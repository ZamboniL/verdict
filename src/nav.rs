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

    /// Go where `Enter` on this item goes: a file's first hunk, or a symbol's line,
    /// with the symbol highlighted.
    pub fn go(&self, r: &mut crate::review::Review) {
        let ident = match self {
            QuickItem::File { .. } => None,
            QuickItem::Symbol { name, .. } => Some(name.clone()),
        };
        r.jump_to(
            self.file_index(),
            self.hunk_index(),
            self.line_index(),
            ident,
        );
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
    if res.defs.is_empty() && res.refs.is_empty() {
        return;
    }
    let index = diff_line_index(files);
    for hit in res.defs.iter_mut().chain(res.refs.iter_mut()) {
        hit.diff_loc = index
            .get(&(hit.path.as_str(), hit.line))
            .map(|&(fi, hi, li)| (fi, hi, Some(li)));
    }
}

/// Search the repository for definitions and references of `symbol`.
/// Uses `rg` if available on PATH, falling back to `git grep`. Hits have no
/// `diff_loc` until [`locate_in_diff`] fills it in.
pub fn peek_symbol(repo: &Path, symbol: &str, origin_ext: Option<&str>) -> PeekResult {
    if !is_ident(symbol) {
        return PeekResult {
            symbol: symbol.to_owned(),
            ..Default::default()
        };
    }
    let hits = grep_rg(repo, symbol).unwrap_or_else(|| grep_git(repo, symbol));
    classify_hits(repo, symbol, origin_ext, hits)
}

/// One line a search matched: repo-relative path, 1-based line number, the line.
type GrepHit = (String, usize, String);

