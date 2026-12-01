// SPDX-License-Identifier: GPL-3.0-or-later
//! What both interfaces share: the review mode and outcome, the background
//! highlighter, choosing between the window and the terminal, and launching the
//! terminal interface somewhere it can own a terminal (tmux, or a terminal emulator)
//! when verdict runs as a hook.

#[cfg(not(any(feature = "gui", feature = "tui")))]
compile_error!("enable at least one of the `gui` and `tui` features");

mod config;
#[cfg(feature = "gui")]
mod gui;
mod highlighter;
mod keys;
mod launch;
mod script;
#[cfg(feature = "tui")]
mod tui;

pub use config::{Choice, TmuxPlace, UiConfig, choice, parse_flag, ui_config};
#[cfg(feature = "tui")]
pub use highlighter::spawn_highlighter;
#[cfg(feature = "gui")]
pub use highlighter::spawn_highlighter_with_theme;
pub use highlighter::{REG, hl_jobs};
pub use launch::tui_child;

use crate::draft::Drafts;
use crate::review::Review;
use highlighter::HlJob;
use launch::elsewhere;
use std::path::{Path, PathBuf};

/// Reload the review from git: when its diff changed and it follows it (`--watch`),
/// or right away when `now` (asked for with Ctrl+R). Returns the files to
/// highlight and what to tell the reviewer; `None` when there was nothing to do.
pub(crate) fn reload(
    repo: &Path,
    r: &mut Review,
    drafts: &mut Drafts,
    now: bool,
) -> Result<Option<(Vec<HlJob>, String)>, String> {
    let Some(w) = r.watch.as_mut() else {
        return if now {
            Err(format!(
                "a review of {} can't be reloaded",
                r.source.describe()
            ))
        } else {
            Ok(None)
        };
    };
    let changed = w.changed(&r.source);
    if !now && !(changed && r.auto_reload) {
        return Ok(None);
    }
    if now {
        w.seen(&r.source);
    }
    let files: Vec<_> = crate::diff::load(repo, &r.source, None)?
        .into_iter()
        .filter(|f| w.wants(&f.path, f.old_path.as_deref()))
        .collect();
    drafts.save(r);
    let old: std::collections::HashSet<String> = r.files.iter().map(|f| f.path.clone()).collect();
    let fresh = files.iter().filter(|f| !old.contains(&f.path)).count();
    let mut new = r.reloaded(repo, files);
    let (d, _) = Drafts::open(repo, &mut new);
    *drafts = d;
    *r = new;
    let n = r.files.len();
    let msg = match (n, fresh) {
        (0, _) => "reloaded: no changes left to review".to_owned(),
        (n, 0) => format!("reloaded: {n} file(s); decisions on unchanged hunks kept"),
        (n, f) => format!("reloaded: {n} file(s), {f} new; decisions on unchanged hunks kept"),
    };
    Ok(Some((hl_jobs(&r.files), msg)))
}

/// How the review was started, which decides where its feedback goes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Launched by the Claude Code Stop hook: feedback goes back to the agent.
    Hook,
    /// Launched by hand: feedback is printed / copied.
    Manual,
    /// Launched by hand on changes a session made: feedback goes back to that
    /// session, resuming it or waiting for its next prompt.
    Session,
}

/// What a submitted review produced.
pub struct Outcome {
    pub message: Option<String>,
    /// What the review asked for, for the session's next review.
    pub asked: Vec<crate::followup::Asked>,
    /// The review to post to a pull request.
    pub github: Option<serde_json::Value>,
}

impl From<crate::review::Submitted> for Outcome {
    fn from(s: crate::review::Submitted) -> Outcome {
        Outcome {
            message: s.message,
            asked: s.asked,
            github: s.github,
        }
    }
}

/// Whether a native window can open here.
fn has_display() -> bool {
    if !cfg!(feature = "gui") {
        return false;
    }
    if cfg!(any(target_os = "macos", windows)) {
        return true;
    }
    let has = |k: &str| std::env::var_os(k).is_some_and(|v| !v.is_empty());
    has("DISPLAY") || has("WAYLAND_DISPLAY")
}

fn want_tui(c: Choice) -> bool {
    match c {
        Choice::Tui => cfg!(feature = "tui"),
        Choice::Gui => !cfg!(feature = "gui"),
        Choice::Auto => !has_display() && cfg!(feature = "tui"),
    }
}

/// Run the review in the chosen interface.
pub fn run(
    repo: PathBuf,
    review: Review,
    mode: Mode,
    choice: Choice,
    cfg: &UiConfig,
) -> Result<Option<Outcome>, String> {
    if let Some(dir) = script::dir() {
        return script::run(repo, review, mode, dir);
    }
    if !want_tui(choice) {
        return run_gui(repo, review, mode);
    }
    match mode {
        Mode::Manual | Mode::Session => run_tui(repo, review, mode),
        // The agent's own interface owns our terminal, so the review needs another one.
        Mode::Hook => match elsewhere(&repo, &review, cfg) {
            Some(r) => r,
            None if has_display() => run_gui(repo, review, mode),
            None => Err(
                "the terminal interface needs tmux, or a `terminal` command in the \
                         [ui] section of config.toml, when run from a hook"
                    .into(),
            ),
        },
    }
}

#[cfg(feature = "gui")]
fn run_gui(repo: PathBuf, review: Review, mode: Mode) -> Result<Option<Outcome>, String> {
    gui::run(repo, review, mode)
}

#[cfg(not(feature = "gui"))]
fn run_gui(_: PathBuf, _: Review, _: Mode) -> Result<Option<Outcome>, String> {
    Err("verdict was built without the `gui` feature".into())
}

#[cfg(feature = "tui")]
fn run_tui(repo: PathBuf, review: Review, mode: Mode) -> Result<Option<Outcome>, String> {
    tui::run(repo, review, mode)
}

#[cfg(not(feature = "tui"))]
fn run_tui(_: PathBuf, _: Review, _: Mode) -> Result<Option<Outcome>, String> {
    Err("verdict was built without the `tui` feature".into())
}
