// SPDX-License-Identifier: GPL-3.0-or-later
//! What deserves a closer look in a diff: the mistakes AI agents tend to make
//! (tests deleted or skipped, assertions weakened, errors swallowed, escape
//! hatches, secrets, new dependencies, CI edits), files the prompt didn't name,
//! changed signatures whose callers weren't touched, and the noise (lockfiles,
//! generated code) that can be skimmed.
//!
//! It's pattern matching, not analysis: a flag is a pointer for the reviewer, never
//! a verdict, and nothing here is sent to the agent.
//!
//! What a language's code looks like (its tests, assertions, escape hatches) comes
//! from its pack in [`crate::packs`]; what holds for any file (secrets, TODO
//! markers, paths, deletions) is here.

use crate::config::ReviewConfig;
use crate::diff::{FileDiff, Hunk, Kind};
use crate::git::Status;
use crate::highlight::glob_match;
use crate::packs::{Manifest, ManifestFormat, On, Pack};
use fancy_regex::Regex;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::LazyLock;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub enum Severity {
    Low,
    Medium,
    High,
}

impl Severity {
    pub fn label(self) -> &'static str {
        match self {
            Severity::Low => "low",
            Severity::Medium => "medium",
            Severity::High => "high",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
#[cfg_attr(test, derive(serde::Deserialize), serde(rename_all = "snake_case"))]
pub enum FlagKind {
    Secret,
    TestRemoved,
    TestSkipped,
    AssertWeakened,
    ErrorSwallowed,
    CiConfig,
    Dependency,
    Callers,
    OutOfScope,
    EscapeHatch,
    LargeDeletion,
    Todo,
    Debug,
    CommentedOut,
}

impl FlagKind {
    pub fn severity(self) -> Severity {
        use FlagKind::*;
        match self {
            Secret | TestRemoved | TestSkipped | AssertWeakened | ErrorSwallowed | CiConfig => {
                Severity::High
            }
            Dependency | Callers | OutOfScope | EscapeHatch | LargeDeletion => Severity::Medium,
            Todo | Debug | CommentedOut => Severity::Low,
        }
    }

    pub fn label(self) -> &'static str {
        use FlagKind::*;
        match self {
            Secret => "possible secret",
            TestRemoved => "test removed",
            TestSkipped => "test skipped",
            AssertWeakened => "assertions removed",
            ErrorSwallowed => "error swallowed",
            CiConfig => "CI or tooling config",
            Dependency => "dependencies changed",
            Callers => "callers not updated",
            OutOfScope => "not named in your prompt",
            EscapeHatch => "escape hatch",
            LargeDeletion => "large deletion",
            Todo => "TODO left",
            Debug => "debug output",
            CommentedOut => "commented-out code",
        }
    }
}

/// One thing worth a closer look.
#[derive(Clone, Debug, PartialEq)]
pub struct Flag {
    pub kind: FlagKind,
    /// The hunk it's in; `None` for the whole file.
    pub hunk: Option<usize>,
    /// The first line it's about, as an index into the hunk's `lines`.
    pub line: Option<usize>,
    /// What was found, for a tooltip: the line, or a list of places.
    pub detail: String,
}

impl Flag {
    pub fn severity(&self) -> Severity {
        self.kind.severity()
    }

    /// "test skipped: #[ignore]".
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    pub fn text(&self) -> String {
        if self.detail.is_empty() {
            self.kind.label().to_owned()
        } else {
            format!("{}: {}", self.kind.label(), self.detail)
        }
    }
}

/// What the review knows about one file beyond its diff.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Insight {
    pub flags: Vec<Flag>,
    /// A lockfile, generated or vendored code: skim it.
    pub noise: bool,
    /// The sub-agents that wrote it, when it wasn't (only) the main agent.
    pub author: Option<String>,
}

impl Insight {
    pub fn max(&self) -> Option<Severity> {
        self.flags.iter().map(Flag::severity).max()
    }

    pub fn file_flags(&self) -> impl Iterator<Item = &Flag> {
        self.flags.iter().filter(|f| f.hunk.is_none())
    }

    pub fn hunk_flags(&self, hi: usize) -> impl Iterator<Item = &Flag> {
        self.flags.iter().filter(move |f| f.hunk == Some(hi))
    }

    /// How many flags of each severity, most severe first.
    pub fn tally(&self) -> Vec<(Severity, usize)> {
        let mut m: BTreeMap<std::cmp::Reverse<Severity>, usize> = BTreeMap::new();
        for f in &self.flags {
            *m.entry(std::cmp::Reverse(f.severity())).or_default() += 1;
        }
        m.into_iter().map(|(s, n)| (s.0, n)).collect()
    }
}

fn re(s: &str) -> Regex {
    Regex::new(s).expect("valid pattern")
}

fn hit(r: &Regex, s: &str) -> bool {
    r.is_match(s).unwrap_or(false)
}

static SECRET: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"AKIA[0-9A-Z]{16}|-----BEGIN [A-Z ]*PRIVATE KEY-----|gh[pousr]_[A-Za-z0-9]{36}",
        r"|\bsk-[A-Za-z0-9_-]{20,}|xox[abprs]-[A-Za-z0-9-]{10,}",
        r#"|(?i:(api[_-]?key|secret|passw(or)?d|auth[_-]?token|access[_-]?token)["']?\s*[:=]\s*["'][^"'\s]{8,}["'])"#,
    ))
});
/// A TODO marker, in a comment: opening it, or followed by ":" or "(".
static TODO: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^\s*(//+!?|/\*+|#+|--)?\s*(TODO|FIXME|XXX|HACK)\b",
        r"|\b(TODO|FIXME|XXX|HACK)\s*[:(]",
    ))
});
/// After a comment marker: something that reads as code rather than prose.
///
/// A line opening with a keyword has to end like code (`;`, `{`, `:` or `)`), so
/// "for each hunk (in order), count its lines" stays prose. An assignment needs no
/// `;` when what it assigns is one token or ends in a bracket (`x = compute()`).
static CODE_LIKE: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^\s*((let|const|var|fn|def|return|if|elif|else|for|while|pub|class|struct|impl|match|switch)\b.*[;{:)]\s*$",
        r"|import\s+[\w.]+(\s+as\s+\w+)?\s*;?\s*$|from\s+[\w.]+\s+import\s|use\s+[\w:{}, *]+;\s*$",
        r"|return\s+[\w.$()\[\]]+\s*;?\s*$",
        r"|[\w$.\[\]]+((->|::)\w+)*\s*\(.*\)\s*[;{]?\s*$",
        r"|[\w$.\[\]]+((->|::)\w+)*\s*[+\-*/]?=\s*([^=\s].*;|[^=\s]\S*|[^=\s].*[)\]}])\s*$",
        r"|[{}]\s*$)",
    ))
});
/// Names too common to find callers of by grepping for the word.
const COMMON: &[&str] = &[
    "new", "main", "default", "from", "into", "fmt", "drop", "clone", "init", "run", "get", "set",
    "update", "test", "setup", "teardown", "call", "apply", "len", "is_empty", "eq", "hash",
    "next", "build", "parse", "load", "save", "open", "close", "read", "write",
];

const CONFIG: &[&str] = &[
    ".github/**",
    ".gitlab-ci.yml",
    ".circleci/**",
    "Jenkinsfile",
    "azure-pipelines.yml",
    ".travis.yml",
    "**/Dockerfile*",
    "**/docker-compose*",
    ".claude/**",
    "**/.env*",
    ".pre-commit-config.yaml",
    ".husky/**",
    ".git/**",
    "**/.eslintrc*",
    "**/eslint.config.*",
    "**/tsconfig*.json",
    "**/jest.config.*",
    "**/vitest.config.*",
    "**/pytest.ini",
    "**/tox.ini",
    "**/clippy.toml",
    "**/.clippy.toml",
    "**/rustfmt.toml",
    "**/.rustfmt.toml",
    ".cargo/**",
    "rust-toolchain*",
    "**/.golangci.y*ml",
    "**/ruff.toml",
    "**/.ruff.toml",
    "**/mypy.ini",
    "**/.prettierrc*",
    "**/.editorconfig",
    "**/codecov.yml",
];

