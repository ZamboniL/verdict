// SPDX-License-Identifier: GPL-3.0-or-later
//! What verdict compares the working tree with: a base commit, and the versions of
//! files the reviewer approved since.
//!
//! The base commit is saved in `.git/verdict/base.json`. Commits made after it, by
//! the agent or anyone else, stay under review. It moves to HEAD:
//!
//! - when a new turn starts, unless the last review left something unapproved;
//! - when a review approves everything it showed;
//! - whenever HEAD moves to another branch, or off the base commit's line (a reset,
//!   a rebase). What the move brought in isn't a change to review.
//!
//! A merge that brings in work from outside (`git merge origin/main`) moves it to
//! that merge commit, for the same reason. Outside work is a branch that doesn't
//! have the base commit in its history, or one a remote-tracking branch holds. The cost:
//! conflict resolutions in such a merge, and commits made before it, aren't
//! reviewed.
//!
//! Approvals are kept per file in `.git/verdict/approved.json`: the content the
//! reviewer approved, and what the base commit held for the file at the time. An
//! approval counts only while the base commit still holds that; otherwise it's
//! dropped and the file is compared with the base commit again. Nothing here
//! guesses how HEAD moved: a stale approval shows a change again, it never hides
//! one.
//!
//! Approved content sits in git's object database with nothing referring to it, so
//! `git gc` may prune it after a couple of weeks. An approval whose content is gone
//! is dropped the same way.

use crate::git::{self, Entry, Index, Item, Mode, Rev, Status};
use crate::store;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// `base.json`.
#[derive(Serialize, Deserialize, Default, Debug)]
struct State {
    /// The base commit; empty before the repository's first commit.
    #[serde(default)]
    commit: String,
    /// The branch HEAD was on (`refs/heads/...`), empty when detached.
    #[serde(default)]
    branch: String,
    /// A review was opened and hasn't approved everything it showed, so the next
    /// turn keeps this commit.
    #[serde(default)]
    pending: bool,
}

/// An approved version of a file.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Approval {
    /// The base commit's blob for the file when it was approved, empty if it had none.
    pub base: String,
    /// The approved content's blob, or `-` for an approved deletion.
    pub oid: String,
    /// The approved content's mode, as git writes it.
    #[serde(default)]
    pub mode: String,
}

impl Approval {
    fn deleted(&self) -> bool {
        self.oid == "-"
    }

    /// `item` is this approved version, mode included.
    fn is(&self, item: Option<&Item>) -> bool {
        match item {
            None => self.deleted(),
            Some(i) => i.oid == self.oid && Mode::parse(&self.mode).is_none_or(|m| m == i.mode),
        }
    }
}

/// The base commit and the approvals that still hold against it.
#[derive(Debug, PartialEq, Eq)]
pub struct Base {
    /// Empty before the repository's first commit.
    pub commit: String,
    pub approved: BTreeMap<String, Approval>,
}

fn file(repo: &Path, name: &str) -> git::Result<PathBuf> {
    store::dir(repo)
        .map(|d| d.join(name))
        .ok_or_else(|| git::Error::Invalid("not a git repository".into()))
}

/// The file's contents, or `None` when it's missing or doesn't parse, so a corrupt
/// file is handled like a missing one rather than read as the default.
fn read<T: for<'de> Deserialize<'de>>(repo: &Path, name: &str) -> Option<T> {
    let text = std::fs::read_to_string(file(repo, name).ok()?).ok()?;
    serde_json::from_str(&text).ok()
}

fn write<T: Serialize>(repo: &Path, name: &str, value: &T) -> git::Result<()> {
    let path = file(repo, name)?;
    let text = serde_json::to_string(value).map_err(|e| git::Error::Invalid(e.to_string()))?;
    store::write_atomic(&path, text).map_err(git::Error::io(&path.display().to_string()))
}

/// The commit HEAD is on; empty before the first commit.
fn head(repo: &Path) -> String {
    git::run(repo, &["rev-parse", "--verify", "--quiet", "HEAD^{commit}"])
        .map(|o| String::from_utf8_lossy(&o).trim().to_owned())
        .unwrap_or_default()
}

/// The branch HEAD is on, empty when it's detached.
fn branch(repo: &Path) -> String {
    git::run(repo, &["symbolic-ref", "--quiet", "HEAD"])
        .map(|o| String::from_utf8_lossy(&o).trim().to_owned())
        .unwrap_or_default()
}

/// `to` is `from` or has it in its history.
fn descends(repo: &Path, from: &str, to: &str) -> bool {
    from.is_empty()
        || from == to
        || (!to.is_empty() && git::run(repo, &["merge-base", "--is-ancestor", from, to]).is_ok())
}

