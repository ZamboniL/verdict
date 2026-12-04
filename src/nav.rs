// SPDX-License-Identifier: GPL-3.0-or-later
//! Code navigation & comprehension shared by both interfaces:
//!
//! - Identifier extraction and whole-word occurrence matching.
//! - Quick-open fuzzy index over changed files and diff symbols (`Ctrl+P` / `@symbol`).
//! - Fast zero-setup Peek Definition & Find References (`git grep` / `rg` + language packs).
//! - External editor launching at `file:line` with auto-detected flags and lifecycle handling.

use crate::diff::{DLine, FileDiff, Hunk, Kind};
use crate::packs;
use fancy_regex::Regex;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{LazyLock, mpsc};

/// Generic definition patterns for types, structs, classes, traits, constants, etc.
/// Complements each language pack's function `def` patterns.
static GENERIC_DEF_PATTERNS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        // Rust: struct, enum, trait, type, const, static, mod, macro_rules!
        r"^\s*(?:pub(?:\s*\([^)]*\))?\s+)?(?:unsafe\s+)?(?:struct|enum|trait|union|type|const|static|mod)\s+(?<n>[A-Za-z_]\w*)\b",
        r"^\s*macro_rules!\s+(?<n>[A-Za-z_]\w*)\b",
        // JS/TS/Java/C#/PHP/Ruby/Python: class, interface, enum, type, namespace, module
        r"^\s*(?:export\s+)?(?:default\s+)?(?:declare\s+)?(?:abstract\s+|final\s+|sealed\s+|public\s+|private\s+|protected\s+|internal\s+)*(?:class|interface|trait|enum|type|namespace|module|record|struct|protocol)\s+(?<n>[A-Za-z_]\w*)\b",
        // Go: type Name ...
        r"^\s*type\s+(?<n>[A-Za-z_]\w*)\b",
        // C/C++: #define NAME
        r"^\s*#\s*define\s+(?<n>[A-Za-z_]\w*)\b",
    ]
    .into_iter()
    .filter_map(|p| Regex::new(p).ok())
    .collect()
});

/// Generic function/method definition fallback when no language pack covers a file.
static GENERIC_FN_PATTERNS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"^\s*(?:pub(?:\s*\([^)]*\))?\s+)?(?:async\s+)?(?:unsafe\s+)?(?:const\s+)?(?:extern\s+\S+\s+)?fn\s+(?<n>[A-Za-z_]\w*)\b",
        r"^\s*(?:export\s+)?(?:default\s+)?(?:async\s+)?function\s*\*?\s+(?<n>[A-Za-z_$][\w$]*)\b",
        r"^\s*(?:async\s+)?def\s+(?<n>[A-Za-z_]\w*)\b",
        r"^\s*func\s+(?:\([^)]*\)\s*)?(?<n>[A-Za-z_]\w*)\b",
    ]
    .into_iter()
    .filter_map(|p| Regex::new(p).ok())
    .collect()
});

/// Common keywords to deprioritize when suggesting identifiers from a line/hunk.
const KEYWORDS: &[&str] = &[
    "if", "else", "for", "while", "loop", "match", "switch", "case", "break", "continue", "return",
    "let", "mut", "const", "var", "val", "fn", "func", "function", "def", "class", "struct",
    "enum", "trait", "impl", "type", "pub", "use", "import", "from", "export", "default", "async",
    "await", "try", "catch", "finally", "throw", "new", "this", "self", "Self", "super", "true",
    "false", "null", "nil", "None", "Some", "Ok", "Err", "in", "as", "is", "of", "not", "and",
    "or", "where", "mod", "crate", "ref", "move", "static", "extern", "unsafe", "void", "int",
    "str", "bool", "usize", "isize", "u8", "u16", "u32", "u64", "i32", "i64", "f32", "f64",
    "String", "Vec", "Option", "Result",
];

// ---------------------------------------------------------------------------
// 1. Identifiers & Occurrence Matching
// ---------------------------------------------------------------------------

/// Whether `c` can be part of a code identifier.
pub fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Whether `c` can start a code identifier.
pub fn is_ident_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}

/// Whether `s` is a single valid identifier (trimmed).
pub fn is_ident(s: &str) -> bool {
    let s = s.trim();
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    is_ident_start(first) && chars.all(is_ident_char)
}