/// Sort `raw_hits` into definitions and references of `symbol`, with snippets.
fn classify_hits(
    repo: &Path,
    symbol: &str,
    origin_ext: Option<&str>,
    mut raw_hits: Vec<GrepHit>,
) -> PeekResult {
    let mut res = PeekResult {
        symbol: symbol.to_owned(),
        ..Default::default()
    };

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

/// Search with ripgrep: fast, and it skips what `.gitignore` ignores. `None` when `rg`
/// isn't installed or fails, so the caller falls back to [`grep_git`]. It searches the
/// same files `git grep --untracked` does: hidden ones too, but not `.git` itself.
fn grep_rg(repo: &Path, symbol: &str) -> Option<Vec<GrepHit>> {
    let out = Command::new("rg")
        .current_dir(repo)
        .args([
            // The user's ripgreprc could change the output (`--column`, `--json`).
            "--no-config",
            "--no-heading",
            "--line-number",
            "--null",
            "--color=never",
            "--hidden",
            "--glob=!.git",
            "--fixed-strings",
            "--word-regexp",
            "--max-filesize=1M",
            "--",
            symbol,
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    // 1 is "no match".
    (out.status.success() || out.status.code() == Some(1)).then(|| parse_grep(&out.stdout))
}

/// Search with `git grep`, which every repository verdict reviews has.
fn grep_git(repo: &Path, symbol: &str) -> Vec<GrepHit> {
    let out = crate::git::run(
        repo,
        &[
            "grep",
            "-n",
            "-z",
            "-I",
            "-w",
            "--untracked",
            "-F",
            "-e",
            symbol,
        ],
    )
    .unwrap_or_default();
    parse_grep(&out)
}

/// Read `rg --null` or `git grep -z` output. Both end the path with a NUL, so a path
/// may contain `:`. After the line number, rg writes `:` and git grep a NUL.
fn parse_grep(out: &[u8]) -> Vec<GrepHit> {
    String::from_utf8_lossy(out)
        .lines()
        .filter_map(|line| {
            let (path, rest) = line.split_once('\0')?;
            let (line_no, content) = rest.split_once(['\0', ':'])?;
            Some((
                path.replace('\\', "/"),
                line_no.parse().ok()?,
                content.trim_end_matches('\r').to_owned(),
            ))
        })
        .collect()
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

/// Where each line of the diff is, by path and working-tree line number, as
/// `(fi, hi, li)`. Grep reports working-tree line numbers, so only the new side is
/// indexed. A line outside every hunk isn't in the diff, so the caller opens the
/// editor for it instead.
fn diff_line_index(files: &[FileDiff]) -> HashMap<(&str, usize), (usize, usize, usize)> {
    let mut index = HashMap::new();
    for (fi, f) in files.iter().enumerate() {
        for (hi, h) in f.hunks.iter().enumerate() {
            for (li, l) in h.lines.iter().enumerate() {
                if let Some(n) = l.new_no {
                    // Hunks don't overlap; should two ever share a line, the first wins.
                    index.entry((f.path.as_str(), n)).or_insert((fi, hi, li));
                }
            }
        }
    }
    index
}

// ---------------------------------------------------------------------------
// 3b. The Peek popup: what both interfaces show and how it answers keys
// ---------------------------------------------------------------------------

/// Which list the Peek popup shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PeekTab {
    #[default]
    Definitions,
    References,
}

impl PeekTab {
    pub fn other(self) -> PeekTab {
        match self {
            PeekTab::Definitions => PeekTab::References,
            PeekTab::References => PeekTab::Definitions,
        }
    }
}

/// `selected` moved by `delta` in a list of `n`, wrapping at both ends.
pub(crate) fn wrap_move(selected: usize, delta: isize, n: usize) -> usize {
    if n == 0 {
        return 0;
    }
    (selected.min(n - 1) as isize + delta).rem_euclid(n as isize) as usize
}

/// Quick-Open (`Ctrl+P`) as both interfaces show it: the changed files and the
/// diff's symbols, the query typed so far, and the selected match.
pub struct QuickOpen {
    pub query: String,
    /// Index into [`QuickOpen::matches`].
    selected: usize,
    items: Vec<QuickItem>,
}

impl QuickOpen {
    /// Quick-Open over `files` as they are now, with an empty query.
    pub fn new(files: &[FileDiff]) -> QuickOpen {
        QuickOpen {
            query: String::new(),
            selected: 0,
            items: collect_quick_items(files),
        }
    }

    /// The items the query matches, best first, with the matched characters.
    pub fn matches(&self) -> Vec<(&QuickItem, Vec<usize>)> {
        filter_quick_items(&self.items, &self.query)
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    /// Select `idx` in [`QuickOpen::matches`], e.g. for a click.
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    pub fn select(&mut self, idx: usize) {
        self.selected = idx;
    }

    pub fn move_by(&mut self, delta: isize) {
        self.selected = wrap_move(self.selected, delta, self.matches().len());
    }

    /// Call after changing `query`: the selection goes back to the first match.
    pub fn edited(&mut self) {
        self.selected = 0;
    }

    /// The Command Palette's query, when the one typed here asks for the palette
    /// by starting with `>`.
    pub fn palette_query(&self) -> Option<&str> {
        self.query.strip_prefix('>')
    }

    /// Whether the query looks for symbols (`@name`) rather than files.
    pub fn symbols(&self) -> bool {
        self.query.trim_start().starts_with('@')
    }

    /// Go to the selected match ([`QuickItem::go`]). False when nothing matches.
    pub fn go(&self, r: &mut crate::review::Review) -> bool {
        let matches = self.matches();
        let Some((item, _)) = matches.get(self.selected.min(matches.len().saturating_sub(1)))
        else {
            return false;
        };
        item.go(r);
        true
    }
}

/// Picking which identifier to peek at, when `d` has no identifier to go on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PeekPicker {
    pub query: String,
    /// Index into [`PeekPicker::matches`].
    pub selected: usize,
    pub candidates: Vec<String>,
}

impl PeekPicker {
    /// The identifiers in hunk `hi` of file `fi`, the line cursor's first when line
    /// mode is on in that hunk. `candidates` is empty when the hunk has none.
    pub fn for_hunk(r: &crate::review::Review, fi: usize, hi: usize) -> PeekPicker {
        let pref = r
            .lines
            .filter(|ls| ls.fi == fi && ls.hi == hi)
            .map(|ls| ls.cursor);
        PeekPicker {
            candidates: identifiers_in_hunk(&r.files[fi].hunks[hi], pref),
            ..Default::default()
        }
    }

    /// The candidates the query matches, in their order, with the matched characters.
    pub fn matches(&self) -> Vec<(&str, Vec<usize>)> {
        self.candidates
            .iter()
            .filter_map(|c| fuzzy_score(c, &self.query).map(|(_, pos)| (c.as_str(), pos)))
            .collect()
    }

    pub fn move_by(&mut self, delta: isize) {
        self.selected = wrap_move(self.selected, delta, self.matches().len());
    }

    /// Call after changing `query`: the selection goes back to the first match.
    pub fn edited(&mut self) {
        self.selected = 0;
    }

    /// The symbol `Enter` looks up: the selected match, or the query itself when
    /// nothing matches and it's an identifier.
    pub fn picked(&self) -> Option<String> {
        let matches = self.matches();
        match matches.get(self.selected.min(matches.len().saturating_sub(1))) {
            Some((sym, _)) => Some((*sym).to_owned()),
            None => is_ident(self.query.trim()).then(|| self.query.trim().to_owned()),
        }
    }
}

/// The Peek Definition & Find References popup, as both interfaces show it.
pub enum Peek {
    /// Choosing the identifier to look up.
    Pick(PeekPicker),
    /// The repository search for `symbol` is running; its result arrives on `rx`.
    /// `tab` is the list to show when it does.
    Searching {
        symbol: String,
        tab: PeekTab,
        rx: mpsc::Receiver<PeekResult>,
    },
    /// The definitions and references found.
    View {
        tab: PeekTab,
        /// Index into the active tab's hits.
        selected: usize,
        result: PeekResult,
    },
}

/// Where the popup sends the reviewer for a hit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PeekGo {
    /// The hit is on a line of the diff: select that hunk, and the line when known.
    Jump {
        fi: usize,
        hi: usize,
        li: Option<usize>,
    },
    /// Open repo-relative `path` at 1-based `line` in the external editor.
    Editor { path: String, line: usize },
}

impl Peek {
    /// Open the popup for `d`: look up the identifier highlighted in the selected
    /// file, or else let the reviewer pick one of the selected hunk's identifiers.
    /// An error says why there's nothing to peek at.
    pub fn start(repo: &Path, r: &crate::review::Review) -> Result<Peek, String> {
        let (fi, hi) = r.sel_pair().ok_or("no hunk selected")?;
        if let Some(ident) = r.highlight_in(fi) {
            return Ok(Peek::search(
                repo,
                r,
                ident.to_owned(),
                PeekTab::Definitions,
            ));
        }
        let picker = PeekPicker::for_hunk(r, fi, hi);
        if picker.candidates.is_empty() {
            return Err("no identifiers found in this hunk".into());
        }
        Ok(Peek::Pick(picker))
    }

    /// Act on `Enter` (or `e`, with `editor`): a jump into the diff is made here,
    /// selecting the hit's line and highlighting the symbol, after which the caller
    /// closes the popup. An editor target is left to the caller to open.
    pub fn enter(&self, r: &mut crate::review::Review, editor: bool) -> Option<PeekGo> {
        let go = self.go(editor)?;
        if let PeekGo::Jump { fi, hi, li } = go {
            r.jump_to(fi, hi, li, self.symbol().map(str::to_owned));
        }
        Some(go)
    }

    /// Start looking up `symbol`, showing `tab` once the result arrives. Hits in files
    /// with the same extension as the selected file come first.
    pub fn search(repo: &Path, r: &crate::review::Review, symbol: String, tab: PeekTab) -> Peek {
        let ext = r
            .cur_file()
            .and_then(|fi| r.files.get(fi))
            .map(|f| f.ext().to_owned());
        Peek::Searching {
            rx: spawn_peek(repo.to_owned(), symbol.clone(), ext),
            symbol,
            tab,
        }
    }

    /// Show the search's result once it has arrived. `Ok(true)` when the popup
    /// changed. An error means the search died without a result: close the popup
    /// and show the message.
    pub fn poll(&mut self, files: &[FileDiff]) -> Result<bool, String> {
        let Peek::Searching { tab, rx, .. } = self else {
            return Ok(false);
        };
        match rx.try_recv() {
            Ok(mut result) => {
                locate_in_diff(&mut result, files);
                // Nothing to define it, but uses: show the uses instead of an empty list.
                let tab = match *tab {
                    PeekTab::Definitions if result.defs.is_empty() && !result.refs.is_empty() => {
                        PeekTab::References
                    }
                    t => t,
                };
                *self = Peek::View {
                    tab,
                    selected: 0,
                    result,
                };
                Ok(true)
            }
            Err(mpsc::TryRecvError::Empty) => Ok(false),
            Err(mpsc::TryRecvError::Disconnected) => Err("symbol search failed".into()),
        }
    }

    /// The symbol being looked up, once it's been picked.
    pub fn symbol(&self) -> Option<&str> {
        match self {
            Peek::Pick(_) => None,
            Peek::Searching { symbol, .. } => Some(symbol),
            Peek::View { result, .. } => Some(&result.symbol),
        }
    }

    /// What the search found, once it's done.
    pub fn result(&self) -> Option<&PeekResult> {
        match self {
            Peek::View { result, .. } => Some(result),
            _ => None,
        }
    }

    /// The list shown, or shown once the search is done.
    pub fn tab(&self) -> PeekTab {
        match self {
            Peek::Pick(_) => PeekTab::Definitions,
            Peek::Searching { tab, .. } | Peek::View { tab, .. } => *tab,
        }
    }

    /// The active tab's hits: none until the search is done.
    pub fn hits(&self) -> &[PeekHit] {
        match self {
            Peek::View { tab, result, .. } => match tab {
                PeekTab::Definitions => &result.defs,
                PeekTab::References => &result.refs,
            },
            _ => &[],
        }
    }

    /// The selected hit's index, within [`Peek::hits`] when there are any.
    pub fn selected(&self) -> usize {
        match self {
            Peek::View { selected, .. } => (*selected).min(self.hits().len().saturating_sub(1)),
            _ => 0,
        }
    }

    pub fn set_tab(&mut self, to: PeekTab) {
        match self {
            Peek::Searching { tab, .. } => *tab = to,
            Peek::View { tab, selected, .. } => {
                *tab = to;
                *selected = 0;
            }
            Peek::Pick(_) => {}
        }
    }

    pub fn switch_tab(&mut self) {
        self.set_tab(self.tab().other());
    }

    pub fn move_by(&mut self, delta: isize) {
        let n = self.hits().len();
        if let Peek::View { selected, .. } = self {
            *selected = wrap_move(*selected, delta, n);
        }
    }

    pub fn select(&mut self, idx: usize) {
        let n = self.hits().len();
        if let Peek::View { selected, .. } = self {
            *selected = idx.min(n.saturating_sub(1));
        }
    }

    /// Where the selected hit sends the reviewer: into the diff when it's on a line
    /// there, unless `editor` asks for the editor anyway.
    pub fn go(&self, editor: bool) -> Option<PeekGo> {
        let hit = self.hits().get(self.selected())?;
        Some(match hit.diff_loc {
            Some((fi, hi, li)) if !editor => PeekGo::Jump { fi, hi, li },
            _ => PeekGo::Editor {
                path: hit.path.clone(),
                line: hit.line,
            },
        })
    }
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

/// Split an editor command into words, the way a shell does, without running one:
/// whitespace separates words, and quotes keep them together. A backslash escapes
/// the next character outside quotes, and `"`, `\`, `$` or `` ` `` inside double
/// quotes; in single quotes it's literal. On Windows a backslash is always literal,
/// because it's the path separator there (`C:\Tools\editor.exe`).
fn split_command(s: &str) -> Vec<String> {
    split_words(s, !cfg!(windows))
}

fn split_words(s: &str, backslash_escapes: bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    // Whether a word has started, so a quoted empty string (`""`) is still one.
    let mut word = false;
    let mut quote: Option<char> = None;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match quote {
            Some(q) if c == q => quote = None,
            Some('"')
                if c == '\\'
                    && backslash_escapes
                    && chars
                        .peek()
                        .is_some_and(|n| matches!(n, '"' | '\\' | '$' | '`')) =>
            {
                cur.extend(chars.next());
            }
            Some(_) => cur.push(c),
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                word = true;
            }
            None if c == '\\' && backslash_escapes => {
                // A trailing backslash has nothing to escape: keep it.
                cur.push(chars.next().unwrap_or('\\'));
                word = true;
            }
            None if c.is_whitespace() => {
                if word {
                    out.push(std::mem::take(&mut cur));
                    word = false;
                }
            }
            None => {
                cur.push(c);
                word = true;
            }
        }
    }
    if word {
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
        cmd.args(&terminal[1..]).arg(&plan.program).args(&plan.args);
        spawn_detached(cmd).map_err(|e| format!("could not launch `{}`: {e}", terminal[0]))
    } else {
        let mut cmd = Command::new(&plan.program);
        cmd.args(&plan.args);
        spawn_detached(cmd).map_err(|e| format!("could not launch `{}`: {e}", plan.name))
    }
}

/// Start `cmd` with no stdio and don't wait for it. A thread waits for it to exit
/// instead, so it doesn't linger as a zombie process until verdict quits.
fn spawn_detached(mut cmd: Command) -> std::io::Result<()> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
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

    /// A repository with `compute` in the places the two searches used to disagree on.
    fn grep_repo(name: &str) -> PathBuf {
        let dir = crate::testutil::repo(name);
        let write = |p: &str, t: &str| {
            let p = dir.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, t).unwrap();
        };
        write(
            "src/lib.rs",
            "pub fn compute() {}\n// computed, not compute_all\n",
        );
        write(".github/ci.yml", "run: compute\n");
        write(".gitignore", "ignored.txt\n");
        write("ignored.txt", "compute\n");
        // A path with a colon, where the line number used to be looked for.
        if !cfg!(windows) {
            write("odd:name.txt", "x\ncompute: 1\n");
        }
        crate::testutil::git(&dir, &["add", "-A"]);
        crate::testutil::git(&dir, &["commit", "-qm", "init"]);
        write("new.rs", "compute();\n");
        dir
    }

    fn sorted(mut hits: Vec<GrepHit>) -> Vec<GrepHit> {
        hits.sort();
        hits
    }

    fn expected_hits() -> Vec<GrepHit> {
        let mut want = vec![
            (".github/ci.yml".into(), 1, "run: compute".into()),
            ("new.rs".into(), 1, "compute();".into()),
            ("src/lib.rs".into(), 1, "pub fn compute() {}".into()),
        ];
        if !cfg!(windows) {
            want.push(("odd:name.txt".into(), 2, "compute: 1".into()));
        }
        sorted(want)
    }

    #[test]
    fn git_grep_finds_tracked_hidden_untracked_and_odd_paths_but_not_ignored() {
        let dir = grep_repo("grep-git");
        assert_eq!(sorted(grep_git(&dir, "compute")), expected_hits());
    }

    #[test]
    fn ripgrep_finds_the_same_lines_as_git_grep() {
        let dir = grep_repo("grep-rg");
        let Some(hits) = grep_rg(&dir, "compute") else {
            eprintln!("rg is not installed; skipping");
            return;
        };
        assert_eq!(sorted(hits), expected_hits());
        assert_eq!(sorted(grep_git(&dir, "compute")), expected_hits());
    }

    #[test]
    fn parse_grep_reads_both_separators_and_keeps_colons_in_paths_and_text() {
        let out = b"a:b.rs\x0012:let x = y: z;\r\nsrc\\c.rs\x003\x00c::d\nbroken line\n";
        assert_eq!(
            parse_grep(out),
            [
                ("a:b.rs".to_owned(), 12, "let x = y: z;".to_owned()),
                ("src/c.rs".to_owned(), 3, "c::d".to_owned()),
            ]
        );
    }

    #[test]
    fn classify_hits_puts_definitions_first_and_same_extension_files_first() {
        let dir = crate::testutil::temp_dir("classify");
        let hits = vec![
            ("b.py".into(), 1, "def compute(): pass".into()),
            ("z.rs".into(), 4, "compute();".into()),
            ("a.rs".into(), 2, "fn compute() {}".into()),
            ("a.py".into(), 9, "compute()".into()),
        ];
        let res = classify_hits(&dir, "compute", Some("rs"), hits);
        let paths = |h: &[PeekHit]| h.iter().map(|h| h.path.clone()).collect::<Vec<_>>();
        assert_eq!(paths(&res.defs), ["a.rs", "b.py"]);
        assert_eq!(paths(&res.refs), ["z.rs", "a.py"]);
        // The file isn't on disk: the snippet is the matched line alone.
        assert_eq!(res.defs[0].snippet, [(2, "fn compute() {}".to_owned())]);
        assert!(!res.truncated);
    }

    #[test]
    fn locate_in_diff_matches_only_new_side_lines_inside_hunks() {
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
        let mut res = PeekResult {
            refs: vec![
                // Old line 50 was deleted in the first hunk; new line 50 is in the second.
                hit("a.rs", 50, None),
                hit("a.rs", 10, None),
                hit("a.rs", 300, None),
                hit("b.rs", 50, None),
            ],
            ..Default::default()
        };
        locate_in_diff(&mut res, &files);
        let locs: Vec<_> = res.refs.iter().map(|h| h.diff_loc).collect();
        assert_eq!(
            locs,
            [Some((0, 1, Some(0))), Some((0, 0, Some(1))), None, None]
        );
    }

    #[test]
    fn quick_open_selects_goes_and_hands_off_to_the_palette() {
        let mut r = crate::review::tests::review();
        let mut qo = QuickOpen::new(&r.files);
        assert_eq!(qo.matches().len(), 2, "both files");
        qo.move_by(-1);
        assert_eq!(qo.selected(), 1);
        qo.query = "b.txt".into();
        qo.edited();
        assert_eq!(qo.selected(), 0);
        assert!(qo.go(&mut r));
        assert_eq!(r.cur_file(), Some(1));

        qo.query = "zzz".into();
        qo.edited();
        assert!(!qo.go(&mut r));
        assert_eq!(qo.palette_query(), None);
        qo.query = ">quit".into();
        assert_eq!(qo.palette_query(), Some("quit"));
        qo.query = " @x".into();
        assert!(qo.symbols());
    }

    #[test]
    fn wrap_move_wraps_at_both_ends_and_survives_an_empty_or_shrunk_list() {
        assert_eq!(wrap_move(0, -1, 3), 2);
        assert_eq!(wrap_move(2, 1, 3), 0);
        assert_eq!(wrap_move(1, 1, 3), 2);
        assert_eq!(wrap_move(5, 0, 0), 0);
        // The list got shorter under the selection: start from its last item.
        assert_eq!(wrap_move(9, -1, 3), 1);
    }

    fn picker(query: &str) -> PeekPicker {
        PeekPicker {
            query: query.into(),
            selected: 0,
            candidates: vec!["total".into(), "to_vec".into(), "main".into()],
        }
    }

    #[test]
    fn picker_matches_in_order_and_enter_takes_the_selected_match() {
        let mut p = picker("to");
        let names: Vec<&str> = p.matches().into_iter().map(|(c, _)| c).collect();
        assert_eq!(names, ["total", "to_vec"]);
        p.move_by(1);
        assert_eq!(p.picked().as_deref(), Some("to_vec"));
        p.move_by(1);
        assert_eq!(p.picked().as_deref(), Some("total"));
        // Typing narrows the list; the selection starts over.
        p.query.push('t');
        p.edited();
        assert_eq!(p.picked().as_deref(), Some("total"));
    }

    #[test]
    fn picker_looks_up_a_typed_identifier_that_matches_no_candidate() {
        assert_eq!(
            picker(" other_name ").picked().as_deref(),
            Some("other_name")
        );
        assert_eq!(picker("not an ident").picked(), None);
    }

    fn hit(path: &str, line: usize, diff_loc: Option<(usize, usize, Option<usize>)>) -> PeekHit {
        PeekHit {
            path: path.into(),
            line,
            text: String::new(),
            snippet: Vec::new(),
            is_def: false,
            diff_loc,
        }
    }

    /// A popup whose search is running, and the sender that finishes it.
    fn searching(tab: PeekTab) -> (Peek, mpsc::Sender<PeekResult>) {
        let (tx, rx) = mpsc::channel();
        let peek = Peek::Searching {
            symbol: "total".into(),
            tab,
            rx,
        };
        (peek, tx)
    }

    #[test]
    fn poll_shows_the_asked_tab_unless_definitions_are_empty_and_references_are_not() {
        let only_refs = PeekResult {
            symbol: "total".into(),
            refs: vec![hit("a.rs", 3, None)],
            ..Default::default()
        };
        let (mut p, tx) = searching(PeekTab::Definitions);
        assert_eq!(p.poll(&[]), Ok(false));
        assert!(p.hits().is_empty());
        tx.send(only_refs.clone()).unwrap();
        assert_eq!(p.poll(&[]), Ok(true));
        assert_eq!(p.tab(), PeekTab::References);
        assert_eq!(p.symbol(), Some("total"));

        // Nothing at all: the asked-for tab stays, empty.
        let (mut p, tx) = searching(PeekTab::Definitions);
        tx.send(PeekResult::default()).unwrap();
        p.poll(&[]).unwrap();
        assert_eq!(p.tab(), PeekTab::Definitions);

        // Switching tabs while the search runs is kept.
        let (mut p, tx) = searching(PeekTab::Definitions);
        p.switch_tab();
        tx.send(only_refs).unwrap();
        p.poll(&[]).unwrap();
        assert_eq!(p.tab(), PeekTab::References);
    }

    #[test]
    fn poll_reports_a_search_that_died_without_a_result() {
        let (mut p, tx) = searching(PeekTab::Definitions);
        drop(tx);
        assert_eq!(p.poll(&[]), Err("symbol search failed".into()));
    }

    #[test]
    fn enter_jumps_into_the_diff_or_opens_the_editor_and_e_always_opens_it() {
        let mut p = Peek::View {
            tab: PeekTab::References,
            selected: 0,
            result: PeekResult {
                refs: vec![hit("a.rs", 3, Some((0, 1, Some(2)))), hit("b.rs", 7, None)],
                ..Default::default()
            },
        };
        assert_eq!(
            p.go(false),
            Some(PeekGo::Jump {
                fi: 0,
                hi: 1,
                li: Some(2)
            })
        );
        let editor = |path: &str, line| {
            Some(PeekGo::Editor {
                path: path.into(),
                line,
            })
        };
        assert_eq!(p.go(true), editor("a.rs", 3));
        p.move_by(1);
        assert_eq!(p.go(false), editor("b.rs", 7));
        p.select(99);
        assert_eq!(p.selected(), 1);
        // The other tab is empty: nothing to go to, and the selection resets.
        p.switch_tab();
        assert_eq!(p.selected(), 0);
        assert_eq!(p.go(false), None);
    }

    /// A review of a.rs, changed from `old` to `new`.
    fn review_of(old: &str, new: &str) -> crate::review::Review {
        let (o, n) = (crate::diff::split_lines(old), crate::diff::split_lines(new));
        let f = FileDiff {
            path: "a.rs".into(),
            old_path: None,
            status: crate::git::Status::Modified,
            mode: crate::git::Mode::Regular,
            binary: false,
            new_exists: true,
            old_bytes: old.into(),
            new_bytes: new.into(),
            hunks: crate::diff::compute_hunks(&o, &n),
            hl: None,
            file_mode: None,
            old_mode: None,
            note: String::new(),
            old: o,
            new: n,
        };
        crate::review::Review::new(vec![f], false, crate::git::Source::Worktree)
    }

    #[test]
    fn start_looks_up_the_highlight_in_the_selected_file_or_offers_the_hunks_identifiers() {
        let dir = crate::testutil::temp_dir("peek-start");
        let mut r = review_of("fn a() {}\n", "fn total() {}\n");
        let Ok(Peek::Pick(picker)) = Peek::start(&dir, &r) else {
            panic!("expected the picker");
        };
        assert!(picker.candidates.contains(&"total".to_owned()));
        r.set_highlight(0, Some("total".into()));
        assert!(matches!(
            Peek::start(&dir, &r),
            Ok(Peek::Searching { symbol, .. }) if symbol == "total"
        ));
        // A highlight in another file is someone else's `total`.
        r.highlight = Some((1, "total".into()));
        assert!(matches!(Peek::start(&dir, &r), Ok(Peek::Pick(_))));

        let r = review_of("1\n", "2\n");
        assert_eq!(
            Peek::start(&dir, &r).err().as_deref(),
            Some("no identifiers found in this hunk")
        );
    }

    #[test]
    fn enter_on_a_hit_in_the_diff_jumps_there_and_highlights_the_symbol() {
        let mut r = review_of("fn a() {}\n", "fn total() {}\n");
        let p = Peek::View {
            tab: PeekTab::Definitions,
            selected: 0,
            result: PeekResult {
                symbol: "total".into(),
                defs: vec![hit("a.rs", 1, Some((0, 0, Some(1))))],
                ..Default::default()
            },
        };
        assert!(matches!(p.enter(&mut r, false), Some(PeekGo::Jump { .. })));
        assert_eq!(r.jump_line, Some((0, 0, 1)));
        assert_eq!(r.highlight_in(0), Some("total"));
        // `e` opens the editor and leaves the review where it is.
        r.jump_line = None;
        assert!(matches!(p.enter(&mut r, true), Some(PeekGo::Editor { .. })));
        assert_eq!(r.jump_line, None);
    }

    #[test]
    fn quick_open_goes_to_a_symbols_line_highlighting_it_or_to_a_files_first_hunk() {
        let mut r = review_of("fn a() {}\n", "fn total() {}\n");
        let items = collect_quick_items(&r.files);
        let (sym, _) = filter_quick_items(&items, "@total")[0];
        sym.go(&mut r);
        assert_eq!(r.highlight_in(0), Some("total"));
        assert!(r.jump_line.is_some());
        r.clear_highlight();
        let (file, _) = filter_quick_items(&items, "a.rs")[0];
        file.go(&mut r);
        assert_eq!(r.sel_pair(), Some((0, 0)));
        assert_eq!((r.highlight.as_ref(), r.jump_line), (None, None));
    }

    #[test]
    fn split_words_quotes_and_escapes_like_a_shell() {
        let words = |s| split_words(s, true);
        assert_eq!(words("code --wait"), ["code", "--wait"]);
        assert_eq!(
            words(r#""/opt/My Editor/bin/ed" -n"#),
            ["/opt/My Editor/bin/ed", "-n"]
        );
        assert_eq!(words(r"/opt/My\ Editor/ed"), ["/opt/My Editor/ed"]);
        // Inside double quotes only `"`, `\`, `$` and `` ` `` are escaped.
        assert_eq!(words(r#"ed "say \"hi\" \n""#), ["ed", r#"say "hi" \n"#]);
        // Inside single quotes nothing is.
        assert_eq!(words(r"ed 'a\ b'"), ["ed", r"a\ b"]);
        // A quoted empty word is still a word.
        assert_eq!(words(r#"ed --title "" x"#), ["ed", "--title", "", "x"]);
        assert_eq!(words(r#"ed --opt="a b""#), ["ed", "--opt=a b"]);
        assert_eq!(words("  "), Vec::<String>::new());
        assert_eq!(words(r"ed \"), ["ed", r"\"]);
    }

    #[test]
    fn split_words_keeps_backslashes_in_windows_paths() {
        assert_eq!(
            split_words(r#""C:\Program Files\Ed\ed.exe" C:\x\{file}"#, false),
            [r"C:\Program Files\Ed\ed.exe", r"C:\x\{file}"]
        );
    }

    #[test]
    fn build_editor_plan_fills_a_quoted_template() {
        let target = EditorTarget {
            path: PathBuf::from("/r/a b.rs"),
            line: 7,
        };
        let plan = build_editor_plan(r#""/opt/My Ed/ed" --goto "{file}:{line}""#, &target).unwrap();
        assert_eq!(plan.program, "/opt/My Ed/ed");
        assert_eq!(plan.args, ["--goto", "/r/a b.rs:7"]);
    }

    /// Without someone waiting for it, an editor that exits stays a zombie process
    /// until verdict quits.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_detached_editor_is_reaped_when_it_exits() {
        let dir = crate::testutil::temp_dir("reap");
        let pid_file = dir.join("pid");
        let mut cmd = Command::new("sh");
        cmd.arg("-c").arg(r#"echo $$ > "$0""#).arg(&pid_file);
        spawn_detached(cmd).unwrap();
        let start = std::time::Instant::now();
        let pid = loop {
            if let Ok(s) = std::fs::read_to_string(&pid_file)
                && s.ends_with('\n')
            {
                break s.trim().to_owned();
            }
            assert!(start.elapsed().as_secs() < 5, "the child never ran");
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        // Its /proc entry goes once it's been waited for; a zombie keeps one.
        let proc_dir = PathBuf::from(format!("/proc/{pid}"));
        while proc_dir.exists() {
            assert!(
                start.elapsed().as_secs() < 5,
                "pid {pid} wasn't reaped: {}",
                std::fs::read_to_string(proc_dir.join("stat")).unwrap_or_default()
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
}
