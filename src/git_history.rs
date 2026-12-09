// SPDX-License-Identifier: GPL-3.0-or-later
//! Read-only GitLens-style repository history queries for the GUI Git sidebar
//! tab: branch commits, recent log, per-file history, branches, worktrees, and
//! single-commit diff inspection.

use crate::diff::{self, FileDiff};
use crate::git;
use std::path::{Path, PathBuf};

/// Git's well-known empty tree OID, used as the `old` side when inspecting a
/// root commit that has no parent.
const EMPTY_TREE_OID: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

/// One commit row shown in the Git sidebar tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitEntry {
    pub hash: String,
    pub short_hash: String,
    pub author: String,
    pub relative_date: String,
    pub subject: String,
    /// Comma-separated ref decorations (`HEAD -> main, origin/main`), if any.
    pub refs: String,
}

/// One local branch entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BranchEntry {
    pub name: String,
    pub current: bool,
    pub upstream: Option<String>,
    pub track: String,
}

/// One git worktree entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorktreeEntry {
    pub path: PathBuf,
    pub branch: Option<String>,
    pub head_short: String,
    pub is_current: bool,
}

/// Complete read-only snapshot rendered by the Git sidebar pane.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RepoSnapshot {
    pub repo_root: PathBuf,
    pub repo_name: String,
    pub branch: String,
    pub head_short: String,
    pub base_ref: Option<String>,
    pub branch_commits: Vec<CommitEntry>,
    pub recent_commits: Vec<CommitEntry>,
    pub file_path: Option<String>,
    pub file_commits: Vec<CommitEntry>,
    pub branches: Vec<BranchEntry>,
    pub worktrees: Vec<WorktreeEntry>,
}

const LOG_FORMAT: &str = "%H%x1f%h%x1f%an%x1f%cr%x1f%s%x1f%D";

/// Load a read-only history snapshot for `repo_root` and optional repo-relative
/// `active_file_rel`. Safe to call on a background thread.
pub fn load_snapshot(repo_root: &Path, active_file_rel: Option<&str>) -> RepoSnapshot {
    let repo_name = repo_root
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(".")
        .to_owned();

    let branch = git_trimmed(repo_root, &["rev-parse", "--abbrev-ref", "HEAD"])
        .unwrap_or_else(|| "HEAD".into());
    let head_short = git_trimmed(repo_root, &["rev-parse", "--short", "HEAD"]).unwrap_or_default();
    let base_ref = detect_base_ref(repo_root, &branch);

    let branch_commits = match base_ref.as_deref() {
        Some(base) => {
            let range = format!("{base}..HEAD");
            git_log(
                repo_root,
                &["log", &format!("--format={LOG_FORMAT}"), "-n", "50", &range],
            )
        }
        None => Vec::new(),
    };

    let recent_commits = git_log(
        repo_root,
        &["log", &format!("--format={LOG_FORMAT}"), "-n", "50"],
    );

    let file_commits = match active_file_rel.filter(|s| !s.is_empty()) {
        Some(rel) => git_log(
            repo_root,
            &[
                "log",
                "--follow",
                &format!("--format={LOG_FORMAT}"),
                "-n",
                "30",
                "--",
                rel,
            ],
        ),
        None => Vec::new(),
    };

    let branches = load_branches(repo_root);
    let worktrees = load_worktrees(repo_root);

    RepoSnapshot {
        repo_root: repo_root.to_path_buf(),
        repo_name,
        branch,
        head_short,
        base_ref,
        branch_commits,
        recent_commits,
        file_path: active_file_rel.map(str::to_owned),
        file_commits,
        branches,
        worktrees,
    }
}

