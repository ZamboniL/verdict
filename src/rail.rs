// SPDX-License-Identifier: GPL-3.0-or-later
//! File rail organization shared by both interfaces:
//! - Quick filters: undecided only, flagged only, and path/glob matching.
//! - Toggleable collapsible directory tree with path compaction and per-folder
//!   progress/risk summaries for folder-level fold and approve actions.

use crate::diff::{Decision, FileDiff};
use crate::review::Review;
use crate::risk::Insight;
use globset::GlobBuilder;
use std::collections::{BTreeMap, HashSet};

/// The file rail's layout and filters, kept the same way by both interfaces.
#[derive(Default)]
pub struct Rail {
    /// A collapsible directory tree (`true`) or a flat list in review order.
    pub tree: bool,
    pub filter: RailFilter,
    /// Directories closed in the tree, by full path.
    collapsed_dirs: HashSet<String>,
}

impl Rail {
    /// The rows to show for `r`'s files, and how many files pass the filters.
    pub fn rows(&self, r: &Review) -> (Vec<RailRow>, usize) {
        let visible = self.filter.filter_files(&r.files, &r.insight);
        let rows = build_rail_rows(
            &r.files,
            &r.insight,
            &r.collapsed,
            &visible,
            self.tree,
            &self.collapsed_dirs,
        );
        (rows, visible.len())
    }

    /// Open the directory at `path` in the tree if it's closed, or close it.
    pub fn toggle_dir(&mut self, path: &str) {
        if !self.collapsed_dirs.remove(path) {
            self.collapsed_dirs.insert(path.to_owned());
        }
    }
}

/// Quick filters applied to the file rail.
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct RailFilter {
    /// Show only files that still have at least one undecided (pending) hunk.
    pub undecided_only: bool,
    /// Show only files that have at least one risk flag.
    pub flagged_only: bool,
    /// Filter files by path substring or glob (e.g. `*.rs`, `src/ui/**`).
    pub path_query: String,
}

impl RailFilter {
    pub fn is_active(&self) -> bool {
        self.undecided_only || self.flagged_only || !self.path_query.trim().is_empty()
    }

    pub fn clear(&mut self) {
        self.undecided_only = false;
        self.flagged_only = false;
        self.path_query.clear();
    }

    /// Return the indices of `files` that pass all active filters, preserving order.
    pub fn filter_files(&self, files: &[FileDiff], insight: &[Insight]) -> Vec<usize> {
        if !self.is_active() {
            return (0..files.len()).collect();
        }
        let path_matcher = PathMatcher::compile(&self.path_query);
        files
            .iter()
            .enumerate()
            .filter(|&(fi, f)| {
                if self.undecided_only && !f.hunks.iter().any(|h| h.decision == Decision::Pending) {
                    return false;
                }
                if self.flagged_only && !insight.get(fi).is_some_and(|ins| !ins.flags.is_empty()) {
                    return false;
                }
                if !path_matcher.matches(&f.path, f.old_path.as_deref()) {
                    return false;
                }
                true
            })
            .map(|(fi, _)| fi)
            .collect()
    }
}

enum PathMatcher {
    All,
    Substring(String),
    Globs(Vec<globset::GlobMatcher>),
}

impl PathMatcher {
    fn compile(raw: &str) -> Self {
        let q = raw.trim();
        if q.is_empty() {
            return Self::All;
        }
        let is_glob = q.contains('*') || q.contains('?') || q.contains('[') || q.contains('{');
        if !is_glob {
            return Self::Substring(q.to_ascii_lowercase());
        }
        let mut matchers = Vec::new();
        let mut push = |pat: &str| {
            if let Ok(g) = GlobBuilder::new(pat)
                .case_insensitive(true)
                .literal_separator(false)
                .build()
            {
                matchers.push(g.compile_matcher());
            }
        };
        push(q);
        // If the user typed `*.rs` without a directory prefix, also match nested paths.
        if !q.contains('/') {
            push(&format!("**/{q}"));
        }
        if matchers.is_empty() {
            Self::Substring(q.to_ascii_lowercase())
        } else {
            Self::Globs(matchers)
        }
    }

    fn matches(&self, path: &str, old_path: Option<&str>) -> bool {
        match self {
            Self::All => true,
            Self::Substring(needle) => {
                path.to_ascii_lowercase().contains(needle)
                    || old_path.is_some_and(|o| o.to_ascii_lowercase().contains(needle))
            }
            Self::Globs(globs) => globs
                .iter()
                .any(|g| g.is_match(path) || old_path.is_some_and(|o| g.is_match(o))),
        }
    }
}

/// One visible row in the file rail (either a directory header or a file entry).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RailRow {
    Dir {
        /// Full directory path relative to repo root (e.g. `src/ui/gui`).
        path: String,
        /// Display segment, compacted across single-child directories (e.g. `ui/gui`).
        label: String,
        depth: usize,
        collapsed: bool,
        /// Indices into `Review::files` of all visible files under this directory.
        file_indices: Vec<usize>,
        decided: usize,
        total: usize,
        has_reject: bool,
        has_risk: bool,
        /// True when every visible file under this directory is currently folded in the diff.
        all_folded: bool,
    },
    File {
        fi: usize,
        depth: usize,
    },
}