/// Extract the identifier around `char_idx` (0-based char offset) in `line`.
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
pub fn ident_at_char(line: &str, char_idx: usize) -> Option<String> {
    let chars: Vec<char> = line.chars().collect();
    if chars.is_empty() {
        return None;
    }
    let idx = if char_idx < chars.len() && is_ident_char(chars[char_idx]) {
        char_idx
    } else if char_idx > 0 && char_idx <= chars.len() && is_ident_char(chars[char_idx - 1]) {
        char_idx - 1
    } else {
        return None;
    };
    let mut start = idx;
    while start > 0 && is_ident_char(chars[start - 1]) {
        start -= 1;
    }
    let mut end = idx + 1;
    while end < chars.len() && is_ident_char(chars[end]) {
        end += 1;
    }
    if !is_ident_start(chars[start]) {
        return None;
    }
    Some(chars[start..end].iter().collect())
}

/// All whole-word byte ranges of `ident` in `line`.
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
pub fn find_occurrences(line: &str, ident: &str) -> Vec<Range<usize>> {
    if ident.is_empty() || line.len() < ident.len() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(pos) = line[from..].find(ident) {
        let start = from + pos;
        let end = start + ident.len();
        let prev_ok = line[..start]
            .chars()
            .next_back()
            .is_none_or(|c| !is_ident_char(c));
        let next_ok = line[end..].chars().next().is_none_or(|c| !is_ident_char(c));
        if prev_ok && next_ok {
            out.push(start..end);
        }
        from = end;
    }
    out
}

/// Deduplicated identifiers in `line`, with non-keywords first.
pub fn identifiers_in_line(line: &str) -> Vec<String> {
    let mut primary = Vec::new();
    let mut secondary = Vec::new();
    let mut seen = HashSet::new();
    let mut start: Option<usize> = None;
    for (i, c) in line.char_indices() {
        if is_ident_char(c) {
            if start.is_none() {
                start = Some(i);
            }
        } else if let Some(s) = start.take() {
            push_ident(&line[s..i], &mut seen, &mut primary, &mut secondary);
        }
    }
    if let Some(s) = start {
        push_ident(&line[s..], &mut seen, &mut primary, &mut secondary);
    }
    primary.extend(secondary);
    primary
}

fn push_ident(
    tok: &str,
    seen: &mut HashSet<String>,
    primary: &mut Vec<String>,
    secondary: &mut Vec<String>,
) {
    if tok.len() < 2 || !is_ident(tok) || !seen.insert(tok.to_owned()) {
        return;
    }
    if KEYWORDS.contains(&tok) {
        secondary.push(tok.to_owned());
    } else {
        primary.push(tok.to_owned());
    }
}

/// Deduplicated candidate identifiers for a hunk, preferring `preferred_line` (if any),
/// then changed lines (`Add`/`Del`), then context lines.
pub fn identifiers_in_hunk(hunk: &Hunk, preferred_line: Option<usize>) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut add_line = |text: &str| {
        for id in identifiers_in_line(text) {
            if seen.insert(id.clone()) {
                out.push(id);
            }
        }
    };
    if let Some(li) = preferred_line
        && let Some(l) = hunk.lines.get(li)
    {
        add_line(&l.text);
    }
    for l in &hunk.lines {
        if l.kind != Kind::Ctx {
            add_line(&l.text);
        }
    }
    for l in &hunk.lines {
        if l.kind == Kind::Ctx {
            add_line(&l.text);
        }
    }
    out.truncate(40);
    out
}

// ---------------------------------------------------------------------------
// 2. Quick-Open Index & Fuzzy Matching (Ctrl+P / @symbol)
// ---------------------------------------------------------------------------

/// One item in the Quick-Open palette (`Ctrl+P`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QuickItem {
    File {
        fi: usize,
        path: String,
        added: usize,
        removed: usize,
    },
    Symbol {
        fi: usize,
        hi: usize,
        /// Index into `files[fi].hunks[hi].lines`, when the symbol is on a line in the hunk.
        li: Option<usize>,
        line_no: Option<usize>,
        name: String,
        kind: &'static str,
        path: String,
    },
}

impl QuickItem {
    pub fn file_index(&self) -> usize {
        match self {
            QuickItem::File { fi, .. } | QuickItem::Symbol { fi, .. } => *fi,
        }
    }