/// Load the read-only diff of a single commit (`hash^..hash`, or empty tree -> `hash`
/// for root commits).
pub fn load_commit_diff(
    repo_root: &Path,
    hash: &str,
    short_hash: &str,
) -> Result<(git::Source, Vec<FileDiff>), String> {
    let parent_spec = format!("{hash}^");
    let old = git_trimmed(
        repo_root,
        &["rev-parse", "--verify", "--quiet", &parent_spec],
    )
    .unwrap_or_else(|| EMPTY_TREE_OID.to_owned());
    let new = git_trimmed(repo_root, &["rev-parse", "--verify", "--quiet", hash])
        .unwrap_or_else(|| hash.to_owned());
    let source = git::Source::Range {
        old,
        new,
        label: short_hash.to_owned(),
    };
    let files = diff::load(repo_root, &source, None).map_err(|e| e.to_string())?;
    Ok((source, files))
}

fn git_trimmed(repo: &Path, args: &[&str]) -> Option<String> {
    let out = git::run(repo, args).ok()?;
    let s = String::from_utf8_lossy(&out).trim().to_owned();
    (!s.is_empty()).then_some(s)
}

fn detect_base_ref(repo: &Path, current_branch: &str) -> Option<String> {
    let candidates = ["origin/main", "main", "origin/master", "master", "@{u}"];
    for cand in candidates {
        if cand == current_branch {
            continue;
        }
        if git::run(repo, &["rev-parse", "--verify", "--quiet", cand]).is_ok() {
            return Some(cand.to_owned());
        }
    }
    None
}

fn git_log(repo: &Path, args: &[&str]) -> Vec<CommitEntry> {
    let Ok(out) = git::run(repo, args) else {
        return Vec::new();
    };
    parse_log_output(&String::from_utf8_lossy(&out))
}

/// Parse `git log --format=%H%x1f%h%x1f%an%x1f%cr%x1f%s%x1f%D` lines.
pub fn parse_log_output(text: &str) -> Vec<CommitEntry> {
    let mut out = Vec::new();
    for line in text.lines() {
        if line.is_empty() {
            continue;
        }
        let mut parts = line.splitn(6, '\x1f');
        let Some(hash) = parts.next() else { continue };
        let Some(short_hash) = parts.next() else {
            continue;
        };
        let Some(author) = parts.next() else { continue };
        let Some(relative_date) = parts.next() else {
            continue;
        };
        let Some(subject) = parts.next() else {
            continue;
        };
        let refs = parts.next().unwrap_or("").trim().to_owned();
        if hash.is_empty() {
            continue;
        }
        out.push(CommitEntry {
            hash: hash.to_owned(),
            short_hash: short_hash.to_owned(),
            author: author.to_owned(),
            relative_date: relative_date.to_owned(),
            subject: subject.to_owned(),
            refs,
        });
    }
    out
}

fn load_branches(repo: &Path) -> Vec<BranchEntry> {
    let Ok(out) = git::run(
        repo,
        &[
            "branch",
            "--sort=-committerdate",
            "--format=%(HEAD)%09%(refname:short)%09%(upstream:short)%09%(upstream:trackshort)",
        ],
    ) else {
        return Vec::new();
    };
    parse_branches(&String::from_utf8_lossy(&out))
}

/// Parse `git branch --format=%(HEAD)%09%(refname:short)%09%(upstream:short)%09%(upstream:trackshort)`.
pub fn parse_branches(text: &str) -> Vec<BranchEntry> {
    let mut out = Vec::new();
    for line in text.lines().take(30) {
        if line.is_empty() {
            continue;
        }
        let mut parts = line.splitn(4, '\t');
        let head = parts.next().unwrap_or("");
        let Some(name) = parts.next().filter(|s| !s.is_empty()) else {
            continue;
        };
        let upstream = parts
            .next()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let track = parts.next().unwrap_or("").trim().to_owned();
        out.push(BranchEntry {
            name: name.to_owned(),
            current: head.trim() == "*",
            upstream,
            track,
        });
    }
    out
}

fn load_worktrees(repo: &Path) -> Vec<WorktreeEntry> {
    let Ok(out) = git::run(repo, &["worktree", "list", "--porcelain"]) else {
        return Vec::new();
    };
    parse_worktrees(&String::from_utf8_lossy(&out), repo)
}

