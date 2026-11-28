// SPDX-License-Identifier: GPL-3.0-or-later
//! What deserves a closer look in a diff: the mistakes AI agents tend to make
//! (tests deleted or skipped, assertions weakened, errors swallowed, escape
//! hatches, secrets, new dependencies, CI edits), files the prompt didn't name,
//! changed signatures whose callers weren't touched, and the noise (lockfiles,
//! generated code) that can be skimmed.
//!
//! It's pattern matching, not analysis: a flag is a pointer for the reviewer, never
//! a verdict, and nothing here is sent to the agent.

use crate::config::ReviewConfig;
use crate::diff::{FileDiff, Hunk, Kind};
use crate::git::Status;
use crate::highlight::glob_match;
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
static SKIP: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"#\[ignore\b|\.skip\(|\bx(it|describe|test)\(|@pytest\.mark\.(skip|xfail)",
        r"|@unittest\.skip|\bt\.Skip(Now|f)?\(|@Disabled\b|@Ignore\b|\b(it|test)\.todo\(",
        r"|\bskip\s*=\s*true",
    ))
});
static TEST_DEF: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"#\[(tokio::)?test\]|\bfn test_\w+|\b(it|test)\s*\(\s*['`\x22]",
        r"|\bdef test_\w+|\bfunc Test\w+\(|@Test\b",
    ))
});
static ASSERT: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"\bassert\w*!?\s*[\(\s]|(?<![.\w])expect\s*\(|\.should\b|\bt\.(Error|Fatal)f?\(|XCTAssert|\.to(Be|Equal|Throw)\w*\(",
    )
});
static TRIVIAL_ASSERT: LazyLock<Regex> =
    LazyLock::new(|| re(r"\bassert!?\s*\(?\s*(true|True|1)\s*\)?\s*;?\s*$"));
static SWALLOW: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"catch\s*(\([^)]*\))?\s*\{\s*\}|except(\s+[\w.,() ]+(\s+as\s+\w+)?)?\s*:\s*pass\b",
        r"|\.catch\(\s*\(\s*\w*\s*\)\s*=>\s*(\{\s*\}|null|undefined)\s*\)",
        r"|if\s+err\s*!=\s*nil\s*\{\s*\}|^\s*_\s*=\s*err\b|\|\|\s*true\s*$",
        r"|rescue\s*(=>\s*\w+)?\s*;?\s*(nil|end)\s*$",
    ))
});
static BARE_EXCEPT: LazyLock<Regex> =
    LazyLock::new(|| re(r"^\s*except(\s+[\w.,() ]+(\s+as\s+\w+)?)?\s*:\s*$"));
static ESCAPE: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"\.unwrap\(\)|(?<!\w)as any\b|:\s*any\b|#!?\[allow\(|\bunsafe\s*\{",
        r"|\bpanic!\(|\bas unknown as\b|!important\b|--no-verify\b",
    ))
});
/// Escape hatches written as comments.
static PRAGMA: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"(//|/\*|#)\s*(@ts-ignore|@ts-expect-error|@ts-nocheck|eslint-disable|nolint|noqa)",
        r"|#\s*type:\s*ignore",
    ))
});
/// A TODO marker, in a comment: opening it, or followed by ":" or "(".
static TODO: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^\s*(//+!?|/\*+|#+|--)?\s*(TODO|FIXME|XXX|HACK)\b",
        r"|\b(TODO|FIXME|XXX|HACK)\s*[:(]",
    ))
});
/// Code left unfinished.
static UNFINISHED: LazyLock<Regex> =
    LazyLock::new(|| re(r"\btodo!\(|\bunimplemented!\(|raise NotImplementedError"));