#[derive(Default)]
struct TreeNode {
    dirs: BTreeMap<String, TreeNode>,
    files: Vec<usize>,
}

impl TreeNode {
    fn insert(&mut self, components: &[&str], fi: usize) {
        if components.len() <= 1 {
            self.files.push(fi);
            return;
        }
        self.dirs
            .entry(components[0].to_owned())
            .or_default()
            .insert(&components[1..], fi);
    }

    fn collect_all_files(&self, out: &mut Vec<usize>) {
        out.extend_from_slice(&self.files);
        for child in self.dirs.values() {
            child.collect_all_files(out);
        }
    }
}

/// Build the ordered rows to render in the file rail.
///
/// In flat mode (`tree_mode == false`), returns one [`RailRow::File`] per visible file
/// in its original review order. In tree mode, groups visible files into a sorted
/// collapsible directory tree with single-child directory compaction.
fn build_rail_rows(
    files: &[FileDiff],
    insight: &[Insight],
    folded_files: &HashSet<usize>,
    visible_files: &[usize],
    tree_mode: bool,
    collapsed_dirs: &HashSet<String>,
) -> Vec<RailRow> {
    if !tree_mode {
        return visible_files
            .iter()
            .map(|&fi| RailRow::File { fi, depth: 0 })
            .collect();
    }

    let mut root = TreeNode::default();
    for &fi in visible_files {
        let parts: Vec<&str> = files[fi].path.split('/').collect();
        root.insert(&parts, fi);
    }

    let mut out = Vec::new();
    emit_children(
        &root,
        "",
        0,
        files,
        insight,
        folded_files,
        collapsed_dirs,
        &mut out,
    );
    out
}