/// The latest commit on HEAD's line since `base` that brought in work from
/// outside, like `git merge origin/main` or `git pull --ff-only`:
/// - a merge on HEAD's first-parent line with a parent that doesn't have `base`
///   in its history, or that a remote-tracking branch holds;
/// - a commit in `base..head` that a remote-tracking branch points to (e.g. a
///   fast-forward pull).
///
/// Merging a local branch started from `base` or after it only brings in work
/// done since, which stays under review.
fn merged_in(repo: &Path, base: &str, head: &str) -> Option<String> {
    if base.is_empty() || base == head {
        return None;
    }
    let range = format!("{base}..{head}");
    let merge = git::run(
        repo,
        &[
            "rev-list",
            "--first-parent",
            "--merges",
            "--parents",
            &range,
        ],
    )
    .ok()
    .and_then(|out| {
        String::from_utf8_lossy(&out).lines().find_map(|line| {
            let mut ids = line.split_whitespace();
            let merge = ids.next()?;
            let _first = ids.next()?;
            ids.any(|p| !descends(repo, base, p) || fetched(repo, p))
                .then(|| merge.to_owned())
        })
    });
    let ff = fast_forwarded(repo, base, head);
    match (merge, ff) {
        (Some(m), Some(f)) => Some(if descends(repo, &m, &f) { f } else { m }),
        (a, b) => a.or(b),
    }
}

/// The latest commit in `base..head` that a remote-tracking branch points to,
/// such as after `git pull --ff-only`.
fn fast_forwarded(repo: &Path, base: &str, head: &str) -> Option<String> {
    let out = git::run(
        repo,
        &[
            "for-each-ref",
            "--format=%(objectname)",
            &format!("--merged={head}"),
            &format!("--contains={base}"),
            "refs/remotes",
        ],
    )
    .ok()?;
    let mut best: Option<String> = None;
    for oid in String::from_utf8_lossy(&out)
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != base)
    {
        if best
            .as_deref()
            .is_none_or(|b| b != oid && descends(repo, b, oid))
        {
            best = Some(oid.to_owned());
        }
    }
    best
}

/// A remote-tracking branch holds `commit`.
fn fetched(repo: &Path, commit: &str) -> bool {
    git::run(
        repo,
        &[
            "for-each-ref",
            "--count=1",
            "--format=%(refname)",
            "--contains",
            commit,
            "refs/remotes",
        ],
    )
    .is_ok_and(|o| !o.trim_ascii().is_empty())
}

/// The entries `commit` holds for `paths` (none before the first commit).
fn items_at(repo: &Path, commit: &str, paths: &[&str]) -> git::Result<HashMap<String, Item>> {
    if commit.is_empty() || paths.is_empty() {
        return Ok(HashMap::new());
    }
    git::items(repo, Rev::Tree(commit), paths)
}

fn oid_at<'a>(at: &'a HashMap<String, Item>, path: &str) -> &'a str {
    at.get(path).map_or("", |i| i.oid.as_str())
}

/// The base, after HEAD's moves are taken into account, with the approvals that
/// still hold.
pub fn load(repo: &Path) -> git::Result<Base> {
    let (head, branch) = (head(repo), branch(repo));
    // verdict never writes an empty commit with no branch (an unborn HEAD has one),
    // so such a file is corrupt, like the one 0.4.1 wrote for an unparseable file.
    let stored = read::<State>(repo, "base.json")
        .filter(|st| !(st.commit.is_empty() && st.branch.is_empty() && !head.is_empty()));
    let mut st = match stored {
        Some(st) => st,
        None => {
            let st = State {
                commit: head.clone(),
                branch: branch.clone(),
                pending: false,
            };
            migrate(repo, &head);
            write(repo, "base.json", &st)?;
            st
        }
    };
    let mut all: BTreeMap<String, Approval> = read(repo, "approved.json").unwrap_or_default();
    let saved = all.len();
    let to = if st.branch != branch || !descends(repo, &st.commit, &head) {
        Some(head.clone())
    } else {
        merged_in(repo, &st.commit, &head)
    };
    if let Some(to) = to {
        st.commit.clone_from(&to);
        st.branch = branch;
        st.pending = false;
        write(repo, "base.json", &st)?;
        // A file the move left just as the new commit has it (a hard reset threw
        // the approved change away) has nothing left to review.
        let at = items_at(
            repo,
            &to,
            &all.keys().map(String::as_str).collect::<Vec<_>>(),
        )?;
        let present: Vec<&str> = all
            .keys()
            .map(String::as_str)
            .filter(|p| git::on_disk(repo, p))
            .collect();
        let hashes = git::hash_files(repo, &present, git::Hash::Stored)?;
        let on_disk: HashMap<&str, String> = present.into_iter().zip(hashes).collect();
        let settled: Vec<String> = all
            .keys()
            .filter(|p| on_disk.get(p.as_str()).map_or("", String::as_str) == oid_at(&at, p))
            .cloned()
            .collect();
        for p in settled {
            all.remove(&p);
        }
    }
    let approved = holding(repo, &st.commit, all)?;
    if approved.len() != saved {
        write(repo, "approved.json", &approved)?;
    }
    Ok(Base {
        commit: st.commit,
        approved,
    })
}