    pub fn hunk_index(&self) -> usize {
        match self {
            QuickItem::File { .. } => 0,
            QuickItem::Symbol { hi, .. } => *hi,
        }
    }

    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    pub fn line_index(&self) -> Option<usize> {
        match self {
            QuickItem::File { .. } => None,
            QuickItem::Symbol { li, .. } => *li,
        }
    }

    pub fn is_symbol(&self) -> bool {
        matches!(self, QuickItem::Symbol { .. })
    }

    /// Primary text matched against the fuzzy query.
    pub fn match_text(&self) -> &str {
        match self {
            QuickItem::File { path, .. } => path,
            QuickItem::Symbol { name, .. } => name,
        }
    }
}

/// Extract a symbol name and kind from a single code line, using the file's pack when available.
pub fn extract_def(line: &str, pack: Option<&packs::Pack>) -> Option<(String, &'static str)> {
    if let Some(p) = pack
        && let Some(name) = p.definition.capture_n(line)
    {
        return Some((name, "fn"));
    }
    for re in GENERIC_DEF_PATTERNS.iter() {
        if let Ok(Some(caps)) = re.captures(line)
            && let Some(m) = caps.name("n")
        {
            let kind = def_kind_hint(line);
            return Some((m.as_str().to_owned(), kind));
        }
    }
    if pack.is_none() {
        for re in GENERIC_FN_PATTERNS.iter() {
            if let Ok(Some(caps)) = re.captures(line)
                && let Some(m) = caps.name("n")
            {
                return Some((m.as_str().to_owned(), "fn"));
            }
        }
    }
    None
}

fn def_kind_hint(line: &str) -> &'static str {
    let t = line.trim_start();
    if t.contains("struct ") {
        "struct"
    } else if t.contains("enum ") {
        "enum"
    } else if t.contains("trait ") {
        "trait"
    } else if t.contains("interface ") {
        "iface"
    } else if t.contains("class ") {
        "class"
    } else if t.contains("type ") {
        "type"
    } else if t.contains("const ") || t.contains("static ") || t.starts_with('#') {
        "const"
    } else if t.contains("mod ") || t.contains("module ") || t.contains("namespace ") {
        "mod"
    } else if t.contains("macro_rules!") {
        "macro"
    } else {
        "sym"
    }
}

/// Collect all files and touched/defined symbols in the diff for `Ctrl+P` / `@symbol`.
pub fn collect_quick_items(files: &[FileDiff]) -> Vec<QuickItem> {
    let mut items = Vec::with_capacity(files.len() * 2);
    for (fi, f) in files.iter().enumerate() {
        let stats = f.line_stats();
        items.push(QuickItem::File {
            fi,
            path: f.path.clone(),
            added: stats.added,
            removed: stats.removed,
        });
        let pack = packs::for_file(&f.path, None);
        let mut seen_in_file: HashSet<(usize, String)> = HashSet::new();
        for (hi, h) in f.hunks.iter().enumerate() {
            // 1. Check hunk header context (`@@ -a,b +c,d @@ fn foo(...)`).
            if let Some(ctx) = hunk_header_context(&h.header)
                && let Some((name, kind)) = extract_def(ctx, pack)
                && seen_in_file.insert((hi, name.clone()))
            {
                let line_no = h.lines.first().and_then(|l| l.new_no.or(l.old_no));
                items.push(QuickItem::Symbol {
                    fi,
                    hi,
                    li: (!h.lines.is_empty()).then_some(0),
                    line_no,
                    name,
                    kind,
                    path: f.path.clone(),
                });
            }
            // 2. Check added/removed/context lines in the hunk for definitions.
            for (li, l) in h.lines.iter().enumerate() {
                if let Some((name, kind)) = extract_def(&l.text, pack)
                    && seen_in_file.insert((hi, name.clone()))
                {
                    items.push(QuickItem::Symbol {
                        fi,
                        hi,
                        li: Some(li),
                        line_no: l.new_no.or(l.old_no),
                        name,
                        kind,
                        path: f.path.clone(),
                    });
                }
            }
        }
    }
    items
}

fn hunk_header_context(header: &str) -> Option<&str> {
    let rest = header.strip_prefix("@@")?;
    let end = rest.find("@@")?;
    let ctx = rest[end + 2..].trim();
    (!ctx.is_empty()).then_some(ctx)
}

