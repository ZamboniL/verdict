// SPDX-License-Identifier: GPL-3.0-or-later
//! Terminal review interface (ratatui).
//!
//! It draws on /dev/tty rather than stdout, so the feedback printed on stdout at the
//! end can still be piped. Long text (multi-line notes, hunk edits) goes to $EDITOR.

mod draw;
mod input;
mod render;
mod rows;
mod theme;
mod tty;

use crate::diff::{self, Decision, FileHl};
use crate::draft::Drafts;
use crate::review::{Effect, Review};
use crate::ui::{Mode, Outcome, hl_jobs, spawn_highlighter};
use crossterm::event;
use ratatui::layout::Rect;
use ratatui::style::Color;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;
use theme::pal;
use tty::{Tty, install_panic_hook, run_editor, run_editor_plan};

/// `n` as a terminal coordinate, held at `u16::MAX` instead of wrapping around.
fn cells(n: usize) -> u16 {
    u16::try_from(n).unwrap_or(u16::MAX)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Hunk(usize, usize),
    /// A line comment: file, hunk, comment.
    Line(usize, usize, usize),
    File(usize),
    General,
    /// Every project rule, one per line.
    Rules,
}

impl Target {
    /// A note a saved reason can fill.
    fn takes_reason(self) -> bool {
        matches!(self, Target::Hunk(..) | Target::Line(..) | Target::File(_))
    }
}

/// A one-line text box in the bottom bar.
struct Input {
    target: Target,
    buf: Vec<char>,
    cur: usize,
    /// The saved reason last put in with Ctrl+R.
    reason: Option<usize>,
}

/// State for the `Ctrl+P` / `@symbol` quick-open modal.
struct QuickOpen {
    query: String,
    selected: usize,
    items: Vec<crate::nav::QuickItem>,
}

use crate::nav::Peek;

/// State for the `Ctrl+Shift+P` searchable Command Palette modal.
struct CommandPalette {
    query: String,
    selected: usize,
}

/// In-diff search (`/` or `Ctrl+F`) state for the terminal interface.
#[derive(Default)]
struct TuiSearch {
    query: String,
    opts: crate::search::SearchOpts,
    compiled: Option<crate::search::CompiledSearch>,
    error: Option<String>,
    matches: Vec<(usize, usize, usize)>,
    current: usize,
}

impl TuiSearch {
    fn recompute(&mut self, files: &[crate::diff::FileDiff]) {
        match crate::search::CompiledSearch::compile(&self.query, self.opts) {
            Ok(Some(c)) => {
                self.matches = crate::search::collect_matches(files, &c);
                self.compiled = Some(c);
                self.error = None;
                if self.matches.is_empty() {
                    self.current = 0;
                } else {
                    self.current %= self.matches.len();
                }
            }
            Ok(None) => {
                self.compiled = None;
                self.error = None;
                self.matches.clear();
                self.current = 0;
            }
            Err(e) => {
                self.compiled = None;
                self.error = Some(e);
                self.matches.clear();
                self.current = 0;
            }
        }
    }
}

enum State {
    Normal,
    Input(Input),
    Search,
    FilterPath,
    ConfirmQuit,
    ConfirmSubmit,
    Help,
    /// The agent's last message, scrolled down this many lines.
    Agent(u16),
    QuickOpen(QuickOpen),
    CommandPalette(CommandPalette),
    Peek(Peek),
}

enum Action {
    None,
    EditInput,
    OpenEditor(crate::nav::EditorPlan),
}

struct App {
    repo: PathBuf,
    r: Review,
    mode: Mode,
    state: State,
    /// Top row of the diff view, and how far each side is scrolled sideways.
    scroll: usize,
    hscroll_left: usize,
    hscroll_right: usize,
    /// Fraction of the inner diff width given to the left pane in split view.
    split_ratio: f32,
    flash: Option<(String, Color)>,
    hl_rx: mpsc::Receiver<(usize, FileHl)>,
    result: Option<Outcome>,
    quit: bool,
    // Layout from the last draw, for the mouse and paging.
    main_area: Rect,
    list_area: Rect,
    list_inner: Rect,
    /// File, hunk and hunk lines (see `Row::lines`) of each visible row.
    visible: Vec<(usize, Option<usize>, diff::Pair)>,
    list_top: usize,
    drafts: Drafts,
    /// Cached flattened rows for the diff view, keyed by `(r.view_rev, width)`.
    rows_cache: Vec<rows::Row>,
    rows_key: Option<(u64, usize)>,
    /// Active gutter drag for multi-line selection: `(fi, hi, prefer_right)`.
    line_drag: Option<(usize, usize, bool)>,
    /// In-diff search (`/` or `Ctrl+F`).
    search: TuiSearch,
    search_active: bool,
    /// One-shot scroll target `(fi, hi, li)` for search / symbol jumps.
    scroll_to_line: Option<(usize, usize, usize)>,
    /// File rail organization: tree view, collapsed dirs, quick filters, cached rows.
    tree_view: bool,
    collapsed_dirs: HashSet<String>,
    rail_filter: crate::rail::RailFilter,
    rail_rows: Vec<crate::rail::RailRow>,
}