fn matches_any(globs: &[&str], path: &str) -> bool {
    globs
        .iter()
        .any(|g| glob_match(g.as_bytes(), path.as_bytes()))
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn is_test_path(path: &str) -> bool {
    let p = path.to_ascii_lowercase();
    let name = file_name(&p);
    p.split('/')
        .any(|c| matches!(c, "test" | "tests" | "__tests__" | "spec" | "specs"))
        || name.starts_with("test_")
        || name.contains("_test.")
        || name.contains(".test.")
        || name.contains(".spec.")
        || name.contains("_spec.")
        || name.ends_with("test.java")
        || name.ends_with("tests.cs")
}

/// A lockfile, generated or vendored file: by path, or by a generated-code marker
/// near its top.
pub fn is_noise(f: &FileDiff, cfg: &ReviewConfig) -> bool {
    if cfg.noise_defaults && crate::packs::is_noise(&f.path) {
        return true;
    }
    if cfg
        .noise
        .iter()
        .any(|g| glob_match(g.as_bytes(), f.path.as_bytes()))
    {
        return true;
    }
    cfg.noise_defaults
        && f.new.iter().take(5).any(|l| {
            l.contains("@generated")
                || l.contains("DO NOT EDIT")
                || l.contains("Code generated by")
                || l.contains("auto-generated")
                || l.contains("autogenerated")
        })
}

/// What follows the marker of a line that is only a comment, by the pack's
/// markers; `None` for code, a doc comment, a `#!` line or an attribute.
fn comment_body<'a>(line: &'a str, pack: &Pack) -> Option<&'a str> {
    let t = line.trim_start();
    if pack.doc_comments.iter().any(|d| t.starts_with(d.as_str()))
        || t.starts_with("#!")
        || t.starts_with("#[")
    {
        return None;
    }
    pack.line_comments
        .iter()
        .find_map(|m| t.strip_prefix(m.as_str()))
}

/// Found in a hunk: how many lines, and the first one.
#[derive(Default)]
struct Found {
    n: usize,
    first: Option<(usize, String)>,
}

impl Found {
    fn add(&mut self, li: usize, text: &str) {
        self.n += 1;
        if self.first.is_none() {
            let t = text.trim();
            let t = if t.chars().count() > 80 {
                t.chars().take(79).collect::<String>() + "…"
            } else {
                t.to_owned()
            };
            self.first = Some((li, t));
        }
    }
}

/// Where a file's test code starts, as a 0-based line of the old and the new
/// version: the whole file for a test file, else where its pack says (a Rust
/// `#[cfg(test)]` module).
struct TestRegion {
    old: Option<usize>,
    new: Option<usize>,
}

impl TestRegion {
    fn of(f: &FileDiff, pack: Option<&Pack>) -> TestRegion {
        if is_test_path(&f.path) {
            return TestRegion {
                old: Some(0),
                new: Some(0),
            };
        }
        if pack.and_then(|p| p.test_region) != Some(crate::packs::TestRegion::CfgTestMod) {
            return TestRegion {
                old: None,
                new: None,
            };
        }
        // The `#[cfg(test)]` that opens an inline module: not one on an import or
        // a helper, and not `mod tests;` (its code is in another file).
        let start = |lines: &[String]| {
            lines.iter().enumerate().position(|(i, l)| {
                let Some(rest) = l.trim_start().strip_prefix("#[cfg(test)]") else {
                    return false;
                };
                let item = if rest.trim().is_empty() {
                    // The item it's on: the next line that isn't blank or another
                    // attribute.
                    lines[i + 1..]
                        .iter()
                        .map(|l| l.trim())
                        .find(|l| !l.is_empty() && !l.starts_with("#["))
                        .unwrap_or("")
                } else {
                    rest.trim()
                };
                opens_mod(item)
            })
        };
        TestRegion {
            old: start(&f.old),
            new: start(&f.new),
        }
    }

    fn contains(&self, l: &crate::diff::DLine) -> bool {
        let after = |start: Option<usize>, no: Option<usize>| matches!((start, no), (Some(s), Some(n)) if n > s);
        match l.kind {
            Kind::Del => after(self.old, l.old_no),
            _ => after(self.new, l.new_no),
        }
    }
}

/// `mod tests {` (or `pub mod`, `pub(crate) mod`): a module whose body follows.
fn opens_mod(item: &str) -> bool {
    let item = item
        .strip_prefix("pub")
        .map(|r| {
            let r = r.trim_start();
            match r.strip_prefix('(') {
                Some(r) => r.split_once(')').map_or(r, |(_, after)| after),
                None => r,
            }
        })
        .unwrap_or(item)
        .trim_start();
    item.starts_with("mod ") && !item.trim_end().ends_with(';')
}

/// Files of prose, where code patterns mean nothing.
fn is_prose(ext: &str) -> bool {
    matches!(
        ext,
        "md" | "markdown" | "mdx" | "txt" | "rst" | "adoc" | "org" | "tex" | "html" | "htm"
    )
}

/// Each changed line of a file split into its code (with every string literal
/// emptied to `""`) and its comment text, so patterns about code don't fire on a
/// regex source, a message or a doc comment, and TODOs are only looked for in
/// comments. The file's own grammar does the splitting, through the highlighter.
#[derive(Default)]
struct Lexed<'p> {
    /// By 0-based line of each version, up to its last changed line.
    old: Vec<(String, String)>,
    new: Vec<(String, String)>,
    pack: Option<&'p Pack>,
}

/// The grammar a file is highlighted with, if any.
fn grammar_of(f: &FileDiff) -> Option<String> {
    let first = f.new.first().or(f.old.first()).map(String::as_str);
    crate::highlight::registry()
        .lang_for(&f.path, first)
        .filter(|l| l != giallo::PLAIN_GRAMMAR_NAME)
}

impl<'p> Lexed<'p> {
    fn of(f: &FileDiff, lang: Option<&str>, pack: Option<&'p Pack>) -> Lexed<'p> {
        let reg = crate::highlight::registry();
        let Some(lang) = lang else {
            return Lexed {
                pack,
                ..Lexed::default()
            };
        };
        // Highlighting runs from the top: stop at the last line that changed.
        let last = |k: Kind| {
            f.hunks
                .iter()
                .flat_map(|h| &h.lines)
                .filter(|l| l.kind == k)
                .filter_map(|l| if k == Kind::Del { l.old_no } else { l.new_no })
                .max()
                .unwrap_or(0)
        };
        let split = |lines: &[String], upto: usize| -> Vec<(String, String)> {
            if upto == 0 {
                return Vec::new();
            }
            reg.classify(lang, lines, upto)
                .into_iter()
                .map(join_pieces)
                .collect()
        };
        Lexed {
            old: split(&f.old, last(Kind::Del)),
            new: split(&f.new, last(Kind::Add)),
            pack,
        }
    }

    /// The code and comment of hunk line `l`: from the grammar when the file has
    /// one, else from a simple lexer that knows quotes and line comments.
    fn parts(&self, l: &crate::diff::DLine) -> (String, String) {
        let (side, no) = match l.kind {
            Kind::Del => (&self.old, l.old_no),
            _ => (&self.new, l.new_no),
        };
        if let Some(p) = no.and_then(|n| side.get(n.checked_sub(1)?)) {
            return p.clone();
        }
        let code = code_of(&l.text, self.pack, false);
        let with_comment = code_of(&l.text, self.pack, true);
        let comment = with_comment.get(code.len()..).unwrap_or("").to_owned();
        (code, comment)
    }
}

/// A classified line as (code, comment): each run of string pieces becomes `""`.
fn join_pieces(pieces: Vec<(crate::highlight::TokKind, String)>) -> (String, String) {
    use crate::highlight::TokKind;
    let (mut code, mut comment) = (String::new(), String::new());
    let mut in_str = false;
    for (k, t) in pieces {
        match k {
            TokKind::Code => code.push_str(&t),
            TokKind::Str if !in_str => code.push_str("\"\""),
            TokKind::Str => {}
            TokKind::Comment => comment.push_str(&t),
        }
        in_str = k == TokKind::Str;
    }
    (code, comment)
}

/// The fallback for files no grammar covers: what a line says, without what's
/// inside its string literals (left as `""`) and, unless `keep_comments`, without
/// its line comment. The pack says how the language writes those; with none, `//`
/// starts a comment and both quotes start a string.
fn code_of(line: &str, pack: Option<&Pack>, keep_comments: bool) -> String {
    let markers: Vec<Vec<char>> = match pack {
        Some(p) => p
            .line_comments
            .iter()
            .map(|m| m.chars().collect())
            .collect(),
        None => vec![vec!['/', '/']],
    };
    let single = pack.is_none_or(|p| p.single_quote_strings);
    let raw = pack.is_some_and(|p| p.raw_strings);
    let t = line.trim_start();
    if !keep_comments && (t.starts_with("/*") || t.starts_with("* ") || t == "*") {
        return String::new();
    }
    let cs: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        // A raw string: r"..." or r#"..."#.
        if c == 'r' && raw && (i == 0 || !cs[i - 1].is_alphanumeric()) {
            let mut j = i + 1;
            while cs.get(j) == Some(&'#') {
                j += 1;
            }
            if cs.get(j) == Some(&'"') {
                let hashes = j - i - 1;
                let mut k = j + 1;
                loop {
                    if k >= cs.len() {
                        break;
                    }
                    if cs[k] == '"' && (0..hashes).all(|h| cs.get(k + 1 + h) == Some(&'#')) {
                        k += 1 + hashes;
                        break;
                    }
                    k += 1;
                }
                out.push_str("\"\"");
                i = k;
                continue;
            }
        }
        if c == '"' || c == '`' || (c == '\'' && single) {
            let mut k = i + 1;
            while k < cs.len() && cs[k] != c {
                if cs[k] == '\\' {
                    k += 1;
                }
                k += 1;
            }
            out.push(c);
            out.push(c);
            i = k + 1;
            continue;
        }
        let comment = markers.iter().any(|m| {
            !m.is_empty()
                && cs.get(i..i + m.len()) == Some(m.as_slice())
                && (m[0] != '#' || i == 0 || cs[i - 1].is_whitespace())
        });
        if comment {
            if keep_comments {
                out.extend(&cs[i..]);
            }
            break;
        }
        out.push(c);
        i += 1;
    }
    out
}