/// Parse `git worktree list --porcelain` blocks. Both sides are normalized before
/// comparing with `current_root`, since normalizing can rewrite a path (`/tmp` is
/// `/private/tmp` on macOS).
pub fn parse_worktrees(text: &str, current_root: &Path) -> Vec<WorktreeEntry> {
    let current_root = crate::hook_session::normalize_path(current_root);
    let current_root = current_root.as_path();
    let mut out = Vec::new();
    let mut path: Option<PathBuf> = None;
    let mut head_short = String::new();
    let mut branch: Option<String> = None;

    let flush = |out: &mut Vec<WorktreeEntry>,
                 path: &mut Option<PathBuf>,
                 head_short: &mut String,
                 branch: &mut Option<String>| {
        if let Some(p) = path.take() {
            let norm = crate::hook_session::normalize_path(&p);
            let is_current = norm == current_root;
            out.push(WorktreeEntry {
                path: norm,
                branch: branch.take(),
                head_short: std::mem::take(head_short),
                is_current,
            });
        }
    };

    for line in text.lines() {
        if line.trim().is_empty() {
            flush(&mut out, &mut path, &mut head_short, &mut branch);
            continue;
        }
        if let Some(rest) = line.strip_prefix("worktree ") {
            flush(&mut out, &mut path, &mut head_short, &mut branch);
            path = Some(PathBuf::from(rest.trim()));
        } else if let Some(rest) = line.strip_prefix("HEAD ") {
            head_short = rest.trim().chars().take(7).collect();
        } else if let Some(rest) = line.strip_prefix("branch ") {
            let r = rest.trim();
            branch = Some(r.strip_prefix("refs/heads/").unwrap_or(r).to_owned());
        } else if line.trim() == "detached" {
            branch = None;
        }
    }
    flush(&mut out, &mut path, &mut head_short, &mut branch);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_log_handles_refs_and_empty_refs() {
        let raw = "aaaa1111\x1faaaa111\x1fAlice\x1f2 hours ago\x1fAdd git tab\x1fHEAD -> main\n\
                   bbbb2222\x1fbbbb222\x1fBob\x1f1 day ago\x1fInitial commit\x1f\n";
        let commits = parse_log_output(raw);
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0].short_hash, "aaaa111");
        assert_eq!(commits[0].author, "Alice");
        assert_eq!(commits[0].refs, "HEAD -> main");
        assert_eq!(commits[1].subject, "Initial commit");
        assert!(commits[1].refs.is_empty());
    }

    #[test]
    fn parse_branches_extracts_current_and_upstream() {
        let raw = "*\tmain\torigin/main\t>\n \tfeat/inbox\t\t\n";
        let branches = parse_branches(raw);
        assert_eq!(branches.len(), 2);
        assert!(branches[0].current);
        assert_eq!(branches[0].name, "main");
        assert_eq!(branches[0].upstream.as_deref(), Some("origin/main"));
        assert_eq!(branches[0].track, ">");
        assert!(!branches[1].current);
        assert_eq!(branches[1].name, "feat/inbox");
        assert!(branches[1].upstream.is_none());
    }

    #[test]
    fn parse_worktrees_handles_main_and_linked() {
        let raw = "\
worktree /tmp/repo
HEAD 1234567890abcdef
branch refs/heads/main

worktree /tmp/repo-wt
HEAD fedcba0987654321
detached
";
        let wts = parse_worktrees(raw, Path::new("/tmp/repo"));
        assert_eq!(wts.len(), 2);
        assert_eq!(wts[0].branch.as_deref(), Some("main"));
        assert_eq!(wts[0].head_short, "1234567");
        assert!(wts[0].is_current);
        assert_eq!(wts[1].branch, None);
        assert_eq!(wts[1].head_short, "fedcba0");
        assert!(!wts[1].is_current);
    }
}