/// Show `review` in the terminal until it's submitted (`Some`) or quit (`None`).
pub fn run(repo: PathBuf, mut review: Review, mode: Mode) -> Result<Option<Outcome>, String> {
    let (tx, rx) = mpsc::channel();
    let jobs = hl_jobs(&review.files);
    let (drafts, restored) = Drafts::open(&repo, &mut review);
    review.start_checks(&repo, || {});
    review.start_risk(&repo, || {});
    spawn_highlighter(jobs, tx, || {});
    let mut app = App {
        repo,
        r: review,
        mode,
        state: State::Normal,
        scroll: 0,
        hscroll_left: 0,
        hscroll_right: 0,
        split_ratio: 0.5,
        flash: None,
        hl_rx: rx,
        result: None,
        quit: false,
        main_area: Rect::default(),
        list_area: Rect::default(),
        list_inner: Rect::default(),
        visible: Vec::new(),
        list_top: 0,
        drafts,
        rows_cache: Vec::new(),
        rows_key: None,
        line_drag: None,
        search: TuiSearch::default(),
        search_active: false,
        scroll_to_line: None,
        tree_view: false,
        collapsed_dirs: HashSet::new(),
        rail_filter: crate::rail::RailFilter::default(),
        rail_rows: Vec::new(),
    };
    if restored > 0 {
        app.info(format!(
            "restored your unsubmitted review of {restored} file(s). x clears a hunk"
        ));
    }
    install_panic_hook();
    let mut tty = Tty::open()?;
    let io = |e: std::io::Error| e.to_string();
    let mut needs_draw = true;
    while !app.quit {
        while let Ok((i, hl)) = app.hl_rx.try_recv() {
            if let Some(f) = app.r.files.get_mut(i) {
                f.hl = Some(hl);
                needs_draw = true;
            }
        }
        if app.r.poll() {
            needs_draw = true;
        }
        if app.poll_peek() {
            needs_draw = true;
        }
        if matches!(app.state, State::Normal) && app.reload(false) {
            needs_draw = true;
        }
        app.drafts.tick(&app.r);
        if needs_draw {
            tty.term.draw(|f| app.draw(f)).map_err(io)?;
            needs_draw = false;
        }
        if !event::poll(Duration::from_millis(100)).map_err(io)? {
            continue;
        }
        needs_draw = true;
        match app.handle(event::read().map_err(io)?) {
            Action::None => {}
            Action::EditInput => app.edit_input(&mut tty),
            Action::OpenEditor(plan) => app.launch_editor(&mut tty, &plan),
        }
    }
    app.drafts.save(&app.r);
    drop(tty);
    Ok(app.result)
}

impl App {
    /// Move the open text box's text to $EDITOR, and save what comes back.
    fn edit_input(&mut self, tty: &mut Tty) {
        let State::Input(inp) = std::mem::replace(&mut self.state, State::Normal) else {
            return;
        };
        let text: String = inp.buf.iter().collect();
        match run_editor(tty, &text, "md") {
            Ok(t) => self.set_text(inp.target, t.trim_end().to_owned()),
            Err(e) => {
                self.error(e);
                self.state = State::Input(inp);
            }
        }
    }

    /// Launch an external editor for a source file at `file:line`.
    fn launch_editor(&mut self, tty: &mut Tty, plan: &crate::nav::EditorPlan) {
        let res = if plan.is_terminal {
            run_editor_plan(tty, plan)
        } else {
            crate::nav::spawn_editor_detached(plan, &[])
        };
        match res {
            Ok(()) => {
                if !plan.is_terminal {
                    self.info(format!("opened in {}", plan.name));
                }
            }
            Err(e) => self.error(e),
        }
    }

    fn editor_action_for(&mut self, target: crate::nav::EditorTarget) -> Action {
        let cfg = crate::ui::ui_config();
        let Some(spec) = crate::nav::resolve_editor_spec(cfg.editor.as_deref()) else {
            self.error("set [ui] editor in config.toml or $EDITOR to open files".into());
            return Action::None;
        };
        match crate::nav::build_editor_plan(&spec, &target) {
            Some(plan) => Action::OpenEditor(plan),
            None => {
                self.error("configured editor command is empty".into());
                Action::None
            }
        }
    }

    fn error(&mut self, e: String) {
        self.flash = Some((e, pal::RED));
    }