static DEBUG: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"\bdbg!\(|\bconsole\.(log|debug|trace)\(|^\s*debugger;?\s*$|\bbreakpoint\(\)",
        r"|\bpdb\.set_trace\(|\bbinding\.pry\b|\bvar_dump\(|\bprint_r\(|\bfmt\.Print(ln|f)?\(",
    ))
});
/// After a comment marker: something that reads as code rather than prose.
static CODE_LIKE: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^\s*((let|const|var|fn|def|return|if|for|while|import|use|from|pub|class|struct|impl)\s.*[\(=:{;]",
        r"|[\w.\[\]]+\s*\(.*\)\s*[;{]?\s*$|[\w.\[\]]+\s*[+\-*/]?=\s*[^=].*;\s*$|[{}]\s*$)",
    ))
});
static DEFS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    vec![
        re(
            r"^\s*(pub(\([^)]*\))?\s+)?(const\s+)?(async\s+)?(unsafe\s+)?(extern\s+\S+\s+)?fn\s+(?<n>\w+)",
        ),
        re(r"^\s*(async\s+)?def\s+(?<n>\w+)\s*\("),
        re(r"^\s*(export\s+)?(default\s+)?(async\s+)?function\s*\*?\s*(?<n>\w+)\s*\("),
        re(r"^\s*func\s+(\([^)]*\)\s*)?(?<n>\w+)\s*\("),
    ]
});

/// Names too common to find callers of by grepping for the word.
const COMMON: &[&str] = &[
    "new", "main", "default", "from", "into", "fmt", "drop", "clone", "init", "run", "get", "set",
    "update", "test", "setup", "teardown", "call", "apply", "len", "is_empty", "eq", "hash",
    "next", "build", "parse", "load", "save", "open", "close", "read", "write",
];

/// Lockfiles, minified bundles, snapshots, vendored and generated code.
const NOISE: &[&str] = &[
    "**/Cargo.lock",
    "**/package-lock.json",
    "**/npm-shrinkwrap.json",
    "**/yarn.lock",
    "**/pnpm-lock.yaml",
    "**/bun.lockb",
    "**/bun.lock",
    "**/poetry.lock",
    "**/uv.lock",
    "**/Pipfile.lock",
    "**/go.sum",
    "**/Gemfile.lock",
    "**/composer.lock",
    "**/flake.lock",
    "**/mix.lock",
    "**/pubspec.lock",
    "**/Podfile.lock",
    "**/packages.lock.json",
    "**/*.min.js",
    "**/*.min.css",
    "**/*.map",
    "**/*.snap",
    "**/__snapshots__/**",
    "**/*.pb.go",
    "**/*_pb2.py",
    "**/*.generated.*",
    "**/*_generated.*",
    "**/*.g.dart",
    "**/vendor/**",
    "**/node_modules/**",
    "**/dist/**",
];