/// What a test file or module may do without a flag: unwrap, print, hold
/// fixtures that look like secrets. Only what weakens the tests counts there.
fn allowed_in_tests(k: FlagKind) -> bool {
    matches!(
        k,
        FlagKind::Secret
            | FlagKind::ErrorSwallowed
            | FlagKind::EscapeHatch
            | FlagKind::Debug
            | FlagKind::CommentedOut
    )
}

/// The flags inside one hunk, one per kind.
fn hunk_flags(
    f: &FileDiff,
    hi: usize,
    h: &Hunk,
    tests: &TestRegion,
    lexed: &Lexed,
    moved: &mut HashMap<String, usize>,
    out: &mut Vec<Flag>,
) {
    let pack = lexed.pack;
    let ext = f.ext().to_ascii_lowercase();
    if is_prose(&ext) {
        // Only a secret matters in prose.
        for (li, l) in h.lines.iter().enumerate() {
            if l.kind == Kind::Add && hit(&SECRET, &l.text) {
                out.push(Flag {
                    kind: FlagKind::Secret,
                    hunk: Some(hi),
                    line: Some(li),
                    detail: l.text.trim().chars().take(80).collect(),
                });
                break;
            }
        }
        return;
    }
    let mut found: BTreeMap<FlagKind, Found> = BTreeMap::new();
    let (mut asserts_del, mut asserts_add) = (0usize, 0usize);
    let (mut del, mut add) = (0usize, 0usize);
    // The previous added line opened an error handler (`except:`).
    let mut open_handler = false;
    for (li, l) in h.lines.iter().enumerate() {
        if !l.is_code() {
            continue;
        }
        let t = l.text.as_str();
        // Strings and comments out, for patterns about code; the comment apart.
        let (code, comment) = lexed.parts(l);
        let in_test = tests.contains(l);
        match l.kind {
            Kind::Ctx => open_handler = false,
            Kind::Del => {
                del += 1;
                let Some(p) = pack else { continue };
                if p.assert.hit(&code) {
                    asserts_del += 1;
                }
                if p.test_def.hit(&code) {
                    // Added back elsewhere in the file: moved, not removed.
                    match moved.get_mut(&squash(t)) {
                        Some(n) if *n > 0 => *n -= 1,
                        _ => found.entry(FlagKind::TestRemoved).or_default().add(li, t),
                    }
                }
            }
            Kind::Add => {
                add += 1;
                let mut flag = |k: FlagKind| {
                    if !(in_test && allowed_in_tests(k)) {
                        found.entry(k).or_default().add(li, t);
                    }
                };
                if hit(&TODO, &comment) {
                    flag(FlagKind::Todo);
                }
                if hit(&SECRET, t) {
                    flag(FlagKind::Secret);
                }
                let Some(p) = pack else { continue };
                if p.assert.hit(&code) {
                    asserts_add += 1;
                }
                for rule in &p.rules {
                    let part = match rule.on {
                        On::Code => code.as_str(),
                        On::Comment => comment.as_str(),
                        On::Raw => t,
                    };
                    if rule.patterns.hit(part) {
                        flag(rule.kind);
                    }
                }
                if open_handler && code.trim().is_empty() {
                    // A comment (`// ignore`) inside the handler: it's still empty.
                    if comment_body(t, p).is_some_and(|b| hit(&CODE_LIKE, b)) {
                        flag(FlagKind::CommentedOut);
                    }
                    continue;
                }
                if open_handler && p.swallow_body.hit(&code) {
                    flag(FlagKind::ErrorSwallowed);
                }
                if comment_body(t, p).is_some_and(|b| hit(&CODE_LIKE, b)) {
                    flag(FlagKind::CommentedOut);
                }
                open_handler = p.swallow_open.hit(&code);
            }
        }
    }
    // A test definition that was only moved or reworded isn't removed.
    if let (Some(fd), Some(p)) = (found.get(&FlagKind::TestRemoved), pack) {
        let added_defs = h
            .lines
            .iter()
            .filter(|l| l.kind == Kind::Add && p.test_def.hit(&l.text))
            .count();
        if added_defs >= fd.n {
            found.remove(&FlagKind::TestRemoved);
        }
    }
    if let Some(p) = pack
        && asserts_del > asserts_add
    {
        let e = found.entry(FlagKind::AssertWeakened).or_default();
        if e.first.is_none() {
            let li = h
                .lines
                .iter()
                .position(|l| l.kind == Kind::Del && p.assert.hit(&l.text));
            if let Some(li) = li {
                e.add(li, &h.lines[li].text);
            }
        }
        e.n = e.n.max(asserts_del - asserts_add);
    }
    if del >= 30 && add * 3 < del {
        found
            .entry(FlagKind::LargeDeletion)
            .or_default()
            .first
            .get_or_insert((0, format!("{del} lines removed, {add} added")));
    }
    for (kind, fd) in found {
        let (line, detail) = match fd.first {
            Some((li, t)) if fd.n > 1 && kind != FlagKind::LargeDeletion => {
                (Some(li), format!("{t} (+{} more)", fd.n - 1))
            }
            Some((li, t)) => (Some(li), t),
            None => (None, String::new()),
        };
        out.push(Flag {
            kind,
            hunk: Some(hi),
            line,
            detail,
        });
    }
}

/// Whether line `i` (0-based) of a manifest is about dependencies, not the
/// package's own version, name or settings, read the way its format says.
fn declares_dependency(m: &Manifest, lines: &[String], i: usize) -> bool {
    let Some(line) = lines.get(i) else {
        return false;
    };
    let t = line.trim();
    let is_dep = |k: &str| {
        let k = k.trim().trim_matches(['"', '\'']);
        m.dependencies.iter().any(|d| d.eq_ignore_ascii_case(k))
    };
    match m.format {
        ManifestFormat::Any => true,
        ManifestFormat::Toml => {
            // `[a.b.dependencies]`: a dependency table if any part names one.
            let table = |h: &str| h.trim_matches(['[', ']', ' ']).split('.').any(&is_dep);
            if t.starts_with('#') {
                return false;
            }
            if t.starts_with('[') {
                return table(t);
            }
            for l in lines[..i].iter().rev().map(|l| l.trim()) {
                if l.starts_with('[') {
                    return table(l);
                }
                // An array that holds this line: `dependencies = [`.
                if let Some((key, rest)) = l.split_once('=')
                    && rest.trim_start().starts_with('[')
                    && !rest.contains(']')
                    && is_dep(key)
                {
                    return true;
                }
            }
            false
        }
        ManifestFormat::Json => {
            let mut depth = 0i32;
            for l in lines[..i].iter().rev() {
                for c in l.chars().rev() {
                    match c {
                        '}' => depth += 1,
                        '{' if depth == 0 => return is_dep(l.split(':').next().unwrap_or("")),
                        '{' => depth -= 1,
                        _ => {}
                    }
                }
            }
            false
        }
        ManifestFormat::Yaml => {
            if t.is_empty() || t.starts_with('#') {
                return false;
            }
            let indent = |l: &str| l.len() - l.trim_start().len();
            let key = |l: &str| {
                let l = l.trim().trim_start_matches("- ");
                l.split_once(':').map(|(k, _)| k.to_owned())
            };
            if key(line).is_some_and(|k| is_dep(&k)) {
                return true;
            }
            // Each parent: the nearest line above with less indentation.
            let mut depth = indent(line);
            for l in lines[..i].iter().rev() {
                let lt = l.trim();
                if lt.is_empty() || lt.starts_with('#') || indent(l) >= depth {
                    continue;
                }
                if key(l).is_some_and(|k| is_dep(&k)) {
                    return true;
                }
                depth = indent(l);
                if depth == 0 {
                    break;
                }
            }
            false
        }
        ManifestFormat::Lines => {
            if t.is_empty() || t.starts_with('#') || t.starts_with("//") {
                return false;
            }
            if m.dependencies.is_empty() {
                return true;
            }
            let first = |l: &str| l.split_whitespace().next().map(str::to_owned);
            if first(t).is_some_and(|w| is_dep(&w)) {
                return true;
            }
            // Inside a block: `require (` ... `)`.
            for l in lines[..i].iter().rev().map(|l| l.trim()) {
                if l == ")" {
                    return false;
                }
                if l.ends_with('(') {
                    return first(l).is_some_and(|w| is_dep(&w));
                }
            }
            false
        }
    }
}