    /// Read the diff again if it changed (watch mode), or now when asked.
    /// Returns whether the screen needs redrawing.
    fn reload(&mut self, now: bool) -> bool {
        match crate::ui::reload(&self.repo, &mut self.r, &mut self.drafts, now) {
            Ok(Some((jobs, msg))) => {
                let (tx, rx) = mpsc::channel();
                spawn_highlighter(jobs, tx, || {});
                self.r.start_risk(&self.repo, || {});
                self.hl_rx = rx;
                self.rows_key = None;
                if self.search_active {
                    self.search.recompute(&self.r.files);
                }
                self.info(msg);
                true
            }
            Ok(None) => false,
            Err(e) => {
                self.error(e);
                true
            }
        }
    }

    fn info(&mut self, s: impl Into<String>) {
        self.flash = Some((s.into(), pal::DIM));
    }

    fn text_of(&self, t: Target) -> String {
        match t {
            Target::Hunk(fi, hi) => self.r.files[fi].hunks[hi].note.clone(),
            Target::Line(fi, hi, ci) => self.r.files[fi].hunks[hi].comments[ci].text.clone(),
            Target::File(fi) => self.r.files[fi].note.clone(),
            Target::General => self.r.general.clone(),
            Target::Rules => self.r.rules.join("\n"),
        }
    }

    fn set_text(&mut self, t: Target, s: String) {
        self.r.dirty = true;
        self.r.touch();
        match t {
            Target::Hunk(fi, hi) => self.r.files[fi].hunks[hi].note = s,
            Target::Line(fi, hi, ci) => {
                self.r.files[fi].hunks[hi].comments[ci].text = s;
                self.r.drop_if_empty(fi, hi, ci);
            }
            Target::File(fi) => self.r.files[fi].note = s,
            Target::General => self.r.general = s,
            Target::Rules => {
                self.r.rules = s.lines().map(|l| l.trim().to_owned()).collect();
                self.r.tidy_rules();
            }
        }
    }

    /// Leave a text box without saving. A new line comment left empty goes away,
    /// and so does an empty rule.
    fn cancel_input(&mut self) {
        match std::mem::replace(&mut self.state, State::Normal) {
            State::Input(Input {
                target: Target::Line(fi, hi, ci),
                ..
            }) => self.r.drop_if_empty(fi, hi, ci),
            State::Input(Input {
                target: Target::Rules,
                ..
            }) => self.r.tidy_rules(),
            _ => {}
        }
    }

    fn open_input(&mut self, target: Target) {
        let buf: Vec<char> = self.text_of(target).chars().collect();
        let cur = buf.len();
        self.state = State::Input(Input {
            target,
            buf,
            cur,
            reason: None,
        });
    }

    /// Ctrl+R in a note: put the next saved reason in place of the text.
    fn next_reason(&mut self) {
        let n = self.r.cfg.reasons.len();
        let State::Input(inp) = &mut self.state else {
            return;
        };
        if n == 0 || !inp.target.takes_reason() {
            return;
        }
        let i = inp.reason.map_or(0, |i| (i + 1) % n);
        inp.reason = Some(i);
        inp.buf = self.r.cfg.reasons[i].chars().collect();
        inp.cur = inp.buf.len();
    }

    /// `!`: a new rule from the selected note, then every rule to edit.
    fn add_rule(&mut self) {
        self.r.add_rule();
        self.open_input(Target::Rules);
    }

    /// Turn what the review asks for next into a text box or a message.
    fn effect(&mut self, e: Effect) -> Action {
        match e {
            Effect::None => {}
            Effect::HunkNote(fi, hi) => self.open_input(Target::Hunk(fi, hi)),
            Effect::FileNote(fi) => self.open_input(Target::File(fi)),
            Effect::LineNote(fi, hi, ci) => self.open_input(Target::Line(fi, hi, ci)),
            Effect::NoLines => self.info("this hunk has no lines to comment on"),
            Effect::Binary => self.info("binary file: it can't be shown in full"),
            Effect::ReadOnly => {
                self.info("this review is feedback only: there's nothing to commit")
            }
        }
        Action::None
    }

    fn set_decision(&mut self, d: Decision) -> Action {
        let e = self.r.set_decision(d);
        self.effect(e)
    }

    fn file_action(&mut self, d: Decision) -> Action {
        let Some(fi) = self.r.cur_file() else {
            return Action::None;
        };
        let e = self.r.file_action(fi, d);
        self.effect(e)
    }

    /// Enter: write the note that fits the selection.
    fn edit_note(&mut self) {
        let Some((fi, hi)) = self.r.sel_pair() else {
            return;
        };
        match self.r.files[fi].hunks[hi].decision {
            Decision::Reject | Decision::Comment | Decision::Ask => {
                self.open_input(Target::Hunk(fi, hi));
            }
            _ if self.r.files[fi].file_mode.is_some() => self.open_input(Target::File(fi)),
            _ => self.info("press r to reject, c to comment or w to ask first"),
        }
    }

    fn submit(&mut self) {
        match self.r.submit(&self.repo) {
            Ok(s) => {
                self.drafts.discard();
                self.result = Some(Outcome::from(s));
                self.quit = true;
            }
            Err(e) => self.error(format!("could not apply: {e}")),
        }
    }
}