const MANIFESTS: &[&str] = &[
    "Cargo.toml",
    "package.json",
    "pyproject.toml",
    "setup.py",
    "setup.cfg",
    "Pipfile",
    "go.mod",
    "Gemfile",
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "composer.json",
    "Package.swift",
    "mix.exs",
    "pubspec.yaml",
    "deno.json",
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
    if cfg.noise_defaults && matches_any(NOISE, &f.path) {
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

fn comment_body<'a>(line: &'a str, ext: &str) -> Option<&'a str> {
    let t = line.trim_start();
    if t.starts_with("///") || t.starts_with("//!") || t.starts_with("/**") {
        return None;
    }
    if let Some(r) = t.strip_prefix("//") {
        return Some(r);
    }
    let hash = matches!(
        ext,
        "py" | "rb" | "sh" | "bash" | "zsh" | "yml" | "yaml" | "toml" | "pl" | "r" | "ex" | "exs"
    );
    if hash && !t.starts_with("#!") && !t.starts_with("#[") {
        if let Some(r) = t.strip_prefix('#') {
            return Some(r);
        }
    }
    if matches!(ext, "sql" | "lua" | "hs") {
        if let Some(r) = t.strip_prefix("--") {
            return Some(r);
        }
    }
    None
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

/// The flags inside one hunk, one per kind.
/// Where a file's test code starts, as a 0-based line of the old and the new
/// version: the whole file for a test file, else a Rust `#[cfg(test)]` module.
struct TestRegion {
    old: Option<usize>,
    new: Option<usize>,
}

impl TestRegion {
    fn of(f: &FileDiff) -> TestRegion {
        if is_test_path(&f.path) {
            return TestRegion {
                old: Some(0),
                new: Some(0),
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
struct Lexed {
    /// By 0-based line of each version, up to its last changed line.
    old: Vec<(String, String)>,
    new: Vec<(String, String)>,
    ext: String,
}

impl Lexed {
    fn of(f: &FileDiff) -> Lexed {
        let ext = f.ext().to_ascii_lowercase();
        let reg = crate::highlight::registry();
        let first = f.new.first().or(f.old.first()).map(String::as_str);
        let lang = reg
            .lang_for(&f.path, first)
            .filter(|l| l != giallo::PLAIN_GRAMMAR_NAME);
        let Some(lang) = lang else {
            return Lexed {
                ext,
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
            reg.classify(&lang, lines, upto)
                .into_iter()
                .map(join_pieces)
                .collect()
        };
        Lexed {
            old: split(&f.old, last(Kind::Del)),
            new: split(&f.new, last(Kind::Add)),
            ext,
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
        let code = code_of(&l.text, &self.ext, false);
        let with_comment = code_of(&l.text, &self.ext, true);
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

/// The fallback for files no grammar covers: what a line of `ext` source says,
/// without what's inside its string literals (left as `""`) and, unless
/// `keep_comments`, without its line comment.
fn code_of(line: &str, ext: &str, keep_comments: bool) -> String {
    let hash = matches!(
        ext,
        "py" | "rb" | "sh" | "bash" | "zsh" | "yml" | "yaml" | "toml" | "pl" | "r" | "ex" | "exs"
    );
    // Rust's 'a is a lifetime, not a string.
    let single = !matches!(ext, "rs");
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
        if c == 'r' && ext == "rs" && (i == 0 || !cs[i - 1].is_alphanumeric()) {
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
        let comment = (c == '/' && cs.get(i + 1) == Some(&'/')) || (c == '#' && hash);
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

fn hunk_flags(
    f: &FileDiff,
    hi: usize,
    h: &Hunk,
    tests: &TestRegion,
    lexed: &Lexed,
    out: &mut Vec<Flag>,
) {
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
    let mut prev_add_except = false;
    for (li, l) in h.lines.iter().enumerate() {
        if !l.is_code() {
            continue;
        }
        let t = l.text.as_str();
        // Strings and comments out, for patterns about code; the comment apart.
        let (code, comment) = lexed.parts(l);
        // In tests, unwrapping, printing and fixtures that look like secrets are
        // normal; only what weakens the tests themselves counts.
        let in_test = tests.contains(l);
        match l.kind {
            Kind::Ctx => prev_add_except = false,
            Kind::Del => {
                del += 1;
                if hit(&ASSERT, &code) {
                    asserts_del += 1;
                }
                if hit(&TEST_DEF, &code) {
                    found.entry(FlagKind::TestRemoved).or_default().add(li, t);
                }
            }
            Kind::Add => {
                add += 1;
                let mut flag = |k: FlagKind| found.entry(k).or_default().add(li, t);
                if hit(&ASSERT, &code) {
                    asserts_add += 1;
                }
                if hit(&TRIVIAL_ASSERT, &code) {
                    flag(FlagKind::AssertWeakened);
                }
                if hit(&SKIP, &code) {
                    flag(FlagKind::TestSkipped);
                }
                if hit(&TODO, &comment) || hit(&UNFINISHED, &code) {
                    flag(FlagKind::Todo);
                }
                if !in_test {
                    if hit(&SECRET, t) {
                        flag(FlagKind::Secret);
                    }
                    if hit(&SWALLOW, &code) || (prev_add_except && code.trim() == "pass") {
                        flag(FlagKind::ErrorSwallowed);
                    }
                    // Comment pragmas (eslint-disable, noqa, nolint) live in comments.
                    if hit(&ESCAPE, &code) || hit(&PRAGMA, &comment) {
                        flag(FlagKind::EscapeHatch);
                    }
                    if hit(&DEBUG, &code) {
                        flag(FlagKind::Debug);
                    }
                    if comment_body(t, &ext).is_some_and(|b| hit(&CODE_LIKE, b)) {
                        flag(FlagKind::CommentedOut);
                    }
                }
                prev_add_except = hit(&BARE_EXCEPT, &code);
            }
        }
    }
    // A test definition that was only moved or reworded isn't removed.
    if let Some(fd) = found.get(&FlagKind::TestRemoved) {
        let added_defs = h
            .lines
            .iter()
            .filter(|l| l.kind == Kind::Add && hit(&TEST_DEF, &l.text))
            .count();
        if added_defs >= fd.n {
            found.remove(&FlagKind::TestRemoved);
        }
    }
    if asserts_del > asserts_add {
        let e = found.entry(FlagKind::AssertWeakened).or_default();
        if e.first.is_none() {
            let li = h
                .lines
                .iter()
                .position(|l| l.kind == Kind::Del && hit(&ASSERT, &l.text));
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

/// Flags about the file as a whole: its path, or its being deleted.
fn file_flags(f: &FileDiff, out: &mut Vec<Flag>) {
    let name = file_name(&f.path);
    if matches_any(CONFIG, &f.path) {
        out.push(Flag {
            kind: FlagKind::CiConfig,
            hunk: None,
            line: None,
            detail: String::new(),
        });
    }
    if MANIFESTS.contains(&name) || (name.starts_with("requirements") && name.ends_with(".txt")) {
        let added: Vec<&str> = f
            .hunks
            .iter()
            .flat_map(|h| &h.lines)
            .filter(|l| l.kind == Kind::Add && !l.text.trim().is_empty())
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
    ];
    prompt
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .flat_map(split_ident)
        .filter(|w| w.len() >= 4 && !STOP.contains(&w.as_str()))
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

fn def_name(line: &str) -> Option<String> {
    DEFS.iter().find_map(|r| {
        r.captures(line)
            .ok()
            .flatten()
            .and_then(|c| c.name("n").map(|m| m.as_str().to_owned()))
    })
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

/// A definition line of a method: Rust or Python with a `self` parameter, or a Go
/// function with a receiver.
fn is_method(line: &str) -> bool {
    static METHOD: LazyLock<Regex> =
        LazyLock::new(|| re(r"\(\s*&?\s*('\w+\s+)?(mut\s+)?self\b|^\s*func\s*\("));
    hit(&METHOD, line)
}

fn changed_signatures(files: &[FileDiff], skip: &[bool]) -> Vec<Changed> {
    let mut out = Vec::new();
    for (fi, f) in files.iter().enumerate() {
        if skip.get(fi).copied().unwrap_or(false) || f.binary {
            continue;
        }
        for (hi, h) in f.hunks.iter().enumerate() {
            let mut added: HashMap<String, String> = HashMap::new();
            for l in h.lines.iter().filter(|l| l.kind == Kind::Add) {
                if let Some(n) = def_name(&l.text) {
                    added.insert(n, squash(&l.text));
                }
            }
            for (li, l) in h.lines.iter().enumerate() {
                if l.kind != Kind::Del {
                    continue;
                }
                let Some(n) = def_name(&l.text) else { continue };
                if n.len() < 3 || COMMON.contains(&n.as_str()) || n.starts_with("test") {
                    continue;
                }
                if added.get(&n) != Some(&squash(&l.text)) {
                    out.push(Changed {
                        still: added.contains_key(&n),
                        method: is_method(&l.text),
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
        if f[0] == b'R' || f[0] == b'C' {
            if let Some(from) = fields.next() {
                paths.insert(String::from_utf8_lossy(from).into_owned());
            }
        }
    }
    paths
}

/// Call sites of functions whose signature changed, in files with no uncommitted
/// changes, so not updated. Skipped when another function has the same name: its
/// calls can't be told from these by name.
fn caller_flags(repo: &Path, files: &[FileDiff], skip: &[bool], out: &mut [Vec<Flag>]) {
    let changed = changed_signatures(files, skip);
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
            format!(r"(\.|::)\s*{name_re}\s*(\(|::<)")
        } else {
            format!(r"(?<![.\w]){name_re}\s*(\(|::<|!\()")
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
            .filter(|(_, _, t)| def_name(t).as_deref() == Some(name.as_str()))
            .count();
        if defs > usize::from(still) {
            continue;
        }
        let sites: Vec<String> = hits
            .iter()
            .filter(|(p, _, t)| {
                !touched.contains(*p)
                    && hit(&call, t)
                    && def_name(t).as_deref() != Some(name.as_str())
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
    for (fi, f) in files.iter().enumerate() {
        if noise[fi] {
            continue;
        }
        file_flags(f, &mut flags[fi]);
        if !f.binary {
            let tests = TestRegion::of(f);
            let lexed = if is_prose(&f.ext().to_ascii_lowercase()) {
                Lexed::default()
            } else {
                Lexed::of(f)
            };
            for (hi, h) in f.hunks.iter().enumerate() {
                hunk_flags(f, hi, h, &tests, &lexed, &mut flags[fi]);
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
        caller_flags(repo, files, &noise, &mut flags);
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
        let k = kinds(&file("Cargo.toml", "[deps]\n", "[deps]\nserde = \"1\"\n"));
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
}