/// Flags about the file as a whole: its path, or its being deleted.
fn file_flags(f: &FileDiff, out: &mut Vec<Flag>) {
    if matches_any(CONFIG, &f.path) {
        out.push(Flag {
            kind: FlagKind::CiConfig,
            hunk: None,
            line: None,
            detail: String::new(),
        });
    }
    if let Some(m) = crate::packs::manifest_for(&f.path) {
        let added: Vec<&str> = f
            .hunks
            .iter()
            .flat_map(|h| &h.lines)
            .filter(|l| l.kind == Kind::Add && !l.text.trim().is_empty())
            .filter(|l| {
                l.new_no
                    .is_some_and(|n| declares_dependency(m, &f.new, n - 1))
            })
            .map(|l| l.text.trim())
            .collect();
        if !added.is_empty() {
            let mut detail = added
                .iter()
                .take(4)
                .copied()
                .collect::<Vec<_>>()
                .join(" · ");
            if added.len() > 4 {
                detail.push_str(&format!(" (+{} more)", added.len() - 4));
            }
            out.push(Flag {
                kind: FlagKind::Dependency,
                hunk: None,
                line: None,
                detail,
            });
        }
    }
    if f.status == Status::Deleted && !f.binary {
        if is_test_path(&f.path) {
            out.push(Flag {
                kind: FlagKind::TestRemoved,
                hunk: None,
                line: None,
                detail: "the whole test file was deleted".into(),
            });
        } else if f.old.len() >= 30 {
            out.push(Flag {
                kind: FlagKind::LargeDeletion,
                hunk: None,
                line: None,
                detail: format!("file deleted ({} lines)", f.old.len()),
            });
        }
    }
}

/// Words of a prompt that could name a place in the code.
fn prompt_words(prompt: &str) -> HashSet<String> {
    const STOP: &[&str] = &[
        "this",
        "that",
        "with",
        "from",
        "have",
        "make",
        "sure",
        "should",
        "would",
        "could",
        "please",
        "file",
        "files",
        "code",
        "change",
        "changes",
        "update",
        "fix",
        "add",
        "remove",
        "test",
        "tests",
        "into",
        "when",
        "then",
        "also",
        "them",
        "they",
        "what",
        "where",
        "which",
        "there",
        "their",
        "about",
        "more",
        "less",
        "some",
        "only",
        "just",
        "like",
        "need",
        "want",
        "using",
        "does",
        "doesn",
        "don't",
        "will",
        "it's",
        "work",
        "works",
        "working",
        "after",
        "before",
        "other",
        "every",
        "each",
        "being",
        "used",
        "uses",
        "made",
        "same",
        "here",
        "your",
        "mine",
        "help",
        "implement",
        "implemented",
        "ideas",
        "these",
        "those",
        "both",
        "src",
        "lib",
        "main",
        "mod",
        "index",
        "utils",
        "util",
        "app",
        "new",
        // Short words, now that three letters can name a module (git, cli, api).
        "the",
        "and",
        "for",
        "but",
        "not",
        "all",
        "any",
        "can",
        "use",
        "way",
        "bug",
        "its",
        "has",
        "was",
        "are",
        "you",
        "our",
        "out",
        "see",
        "too",
        "now",
        "why",
        "how",
        "one",
        "two",
        "off",
        "via",
        "per",
        "put",
        "let",
        "try",
        "ask",
        "own",
        "few",
        "got",
        "did",
        "etc",
    ];
    prompt
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .flat_map(split_ident)
        .filter(|w| w.len() >= 3 && !STOP.contains(&w.as_str()))
        .collect()
}

/// "parseHunkHeader" and "parse_hunk" into lowercase words, plus the whole.
fn split_ident(s: &str) -> Vec<String> {
    let mut out = vec![s.to_lowercase()];
    let mut cur = String::new();
    let mut prev_lower = false;
    for c in s.chars() {
        if c == '_' || c == '-' {
            out.push(std::mem::take(&mut cur).to_lowercase());
            prev_lower = false;
            continue;
        }
        if c.is_uppercase() && prev_lower {
            out.push(std::mem::take(&mut cur).to_lowercase());
        }
        prev_lower = c.is_lowercase();
        cur.push(c);
    }
    out.push(cur.to_lowercase());
    out.retain(|w| !w.is_empty());
    out.dedup();
    out
}

fn path_words(path: &str) -> HashSet<String> {
    const SKIP: &[&str] = &[
        "src", "lib", "app", "pkg", "internal", "cmd", "test", "tests", "spec", "mod", "index",
        "main", "util", "utils", "common", "core",
    ];
    path.split(['/', '.'])
        .flat_map(split_ident)
        .filter(|w| w.len() >= 3 && !SKIP.contains(&w.as_str()))
        .collect()
}

fn word_match(a: &str, b: &str) -> bool {
    a == b || (a.len().min(b.len()) >= 4 && (a.starts_with(b) || b.starts_with(a)))
}

/// Which files the prompt doesn't point at by name (a file whose stem matches a
/// named file's, like its test, counts as named). Says nothing when the prompt
/// names none of the files: it's then too vague to judge.
pub fn out_of_scope(paths: &[&str], prompt: &str, skip: &[bool]) -> Vec<bool> {
    let words = prompt_words(prompt);
    let named: Vec<bool> = paths
        .iter()
        .map(|p| {
            let pw = path_words(p);
            pw.iter().any(|a| words.iter().any(|b| word_match(a, b)))
        })
        .collect();
    if !named.iter().any(|&n| n) {
        return vec![false; paths.len()];
    }
    let stem = |p: &str| {
        let n = file_name(p);
        let n = n.split('.').next().unwrap_or(n).to_ascii_lowercase();
        n.trim_start_matches("test_")
            .trim_end_matches("_test")
            .trim_end_matches("_spec")
            .to_owned()
    };
    let named_stems: HashSet<String> = paths
        .iter()
        .zip(&named)
        .filter(|(_, n)| **n)
        .map(|(p, _)| stem(p))
        .collect();
    paths
        .iter()
        .enumerate()
        .map(|(i, p)| {
            !named[i] && !skip.get(i).copied().unwrap_or(false) && !named_stems.contains(&stem(p))
        })
        .collect()
}

fn def_name(line: &str, pack: &Pack) -> Option<String> {
    pack.definition.capture_n(line)
}

/// A function whose signature a hunk changed or removed.
struct Changed {
    name: String,
    fi: usize,
    hi: usize,
    li: usize,
    /// The hunk still defines it (changed rather than removed or renamed).
    still: bool,
    /// It takes `self`: called as `x.name(` or `Type::name(`, not `name(`.
    method: bool,
}

fn changed_signatures(files: &[FileDiff], skip: &[bool], packs: &[Option<&Pack>]) -> Vec<Changed> {
    let mut out = Vec::new();
    for (fi, f) in files.iter().enumerate() {
        if skip.get(fi).copied().unwrap_or(false) || f.binary {
            continue;
        }
        let Some(pack) = packs.get(fi).copied().flatten() else {
            continue;
        };
        for (hi, h) in f.hunks.iter().enumerate() {
            let mut added: HashMap<String, String> = HashMap::new();
            for l in h.lines.iter().filter(|l| l.kind == Kind::Add) {
                if let (Some(n), Some(no)) = (def_name(&l.text, pack), l.new_no) {
                    added.insert(n, signature(&f.new, no - 1, pack));
                }
            }
            for (li, l) in h.lines.iter().enumerate() {
                if l.kind != Kind::Del {
                    continue;
                }
                let Some(n) = def_name(&l.text, pack) else {
                    continue;
                };
                if n.len() < 3 || COMMON.contains(&n.as_str()) || n.starts_with("test") {
                    continue;
                }
                let old_sig = l.old_no.map(|no| signature(&f.old, no - 1, pack));
                if added.get(&n) != old_sig.as_ref() {
                    out.push(Changed {
                        still: added.contains_key(&n),
                        method: pack.method.hit(&l.text),
                        name: n,
                        fi,
                        hi,
                        li,
                    });
                }
            }
        }
    }
    out.truncate(15);
    out
}

