// SPDX-License-Identifier: GPL-3.0-or-later
//! The reviewed baseline: what verdict compares the working tree with.
//!
//! It's an index file of verdict's own, `.git/verdict/index`, holding each file as
//! the reviewer last accepted it. Approving a hunk writes it here, and nothing
//! else does, so whatever the agent does with git, `git add`, `git commit` and the
//! rest, its changes stay under review until someone reviews them. verdict never
//! changes git's index or the working tree.
//!
//! The first time verdict needs the baseline it copies git's index, so what was
//! staged before verdict ever ran counts as reviewed, as it did when approving
//! meant staging.
//!
//! The baseline follows HEAD when HEAD moves for any reason other than new
//! commits: a checkout, a pull, a reset, a rebase. Each file the move changed
//! takes its new version, unless the reviewer had approved a change to it that
//! the move didn't bring along; and a file left just as HEAD has it (a reset
//! threw the change away) takes HEAD's version. Commits made here (`git commit`,
//! `--amend`) leave the baseline as it is, so what they hold is still reviewed.
//!
//! `git gc` doesn't know about the index file, so approved content only it holds
//! could be pruned. Every change to the baseline also records it as a commit at
//! `refs/verdict/baseline`, which keeps that content reachable.

use crate::git::{self, Index, IndexOp, Mode, Rev};
use crate::store;
use std::path::{Path, PathBuf};

/// The baseline's index file, created and brought up to date with HEAD first.
pub fn path(repo: &Path) -> git::Result<PathBuf> {
    let dir = store::dir(repo).ok_or_else(|| git::Error::Invalid("not a git repository".into()))?;
    let index = dir.join("index");
    let head_file = dir.join("baseline-head");
    let head = head(repo);
    if !index.is_file() {
        seed(repo, &index)?;
        save_head(&head_file, &head)?;
        pin(repo, &index);
        return Ok(index);
    }
    let was = std::fs::read_to_string(&head_file)
        .map(|s| s.trim().to_owned())
        .ok();
    match was {
        Some(was) if was == head => {}
        Some(was) => {
            if !committed_here(repo, &was, &head) {
                follow(repo, &index, &was, &head)?;
                pin(repo, &index);
            }
            save_head(&head_file, &head)?;
        }
        // An index without its HEAD: we can't tell how HEAD moved. Keep it.
        None => save_head(&head_file, &head)?,
    }
    Ok(index)
}

/// Accept the working tree's version of `paths` (every file when empty) as
/// reviewed, without a review.
pub fn accept(repo: &Path, paths: &[String]) -> git::Result<()> {
    let index = path(repo)?;
    let mut args = vec!["add", "-A", "--"];
    args.extend(paths.iter().map(String::as_str));
    git::run_in(repo, Index::File(&index), &args)?;
    pin(repo, &index);
    Ok(())
}

/// Make every change in `ops` to the baseline, all or none.
pub fn write(repo: &Path, ops: &[IndexOp]) -> git::Result<()> {
    if ops.is_empty() {
        return Ok(());
    }
    let index = path(repo)?;
    git::update_index(repo, Index::File(&index), ops)?;
    pin(repo, &index);
    Ok(())
}

/// Point `refs/verdict/baseline` at a commit of the baseline, so `git gc` keeps
/// what it holds. Best effort: a baseline git can't write as a tree (one copied
/// from an index in the middle of a merge conflict) goes without, and so does a
/// failure here, since the review itself doesn't need the ref.
fn pin(repo: &Path, index: &Path) {
    let run = |args: &[&str]| {
        git::run_in(repo, Index::File(index), args)
            .ok()
            .map(|o| String::from_utf8_lossy(&o).trim().to_owned())
    };
    let Some(tree) = run(&["write-tree"]) else {
        return;
    };
    let Some(commit) = run(&[
        "-c",
        "user.name=verdict",
        "-c",
        "user.email=verdict@localhost",
        "commit-tree",
        &tree,
        "-m",
        "verdict: reviewed baseline",
    ]) else {
        return;
    };
    let _ = run(&["update-ref", "refs/verdict/baseline", &commit]);
}

/// HEAD's commit id, or "" before the first commit.
fn head(repo: &Path) -> String {
    git::run(repo, &["rev-parse", "--verify", "--quiet", "HEAD^{commit}"])
        .map(|o| String::from_utf8_lossy(&o).trim().to_owned())
        .unwrap_or_default()
}

fn save_head(file: &Path, head: &str) -> git::Result<()> {
    store::write_atomic(file, format!("{head}\n")).map_err(git::Error::io(&file.to_string_lossy()))
}

/// Start the baseline as a copy of git's index (empty if there's none yet).
fn seed(repo: &Path, index: &Path) -> git::Result<()> {
    let name = index.to_string_lossy();
    let real = git::git_dir(repo).map(|d| d.join("index"));
    match real.and_then(|r| std::fs::read(r).ok()) {
        Some(bytes) => store::write_atomic(index, bytes).map_err(git::Error::io(&name)),
        None => {
            if let Some(d) = index.parent() {
                std::fs::create_dir_all(d).map_err(git::Error::io(&name))?;
            }
            git::run_in(repo, Index::File(index), &["read-tree", "--empty"]).map(|_| ())
        }
    }
}