/// Case-insensitive subsequence fuzzy match. Returns `(score, matched_char_indices)`.
/// Higher score = better match.
pub fn fuzzy_score(haystack: &str, needle: &str) -> Option<(i32, Vec<usize>)> {
    let needle = needle.trim();
    if needle.is_empty() {
        return Some((0, Vec::new()));
    }
    let h_chars: Vec<char> = haystack.chars().collect();
    let n_chars: Vec<char> = needle.chars().flat_map(char::to_lowercase).collect();
    if n_chars.is_empty() {
        return Some((0, Vec::new()));
    }
    let mut positions = Vec::with_capacity(n_chars.len());
    let mut ni = 0;
    let mut score: i32 = 0;
    let mut prev_match: Option<usize> = None;

    for (hi, &hc) in h_chars.iter().enumerate() {
        let lc = hc.to_lowercase().next().unwrap_or(hc);
        if lc == n_chars[ni] {
            positions.push(hi);
            // Base match bonus.
            score += 10;
            // Consecutive match bonus.
            if prev_match == Some(hi.saturating_sub(1)) && hi > 0 {
                score += 15;
            }
            // Start of string or word/path boundary bonus.
            if hi == 0 {
                score += 20;
            } else {
                let prev = h_chars[hi - 1];
                if matches!(prev, '/' | '\\' | '_' | '-' | '.' | ':' | ' ') {
                    score += 16;
                } else if prev.is_lowercase() && hc.is_uppercase() {
                    score += 12;
                }
            }
            // Exact case match slight bonus.
            if hc == needle.chars().nth(ni).unwrap_or(hc) {
                score += 2;
            }
            prev_match = Some(hi);
            ni += 1;
            if ni == n_chars.len() {
                break;
            }
        }
    }
    if ni != n_chars.len() {
        return None;
    }
    // Prefer shorter targets and tighter spans.
    let span = positions.last().copied().unwrap_or(0) - positions.first().copied().unwrap_or(0);
    score -= (span as i32).min(60);
    score -= (h_chars.len() as i32 / 4).min(30);
    // Bonus if the match is in the filename (after last `/`).
    if let Some(slash) = h_chars.iter().rposition(|&c| c == '/' || c == '\\')
        && positions.first().is_some_and(|&p| p > slash)
    {
        score += 18;
    }
    Some((score, positions))
}

/// Filter and rank `items` for a Quick-Open query.
/// A leading `@` switches to symbol-only mode; otherwise files are matched (and symbols if
/// the query contains `@`, e.g. `file@sym` or `@sym`).
pub fn filter_quick_items<'a>(
    items: &'a [QuickItem],
    raw_query: &str,
) -> Vec<(&'a QuickItem, Vec<usize>)> {
    let trimmed = raw_query.trim();
    let (symbols_only, query) = if let Some(rest) = trimmed.strip_prefix('@') {
        (true, rest.trim())
    } else {
        (false, trimmed)
    };
    let mut scored: Vec<(i32, usize, &QuickItem, Vec<usize>)> = Vec::new();
    for (idx, item) in items.iter().enumerate() {
        if symbols_only != item.is_symbol() {
            continue;
        }
        if let Some((score, pos)) = fuzzy_score(item.match_text(), query) {
            scored.push((score, idx, item, pos));
        }
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored
        .into_iter()
        .map(|(_, _, item, pos)| (item, pos))
        .collect()
}

// ---------------------------------------------------------------------------
// 3. Peek Definition & Find References
// ---------------------------------------------------------------------------

/// One definition or reference hit returned by [`peek_symbol`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeekHit {
    pub path: String,
    /// 1-based line number.
    pub line: usize,
    /// The matched line text (trimmed of trailing newline).
    pub text: String,
    /// Small context snippet `(1-based line_no, text)` around `line`.
    pub snippet: Vec<(usize, String)>,
    /// Whether this hit is a definition (vs reference).
    pub is_def: bool,
    /// If this file & line is inside the current review diff, `(fi, hi, li)`.
    pub diff_loc: Option<(usize, usize, Option<usize>)>,
}

/// Result of looking up a symbol across the repository.
#[derive(Clone, Debug, Default)]
pub struct PeekResult {
    pub symbol: String,
    pub defs: Vec<PeekHit>,
    pub refs: Vec<PeekHit>,
    pub truncated: bool,
}

