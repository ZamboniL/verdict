// SPDX-License-Identifier: GPL-3.0-or-later
//! In-diff search shared by both interfaces: literal or regex queries with
//! case-sensitivity and whole-word toggles, match collection across hunks, and
//! byte/char span extraction for highlighting.

use crate::diff::FileDiff;
use regex::{Regex, RegexBuilder};
use std::ops::Range;

/// Search mode toggles matching standard code editors (`Aa`, `\b`, `.*`).
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct SearchOpts {
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
}

/// A compiled in-diff search query ready to match lines and extract ranges.
#[derive(Clone, Debug)]
pub struct CompiledSearch {
    re: Regex,
}

impl CompiledSearch {
    /// Compile `query` with `opts`. Returns `Ok(None)` for an empty query, or
    /// `Err(message)` when `opts.regex` is enabled and `query` is not a valid regex.
    pub fn compile(query: &str, opts: SearchOpts) -> Result<Option<Self>, String> {
        if query.is_empty() {
            return Ok(None);
        }
        let core = if opts.regex {
            query.to_owned()
        } else {
            regex::escape(query)
        };
        let pattern = if opts.whole_word {
            format!(r"\b(?:{core})\b")
        } else {
            core
        };
        let re = RegexBuilder::new(&pattern)
            .case_insensitive(!opts.case_sensitive)
            .build()
            .map_err(|e| short_regex_err(&e))?;
        Ok(Some(Self { re }))
    }

    /// Whether `line` contains at least one non-empty match.
    pub fn is_match(&self, line: &str) -> bool {
        self.re.find_iter(line).any(|m| m.start() < m.end())
    }

    /// Non-overlapping byte ranges of non-empty matches in `line`.
    #[cfg_attr(not(feature = "tui"), allow(dead_code))]
    pub fn find_byte_ranges(&self, line: &str) -> Vec<Range<usize>> {
        self.re
            .find_iter(line)
            .filter(|m| m.start() < m.end())
            .map(|m| m.start()..m.end())
            .collect()
    }

    /// Non-overlapping character index ranges of non-empty matches in `line`.
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    pub fn find_char_ranges(&self, line: &str) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let mut byte_pos = 0;
        let mut char_pos = 0;
        for m in self.re.find_iter(line) {
            if m.start() == m.end() {
                continue;
            }
            char_pos += line[byte_pos..m.start()].chars().count();
            let start = char_pos;
            char_pos += line[m.start()..m.end()].chars().count();
            byte_pos = m.end();
            out.push((start, char_pos));
        }
        out
    }
}

fn short_regex_err(e: &regex::Error) -> String {
    match e {
        regex::Error::Syntax(s) => s
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .map(|l| l.trim().to_owned())
            .unwrap_or_else(|| "invalid regex".into()),
        regex::Error::CompiledTooBig(_) => "regex is too large".into(),
        _ => "invalid regex".into(),
    }
}

/// Collect `(fi, hi, li)` for every diff line matching `compiled`.
pub fn collect_matches(
    files: &[FileDiff],
    compiled: &CompiledSearch,
) -> Vec<(usize, usize, usize)> {
    let mut out = Vec::new();
    for (fi, f) in files.iter().enumerate() {
        for (hi, h) in f.hunks.iter().enumerate() {
            for (li, l) in h.lines.iter().enumerate() {
                if compiled.is_match(&l.text) {
                    out.push((fi, hi, li));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_case_insensitive_literal() {
        let s = CompiledSearch::compile("foo.bar", SearchOpts::default())
            .unwrap()
            .unwrap();
        assert!(s.is_match("x Foo.Bar y"));
        assert!(!s.is_match("x fooXbar y"));
        assert_eq!(s.find_char_ranges("a FOO.bar b"), vec![(2, 9)]);
    }

    #[test]
    fn case_sensitive_matches_exact_case() {
        let opts = SearchOpts {
            case_sensitive: true,
            ..Default::default()
        };
        let s = CompiledSearch::compile("Foo", opts).unwrap().unwrap();
        assert!(s.is_match("let Foo = 1;"));
        assert!(!s.is_match("let foo = 1;"));
    }

    #[test]
    fn whole_word_skips_partial_identifiers() {
        let opts = SearchOpts {
            whole_word: true,
            ..Default::default()
        };
        let s = CompiledSearch::compile("run", opts).unwrap().unwrap();
        assert!(s.is_match("fn run() {}"));
        assert!(!s.is_match("fn runner() {}"));
        assert!(!s.is_match("let overrun = 1;"));
        assert_eq!(s.find_byte_ranges("runner run()"), vec![7..10]);
    }

    #[test]
    fn regex_mode_and_invalid_pattern() {
        let opts = SearchOpts {
            regex: true,
            ..Default::default()
        };
        let s = CompiledSearch::compile(r"fn\s+\w+", opts).unwrap().unwrap();
        assert!(s.is_match("pub fn hello_world()"));
        assert_eq!(s.find_char_ranges("pub fn hello()"), vec![(4, 12)]);

        let err = CompiledSearch::compile("[unclosed", opts).unwrap_err();
        assert!(!err.is_empty());
    }

    #[test]
    fn utf8_char_ranges_are_accurate() {
        let s = CompiledSearch::compile("café", SearchOpts::default())
            .unwrap()
            .unwrap();
        assert_eq!(s.find_char_ranges("→ Café!"), vec![(2, 6)]);
        assert_eq!(s.find_byte_ranges("→ Café!"), vec![4..9]);
    }
}