/// The approvals in `all` that still hold against `commit`.
fn holding(
    repo: &Path,
    commit: &str,
    all: BTreeMap<String, Approval>,
) -> git::Result<BTreeMap<String, Approval>> {
    if all.is_empty() {
        return Ok(all);
    }
    let paths: Vec<&str> = all.keys().map(String::as_str).collect();
    let at = items_at(repo, commit, &paths)?;
    let oids: Vec<&str> = all
        .values()
        .filter(|a| !a.deleted())
        .map(|a| a.oid.as_str())
        .collect();
    let stored = git::present(repo, &oids)?;
    Ok(all
        .into_iter()
        .filter(|(p, a)| oid_at(&at, p) == a.base && (a.deleted() || stored.contains(&a.oid)))
        .collect())
}

/// Move the base to `to`. An approval is dropped once `to` holds its content.
/// Otherwise it's recorded against what `to` holds, except that with `absorb`, a
/// file the commits up to `to` changed takes their version: those commits count
/// as reviewed, and the approval was made against what came before them.
fn advance(
    repo: &Path,
    approved: BTreeMap<String, Approval>,
    to: &str,
    pending: bool,
    absorb: bool,
) -> git::Result<()> {
    let paths: Vec<&str> = approved.keys().map(String::as_str).collect();
    let at = items_at(repo, to, &paths)?;
    let kept: BTreeMap<String, Approval> = approved
        .into_iter()
        .filter_map(|(p, mut a)| {
            let now = oid_at(&at, &p);
            let committed = a.is(at.get(&p));
            let superseded = absorb && now != a.base;
            (!committed && !superseded).then(|| {
                now.clone_into(&mut a.base);
                (p, a)
            })
        })
        .collect();
    write(repo, "approved.json", &kept)?;
    write(
        repo,
        "base.json",
        &State {
            commit: to.to_owned(),
            branch: branch(repo),
            pending,
        },
    )
}

/// A new turn starts: unless the last review left something unapproved, the base
/// moves to HEAD, so what was committed since isn't reviewed again.
#[cfg(test)]
pub fn start_turn(repo: &Path) {
    let Ok(b) = load(repo) else {
        return;
    };
    let pending = read::<State>(repo, "base.json").is_some_and(|s| s.pending);
    let head = head(repo);
    if !pending && b.commit != head {
        let _ = advance(repo, b.approved, &head, false, true);
    }
}

/// A review of the working tree is opening. Until one approves everything, new
/// turns keep the base where it is.
#[cfg(test)]
pub fn mark_pending(repo: &Path) {
    let st = read::<State>(repo, "base.json").or_else(|| {
        load(repo)
            .ok()
            .and_then(|_| read::<State>(repo, "base.json"))
    });
    if let Some(mut st) = st
        && !st.pending
    {
        st.pending = true;
        let _ = write(repo, "base.json", &st);
    }
}

/// Move the base to HEAD and clear saved approvals, so only uncommitted working
/// tree changes remain under review. Returns the new base commit (empty before
/// the first commit).
pub fn reset(repo: &Path) -> git::Result<String> {
    let head = head(repo);
    write(repo, "approved.json", &BTreeMap::<String, Approval>::new())?;
    write(
        repo,
        "base.json",
        &State {
            commit: head.clone(),
            branch: branch(repo),
            pending: false,
        },
    )?;
    Ok(head)
}

/// When verdict's base commit is behind HEAD, returns `(short_commit, count)`
/// where `count` is the number of commits in `base..HEAD`.
pub fn behind_head(repo: &Path) -> Option<(String, usize)> {
    let b = load(repo).ok()?;
    if b.commit.is_empty() {
        return None;
    }
    let head = head(repo);
    if head.is_empty() || b.commit == head {
        return None;
    }
    let range = format!("{}..{head}", b.commit);
    let out = git::run(repo, &["rev-list", "--count", &range]).ok()?;
    let n: usize = String::from_utf8_lossy(&out).trim().parse().ok()?;
    (n > 0).then(|| (b.commit[..b.commit.len().min(7)].to_owned(), n))
}