/// Whether HEAD got from `was` to `now` only by commits made here: every reflog
/// entry since HEAD was at `was` is a commit (an amend included, a merge's not).
/// Without a reflog that says, a move forward counts as commits.
fn committed_here(repo: &Path, was: &str, now: &str) -> bool {
    let log = git::run(repo, &["log", "-g", "--format=%H %gs", "-n", "500", "HEAD"])
        .map(|o| String::from_utf8_lossy(&o).into_owned())
        .unwrap_or_default();
    let mut seen = false;
    for line in log.lines() {
        let (id, subject) = line.split_once(' ').unwrap_or((line, ""));
        if id == was {
            return true;
        }
        seen = true;
        let commit = subject.starts_with("commit:")
            || subject.starts_with("commit (amend):")
            || subject.starts_with("commit (initial):");
        if !commit {
            return false;
        }
    }
    // The whole reflog is commits from an unborn HEAD.
    if seen && was.is_empty() {
        return true;
    }
    !was.is_empty()
        && !now.is_empty()
        && git::run(repo, &["merge-base", "--is-ancestor", was, now]).is_ok()
}

/// HEAD moved from `was` to `now` some other way: carry the move into the
/// baseline. A file the move changed takes its version at `now`, unless the
/// baseline holds something other than its version at `was` (an approved change
/// not committed), which stays.
fn follow(repo: &Path, index: &Path, was: &str, now: &str) -> git::Result<()> {
    let empty = || -> git::Result<String> {
        let o = git::run_stdin(repo, &["hash-object", "-t", "tree", "--stdin"], b"")?;
        Ok(String::from_utf8_lossy(&o).trim().to_owned())
    };
    let was = if was.is_empty() {
        empty()?
    } else {
        was.to_owned()
    };
    let now = if now.is_empty() {
        empty()?
    } else {
        now.to_owned()
    };
    let out = git::run(repo, &["diff-tree", "-r", "-z", "--no-renames", &was, &now])?;
    // ":<old mode> <new mode> <old oid> <new oid> <status>\0<path>\0"
    let mut moved = Vec::new();
    let mut fields = out.split(|b| *b == 0).filter(|f| !f.is_empty());
    while let (Some(meta), Some(p)) = (fields.next(), fields.next()) {
        let meta = String::from_utf8_lossy(meta);
        let f: Vec<&str> = meta.trim_start_matches(':').split(' ').collect();
        let [old_mode, new_mode, old_oid, new_oid, _] = f.as_slice() else {
            continue;
        };
        let side = |mode: &str, oid: &str| Mode::parse(mode).map(|m| (m, oid.to_owned()));
        moved.push((
            String::from_utf8_lossy(p).into_owned(),
            side(old_mode, old_oid),
            side(new_mode, new_oid),
        ));
    }
    if moved.is_empty() {
        return Ok(());
    }
    let paths: Vec<&str> = moved.iter().map(|m| m.0.as_str()).collect();
    let base = git::items(repo, Rev::Index(Index::File(index)), &paths)?;
    let ops: Vec<IndexOp> = moved
        .iter()
        .filter(|(p, before, _)| base.get(p).map(|i| (i.mode, i.oid.clone())) == *before)
        .map(|(p, _, after)| match after {
            Some((mode, oid)) => IndexOp::Set {
                path: p.clone(),
                mode: *mode,
                oid: oid.clone(),
            },
            None => IndexOp::Remove { path: p.clone() },
        })
        .collect();
    git::update_index(repo, Index::File(index), &ops)?;
    settle(repo, index, &now)
}