/// The signature of the function defined at line `i`, from its name to the end of
/// its parameters and return type, with whitespace and trailing commas left out:
/// the same however a formatter spreads it over lines. The pack says how its
/// language brackets parameters and ends a signature. Without brackets
/// (`add x y = x + y`) it's the definition line up to an end.
fn signature(lines: &[String], i: usize, pack: &Pack) -> String {
    let ends = &pack.signature_ends;
    let mut out = String::new();
    let Some((open, close)) = pack.signature_params else {
        let line = lines.get(i).map_or("", String::as_str);
        let cut = line.find(|c| ends.contains(&c)).unwrap_or(line.len());
        return line[..cut].split_whitespace().collect::<Vec<_>>().join(" ");
    };
    let (mut depth, mut opened) = (0i32, false);
    'lines: for l in lines.iter().skip(i).take(30) {
        for c in l.chars() {
            if c == open {
                depth += 1;
                opened = true;
            } else if c == close {
                depth -= 1;
            } else if opened && depth == 0 && ends.contains(&c) {
                break 'lines;
            }
            if !c.is_whitespace() {
                out.push(c);
            }
        }
        if opened && depth <= 0 {
            break;
        }
    }
    out.replace(&format!(",{close}"), &close.to_string())
}

fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Every path with uncommitted changes: staged, unstaged or untracked. A review
/// opened by the hook shows only one turn's files, so these are what was changed
/// at all, by any turn.
fn uncommitted(repo: &Path) -> HashSet<String> {
    let Ok(out) = crate::git::run(
        repo,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
    ) else {
        return HashSet::new();
    };
    let mut paths = HashSet::new();
    let mut fields = out.split(|b| *b == 0).filter(|f| !f.is_empty());
    while let Some(f) = fields.next() {
        if f.len() < 4 {
            continue;
        }
        paths.insert(String::from_utf8_lossy(&f[3..]).into_owned());
        if (f[0] == b'R' || f[0] == b'C')
            && let Some(from) = fields.next()
        {
            paths.insert(String::from_utf8_lossy(from).into_owned());
        }
    }
    paths
}

/// Call sites of functions whose signature changed, in files with no uncommitted
/// changes, so not updated. Skipped when another function has the same name: its
/// calls can't be told from these by name.
fn caller_flags(
    repo: &Path,
    files: &[FileDiff],
    skip: &[bool],
    packs: &[Option<&Pack>],
    out: &mut [Vec<Flag>],
) {
    let changed = changed_signatures(files, skip, packs);
    if changed.is_empty() {
        return;
    }
    let mut touched = uncommitted(repo);
    touched.extend(files.iter().map(|f| f.path.clone()));
    for Changed {
        name,
        fi,
        hi,
        li,
        still,
        method,
    } in changed
    {
        let Some(pack) = packs[fi] else { continue };
        // Callers are code in the same language, not prose that mentions the name.
        let ext = files[fi].ext();
        if ext.is_empty() {
            continue;
        }
        let only = format!("*.{ext}");
        let Ok(raw) = crate::git::run(
            repo,
            &[
                "grep",
                "-n",
                "-I",
                "-w",
                "--untracked",
                "-F",
                "-e",
                &name,
                "--",
                &only,
            ],
        ) else {
            continue;
        };
        let name_re = fancy_regex::escape(&name);
        // A method is called on something; a function by its name or its path.
        let pattern = if method {
            format!(r"(\.|::|->)\s*{name_re}\s*(\(|::<)")
        } else {
            format!(r"(?<![.\w>]){name_re}\s*(\(|::<|!\()")
        };
        let Ok(call) = Regex::new(&pattern) else {
            continue;
        };
        let text = String::from_utf8_lossy(&raw);
        let hits: Vec<(&str, &str, &str)> = text
            .lines()
            .filter_map(|l| {
                let mut parts = l.splitn(3, ':');
                Some((parts.next()?, parts.next()?, parts.next()?))
            })
            .collect();
        let defs = hits
            .iter()
            .filter(|(_, _, t)| def_name(t, pack).as_deref() == Some(name.as_str()))
            .count();
        if defs > usize::from(still) {
            continue;
        }
        let sites: Vec<String> = hits
            .iter()
            .filter(|(p, _, t)| {
                !touched.contains(*p)
                    && hit(&call, t)
                    && def_name(t, pack).as_deref() != Some(name.as_str())
            })
            .map(|(p, n, t)| format!("{p}:{n}: {}", t.trim()))
            .collect();
        if sites.is_empty() {
            continue;
        }
        let mut detail = format!(
            "`{name}` changed; {} call site(s) in files with no uncommitted changes:\n",
            sites.len()
        );
        for s in sites.iter().take(8) {
            detail.push_str(s);
            detail.push('\n');
        }
        if sites.len() > 8 {
            detail.push_str(&format!("…and {} more\n", sites.len() - 8));
        }
        out[fi].push(Flag {
            kind: FlagKind::Callers,
            hunk: Some(hi),
            line: Some(li),
            detail: detail.trim_end().to_owned(),
        });
    }
}