/// Record approved versions of files: a path with its mode and blob, or `None` for
/// an approved deletion. `everything` says the review approved all it showed, and
/// `shown` is every path it showed. That moves the base to HEAD, but what the review
/// didn't show (other paths under review, a pathspec, another session's files) stays
/// under review: the base commit's version of each is kept as an approval, so it's
/// still the old side after the move.
pub fn record(
    repo: &Path,
    versions: Vec<(String, Option<(Mode, String)>)>,
    everything: bool,
    shown: &HashSet<String>,
) -> git::Result<()> {
    let b = load(repo)?;
    let paths: Vec<&str> = versions.iter().map(|v| v.0.as_str()).collect();
    let at = items_at(repo, &b.commit, &paths)?;
    let unshown: Vec<String> = if everything {
        b.changed(repo)?
            .into_iter()
            .map(|e| e.path)
            .filter(|p| !shown.contains(p) && !b.approved.contains_key(p))
            .collect()
    } else {
        Vec::new()
    };
    let mut approved = b.approved;
    for (path, version) in versions {
        let base = oid_at(&at, &path).to_owned();
        let (oid, mode) = match version {
            Some((mode, oid)) => (oid, mode.as_str().to_owned()),
            None => ("-".to_owned(), String::new()),
        };
        let a = Approval { base, oid, mode };
        // Approving the base commit's own content leaves nothing to remember.
        if a.is(at.get(&path)) {
            approved.remove(&path);
        } else {
            approved.insert(path, a);
        }
    }
    if everything {
        let head = head(repo);
        let paths: Vec<&str> = unshown.iter().map(String::as_str).collect();
        let (then, now) = (
            items_at(repo, &b.commit, &paths)?,
            items_at(repo, &head, &paths)?,
        );
        // Only paths the move changes need their old version kept.
        let mut kept = false;
        for p in unshown {
            let a = match then.get(&p) {
                Some(i) => Approval {
                    base: i.oid.clone(),
                    oid: i.oid.clone(),
                    mode: i.mode.as_str().to_owned(),
                },
                None => Approval {
                    base: String::new(),
                    oid: "-".to_owned(),
                    mode: String::new(),
                },
            };
            if !a.is(now.get(&p)) {
                approved.insert(p, a);
                kept = true;
            }
        }
        return advance(repo, approved, &head, kept, false);
    }
    write(repo, "approved.json", &approved)?;
    write(
        repo,
        "base.json",
        &State {
            commit: b.commit,
            branch: branch(repo),
            pending: true,
        },
    )
}

/// What versions before 0.3 kept: a reviewed index in `.git/verdict/index`. Its
/// differences from HEAD become approvals, and it's removed.
fn migrate(repo: &Path, head: &str) {
    let Ok(dir) = file(repo, "") else {
        return;
    };
    let index = dir.join("index");
    if !index.is_file() {
        return;
    }
    if !head.is_empty()
        && let Ok(out) = git::run_in(
            repo,
            Index::File(&index),
            &["diff-index", "--cached", "-z", "--no-renames", head],
        )
    {
        // ":<old mode> <new mode> <old oid> <new oid> <status>\0<path>\0"
        let mut approved = BTreeMap::new();
        let mut fields = out.split(|b| *b == 0).filter(|f| !f.is_empty());
        while let (Some(meta), Some(p)) = (fields.next(), fields.next()) {
            let Some(p) = git::utf8_path(p) else {
                continue;
            };
            let meta = String::from_utf8_lossy(meta);
            let f: Vec<&str> = meta.trim_start_matches(':').split(' ').collect();
            let [_, new_mode, old_oid, new_oid, _] = f.as_slice() else {
                continue;
            };
            let zero = |o: &str| o.bytes().all(|b| b == b'0');
            approved.insert(
                p,
                Approval {
                    base: if zero(old_oid) {
                        String::new()
                    } else {
                        (*old_oid).to_owned()
                    },
                    oid: if zero(new_oid) {
                        "-".into()
                    } else {
                        (*new_oid).to_owned()
                    },
                    mode: if zero(new_oid) {
                        String::new()
                    } else {
                        (*new_mode).to_owned()
                    },
                },
            );
        }
        let _ = write(repo, "approved.json", &approved);
    }
    let _ = std::fs::remove_file(&index);
    let _ = std::fs::remove_file(dir.join("baseline-head"));
    let _ = git::run(repo, &["update-ref", "-d", "refs/verdict/baseline"]);
}

impl Base {
    /// The tree to diff against: the base commit, or the empty tree.
    fn tree(&self, repo: &Path) -> git::Result<String> {
        if !self.commit.is_empty() {
            return Ok(self.commit.clone());
        }
        let o = git::run_stdin(repo, &["hash-object", "-t", "tree", "--stdin"], b"")?;
        Ok(String::from_utf8_lossy(&o).trim().to_owned())
    }