/// Run [`peek_symbol`] on a background thread, so a repo-wide search never blocks the
/// interface. The result arrives on the returned channel; call [`locate_in_diff`] on it.
pub fn spawn_peek(
    repo: PathBuf,
    symbol: String,
    origin_ext: Option<String>,
) -> mpsc::Receiver<PeekResult> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(peek_symbol(&repo, &symbol, origin_ext.as_deref()));
    });
    rx
}

/// Point each hit that falls on a line of the review's diff at that line.
pub fn locate_in_diff(res: &mut PeekResult, files: &[FileDiff]) {
    for hit in res.defs.iter_mut().chain(res.refs.iter_mut()) {
        hit.diff_loc = find_diff_loc(files, &hit.path, hit.line);
    }
}

/// Search the repository for definitions and references of `symbol`.
/// Uses `rg` if available on PATH, falling back to `git grep`. Hits have no
/// `diff_loc` until [`locate_in_diff`] fills it in.
pub fn peek_symbol(repo: &Path, symbol: &str, origin_ext: Option<&str>) -> PeekResult {
    let mut res = PeekResult {
        symbol: symbol.to_owned(),
        ..Default::default()
    };
    if !is_ident(symbol) {
        return res;
    }

    let raw = run_repo_grep(repo, symbol);
    let text = String::from_utf8_lossy(&raw);

    let mut raw_hits: Vec<(String, usize, String)> = Vec::new();
    for line in text.lines() {
        if let Some((path, line_no, content)) = parse_grep_line(line) {
            raw_hits.push((path, line_no, content));
        }
    }

    // Cache file contents so we only read each matched file once for snippets.
    let mut file_lines: HashMap<String, Vec<String>> = HashMap::new();
    let max_defs = 50usize;
    let max_refs = 120usize;

    // Sort hits so same-extension files come first, then by path & line.
    raw_hits.sort_by(|a, b| {
        let ext_rank = |p: &str| {
            let e = Path::new(p)
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            if origin_ext.is_some_and(|oe| !oe.is_empty() && oe.eq_ignore_ascii_case(e)) {
                0u8
            } else {
                1u8
            }
        };
        ext_rank(&a.0)
            .cmp(&ext_rank(&b.0))
            .then_with(|| a.0.cmp(&b.0))
            .then_with(|| a.1.cmp(&b.1))
    });

    for (path, line_no, content) in raw_hits {
        let pack = packs::for_file(&path, None);
        let is_def = extract_def(&content, pack).is_some_and(|(n, _)| n == symbol);
        if is_def && res.defs.len() >= max_defs {
            res.truncated = true;
            continue;
        }
        if !is_def && res.refs.len() >= max_refs {
            res.truncated = true;
            continue;
        }
        let lines = file_lines.entry(path.clone()).or_insert_with(|| {
            std::fs::read_to_string(repo.join(&path))
                .map(|s| s.lines().map(String::from).collect())
                .unwrap_or_default()
        });
        let snippet = build_snippet(lines, line_no, &content);
        let hit = PeekHit {
            path,
            line: line_no,
            text: content,
            snippet,
            is_def,
            diff_loc: None,
        };
        if is_def {
            res.defs.push(hit);
        } else {
            res.refs.push(hit);
        }
    }
    res
}