#[allow(clippy::too_many_arguments)]
fn emit_children(
    node: &TreeNode,
    prefix: &str,
    depth: usize,
    files: &[FileDiff],
    insight: &[Insight],
    folded_files: &HashSet<usize>,
    collapsed_dirs: &HashSet<String>,
    out: &mut Vec<RailRow>,
) {
    // Directories first (sorted alphabetically), then direct files (sorted by filename).
    for (name, child) in &node.dirs {
        // Compact single-child directory chains that have no direct files.
        let mut label = name.clone();
        let mut full_path = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        let mut cur = child;
        while cur.files.is_empty() && cur.dirs.len() == 1 {
            let (next_name, next_node) = cur.dirs.iter().next().unwrap();
            label.push('/');
            label.push_str(next_name);
            full_path.push('/');
            full_path.push_str(next_name);
            cur = next_node;
        }

        let mut file_indices = Vec::new();
        cur.collect_all_files(&mut file_indices);

        let mut decided = 0usize;
        let mut total = 0usize;
        let mut has_reject = false;
        let mut has_risk = false;
        let mut all_folded = !file_indices.is_empty();
        for &fi in &file_indices {
            let f = &files[fi];
            total += f.hunks.len();
            for h in &f.hunks {
                if h.decision != Decision::Pending {
                    decided += 1;
                }
                if h.decision == Decision::Reject {
                    has_reject = true;
                }
            }
            if insight.get(fi).is_some_and(|i| !i.flags.is_empty()) {
                has_risk = true;
            }
            if !folded_files.contains(&fi) {
                all_folded = false;
            }
        }

        let collapsed = collapsed_dirs.contains(&full_path);
        out.push(RailRow::Dir {
            path: full_path.clone(),
            label,
            depth,
            collapsed,
            file_indices,
            decided,
            total,
            has_reject,
            has_risk,
            all_folded,
        });

        if !collapsed {
            emit_children(
                cur,
                &full_path,
                depth + 1,
                files,
                insight,
                folded_files,
                collapsed_dirs,
                out,
            );
        }
    }

    let mut direct = node.files.clone();
    direct.sort_by(|&a, &b| {
        let na = files[a].path.rsplit('/').next().unwrap_or(&files[a].path);
        let nb = files[b].path.rsplit('/').next().unwrap_or(&files[b].path);
        na.cmp(nb)
    });
    for fi in direct {
        out.push(RailRow::File { fi, depth });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::{DLine, Hunk, Kind};
    use crate::git::Status;
    use crate::risk::{Flag, FlagKind};

    fn fake_file(path: &str, decisions: &[Decision]) -> FileDiff {
        FileDiff {
            path: path.into(),
            old_path: None,
            status: Status::Modified,
            binary: false,
            old: Vec::new(),
            new: Vec::new(),
            hunks: decisions
                .iter()
                .map(|&d| Hunk {
                    old: 0..0,
                    new: 0..1,
                    ctx_old: 0..0,
                    ctx_new: 0..1,
                    header: "@@ -1,1 +1,1 @@".into(),
                    lines: vec![DLine::new(Kind::Add, None, Some(1), "x".into())],
                    decision: d,
                    note: String::new(),
                    comments: Vec::new(),
                    suggestions: Vec::new(),
                    mechanical: None,
                })
                .collect(),
            file_mode: None,
            note: String::new(),
            split_ops: Vec::new(),
            hl: None,
            mode: crate::git::Mode::Regular,
            old_mode: None,
            new_exists: true,
            old_bytes: Vec::new(),
            new_bytes: Vec::new(),
        }
    }

    fn flagged_insight() -> Insight {
        Insight {
            flags: vec![Flag {
                kind: FlagKind::Todo,
                hunk: Some(0),
                line: Some(0),
                detail: "detail".into(),
            }],
            ..Default::default()
        }
    }

    #[test]
    fn filters_undecided_flagged_and_glob() {
        let files = vec![
            fake_file("src/ui/gui/mod.rs", &[Decision::Approve]),
            fake_file("src/ui/tui/mod.rs", &[Decision::Pending]),
            fake_file("README.md", &[Decision::Pending]),
        ];
        let insights = vec![Insight::default(), flagged_insight(), Insight::default()];

        let f_undecided = RailFilter {
            undecided_only: true,
            ..Default::default()
        };
        assert_eq!(f_undecided.filter_files(&files, &insights), vec![1, 2]);

        let f_flagged = RailFilter {
            flagged_only: true,
            ..Default::default()
        };
        assert_eq!(f_flagged.filter_files(&files, &insights), vec![1]);

        let f_glob = RailFilter {
            path_query: "*.rs".into(),
            ..Default::default()
        };
        assert_eq!(f_glob.filter_files(&files, &insights), vec![0, 1]);

        let f_sub = RailFilter {
            path_query: "tui".into(),
            ..Default::default()
        };
        assert_eq!(f_sub.filter_files(&files, &insights), vec![1]);
    }

    #[test]
    fn rail_rows_follow_its_tree_mode_filters_and_closed_dirs() {
        let r = Review::new(
            vec![
                fake_file("src/a.rs", &[Decision::Pending]),
                fake_file("src/b.rs", &[Decision::Approve]),
                fake_file("README.md", &[Decision::Pending]),
            ],
            false,
            crate::git::Source::Worktree,
        );
        let mut rail = Rail::default();
        assert_eq!(rail.rows(&r), (rows_of(&[0, 1, 2]), 3));

        rail.tree = true;
        let (rows, shown) = rail.rows(&r);
        assert_eq!((rows.len(), shown), (4, 3), "src/, its two files, README");
        rail.toggle_dir("src");
        assert_eq!(rail.rows(&r).0.len(), 2);
        rail.toggle_dir("src");
        assert_eq!(rail.rows(&r).0.len(), 4);

        rail.filter.undecided_only = true;
        assert_eq!(rail.rows(&r).1, 2);
    }

    fn rows_of(fis: &[usize]) -> Vec<RailRow> {
        fis.iter()
            .map(|&fi| RailRow::File { fi, depth: 0 })
            .collect()
    }

    #[test]
    fn tree_compacts_single_child_dirs_and_respects_collapse() {
        let files = vec![
            fake_file("src/ui/gui/mod.rs", &[Decision::Approve]),
            fake_file("src/ui/gui/diff.rs", &[Decision::Pending]),
            fake_file("src/ui/tui/mod.rs", &[Decision::Reject]),
            fake_file("Cargo.toml", &[Decision::Pending]),
        ];
        let insights = vec![Insight::default(); files.len()];
        let folded = HashSet::new();
        let visible = vec![0, 1, 2, 3];
        let mut collapsed = HashSet::new();

        let rows = build_rail_rows(&files, &insights, &folded, &visible, true, &collapsed);
        // Expect: Dir("src/ui"), Dir("src/ui/gui"), File(1 diff.rs), File(0 mod.rs),
        //         Dir("src/ui/tui"), File(2 mod.rs), File(3 Cargo.toml)
        assert!(matches!(
            &rows[0],
            RailRow::Dir { path, label, depth: 0, decided: 2, total: 3, has_reject: true, .. }
            if path == "src/ui" && label == "src/ui"
        ));
        assert!(matches!(
            &rows[1],
            RailRow::Dir { path, label, depth: 1, decided: 1, total: 2, .. }
            if path == "src/ui/gui" && label == "gui"
        ));
        assert_eq!(rows[2], RailRow::File { fi: 1, depth: 2 });
        assert_eq!(rows[3], RailRow::File { fi: 0, depth: 2 });
        assert!(matches!(
            &rows[4],
            RailRow::Dir { path, label, depth: 1, .. }
            if path == "src/ui/tui" && label == "tui"
        ));
        assert_eq!(rows[5], RailRow::File { fi: 2, depth: 2 });
        assert_eq!(rows[6], RailRow::File { fi: 3, depth: 0 });

        // Collapsing "src/ui/gui" hides its two files.
        collapsed.insert("src/ui/gui".into());
        let rows2 = build_rail_rows(&files, &insights, &folded, &visible, true, &collapsed);
        assert_eq!(rows2.len(), 5);
    }
}