    /// Files whose working-tree content differs from the base (new files
    /// included): from the approved version when there is one, else from the base
    /// commit.
    pub fn changed(&self, repo: &Path) -> git::Result<Vec<Entry>> {
        let tree = self.tree(repo)?;
        let mut found: BTreeMap<String, Status> = BTreeMap::new();
        // Plumbing, not `git diff`: that one rewrites git's index to refresh its stat
        // data, even with optional locks off, and the agent's own git commands would
        // then fail on index.lock. Files whose stat data is stale are listed as
        // modified, so those are hashed to check.
        let out = git::run(repo, &["diff-index", "-z", "--no-renames", &tree, "--"])?;
        let mut maybe: Vec<(String, String)> = Vec::new();
        // ":<old mode> <new mode> <old oid> <new oid> <status>\0<path>\0"
        let mut fields = out.split(|b| *b == 0).filter(|f| !f.is_empty());
        while let (Some(meta), Some(path)) = (fields.next(), fields.next()) {
            let meta = String::from_utf8_lossy(meta);
            let f: Vec<&str> = meta.trim_start_matches(':').split(' ').collect();
            let [old_mode, new_mode, old_oid, _, st] = f.as_slice() else {
                continue;
            };
            let Some(path) = git::utf8_path(path) else {
                continue;
            };
            let status = match st.as_bytes().first() {
                Some(b'A') => Status::Untracked,
                Some(b'D') => Status::Deleted,
                Some(b'M' | b'T') => {
                    // A mode change is a change even when the content isn't.
                    if old_mode == new_mode {
                        maybe.push((path.clone(), (*old_oid).to_owned()));
                    }
                    Status::Modified
                }
                _ => continue,
            };
            found.insert(path, status);
        }
        let on_disk: Vec<&(String, String)> = maybe
            .iter()
            .filter(|(p, _)| git::on_disk(repo, p))
            .collect();
        let paths: Vec<&str> = on_disk.iter().map(|(p, _)| p.as_str()).collect();
        let hashes = git::hash_files(repo, &paths, git::Hash::Stored)?;
        for ((p, old), h) in on_disk.into_iter().zip(hashes) {
            if *old == h {
                found.remove(p);
            }
        }
        let out = git::run(
            repo,
            &["ls-files", "-z", "--others", "--exclude-standard", "--"],
        )?;
        for p in out.split(|b| *b == 0).filter(|f| !f.is_empty()) {
            let Some(p) = git::utf8_path(p) else {
                continue;
            };
            // Taken out of git's index but still on disk: not deleted.
            let status = match found.get(&p) {
                Some(Status::Deleted) => Status::Modified,
                _ => Status::Untracked,
            };
            found.insert(p, status);
        }
        if !self.approved.is_empty() {
            let present: Vec<&str> = self
                .approved
                .keys()
                .map(String::as_str)
                .filter(|p| git::on_disk(repo, p))
                .collect();
            let hashes = git::hash_files(repo, &present, git::Hash::Stored)?;
            let on_disk: HashMap<&str, String> = present.into_iter().zip(hashes).collect();
            let exec_bit = git::tracks_exec_bit(repo);
            // The file on disk has the approved mode.
            let same_mode = |p: &str, a: &Approval| {
                let Some(m) = Mode::parse(&a.mode) else {
                    return true;
                };
                std::fs::symlink_metadata(repo.join(p))
                    .is_ok_and(|meta| git::worktree_mode(&meta, Some(m), exec_bit) == m)
            };
            for (p, a) in &self.approved {
                let status = match (a.deleted(), on_disk.get(p.as_str())) {
                    (true, None) => None,
                    (true, Some(_)) => Some(Status::Untracked),
                    (false, None) => Some(Status::Deleted),
                    (false, Some(h)) if *h == a.oid && same_mode(p, a) => None,
                    (false, Some(_)) => Some(Status::Modified),
                };
                match status {
                    Some(s) => found.insert(p.clone(), s),
                    None => found.remove(p),
                };
            }
        }
        Ok(found
            .into_iter()
            .map(|(path, status)| Entry { path, status })
            .collect())
    }

    /// The old side of `paths`: the approved version, else the base commit's.
    /// Paths with neither are left out.
    pub fn items(&self, repo: &Path, paths: &[&str]) -> git::Result<HashMap<String, Item>> {
        let mut at = items_at(repo, &self.commit, paths)?;
        for p in paths {
            let Some(a) = self.approved.get(*p) else {
                continue;
            };
            if a.deleted() {
                at.remove(*p);
                continue;
            }
            let mode = Mode::parse(&a.mode)
                .or_else(|| at.get(*p).map(|i| i.mode))
                .unwrap_or(Mode::Regular);
            at.insert(
                (*p).to_owned(),
                Item {
                    mode,
                    oid: a.oid.clone(),
                },
            );
        }
        Ok(at)
    }