fn run_repo_grep(repo: &Path, symbol: &str) -> Vec<u8> {
    // Try ripgrep first (fast, respects .gitignore, handles untracked files).
    if let Ok(out) = Command::new("rg")
        .current_dir(repo)
        .args([
            "--no-heading",
            "--line-number",
            "--color=never",
            "--fixed-strings",
            "--word-regexp",
            "--max-filesize=1M",
            "--",
            symbol,
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        && (out.status.success() || out.status.code() == Some(1))
    {
        return out.stdout;
    }
    // Fall back to `git grep` (always available in Verdict repos).
    crate::git::run(
        repo,
        &["grep", "-n", "-I", "-w", "--untracked", "-F", "-e", symbol],
    )
    .unwrap_or_default()
}

fn parse_grep_line(line: &str) -> Option<(String, usize, String)> {
    let mut parts = line.splitn(3, ':');
    let path = parts.next()?.replace('\\', "/");
    let line_no: usize = parts.next()?.parse().ok()?;
    let content = parts.next()?.trim_end_matches('\r').to_owned();
    Some((path, line_no, content))
}

fn build_snippet(lines: &[String], line_no: usize, fallback: &str) -> Vec<(usize, String)> {
    if lines.is_empty() || line_no == 0 || line_no > lines.len() {
        return vec![(line_no, fallback.to_owned())];
    }
    let idx = line_no - 1;
    let start = idx.saturating_sub(2);
    let end = (idx + 9).min(lines.len());
    (start..end).map(|i| (i + 1, lines[i].clone())).collect()
}

fn find_diff_loc(
    files: &[FileDiff],
    path: &str,
    line_no: usize,
) -> Option<(usize, usize, Option<usize>)> {
    let fi = files.iter().position(|f| f.path == path)?;
    let f = &files[fi];
    for (hi, h) in f.hunks.iter().enumerate() {
        // Grep reports working-tree line numbers, so only the new side can match.
        if let Some(li) = h.lines.iter().position(|l| l.new_no == Some(line_no)) {
            return Some((fi, hi, Some(li)));
        }
    }
    // Outside every hunk: not in the diff, so the caller opens the editor instead.
    None
}

// ---------------------------------------------------------------------------
// 4. Open in External Editor at file:line
// ---------------------------------------------------------------------------

/// Where to open an external editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorTarget {
    pub path: PathBuf,
    /// 1-based line number.
    pub line: usize,
}

/// How an external editor should be launched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorPlan {
    /// Display name for error/status messages.
    pub name: String,
    /// Executable program.
    pub program: String,
    /// Arguments passed to `program`.
    pub args: Vec<String>,
    /// True for terminal editors (`vim`, `nvim`, `hx`, `nano`, `emacs -nw`), false for GUI editors.
    pub is_terminal: bool,
}

/// Determine the current file & 1-based line number from a `Review`'s selection.
pub fn current_editor_target(
    repo: &Path,
    r: &crate::review::Review,
) -> Result<EditorTarget, String> {
    let (fi, hi) = r
        .sel_pair()
        .ok_or_else(|| "no hunk selected to open".to_owned())?;
    let file = &r.files[fi];
    let hunk = &file.hunks[hi];
    let line = if let Some(ls) = r.lines
        && ls.fi == fi
        && ls.hi == hi
    {
        working_line(&hunk.lines, ls.cursor)
    } else {
        first_change_line(&hunk.lines)
    }
    .unwrap_or(1);
    let abs = repo.join(&file.path);
    if !abs.exists() {
        return Err(format!("{} is not in the working tree", file.path));
    }
    Ok(EditorTarget { path: abs, line })
}

/// Working-tree line number of `lines[li]`. A removed line no longer exists there, so
/// it maps to where it used to be: the next surviving line, or one past the previous one.
pub fn working_line(lines: &[DLine], li: usize) -> Option<usize> {
    let l = lines.get(li)?;
    if let Some(n) = l.new_no {
        return Some(n);
    }
    if let Some(n) = lines[li + 1..].iter().find_map(|l| l.new_no) {
        return Some(n);
    }
    lines[..li]
        .iter()
        .rev()
        .find_map(|l| l.new_no)
        .map(|n| n + 1)
}

/// Working-tree line number of the first changed line in `lines` (or of the first line).
pub fn first_change_line(lines: &[DLine]) -> Option<usize> {
    let li = lines.iter().position(|l| l.kind != Kind::Ctx).unwrap_or(0);
    working_line(lines, li)
}

/// Resolve the editor command from `[ui] editor`, `$VISUAL`, or `$EDITOR`.
pub fn resolve_editor_spec(config_editor: Option<&str>) -> Option<String> {
    if let Some(e) = config_editor.map(str::trim).filter(|s| !s.is_empty()) {
        return Some(e.to_owned());
    }
    ["VISUAL", "EDITOR"]
        .iter()
        .filter_map(|k| std::env::var(k).ok())
        .find(|v| !v.trim().is_empty())
}