/// Files that are now just as they are at `now` take that version: nothing in
/// them is new since the move.
fn settle(repo: &Path, index: &Path, now: &str) -> git::Result<()> {
    let entries = git::changed(repo, Index::File(index))?;
    if entries.is_empty() {
        return Ok(());
    }
    let paths: Vec<&str> = entries.iter().map(|e| e.path.as_str()).collect();
    let at_now = git::items(repo, Rev::Tree(now), &paths)?;
    let present: Vec<&str> = paths
        .iter()
        .copied()
        .filter(|p| repo.join(p).is_file())
        .collect();
    let hashes = git::hash_files(repo, &present, git::Hash::Stored)?;
    let on_disk: std::collections::HashMap<&str, String> =
        present.into_iter().zip(hashes).collect();
    let ops: Vec<IndexOp> = paths
        .iter()
        .filter_map(|p| match (at_now.get(*p), on_disk.get(p)) {
            (Some(i), Some(h)) if i.oid == *h => Some(IndexOp::Set {
                path: (*p).to_owned(),
                mode: i.mode,
                oid: i.oid.clone(),
            }),
            (None, None) => Some(IndexOp::Remove {
                path: (*p).to_owned(),
            }),
            _ => None,
        })
        .collect();
    git::update_index(repo, Index::File(index), &ops)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::testutil::{self, git};

    /// What the baseline holds for `path`.
    pub fn blob(dir: &Path, path: &str) -> Option<String> {
        let index = super::path(dir).unwrap();
        git::items(dir, Rev::Index(Index::File(&index)), &[path])
            .unwrap()
            .remove(path)
            .map(|i| String::from_utf8(git::blobs(dir, &[&i.oid]).unwrap().remove(0)).unwrap())
    }

    fn changed(dir: &Path) -> Vec<String> {
        let index = super::path(dir).unwrap();
        let mut v: Vec<String> = git::changed(dir, Index::File(&index))
            .unwrap()
            .into_iter()
            .map(|e| e.path)
            .collect();
        v.sort();
        v
    }

    #[test]
    fn staging_and_committing_keep_changes_under_review() {
        let dir = testutil::repo("baseline-commit");
        std::fs::write(dir.join("a.txt"), "one\n").unwrap();
        git(&dir, &["add", "."]);
        git(&dir, &["commit", "-qm", "c1"]);
        assert!(changed(&dir).is_empty());
        std::fs::write(dir.join("a.txt"), "two\n").unwrap();
        std::fs::write(dir.join("b.txt"), "new\n").unwrap();
        git(&dir, &["add", "."]);
        assert_eq!(changed(&dir), ["a.txt", "b.txt"]);
        git(&dir, &["commit", "-qm", "c2"]);
        assert_eq!(changed(&dir), ["a.txt", "b.txt"]);
        git(&dir, &["commit", "-q", "--amend", "-m", "c2 again"]);
        assert_eq!(changed(&dir), ["a.txt", "b.txt"]);
        assert_eq!(blob(&dir, "a.txt").as_deref(), Some("one\n"));
        // The baseline is kept from gc by a ref.
        let pinned = git(&dir, &["show", "refs/verdict/baseline:a.txt"]);
        assert_eq!(pinned, "one\n");
        // Accepting by hand.
        accept(&dir, &["b.txt".into()]).unwrap();
        assert_eq!(changed(&dir), ["a.txt"]);
        accept(&dir, &[]).unwrap();
        assert!(changed(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn first_use_copies_the_index() {
        let dir = testutil::repo("baseline-seed");
        std::fs::write(dir.join("a.txt"), "one\n").unwrap();
        git(&dir, &["add", "."]);
        git(&dir, &["commit", "-qm", "c1"]);
        std::fs::write(dir.join("a.txt"), "two\n").unwrap();
        git(&dir, &["add", "."]);
        std::fs::write(dir.join("a.txt"), "three\n").unwrap();
        assert_eq!(blob(&dir, "a.txt").as_deref(), Some("two\n"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn checkouts_and_resets_move_the_baseline() {
        let dir = testutil::repo("baseline-follow");
        std::fs::write(dir.join("a.txt"), "one\n").unwrap();
        std::fs::write(dir.join("b.txt"), "b\n").unwrap();
        git(&dir, &["add", "."]);
        git(&dir, &["commit", "-qm", "c1"]);
        git(&dir, &["checkout", "-qb", "side"]);
        std::fs::write(dir.join("a.txt"), "side\n").unwrap();
        std::fs::write(dir.join("c.txt"), "c\n").unwrap();
        git(&dir, &["add", "."]);
        git(&dir, &["commit", "-qm", "on side"]);
        git(&dir, &["checkout", "-q", "main"]);
        // The baseline starts on main, with b.txt's change approved.
        assert!(changed(&dir).is_empty());
        std::fs::write(dir.join("b.txt"), "b approved\n").unwrap();
        accept(&dir, &[]).unwrap();
        // Switching branches isn't a change to review; the approval stays.
        git(&dir, &["checkout", "-q", "side"]);
        assert!(changed(&dir).is_empty());
        assert_eq!(blob(&dir, "a.txt").as_deref(), Some("side\n"));
        assert_eq!(blob(&dir, "b.txt").as_deref(), Some("b approved\n"));
        assert_eq!(blob(&dir, "c.txt").as_deref(), Some("c\n"));
        // An agent change carried across a checkout stays under review.
        std::fs::write(dir.join("d.txt"), "agent\n").unwrap();
        git(&dir, &["checkout", "-q", "main"]);
        assert_eq!(changed(&dir), ["d.txt"]);
        assert_eq!(blob(&dir, "a.txt").as_deref(), Some("one\n"));
        // A hard reset throws the approved change away: nothing left to review in b.
        git(&dir, &["reset", "-q", "--hard", "side"]);
        assert_eq!(changed(&dir), ["d.txt"]);
        assert_eq!(blob(&dir, "b.txt").as_deref(), Some("b\n"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