    /// A short description of what the old side is, for errors.
    pub fn describe(&self) -> String {
        if self.commit.is_empty() {
            "the empty tree".into()
        } else {
            format!(
                "the base commit {}",
                &self.commit[..self.commit.len().min(12)]
            )
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::testutil::{self, git};

    /// What the old side holds for `path`: the approved version or the base
    /// commit's.
    pub fn blob(dir: &Path, path: &str) -> Option<String> {
        let b = load(dir).unwrap();
        b.items(dir, &[path])
            .unwrap()
            .remove(path)
            .map(|i| String::from_utf8(git::blobs(dir, &[&i.oid]).unwrap().remove(0)).unwrap())
    }

    pub fn changed(dir: &Path) -> Vec<String> {
        load(dir)
            .unwrap()
            .changed(dir)
            .unwrap()
            .into_iter()
            .map(|e| e.path)
            .collect()
    }

    /// Approve the working tree's version of `path` (deleted if it's gone).
    pub fn approve(dir: &Path, path: &str, everything: bool) {
        let v = std::fs::read(dir.join(path))
            .ok()
            .map(|c| (Mode::Regular, git::hash_object(dir, &c).unwrap()));
        let shown = HashSet::from([path.to_owned()]);
        record(dir, vec![(path.to_owned(), v)], everything, &shown).unwrap();
    }

    /// Paths whose content is approved.
    fn approved_paths(dir: &Path) -> std::collections::HashSet<String> {
        load(dir).unwrap().approved.into_keys().collect()
    }

    fn commit(dir: &Path, msg: &str) {
        git(dir, &["add", "-A"]);
        git(dir, &["commit", "-qm", msg]);
    }

    #[test]
    fn unreadable_base_json_is_treated_as_missing() {
        let dir = testutil::repo("base-unreadable");
        std::fs::write(dir.join("a.txt"), "one\n").unwrap();
        commit(&dir, "c1");
        assert!(changed(&dir).is_empty());
        git(&dir, &["checkout", "-q", "--detach"]);
        std::fs::write(store::dir(&dir).unwrap().join("base.json"), "").unwrap();
        // Nothing changed since HEAD: an unreadable base.json mustn't make the empty
        // tree the base and show every file as added.
        assert!(changed(&dir).is_empty(), "{:?}", changed(&dir));
        assert_eq!(load(&dir).unwrap().commit, head(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_base_json_with_no_commit_and_no_branch_is_treated_as_missing() {
        let dir = testutil::repo("base-poisoned");
        std::fs::write(dir.join("a.txt"), "one\n").unwrap();
        commit(&dir, "c1");
        assert!(changed(&dir).is_empty());
        git(&dir, &["checkout", "-q", "--detach"]);
        // What 0.4.1 wrote after reading an unparseable base.json while detached.
        std::fs::write(
            store::dir(&dir).unwrap().join("base.json"),
            r#"{"commit":"","branch":"","pending":true}"#,
        )
        .unwrap();
        assert!(changed(&dir).is_empty(), "{:?}", changed(&dir));
        assert_eq!(load(&dir).unwrap().commit, head(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn commits_stay_under_review_until_a_turn_starts_clear() {
        let dir = testutil::repo("base-commit");
        std::fs::write(dir.join("a.txt"), "one\n").unwrap();
        commit(&dir, "c1");
        assert!(changed(&dir).is_empty());
        // The agent edits, stages, commits and amends during the turn.
        std::fs::write(dir.join("a.txt"), "two\n").unwrap();
        std::fs::write(dir.join("b.txt"), "new\n").unwrap();
        git(&dir, &["add", "."]);
        assert_eq!(changed(&dir), ["a.txt", "b.txt"]);
        commit(&dir, "c2");
        git(&dir, &["commit", "-q", "--amend", "-m", "c2 again"]);
        assert_eq!(changed(&dir), ["a.txt", "b.txt"]);
        assert_eq!(blob(&dir, "a.txt").as_deref(), Some("one\n"));
        // A review that leaves something unapproved keeps the base for the next turn.
        mark_pending(&dir);
        approve(&dir, "b.txt", false);
        assert_eq!(changed(&dir), ["a.txt"]);
        start_turn(&dir);
        assert_eq!(changed(&dir), ["a.txt"]);
        // Approving everything moves the base to HEAD; nothing is left to remember.
        approve(&dir, "a.txt", true);
        assert!(changed(&dir).is_empty());
        assert_eq!(load(&dir).unwrap().commit, head(&dir));
        assert!(approved_paths(&dir).is_empty());
        // The user's own commit between turns is taken as it is, even in a file
        // with an approved change that isn't committed.
        std::fs::write(dir.join("a.txt"), "two\napproved\n").unwrap();
        approve(&dir, "a.txt", true);
        std::fs::write(dir.join("a.txt"), "two\napproved\nmine\n").unwrap();
        std::fs::write(dir.join("c.txt"), "mine\n").unwrap();
        commit(&dir, "c3");
        assert_eq!(changed(&dir), ["a.txt", "c.txt"]);
        start_turn(&dir);
        assert!(changed(&dir).is_empty());
        assert!(approved_paths(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn approvals_survive_a_move_of_the_base_and_show_later_edits_alone() {
        let dir = testutil::repo("base-approved");
        std::fs::write(dir.join("a.txt"), "one\n").unwrap();
        commit(&dir, "c1");
        std::fs::write(dir.join("a.txt"), "one\ntwo\n").unwrap();
        std::fs::write(dir.join("x.txt"), "x\n").unwrap();
        approve(&dir, "a.txt", false);
        assert_eq!(changed(&dir), ["x.txt"]);
        // The agent commits a and x; x is still unreviewed, so the base stays.
        commit(&dir, "c2");
        start_turn(&dir);
        assert_eq!(changed(&dir), ["x.txt"]);
        // A later edit to an approved file is compared with the approved version.
        std::fs::write(dir.join("a.txt"), "one\ntwo\nthree\n").unwrap();
        assert_eq!(blob(&dir, "a.txt").as_deref(), Some("one\ntwo\n"));
        // Approving everything moves the base to HEAD, which holds a's approved
        // version, so that approval is dropped and the edit still shows.
        approve(&dir, "x.txt", false);
        approve(&dir, "a.txt", true);
        assert!(changed(&dir).is_empty());
        assert_eq!(load(&dir).unwrap().commit, head(&dir));
        assert_eq!(approved_paths(&dir), ["a.txt".to_owned()].into());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn leaving_the_base_line_moves_the_base_to_head() {
        let dir = testutil::repo("base-switch");
        std::fs::write(dir.join("a.txt"), "one\n").unwrap();
        std::fs::write(dir.join("b.txt"), "b\n").unwrap();
        commit(&dir, "c1");
        git(&dir, &["checkout", "-qb", "side"]);
        std::fs::write(dir.join("a.txt"), "side\n").unwrap();
        std::fs::write(dir.join("c.txt"), "c\n").unwrap();
        commit(&dir, "on side");
        git(&dir, &["checkout", "-q", "main"]);
        assert!(changed(&dir).is_empty());
        // An approved change to b, and an agent change in d, carried across.
        std::fs::write(dir.join("b.txt"), "b approved\n").unwrap();
        approve(&dir, "b.txt", false);
        std::fs::write(dir.join("d.txt"), "agent\n").unwrap();
        // Switching branches mid-turn: what side brought in isn't reviewed.
        git(&dir, &["checkout", "-q", "side"]);
        assert_eq!(changed(&dir), ["d.txt"]);
        assert_eq!(blob(&dir, "a.txt").as_deref(), Some("side\n"));
        assert_eq!(blob(&dir, "b.txt").as_deref(), Some("b approved\n"));
        // A hard reset throws the approved change away: nothing left in b.
        git(&dir, &["reset", "-q", "--hard", "main"]);
        assert_eq!(changed(&dir), ["d.txt"]);
        assert!(approved_paths(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn merging_outside_work_moves_the_base_to_the_merge() {
        let dir = testutil::repo("base-merge");
        std::fs::write(dir.join("a.txt"), "one\n").unwrap();
        commit(&dir, "c1");
        // Someone else's work on main, and a branch started from the base.
        git(&dir, &["checkout", "-qb", "other"]);
        std::fs::write(dir.join("theirs.txt"), "theirs\n").unwrap();
        commit(&dir, "theirs");
        git(&dir, &["checkout", "-q", "main"]);
        git(&dir, &["checkout", "-qb", "feature"]);
        // The base sits on `feature`, past the point `other` forked from.
        std::fs::write(dir.join("f.txt"), "f\n").unwrap();
        commit(&dir, "feature");
        assert!(changed(&dir).is_empty());
        // The agent commits, merges a branch of its own, then merges `other`.
        std::fs::write(dir.join("before.txt"), "before\n").unwrap();
        commit(&dir, "before");
        git(&dir, &["checkout", "-qb", "mine"]);
        std::fs::write(dir.join("mine.txt"), "mine\n").unwrap();
        commit(&dir, "mine");
        git(&dir, &["checkout", "-q", "feature"]);
        git(&dir, &["merge", "-q", "--no-ff", "--no-edit", "mine"]);
        assert_eq!(changed(&dir), ["before.txt", "mine.txt"]);
        git(&dir, &["merge", "-q", "--no-edit", "other"]);
        let merge = head(&dir);
        // What the merge brought in isn't reviewed; work after it is.
        std::fs::write(dir.join("after.txt"), "after\n").unwrap();
        commit(&dir, "after");
        std::fs::write(dir.join("a.txt"), "two\n").unwrap();
        assert_eq!(changed(&dir), ["a.txt", "after.txt"]);
        assert_eq!(load(&dir).unwrap().commit, merge);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_approved_blob_drops_the_approval() {
        let dir = testutil::repo("base-gc");
        std::fs::write(dir.join("a.txt"), "one\n").unwrap();
        commit(&dir, "c1");
        std::fs::write(dir.join("a.txt"), "two\n").unwrap();
        let mut approved = BTreeMap::new();
        approved.insert(
            "a.txt".to_owned(),
            Approval {
                base: items_at(&dir, &head(&dir), &["a.txt"]).unwrap()["a.txt"]
                    .oid
                    .clone(),
                oid: "1".repeat(40),
                mode: "100644".into(),
            },
        );
        load(&dir).unwrap();
        write(&dir, "approved.json", &approved).unwrap();
        assert_eq!(changed(&dir), ["a.txt"]);
        assert!(approved_paths(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_old_reviewed_index_becomes_approvals() {
        let dir = testutil::repo("base-migrate");
        std::fs::write(dir.join("a.txt"), "one\n").unwrap();
        std::fs::write(dir.join("gone.txt"), "bye\n").unwrap();
        commit(&dir, "c1");
        std::fs::write(dir.join("a.txt"), "two\n").unwrap();
        std::fs::remove_file(dir.join("gone.txt")).unwrap();
        // What 0.2 left: a reviewed index with a's change and gone's deletion.
        let index = dir.join(".git/verdict/index");
        std::fs::create_dir_all(index.parent().unwrap()).unwrap();
        std::fs::copy(dir.join(".git/index"), &index).unwrap();
        let env = |args: &[&str]| {
            let out = std::process::Command::new("git")
                .arg("-C")
                .arg(&dir)
                .env("GIT_INDEX_FILE", &index)
                .args(args)
                .output()
                .unwrap();
            assert!(out.status.success());
        };
        env(&["add", "-A"]);
        git(&dir, &["update-ref", "refs/verdict/baseline", "HEAD"]);
        assert!(changed(&dir).is_empty());
        assert!(!index.exists());
        assert!(
            std::process::Command::new("git")
                .arg("-C")
                .arg(&dir)
                .args(["rev-parse", "--verify", "--quiet", "refs/verdict/baseline"])
                .output()
                .unwrap()
                .stdout
                .is_empty()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn works_before_the_first_commit() {
        let dir = testutil::repo("base-unborn");
        std::fs::write(dir.join("a.txt"), "one\n").unwrap();
        assert_eq!(changed(&dir), ["a.txt"]);
        approve(&dir, "a.txt", false);
        assert!(changed(&dir).is_empty());
        commit(&dir, "c1");
        // The first commit is a descendant of "nothing", so the approval holds.
        assert!(changed(&dir).is_empty());
        approve(&dir, "a.txt", true);
        assert_eq!(load(&dir).unwrap().commit, head(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fast_forward_pull_moves_the_base_to_the_remote_commit() {
        let dir = testutil::repo("base-ff-pull");
        std::fs::write(dir.join("a.txt"), "one\n").unwrap();
        commit(&dir, "c1");
        assert!(changed(&dir).is_empty());
        // Simulate a fast-forward pull from origin/main (even with pending=true),
        // followed by a local commit on top.
        mark_pending(&dir);
        std::fs::write(dir.join("pulled.txt"), "from remote\n").unwrap();
        commit(&dir, "pulled");
        let pulled = head(&dir);
        git(&dir, &["update-ref", "refs/remotes/origin/main", &pulled]);
        std::fs::write(dir.join("local.txt"), "local\n").unwrap();
        commit(&dir, "local");
        // Pulled commit is no longer shown; only the local commit after it stays.
        assert_eq!(changed(&dir), ["local.txt"]);
        assert_eq!(load(&dir).unwrap().commit, pulled);
        assert!(!read::<State>(&dir, "base.json").unwrap().pending);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reset_moves_base_to_head_and_clears_approvals_and_pending() {
        let dir = testutil::repo("base-reset");
        std::fs::write(dir.join("a.txt"), "one\n").unwrap();
        commit(&dir, "c1");
        assert!(changed(&dir).is_empty());
        mark_pending(&dir);
        std::fs::write(dir.join("a.txt"), "two\n").unwrap();
        commit(&dir, "c2");
        std::fs::write(dir.join("b.txt"), "uncommitted\n").unwrap();
        assert_eq!(behind_head(&dir).map(|(_, n)| n), Some(1));
        assert_eq!(changed(&dir), ["a.txt", "b.txt"]);

        let new_base = reset(&dir).unwrap();
        assert_eq!(new_base, head(&dir));
        assert_eq!(behind_head(&dir), None);
        assert!(!read::<State>(&dir, "base.json").unwrap().pending);
        assert!(approved_paths(&dir).is_empty());
        assert_eq!(changed(&dir), ["b.txt"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