/// Build an [`EditorPlan`] for opening `target` in `editor_spec`.
pub fn build_editor_plan(editor_spec: &str, target: &EditorTarget) -> Option<EditorPlan> {
    let tokens: Vec<String> = split_command(editor_spec);
    let program = tokens.first()?.clone();
    let extra = &tokens[1..];
    let file_str = target.path.to_string_lossy().into_owned();
    let line_str = target.line.max(1).to_string();

    let base = Path::new(&program)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(&program)
        .to_ascii_lowercase();

    let is_terminal = is_terminal_editor(&base, extra);

    // Explicit template placeholders `{file}` / `{line}` in config.
    if tokens
        .iter()
        .any(|t| t.contains("{file}") || t.contains("{line}"))
    {
        let fill = |a: &String| a.replace("{file}", &file_str).replace("{line}", &line_str);
        let program = fill(&program);
        let mut args: Vec<String> = extra.iter().map(fill).collect();
        // A template that only places the line still needs the file.
        if !tokens.iter().any(|t| t.contains("{file}")) {
            args.push(file_str);
        }
        return Some(EditorPlan {
            name: program.clone(),
            program,
            args,
            is_terminal,
        });
    }

    let mut args: Vec<String> = extra.to_vec();
    match base.as_str() {
        "code" | "code-insiders" | "cursor" | "windsurf" | "codium" | "vscodium" => {
            args.push("--goto".into());
            args.push(format!("{file_str}:{line_str}"));
        }
        "zed" | "zeditor" | "subl" | "sublime_text" | "hx" | "helix" | "micro" => {
            args.push(format!("{file_str}:{line_str}"));
        }
        "vim" | "nvim" | "vi" | "gvim" | "mvim" | "nano" | "emacs" | "emacsclient" | "kak" => {
            args.push(format!("+{line_str}"));
            args.push(file_str);
        }
        "idea" | "rustrover" | "goland" | "pycharm" | "webstorm" | "clion" | "phpstorm"
        | "rubymine" | "rider" | "fleet" => {
            args.push("--line".into());
            args.push(line_str);
            args.push(file_str);
        }
        "kate" => {
            args.push("-l".into());
            args.push(line_str);
            args.push(file_str);
        }
        _ => {
            // Unknown editor: pass file path directly.
            args.push(file_str);
        }
    }

    Some(EditorPlan {
        name: program.clone(),
        program,
        args,
        is_terminal,
    })
}

fn is_terminal_editor(base: &str, extra: &[String]) -> bool {
    match base {
        "vim" | "nvim" | "vi" | "hx" | "helix" | "nano" | "micro" | "kak" | "joe" | "ed" => true,
        "emacs" | "emacsclient" => extra.iter().any(|a| a == "-nw" || a == "-t"),
        _ => false,
    }
}

