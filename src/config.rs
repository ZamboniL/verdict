// SPDX-License-Identifier: GPL-3.0-or-later
//! The `[review]` table of config.toml: what counts as noise, the saved reasons,
//! the checks to run, where project rules go, and the order files are shown in.
//!
//! ```toml
//! [review]
//! noise = ["docs/generated/**"]   # added to the built-in lockfile/generated list
//! noise_defaults = true           # false: only your own patterns
//! reasons = ["Needs a test", "Too clever: simplify"]
//! checks = ["cargo test"]         # run when a review opens, shown with the result
//! rules_file = "CLAUDE.md"        # where the agent adds project rules
//! order = "risk"                  # or "path": the order git lists them in
//! commit_when_approved = false    # true: ask for a commit when all is approved
//! ```

/// Shown as quick picks for a reason or comment when the config has none.
pub const DEFAULT_REASONS: &[&str] = &[
    "Needs a test",
    "Too clever: simplify it",
    "Out of scope for this task",
    "Don't change this",
    "Match the existing style",
    "Handle the error instead of ignoring it",
];

/// The `[review]` table, with defaults for what it leaves out.
#[derive(Clone, Debug, PartialEq)]
pub struct ReviewConfig {
    /// Extra noise globs, matched against repo-relative paths.
    pub noise: Vec<String>,
    /// Use the built-in noise globs (lockfiles, minified and generated files).
    pub noise_defaults: bool,
    /// Saved reasons and comments to pick from.
    pub reasons: Vec<String>,
    /// Shell commands run when a review of the working tree opens.
    pub checks: Vec<String>,
    /// Where the agent is asked to add rules made from review comments, relative
    /// to the repo.
    pub rules_file: String,
    /// Riskiest files first (the default), or git's order.
    pub risk_order: bool,
    /// Ask the agent to commit when every hunk is approved and there's no other
    /// feedback.
    pub commit_when_approved: bool,
}

impl Default for ReviewConfig {
    fn default() -> ReviewConfig {
        ReviewConfig {
            noise: Vec::new(),
            noise_defaults: true,
            reasons: DEFAULT_REASONS.iter().map(|s| (*s).to_owned()).collect(),
            checks: Vec::new(),
            rules_file: "CLAUDE.md".into(),
            risk_order: true,
            commit_when_approved: false,
        }
    }
}

fn strings(v: Option<&toml::Value>) -> Option<Vec<String>> {
    match v? {
        toml::Value::String(s) => Some(vec![s.clone()]),
        toml::Value::Array(a) => Some(
            a.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .filter(|s| !s.trim().is_empty())
                .collect(),
        ),
        _ => None,
    }
}

/// Parse the `[review]` table out of a whole config.toml.
pub fn parse(text: &str) -> ReviewConfig {
    let mut c = ReviewConfig::default();
    let Ok(v) = text.parse::<toml::Table>() else {
        return c;
    };
    let Some(t) = v.get("review").and_then(|r| r.as_table()) else {
        return c;
    };
    if let Some(n) = strings(t.get("noise")) {
        c.noise = n;
    }
    if let Some(b) = t.get("noise_defaults").and_then(toml::Value::as_bool) {
        c.noise_defaults = b;
    }
    if let Some(r) = strings(t.get("reasons")) {
        c.reasons = r;
    }
    if let Some(ch) = strings(t.get("checks").or_else(|| t.get("check"))) {
        c.checks = ch;
    }
    if let Some(f) = t
        .get("rules_file")
        .and_then(|f| f.as_str())
        .filter(|f| !f.trim().is_empty())
    {
        c.rules_file = f.to_owned();
    }
    if let Some(o) = t.get("order").and_then(|o| o.as_str()) {
        c.risk_order = o != "path";
    }
    if let Some(b) = t.get("commit_when_approved").and_then(toml::Value::as_bool) {
        c.commit_when_approved = b;
    }
    c
}

/// The `[review]` table of the user's config.toml.
pub fn load() -> ReviewConfig {
    let path = crate::highlight::config_dir().join("config.toml");
    std::fs::read_to_string(path)
        .map(|t| parse(&t))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_review_table() {
        let c = parse(
            r#"
            [ui]
            mode = "tui"
            [review]
            noise = "gen/**"
            noise_defaults = false
            reasons = ["a", "", "b"]
            check = "cargo test"
            rules_file = "AGENTS.md"
            order = "path"
            commit_when_approved = true
            "#,
        );
        assert_eq!(c.noise, ["gen/**"]);
        assert!(!c.noise_defaults);
        assert_eq!(c.reasons, ["a", "b"]);
        assert_eq!(c.checks, ["cargo test"]);
        assert_eq!(c.rules_file, "AGENTS.md");
        assert!(!c.risk_order);
        assert!(c.commit_when_approved);
        assert_eq!(parse("not toml ["), ReviewConfig::default());
        assert_eq!(parse("[ui]\nmode='gui'"), ReviewConfig::default());
    }
}