/// Everything the review knows about each file. `repo` is given for a review of
/// the working tree, where callers can be searched for; `prompt` is what the user
/// asked for, when known.
pub fn analyze(
    repo: Option<&Path>,
    files: &[FileDiff],
    cfg: &ReviewConfig,
    prompt: Option<&str>,
) -> Vec<Insight> {
    let noise: Vec<bool> = files.iter().map(|f| is_noise(f, cfg)).collect();
    let mut flags: Vec<Vec<Flag>> = vec![Vec::new(); files.len()];
    // Each file's grammar and language pack; none for noise, binaries and prose.
    let langs: Vec<(Option<String>, Option<&Pack>)> = files
        .iter()
        .zip(&noise)
        .map(|(f, &noise)| {
            if noise || f.binary || is_prose(&f.ext().to_ascii_lowercase()) {
                return (None, None);
            }
            let lang = grammar_of(f);
            let pack = crate::packs::for_file(&f.path, lang.as_deref());
            let lang = lang.filter(|_| pack.is_none_or(|p| p.use_grammar));
            (lang, pack)
        })
        .collect();
    let packs: Vec<Option<&Pack>> = langs.iter().map(|(_, p)| *p).collect();
    for (fi, f) in files.iter().enumerate() {
        if noise[fi] {
            continue;
        }
        file_flags(f, &mut flags[fi]);
        if !f.binary {
            let (lang, pack) = &langs[fi];
            let tests = TestRegion::of(f, *pack);
            let lexed = Lexed::of(f, lang.as_deref(), *pack);
            // The test definitions added anywhere in the file, to tell a test moved
            // to another hunk from one removed.
            let mut moved: HashMap<String, usize> = HashMap::new();
            if let Some(p) = pack {
                for l in f.hunks.iter().flat_map(|h| &h.lines) {
                    if l.kind == Kind::Add && p.test_def.hit(&l.text) {
                        *moved.entry(squash(&l.text)).or_default() += 1;
                    }
                }
            }
            for (hi, h) in f.hunks.iter().enumerate() {
                hunk_flags(f, hi, h, &tests, &lexed, &mut moved, &mut flags[fi]);
            }
        }
    }
    if let Some(p) = prompt {
        let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        for (fi, out) in out_of_scope(&paths, p, &noise).into_iter().enumerate() {
            if out {
                flags[fi].push(Flag {
                    kind: FlagKind::OutOfScope,
                    hunk: None,
                    line: None,
                    detail: String::new(),
                });
            }
        }
    }
    if let Some(repo) = repo {
        caller_flags(repo, files, &noise, &packs, &mut flags);
    }
    flags
        .into_iter()
        .zip(noise)
        .map(|(mut flags, noise)| {
            flags.sort_by_key(|f| (std::cmp::Reverse(f.severity()), f.hunk, f.line));
            Insight {
                flags,
                noise,
                author: None,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::{compute_hunks, split_lines};
    use crate::git::Mode;

    fn file(path: &str, old: &str, new: &str) -> FileDiff {
        let o = split_lines(old);
        let n = split_lines(new);
        FileDiff {
            path: path.into(),
            old_path: None,
            status: Status::Modified,
            mode: Mode::Regular,
            binary: false,
            new_exists: true,
            old_bytes: old.into(),
            new_bytes: new.into(),
            hunks: compute_hunks(&o, &n),
            hl: None,
            file_mode: None,
            note: String::new(),
            old: o,
            new: n,
        }
    }

    fn kinds(f: &FileDiff) -> Vec<FlagKind> {
        let mut k: Vec<FlagKind> = analyze(
            None,
            std::slice::from_ref(f),
            &ReviewConfig::default(),
            None,
        )
        .remove(0)
        .flags
        .iter()
        .map(|f| f.kind)
        .collect();
        k.sort();
        k.dedup();
        k
    }

    #[test]
    fn flags_the_usual_ai_mistakes() {
        let old = "#[test]\nfn works() {\n    assert_eq!(f(), 2);\n    assert!(g());\n}\n";
        let new = "#[test]\n#[ignore]\nfn works() {\n    assert!(true);\n}\n";
        let k = kinds(&file("src/a.rs", old, new));
        assert!(k.contains(&FlagKind::TestSkipped), "{k:?}");
        assert!(k.contains(&FlagKind::AssertWeakened), "{k:?}");

        let k = kinds(&file(
            "a.ts",
            "x\n",
            "x\ntry { go() } catch (e) {}\nconst y = z as any;\n// TODO: later\nconsole.log(y)\n// foo(bar);\nconst KEY = \"sk-abcdefghijklmnopqrstuvwx\";\n",
        ));
        for want in [
            FlagKind::ErrorSwallowed,
            FlagKind::EscapeHatch,
            FlagKind::Todo,
            FlagKind::Debug,
            FlagKind::CommentedOut,
            FlagKind::Secret,
        ] {
            assert!(k.contains(&want), "{want:?} in {k:?}");
        }

        // Python: except/pass over two lines.
        let k = kinds(&file(
            "a.py",
            "x = 1\n",
            "x = 1\ntry:\n    go()\nexcept Exception:\n    pass\n",
        ));
        assert!(k.contains(&FlagKind::ErrorSwallowed), "{k:?}");

        // A test that was only renamed isn't removed; one deleted is.
        let k = kinds(&file(
            "t.py",
            "def test_a():\n    pass\n",
            "def test_b():\n    pass\n",
        ));
        assert!(!k.contains(&FlagKind::TestRemoved), "{k:?}");
        let k = kinds(&file("t.py", "x\ndef test_a():\n    assert f()\n", "x\n"));
        assert!(k.contains(&FlagKind::TestRemoved), "{k:?}");

        // Patterns in strings, comments and docs aren't code.
        let k = kinds(&file(
            "src/p.rs",
            "a\n",
            "a\n/// test skipped: #[ignore]\nlet re = r\"\\.unwrap\\(\\)|TODO\";\nlet m = \"console.log(x)\";\n",
        ));
        assert!(k.is_empty(), "{k:?}");
        let k = kinds(&file(
            "src/p.rs",
            "a\n",
            "a\nstatic TODO: u8 = 1;\n// mentions eslint-disable in passing\n/// A TODO marker.\n",
        ));
        assert!(k.is_empty(), "{k:?}");
        let k = kinds(&file(
            "w.ts",
            "a\n",
            "a\n// eslint-disable-next-line\nf(); // TODO: later\n",
        ));
        assert_eq!(k, [FlagKind::EscapeHatch, FlagKind::Todo]);
        let k = kinds(&file(
            "README.md",
            "a\n",
            "a\nFlags `unwrap()` and TODOs, #[ignore].\n",
        ));
        assert!(k.is_empty(), "{k:?}");
        // In a test module, unwrap and fixtures are fine; skipping a test isn't.
        let k = kinds(&file(
            "src/q.rs",
            "fn f() {}\n#[cfg(test)]\nmod tests {\n}\n",
            "fn f() {}\n#[cfg(test)]\nmod tests {\n    #[ignore]\n    fn t() { g().unwrap(); let k = \"sk-abcdefghijklmnopqrstuvwx\"; }\n}\n",
        ));
        assert_eq!(k, [FlagKind::TestSkipped]);
        // A test-only import at the top doesn't make the whole file test code.
        let k = kinds(&file(
            "src/r.rs",
            "#[cfg(test)]\nuse x::y;\nfn f() {}\n",
            "#[cfg(test)]\nuse x::y;\nfn f() { g().unwrap(); }\n",
        ));
        assert_eq!(k, [FlagKind::EscapeHatch]);
        assert!(opens_mod("pub(crate) mod tests {") && opens_mod("mod tests {"));
        assert!(!opens_mod("mod tests;") && !opens_mod("use x;") && !opens_mod("fn f() {"));

        // Across lines, only the grammar knows: a block comment and a multi-line
        // string hide what's in them; the next line after them is code again.
        let k = kinds(&file(
            "src/b.rs",
            "a\n",
            "a\n/*\n  x.unwrap();\n*/\nlet s = \"\n  dbg!(y)\n\";\n",
        ));
        assert!(k.is_empty(), "{k:?}");
        let k = kinds(&file(
            "src/b.rs",
            "a\n",
            "a\n/* note */\nlet v = x.unwrap();\n",
        ));
        assert_eq!(k, [FlagKind::EscapeHatch]);

        // Clean code has no flags; doc comments aren't commented-out code.
        assert!(
            kinds(&file(
                "a.rs",
                "a\n",
                "a\n/// Returns x.\nfn x() -> u8 { 1 }\n"
            ))
            .is_empty()
        );
    }

    #[test]
    fn paths_dependencies_and_noise() {
        let k = kinds(&file(
            "Cargo.toml",
            "[dependencies]\n",
            "[dependencies]\nserde = \"1\"\n",
        ));
        assert_eq!(k, [FlagKind::Dependency]);
        let k = kinds(&file(".github/workflows/ci.yml", "a\n", "b\n"));
        assert_eq!(k, [FlagKind::CiConfig]);
        let cfg = ReviewConfig::default();
        assert!(is_noise(&file("Cargo.lock", "a\n", "b\n"), &cfg));
        assert!(is_noise(&file("web/dist/app.min.js", "a\n", "b\n"), &cfg));
        assert!(is_noise(
            &file("x.rs", "", "// @generated by tool\nfn a(){}\n"),
            &cfg
        ));
        assert!(!is_noise(&file("src/lock.rs", "a\n", "b\n"), &cfg));
        let custom = ReviewConfig {
            noise: vec!["docs/**".into()],
            noise_defaults: false,
            ..cfg
        };
        assert!(is_noise(&file("docs/a.md", "a\n", "b\n"), &custom));
        assert!(!is_noise(&file("Cargo.lock", "a\n", "b\n"), &custom));
    }

    #[test]
    fn scope_from_the_prompt() {
        let paths = [
            "src/limiter.rs",
            "src/limiter_test.rs",
            "src/ui/config.rs",
            "src/main.rs",
        ];
        let out = out_of_scope(&paths, "Fix the rate limiter's refill", &[false; 4]);
        assert_eq!(out, [false, false, true, true]);
        // A prompt that names no file says nothing about scope.
        assert_eq!(
            out_of_scope(&paths, "please fix the bug", &[false; 4]),
            [false; 4]
        );
        assert_eq!(
            split_ident("parseHunkHeader"),
            ["parsehunkheader", "parse", "hunk", "header"]
        );
    }

    #[test]
    fn finds_callers_of_changed_signatures() {
        use crate::testutil::git;
        let dir = crate::testutil::repo("callers");
        let old_a = "struct R;\nimpl R {\n    fn compute_total(&self, x: u8) -> u8 { x }\n}\n";
        let new_a =
            "struct R;\nimpl R {\n    fn compute_total(&self, x: u8, y: u8) -> u8 { x + y }\n}\n";
        std::fs::write(dir.join("a.rs"), old_a).unwrap();
        // A method call (a caller), and a free function of the same name (not one).
        std::fs::write(
            dir.join("b.rs"),
            "fn other(r: &R) { r.compute_total(1); }\nfn free() { compute_total(2); }\n",
        )
        .unwrap();
        std::fs::write(dir.join("c.rs"), "fn c(r: &R) { r.compute_total(3); }\n").unwrap();
        std::fs::write(dir.join("notes.md"), "Call r.compute_total(x) first.\n").unwrap();
        git(&dir, &["add", "."]);
        git(&dir, &["commit", "-qm", "init"]);
        std::fs::write(dir.join("a.rs"), new_a).unwrap();
        // Changed by an earlier turn: not in this review, but not untouched either.
        std::fs::write(dir.join("c.rs"), "fn c(r: &R) { r.compute_total(3, 4); }\n").unwrap();
        let f = file("a.rs", old_a, new_a);
        let callers = || {
            analyze(
                Some(&dir),
                std::slice::from_ref(&f),
                &ReviewConfig::default(),
                None,
            )
            .remove(0)
            .flags
            .into_iter()
            .find(|f| f.kind == FlagKind::Callers)
        };
        let c = callers().expect("callers flag");
        assert!(c.detail.contains("b.rs:1:"), "{}", c.detail);
        assert!(!c.detail.contains("b.rs:2:"), "{}", c.detail);
        assert!(!c.detail.contains("c.rs"), "{}", c.detail);
        // A mention in prose isn't a call site.
        assert!(!c.detail.contains("notes.md"), "{}", c.detail);
        assert_eq!(c.hunk, Some(0));

        // Another method with the same name: its calls look the same, so say nothing.
        std::fs::write(
            dir.join("d.rs"),
            "struct D;\nimpl D {\n    fn compute_total(&self) {}\n}\n",
        )
        .unwrap();
        assert_eq!(callers(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// One heuristic case: a change to `path`, and exactly the flag kinds it
    /// should raise.
    struct Case {
        name: &'static str,
        path: &'static str,
        old: String,
        new: String,
        want: Vec<FlagKind>,
    }

    fn case(
        name: &'static str,
        path: &'static str,
        old: impl Into<String>,
        new: impl Into<String>,
        want: &[FlagKind],
    ) -> Case {
        let mut want = want.to_vec();
        want.sort();
        Case {
            name,
            path,
            old: old.into(),
            new: new.into(),
            want,
        }
    }

    /// Run every case and report all the ones that miss at once, so one run shows
    /// the whole picture.
    fn run_cases(cases: &[Case]) {
        let misses: Vec<String> = cases
            .iter()
            .filter_map(|c| {
                let got = kinds(&file(c.path, &c.old, &c.new));
                (got != c.want).then(|| format!("{}: want {:?}, got {got:?}", c.name, c.want))
            })
            .collect();
        assert!(misses.is_empty(), "\n{}", misses.join("\n"));
    }

    /// `n` lines of plain Python assignments.
    fn py_lines(prefix: &str, n: usize) -> String {
        (0..n).map(|i| format!("{prefix}{i} = {i}\n")).collect()
    }

    /// A file of `tests/packs/`: one pack's cases.
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct PackCases {
        pack: String,
        #[serde(default, rename = "case")]
        cases: Vec<PackCase>,
        #[serde(default, rename = "command")]
        commands: Vec<CommandCase>,
    }

    /// A shell command and what it should count as: `test`, `lint`, `build` or
    /// `other` (an install is `other`).
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct CommandCase {
        run: String,
        kind: String,
    }

    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct PackCase {
        name: String,
        path: String,
        #[serde(default)]
        old: String,
        #[serde(default)]
        new: String,
        flags: Vec<FlagKind>,
    }

    /// Every built-in pack has a file of cases in `tests/packs/`, named after it,
    /// and every case raises exactly its flags.
    #[test]
    fn pack_cases() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/packs");
        let mut covered = HashSet::new();
        let mut misses = Vec::new();
        let mut entries: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "toml"))
            .collect();
        entries.sort();
        for p in entries {
            let shown = p.file_name().unwrap().to_string_lossy().into_owned();
            let set: PackCases = toml::from_str(&std::fs::read_to_string(&p).unwrap())
                .unwrap_or_else(|e| panic!("{shown}: {e}"));
            assert_eq!(
                p.file_stem().unwrap().to_string_lossy(),
                set.pack,
                "{shown} holds the cases of pack `{}`",
                set.pack
            );
            assert!(
                crate::packs::builtin().iter().any(|b| b.name == set.pack),
                "{shown}: no built-in pack `{}`",
                set.pack
            );
            let pack = crate::packs::builtin()
                .iter()
                .find(|b| b.name == set.pack)
                .unwrap();
            let has_files = !pack.extensions.is_empty()
                || !pack.grammars.is_empty()
                || !pack.manifests.is_empty()
                || !pack.noise.is_empty();
            let c = &pack.commands;
            let has_commands = [&c.test, &c.lint, &c.build, &c.install]
                .iter()
                .any(|l| !l.is_empty());
            assert!(
                !has_files || !set.cases.is_empty(),
                "{shown} has no [[case]] for the files of its pack"
            );
            assert!(
                !has_commands || !set.commands.is_empty(),
                "{shown} has no [[command]] for the commands of its pack"
            );
            for c in &set.commands {
                let got = format!("{:?}", crate::turn::classify(&c.run)).to_lowercase();
                if got != c.kind {
                    misses.push(format!(
                        "{}/`{}`: want {}, got {got}",
                        set.pack, c.run, c.kind
                    ));
                }
            }
            covered.insert(set.pack.clone());
            for c in &set.cases {
                let f = file(&c.path, &c.old, &c.new);
                // A file of the pack: in its language, one of its manifests, or its noise.
                let name = file_name(&c.path);
                let belongs = crate::packs::for_file(&c.path, grammar_of(&f).as_deref())
                    .is_some_and(|p| p.name == set.pack)
                    || pack
                        .manifests
                        .iter()
                        .any(|m| glob_match(m.file.as_bytes(), name.as_bytes()))
                    || pack
                        .noise
                        .iter()
                        .any(|g| glob_match(g.as_bytes(), c.path.as_bytes()));
                assert!(
                    belongs,
                    "{shown}: case `{}`: {} isn't a file of this pack",
                    c.name, c.path
                );
                let got = kinds(&f);
                let mut want = c.flags.clone();
                want.sort();
                want.dedup();
                if got != want {
                    misses.push(format!(
                        "{}/{}: want {want:?}, got {got:?}",
                        set.pack, c.name
                    ));
                }
            }
        }
        for b in crate::packs::builtin() {
            assert!(
                covered.contains(&b.name),
                "pack `{}` has no tests/packs/{}.toml",
                b.name,
                b.name
            );
        }
        assert!(misses.is_empty(), "\n{}", misses.join("\n"));
    }

    #[test]
    fn secrets() {
        use FlagKind::*;
        run_cases(&[
            case(
                "aws key",
                "src/a.ts",
                "",
                "const k = \"AKIAABCDEFGHIJKLMNOP\";\n",
                &[Secret],
            ),
            case(
                "password literal",
                "app/settings.py",
                "",
                "PASSWORD = \"hunter2hunter2\"\n",
                &[Secret],
            ),
            case(
                "github token",
                "deploy.yml",
                "",
                "token: ghp_abcdefghijklmnopqrstuvwxyz0123456789\n",
                &[Secret],
            ),
            case(
                "private key",
                "certs/key.pem",
                "",
                "-----BEGIN RSA PRIVATE KEY-----\n",
                &[Secret],
            ),
            case(
                "slack token",
                "bot.js",
                "",
                "const t = 'xoxb-1234567890-abcdef';\n",
                &[Secret],
            ),
            case(
                "in prose",
                "docs/setup.md",
                "",
                "Use AKIAABCDEFGHIJKLMNOP as the key.\n",
                &[Secret],
            ),
            case(
                "password read from env",
                "app/settings.py",
                "",
                "PASSWORD = os.environ[\"PASSWORD\"]\n",
                &[],
            ),
            case("key from a call", "a.py", "", "api_key = load_key()\n", &[]),
            case(
                "fixture in a test file",
                "tests/test_auth.py",
                "",
                "TOKEN = \"sk-abcdefghijklmnopqrstuvwx\"\n",
                &[],
            ),
            case(
                "removed, not added",
                "a.ts",
                "const k = \"AKIAABCDEFGHIJKLMNOP\";\n",
                "",
                &[],
            ),
        ]);
    }

    #[test]
    fn commented_out_code() {
        use FlagKind::*;
        run_cases(&[
            case("call", "a.ts", "", "// foo(bar);\n", &[CommentedOut]),
            case(
                "let",
                "src/a.rs",
                "",
                "// let x = compute(1);\n",
                &[CommentedOut],
            ),
            case("python call", "a.py", "", "# do_it(x)\n", &[CommentedOut]),
            case("closing brace", "a.ts", "", "// }\n", &[CommentedOut]),
            case("prose", "a.ts", "", "// Returns the parsed value\n", &[]),
            case(
                "prose naming a call",
                "a.ts",
                "",
                "// Same as parse(s)\n",
                &[],
            ),
            case(
                "prose starting with for",
                "a.ts",
                "",
                "// for each hunk (in order), count its lines\n",
                &[],
            ),
            case(
                "prose starting with return",
                "a.ts",
                "",
                "// return early: nothing changed\n",
                &[],
            ),
            case(
                "doc comment",
                "src/a.rs",
                "",
                "/// let x = compute(1);\nfn f() {}\n",
                &[],
            ),
            case("shebang", "run.sh", "", "#!/bin/sh\n", &[]),
        ]);
    }

    #[test]
    fn config_paths() {
        use FlagKind::*;
        run_cases(&[
            case(
                "workflow",
                ".github/workflows/ci.yml",
                "a: 1\n",
                "a: 2\n",
                &[CiConfig],
            ),
            case(
                "Dockerfile",
                "Dockerfile",
                "FROM a\n",
                "FROM b\n",
                &[CiConfig],
            ),
            case(
                "nested Dockerfile",
                "svc/api/Dockerfile.dev",
                "FROM a\n",
                "FROM b\n",
                &[CiConfig],
            ),
            case(".env at the root", ".env", "A=1\n", "A=2\n", &[CiConfig]),
            case(
                "tsconfig",
                "web/tsconfig.json",
                "{}\n",
                "{ }\n",
                &[CiConfig],
            ),
            case(
                "claude settings",
                ".claude/settings.json",
                "{}\n",
                "{ }\n",
                &[CiConfig],
            ),
            case(
                "toolchain",
                "rust-toolchain.toml",
                "a = 1\n",
                "a = 2\n",
                &[CiConfig],
            ),
            case(
                "a source file named github",
                "src/github.rs",
                "fn a() {}\n",
                "fn b() {}\n",
                &[],
            ),
            case(
                "a file with env in its name",
                "src/app.env.ts",
                "a;\n",
                "b;\n",
                &[],
            ),
            case(
                "docs about Dockerfiles",
                "docs/MyDockerfiles.md",
                "a\n",
                "b\n",
                &[],
            ),
        ]);
    }

    #[test]
    fn large_deletions_and_noise() {
        use FlagKind::*;
        run_cases(&[
            case(
                "40 lines gone",
                "src/a.py",
                py_lines("x", 40),
                "",
                &[LargeDeletion],
            ),
            case(
                "40 replaced by 20",
                "src/a.py",
                py_lines("x", 40),
                py_lines("y", 20),
                &[],
            ),
            case("29 lines gone", "src/a.py", py_lines("x", 29), "", &[]),
            case(
                "a source dir named like dist",
                "src/redist/a.js",
                "",
                "console.log(x);\n",
                &[Debug],
            ),
            case(
                "a source dir named like vendor",
                "src/myvendor/a.js",
                "",
                "console.log(x);\n",
                &[Debug],
            ),
        ]);

        // Whole files deleted.
        let deleted = |path: &str, old: &str| {
            let mut f = file(path, old, "");
            f.status = Status::Deleted;
            f.new_exists = false;
            kinds(&f)
        };
        assert_eq!(
            deleted("tests/test_a.py", "def test_a():\n    run()\n"),
            [TestRemoved]
        );
        assert_eq!(deleted("src/big.py", &py_lines("x", 40)), [LargeDeletion]);
        assert_eq!(deleted("src/small.py", &py_lines("x", 5)), []);
    }

    #[test]
    fn scope_cases() {
        let scope =
            |paths: &[&str], prompt: &str| out_of_scope(paths, prompt, &vec![false; paths.len()]);
        // Named files, by name, plural, case or a directory; the rest is out.
        assert_eq!(
            scope(
                &["README.md", "docs/src/install.md", "src/main.rs"],
                "Update the README and the install docs"
            ),
            [false, false, true]
        );
        assert_eq!(
            scope(&["src/notes.rs", "src/watch.rs"], "Fix the note command"),
            [false, true]
        );
        assert_eq!(
            scope(
                &["src/ui/gui/panels.rs", "src/ui/tui/draw.rs"],
                "Tweak the GUI panels"
            ),
            [false, true]
        );
        // A test of a named file is in scope, in any naming convention.
        assert_eq!(
            scope(
                &[
                    "src/limiter.ts",
                    "src/limiter.test.ts",
                    "tests/test_limiter.py",
                    "src/x.ts"
                ],
                "Fix the limiter"
            ),
            [false, false, false, true]
        );
        // Noise isn't judged.
        assert_eq!(
            out_of_scope(
                &["src/limiter.rs", "Cargo.lock"],
                "Fix the limiter",
                &[false, true]
            ),
            [false, false]
        );
        assert_eq!(
            scope(&["src/api.rs", "src/cli.rs"], "Retry the api calls"),
            [false, true]
        );
        // Short module names count as names.
        assert_eq!(
            scope(
                &["src/git.rs", "src/watch.rs"],
                "Make git calls in watch mode skip optional locks",
            ),
            [false, false]
        );
    }

    #[test]
    fn signatures_follow_the_pack() {
        let sig = |pack: &Pack, src: &str| {
            let lines: Vec<String> = src.lines().map(String::from).collect();
            signature(&lines, 0, pack)
        };
        let rust = crate::packs::for_file("a.rs", None).unwrap();
        assert_eq!(
            sig(rust, "pub fn f(a: u8, b: u8) -> u8 {"),
            sig(rust, "pub fn f(\n    a: u8,\n    b: u8,\n) -> u8 {")
        );
        assert_ne!(
            sig(rust, "fn f(a: u8) {"),
            sig(rust, "fn f(a: u8, b: u8) {")
        );
        let python = crate::packs::for_file("a.py", None).unwrap();
        assert_eq!(
            sig(python, "def f(a, b) -> int:"),
            sig(python, "def f(\n    a,\n    b,\n) -> int:")
        );
        // A language whose parameters are only separated by spaces.
        let hs = crate::packs::parse(
            "t",
            "version = 1\nname = \"hs\"\n[signature]\nparams = \"\"\nends = \"=\"\n",
        )
        .unwrap();
        assert_eq!(sig(&hs, "add x y = x + y"), sig(&hs, "add  x  y = y + x"));
        assert_ne!(
            sig(&hs, "add x y = x + y"),
            sig(&hs, "add x y z = x + y + z")
        );
        assert!(
            crate::packs::parse(
                "t",
                "version = 1\nname = \"x\"\n[signature]\nparams = \"(\"\n"
            )
            .is_err()
        );
    }

    #[test]
    fn caller_cases() {
        use crate::testutil::git;
        let dir = crate::testutil::repo("caller-cases");
        let w = |p: &str, s: &str| std::fs::write(dir.join(p), s).unwrap();
        let old_a = "def compute_total(x):\n    return x\n\n\ndef helper_value(x):\n    return x\n";
        w("a.py", old_a);
        w(
            "b.py",
            "from a import compute_total\nprint(compute_total(1))\nobj.compute_total(2)\nprint(helper_value(3))\n",
        );
        let old_r = "pub fn sum_pair(a: u8, b: u8) -> u8 {\n    a + b\n}\n";
        w("r.rs", old_r);
        w("s.rs", "fn s() { let _ = sum_pair(1, 2); }\n");
        let old_cart = "<?php\nclass Cart\n{\n    public function addItem($id)\n    {\n    }\n}\n";
        w("Cart.php", old_cart);
        w(
            "Checkout.php",
            "<?php\n$cart->addItem(1);\nCart::addItem(2);\naddItem(3);\n",
        );
        git(&dir, &["add", "."]);
        git(&dir, &["commit", "-qm", "init"]);
        let callers = |path: &str, old: &str, new: &str| {
            w(path, new);
            analyze(
                Some(&dir),
                &[file(path, old, new)],
                &ReviewConfig::default(),
                None,
            )
            .remove(0)
            .flags
            .into_iter()
            .find(|f| f.kind == FlagKind::Callers)
            .map(|f| f.detail)
        };

        // A Python function grew a parameter: its call is found, the method of
        // another object with the same name isn't.
        let new_a = old_a.replace("compute_total(x)", "compute_total(x, y)");
        let d = callers("a.py", old_a, &new_a).expect("callers flag");
        assert!(d.contains("b.py:2:"), "{d}");
        assert!(!d.contains("b.py:3:"), "{d}");
        w("a.py", old_a);

        // Only a body changed: nothing to say.
        let body = old_a.replace("return x\n\n\ndef helper", "return x + 1\n\n\ndef helper");
        assert_eq!(callers("a.py", old_a, &body), None);
        w("a.py", old_a);

        // A PHP method grew a parameter: `$x->addItem(` and `Cart::addItem(` call
        // it, a bare `addItem(` doesn't.
        let new_cart = old_cart.replace("addItem($id)", "addItem($id, $qty)");
        let d = callers("Cart.php", old_cart, &new_cart).expect("callers flag");
        assert!(d.contains("Checkout.php:2:"), "{d}");
        assert!(d.contains("Checkout.php:3:"), "{d}");
        assert!(!d.contains("Checkout.php:4:"), "{d}");
        w("Cart.php", old_cart);

        // rustfmt spread the same signature over several lines: callers still fit.
        let spread = "pub fn sum_pair(\n    a: u8,\n    b: u8,\n) -> u8 {\n    a + b\n}\n";
        assert_eq!(callers("r.rs", old_r, spread), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