fn split_command(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    for c in s.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => cur.push(c),
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c.is_whitespace() => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            None => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Spawn a detached editor process (for GUI editors, or a terminal editor wrapped in `[ui] terminal`).
pub fn spawn_editor_detached(plan: &EditorPlan, terminal: &[String]) -> Result<(), String> {
    if plan.is_terminal {
        if terminal.is_empty() {
            return Err(format!(
                "`{}` is a terminal editor; set `[ui] editor = \"code\"` or `[ui] terminal` in config.toml",
                plan.name
            ));
        }
        let mut cmd = Command::new(&terminal[0]);
        cmd.args(&terminal[1..])
            .arg(&plan.program)
            .args(&plan.args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        cmd.spawn()
            .map(|_| ())
            .map_err(|e| format!("could not launch `{}`: {e}", terminal[0]))
    } else {
        let mut cmd = Command::new(&plan.program);
        cmd.args(&plan.args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        cmd.spawn()
            .map(|_| ())
            .map_err(|e| format!("could not launch `{}`: {e}", plan.name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ident_at_char_extracts_whole_word() {
        let line = "    let count_items = total_count + 1;";
        assert_eq!(ident_at_char(line, 8), Some("count_items".into()));
        assert_eq!(ident_at_char(line, 18), Some("count_items".into()));
        assert_eq!(ident_at_char(line, 0), None);
        assert_eq!(ident_at_char(line, 36), None); // '1'
    }

    #[test]
    fn find_occurrences_respects_word_boundaries() {
        let line = "foo + foo_bar + bar_foo + foo()";
        let hits = find_occurrences(line, "foo");
        assert_eq!(hits, vec![0..3, 26..29]);
    }

    #[test]
    fn fuzzy_score_ranks_tight_boundary_matches_higher() {
        let (s1, _) = fuzzy_score("src/ui/gui/code.rs", "code").unwrap();
        let (s2, _) = fuzzy_score("src/commands/setup_old_data_extra.rs", "code").unwrap();
        assert!(s1 > s2, "expected {s1} > {s2}");
        assert!(fuzzy_score("src/main.rs", "zzz").is_none());
    }

    #[test]
    fn build_editor_plan_detects_common_editors() {
        let t = EditorTarget {
            path: PathBuf::from("/repo/src/main.rs"),
            line: 42,
        };
        let p = build_editor_plan("code", &t).unwrap();
        assert!(!p.is_terminal);
        assert_eq!(p.args, vec!["--goto", "/repo/src/main.rs:42"]);

        let p = build_editor_plan("nvim", &t).unwrap();
        assert!(p.is_terminal);
        assert_eq!(p.args, vec!["+42", "/repo/src/main.rs"]);

        let p = build_editor_plan("zed", &t).unwrap();
        assert!(!p.is_terminal);
        assert_eq!(p.args, vec!["/repo/src/main.rs:42"]);

        let p = build_editor_plan("myed --open {file} --at {line}", &t).unwrap();
        assert_eq!(p.args, vec!["--open", "/repo/src/main.rs", "--at", "42"]);

        let p = build_editor_plan("myed --line {line}", &t).unwrap();
        assert_eq!(p.args, vec!["--line", "42", "/repo/src/main.rs"]);
    }

    #[test]
    fn working_line_maps_removed_lines_to_the_new_side() {
        let l = |kind, old: Option<usize>, new: Option<usize>| {
            DLine::new(kind, old, new, String::new())
        };
        // An earlier hunk shifted lines: old 100 sits at new 140.
        let lines = vec![
            l(Kind::Ctx, Some(99), Some(139)),
            l(Kind::Del, Some(100), None),
            l(Kind::Ctx, Some(101), Some(140)),
        ];
        assert_eq!(working_line(&lines, 1), Some(140));
        assert_eq!(first_change_line(&lines), Some(140));
        // A trailing deletion maps one past the previous surviving line.
        let tail = vec![
            l(Kind::Ctx, Some(9), Some(20)),
            l(Kind::Del, Some(10), None),
        ];
        assert_eq!(working_line(&tail, 1), Some(21));
    }

    #[test]
    fn peek_symbol_finds_defs_and_refs_in_repo() {
        let dir = crate::testutil::repo("peek");
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(
            dir.join("src/lib.rs"),
            "pub fn compute_total(x: i32) -> i32 {\n    x + 1\n}\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("src/main.rs"),
            "fn main() {\n    let v = compute_total(5);\n    println!(\"{v}\");\n}\n",
        )
        .unwrap();
        crate::testutil::git(&dir, &["add", "-A"]);
        crate::testutil::git(&dir, &["commit", "-qm", "init"]);

        let res = spawn_peek(dir.clone(), "compute_total".into(), Some("rs".into()))
            .recv()
            .unwrap();
        assert_eq!(res.defs.len(), 1);
        assert_eq!(res.defs[0].path, "src/lib.rs");
        assert_eq!(res.defs[0].line, 1);
        assert_eq!(res.refs.len(), 1);
        assert_eq!(res.refs[0].path, "src/main.rs");
        assert_eq!(res.refs[0].line, 2);
    }

    #[test]
    fn find_diff_loc_matches_only_new_side_lines_inside_hunks() {
        let l = |kind, old: Option<usize>, new: Option<usize>| {
            DLine::new(kind, old, new, String::new())
        };
        let hunk = |lines| Hunk {
            lines,
            ..Hunk::placeholder("@@", String::new())
        };
        let files = [FileDiff {
            path: "a.rs".into(),
            old_path: None,
            status: crate::git::Status::Modified,
            mode: crate::git::Mode::Regular,
            binary: false,
            new_exists: true,
            old_bytes: Vec::new(),
            new_bytes: Vec::new(),
            hunks: vec![
                hunk(vec![
                    l(Kind::Del, Some(50), None),
                    l(Kind::Ctx, Some(51), Some(10)),
                ]),
                hunk(vec![l(Kind::Add, None, Some(50))]),
            ],
            hl: None,
            file_mode: None,
            old_mode: None,
            note: String::new(),
            old: Vec::new(),
            new: Vec::new(),
        }];
        // Old line 50 was deleted in the first hunk; new line 50 is in the second.
        assert_eq!(find_diff_loc(&files, "a.rs", 50), Some((0, 1, Some(0))));
        assert_eq!(find_diff_loc(&files, "a.rs", 300), None);
    }
}
