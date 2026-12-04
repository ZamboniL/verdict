// SPDX-License-Identifier: GPL-3.0-or-later
//! Keys and the mouse.

use super::{Action, App, Input, Peek, PeekTab, QuickOpen, State, Target};
use crate::diff;
use crate::ui::keys::{self, Command, Key};
use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};
use ratatui::layout::{Position, Rect};

impl App {
    pub(super) fn handle(&mut self, ev: Event) -> Action {
        match ev {
            Event::Key(k) if k.kind != KeyEventKind::Release => self.key(k),
            Event::Mouse(m) => {
                let shift = m.modifiers.contains(KeyModifiers::SHIFT);
                self.mouse(m.kind, m.column, m.row, shift);
                Action::None
            }
            _ => Action::None,
        }
    }

    fn key(&mut self, mut k: KeyEvent) -> Action {
        self.line_drag = None;
        // Some terminals report Shift+s as 's' plus SHIFT rather than 'S'.
        if let KeyCode::Char(c) = k.code
            && k.modifiers.contains(KeyModifiers::SHIFT)
            && c.is_ascii_lowercase()
        {
            k.code = KeyCode::Char(c.to_ascii_uppercase());
        }
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        let cmd = key_of(k.code).and_then(|key| keys::command(key, ctrl, self.r.lines.is_some()));
        // Submitting works from anywhere, a text box included.
        if cmd == Some(Command::Submit) {
            if let State::Input(inp) = std::mem::replace(&mut self.state, State::Normal) {
                self.set_text(inp.target, inp.buf.iter().collect());
            }
            self.submit();
            return Action::None;
        }
        self.flash = None;
        if !matches!(self.state, State::Normal) {
            return self.modal_key(k);
        }
        match cmd {
            Some(c) => self.run(c),
            None => Action::None,
        }
    }

    /// A key while a text box, a question or a box over the review is open.
    fn modal_key(&mut self, k: KeyEvent) -> Action {
        match &mut self.state {
            State::Input(_) => return self.input_key(k),
            State::ConfirmQuit => {
                if matches!(k.code, KeyCode::Char('y' | 'Y')) {
                    self.drafts.discard();
                    self.quit = true;
                } else {
                    self.state = State::Normal;
                }
            }
            State::ConfirmSubmit => {
                self.state = State::Normal;
                if matches!(k.code, KeyCode::Char('y' | 'Y' | 'S') | KeyCode::Enter) {
                    self.submit();
                }
            }
            State::Help => self.state = State::Normal,
            State::Agent(scroll) => match k.code {
                KeyCode::Char('j') | KeyCode::Down => *scroll = scroll.saturating_add(1),
                KeyCode::Char('k') | KeyCode::Up => *scroll = scroll.saturating_sub(1),
                KeyCode::PageDown | KeyCode::Char(' ') => *scroll = scroll.saturating_add(10),
                KeyCode::PageUp => *scroll = scroll.saturating_sub(10),
                KeyCode::Char('g') | KeyCode::Home => *scroll = 0,
                KeyCode::Char('t' | 'q') | KeyCode::Esc | KeyCode::Enter => {
                    self.state = State::Normal;
                }
                _ => {}
            },
            State::QuickOpen(_) => return self.quick_open_key(k),
            State::Peek(_) => return self.peek_key(k),
            State::Normal => {}
        }
        Action::None
    }

    /// Carry out a shortcut.
    fn run(&mut self, c: Command) -> Action {
        let page = (self.main_area.height as isize / 2).max(1);
        match c {
            Command::Next => self.r.next(),
            Command::Prev => self.r.prev(),
            Command::First => self.r.first(),
            Command::Last => self.r.last(),
            Command::NextFile => self.r.next_file(),
            Command::PrevFile => self.r.prev_file(),
            Command::NextPending => self.r.next_pending(),
            Command::NextNote { forward } => {
                if !self.r.next_noted(forward) {
                    self.info("the agent hasn't written a note on any hunk");
                }
            }
            Command::Decide(d) => return self.set_decision(d),
            Command::File(d) => return self.file_action(d),
            Command::Clear => self.r.clear(),
            Command::ApproveAllPending => self.r.approve_all_pending(),
            Command::ToggleFull => {
                if let Some(fi) = self.r.cur_file() {
                    let e = self.r.toggle_full(fi);
                    return self.effect(e);
                }
            }
            Command::ToggleSplit => self.r.toggle_split(),
            Command::ToggleWrap => {}
            Command::ToggleWhitespace => self.r.toggle_ignore_ws(),
            Command::ResizeSplit { wider_left } => {
                if self.r.split {
                    let delta = if wider_left { 0.05 } else { -0.05 };
                    self.split_ratio = (self.split_ratio + delta).clamp(0.15, 0.85);
                }
            }
            Command::ToggleFold => {
                if let Some(fi) = self.r.cur_file() {
                    self.r.toggle_fold(fi);
                }
            }
            Command::ToggleLines => {
                let e = self.r.toggle_lines();
                return self.effect(e);
            }
            Command::MoveLine { down, extend } => self.r.move_line(down, extend),
            Command::SwitchLineSide { right } => self.r.switch_line_side(right),
            Command::CommentLines => {
                let e = self.r.comment_lines();
                return self.effect(e);
            }
            Command::LeaveLines => self.r.lines = None,
            Command::Reload => {
                self.reload(true);
            }
            Command::AgentMessage => {
                if crate::brief::sections(&self.r).is_empty() {
                    self.info("nothing is known about the turn behind this review");
                } else {
                    self.state = State::Agent(0);
                }
            }
            Command::AddRule => self.add_rule(),
            Command::ApproveNoise => match self.r.approve_noise() {
                0 if self.r.noise_files() == 0 => self.info("no lockfiles or generated files here"),
                0 => self.info("the generated files are already decided"),
                n => self.info(format!(
                    "approved {n} hunk(s) of lockfiles and generated files"
                )),
            },
            Command::Note => self.edit_note(),
            Command::GeneralNote => self.open_input(Target::General),
            Command::ToggleCommit => match self.r.toggle_commit() {
                crate::review::Effect::ReadOnly => {
                    self.info("this review is feedback only: nothing to commit")
                }
                _ if self.r.wants_commit() => {
                    self.info("the agent will be asked to commit the work")
                }
                _ => self.info("the agent won't be asked to commit"),
            },
            Command::ScrollPage { down } => self.scroll_by(if down { page } else { -page }),
            Command::ScrollSideways { right: true } => {
                self.hscroll_left += 8;
                self.hscroll_right += 8;
            }
            Command::ScrollSideways { right: false } => {
                self.hscroll_left = self.hscroll_left.saturating_sub(8);
                self.hscroll_right = self.hscroll_right.saturating_sub(8);
            }
            Command::ScrollHome => {
                self.hscroll_left = 0;
                self.hscroll_right = 0;
            }
            Command::Help => self.state = State::Help,
            Command::Search => {}
            Command::QuickOpen => {
                let items = crate::nav::collect_quick_items(&self.r.files);
                self.state = State::QuickOpen(QuickOpen {
                    query: String::new(),
                    selected: 0,
                    items,
                });
            }
            Command::PeekSymbol => self.open_peek_picker(),
            Command::OpenEditor => match crate::nav::current_editor_target(&self.repo, &self.r) {
                Ok(target) => return self.editor_action_for(target),
                Err(e) => self.error(e),
            },
            Command::AskSubmit => self.state = State::ConfirmSubmit,
            Command::Submit => self.submit(),
            Command::Quit => self.ask_quit(),
        }
        Action::None
    }

    fn ask_quit(&mut self) {
        if self.r.dirty {
            self.state = State::ConfirmQuit;
        } else {
            self.quit = true;
        }
    }

    /// A key in the text box: Esc cancels, Enter saves, Ctrl+O opens $EDITOR, and
    /// the rest edit the text.
    fn input_key(&mut self, k: KeyEvent) -> Action {
        let State::Input(inp) = &mut self.state else {
            return Action::None;
        };
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        let newline = k
            .modifiers
            .intersects(KeyModifiers::ALT | KeyModifiers::SHIFT);
        match k.code {
            KeyCode::Esc => self.cancel_input(),
            KeyCode::Enter if !newline => {
                let State::Input(inp) = std::mem::replace(&mut self.state, State::Normal) else {
                    unreachable!()
                };
                let text: String = inp.buf.iter().collect();
                self.set_text(inp.target, text.trim_end().to_owned());
            }
            KeyCode::Char('o') if ctrl => return Action::EditInput,
            KeyCode::Char('r') if ctrl => self.next_reason(),
            _ => inp.edit(k),
        }
        Action::None
    }

    fn scroll_by(&mut self, d: isize) {
        self.scroll = self.scroll.saturating_add_signed(d);
    }

    fn mouse(&mut self, kind: MouseEventKind, x: u16, y: u16, shift: bool) {
        let inside = |r: Rect| r.contains(Position { x, y });
        match kind {
            MouseEventKind::ScrollDown if inside(self.main_area) => self.scroll_by(3),
            MouseEventKind::ScrollUp if inside(self.main_area) => self.scroll_by(-3),
            MouseEventKind::ScrollRight | MouseEventKind::ScrollLeft => {
                let right = matches!(kind, MouseEventKind::ScrollRight);
                let step = |v: &mut usize| {
                    if right {
                        *v += 4;
                    } else {
                        *v = v.saturating_sub(4);
                    }
                };
                if self.r.split && inside(self.main_area) {
                    let col = x - self.main_area.x;
                    let lw = self.split_left_width(self.main_area.width.saturating_sub(2));
                    if col <= lw + 1 {
                        step(&mut self.hscroll_left);
                    } else {
                        step(&mut self.hscroll_right);
                    }
                } else {
                    step(&mut self.hscroll_left);
                    step(&mut self.hscroll_right);
                }
            }
            MouseEventKind::Down(MouseButton::Left) if matches!(self.state, State::Normal) => {
                self.line_drag = None;
                if inside(self.main_area) {
                    self.click_diff(x - self.main_area.x, y - self.main_area.y, shift);
                } else if inside(self.list_area) {
                    let fi = self.list_top + (y - self.list_area.y) as usize;
                    if fi < self.r.files.len() {
                        self.r.select_file(fi);
                    }
                }
            }
            MouseEventKind::Drag(MouseButton::Left) if matches!(self.state, State::Normal) => {
                self.drag_diff(y);
            }
            MouseEventKind::Up(MouseButton::Left) => {
                self.line_drag = None;
            }
            _ => {}
        }
    }

    /// A click at column `col` of visible row `row` of the diff view.
    fn click_diff(&mut self, col: u16, row: u16, shift: bool) {
        match self.visible.get(row as usize).copied() {
            Some((fi, Some(hi), sides)) => match self.gutter_hit(fi, col, sides) {
                // A line number: pick that line for a comment (Shift extends; dragging extends).
                Some((li, prefer_right)) => {
                    self.r.click_line(fi, hi, li, shift);
                    if self.r.lines.is_some_and(|l| (l.fi, l.hi) == (fi, hi)) {
                        self.line_drag = Some((fi, hi, prefer_right));
                    }
                }
                None => self.r.select_quietly(fi, hi),
            },
            Some((fi, None, _)) => self.r.select_quietly(fi, 0),
            None => {}
        }
    }

    /// Extend an active gutter drag to the visible row at terminal row `y`.
    fn drag_diff(&mut self, y: u16) {
        let Some((drag_fi, drag_hi, prefer_right)) = self.line_drag else {
            return;
        };
        if self.visible.is_empty() || self.main_area.height == 0 {
            return;
        }
        let max_row = self.visible.len() - 1;
        let row = if y < self.main_area.y {
            0
        } else {
            ((y - self.main_area.y) as usize).min(max_row)
        };
        let Some((fi, Some(hi), (left, right))) = self.visible.get(row).copied() else {
            return;
        };
        if (fi, hi) != (drag_fi, drag_hi) {
            return;
        }
        let li = if prefer_right {
            right.or(left)
        } else {
            left.or(right)
        };
        if let Some(li) = li {
            self.r.click_line(fi, hi, li, true);
        }
    }

    /// The hunk line whose line number is at column `col` of a diff row, if any,
    /// along with whether it was hit on the right gutter in split view.
    fn gutter_hit(&self, fi: usize, col: u16, (left, right): diff::Pair) -> Option<(usize, bool)> {
        let f = &self.r.files[fi];
        let digits = f.old.len().max(f.new.len()).to_string().len().max(3) as u16;
        if !self.r.is_file_split(fi) {
            // Bar, then " old new ".
            return (col < 2 * digits + 4)
                .then_some(left)
                .flatten()
                .map(|li| (li, false));
        }
        let lw = self.split_left_width(self.main_area.width.saturating_sub(2));
        if col < digits + 3 {
            left.or(right).map(|li| (li, false))
        } else if col >= lw + 2 && col < lw + digits + 4 {
            right.or(left).map(|li| (li, true))
        } else {
            None
        }
    }
}

impl Input {
    fn insert(&mut self, c: char) {
        self.buf.insert(self.cur, c);
        self.cur += 1;
    }

    /// Readline-style editing: typing, newlines, moving, deleting.
    fn edit(&mut self, k: KeyEvent) {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        match k.code {
            KeyCode::Enter => self.insert('\n'),
            KeyCode::Char('j') if ctrl => self.insert('\n'),
            KeyCode::Char('a') if ctrl => self.cur = 0,
            KeyCode::Char('e') if ctrl => self.cur = self.buf.len(),
            KeyCode::Char('u') if ctrl => {
                self.buf.drain(..self.cur);
                self.cur = 0;
            }
            KeyCode::Char('k') if ctrl => self.buf.truncate(self.cur),
            KeyCode::Char('w') if ctrl => {
                let mut i = self.cur;
                while i > 0 && self.buf[i - 1].is_whitespace() {
                    i -= 1;
                }
                while i > 0 && !self.buf[i - 1].is_whitespace() {
                    i -= 1;
                }
                self.buf.drain(i..self.cur);
                self.cur = i;
            }
            KeyCode::Char(c) if !ctrl => self.insert(c),
            KeyCode::Backspace if self.cur > 0 => {
                self.cur -= 1;
                self.buf.remove(self.cur);
            }
            KeyCode::Delete if self.cur < self.buf.len() => {
                self.buf.remove(self.cur);
            }
            KeyCode::Left => self.cur = self.cur.saturating_sub(1),
            KeyCode::Right => self.cur = (self.cur + 1).min(self.buf.len()),
            KeyCode::Home => self.cur = 0,
            KeyCode::End => self.cur = self.buf.len(),
            _ => {}
        }
    }
}

impl App {
    fn quick_open_key(&mut self, k: KeyEvent) -> Action {
        let State::QuickOpen(qo) = &mut self.state else {
            return Action::None;
        };
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        match k.code {
            KeyCode::Esc => {
                self.state = State::Normal;
                return Action::None;
            }
            KeyCode::Up => {
                let n = crate::nav::filter_quick_items(&qo.items, &qo.query).len();
                if n > 0 {
                    qo.selected = if qo.selected == 0 {
                        n - 1
                    } else {
                        qo.selected - 1
                    };
                }
            }
            KeyCode::Down => {
                let n = crate::nav::filter_quick_items(&qo.items, &qo.query).len();
                if n > 0 {
                    qo.selected = (qo.selected + 1) % n;
                }
            }
            KeyCode::Char('p') if ctrl => {
                let n = crate::nav::filter_quick_items(&qo.items, &qo.query).len();
                if n > 0 {
                    qo.selected = if qo.selected == 0 {
                        n - 1
                    } else {
                        qo.selected - 1
                    };
                }
            }
            KeyCode::Char('n') if ctrl => {
                let n = crate::nav::filter_quick_items(&qo.items, &qo.query).len();
                if n > 0 {
                    qo.selected = (qo.selected + 1) % n;
                }
            }
            KeyCode::Enter => {
                let filtered = crate::nav::filter_quick_items(&qo.items, &qo.query);
                let target = filtered
                    .get(qo.selected)
                    .map(|(it, _)| (it.file_index(), it.hunk_index()));
                self.state = State::Normal;
                if let Some((fi, hi)) = target {
                    self.r.select_hunk(fi, hi);
                }
                return Action::None;
            }
            KeyCode::Backspace => {
                qo.query.pop();
                qo.selected = 0;
            }
            KeyCode::Char(c) if !ctrl => {
                qo.query.push(c);
                qo.selected = 0;
            }
            _ => {}
        }
        Action::None
    }

    /// Show the background Peek search's result once it arrives. True when the screen changed.
    pub(super) fn poll_peek(&mut self) -> bool {
        let State::Peek(Peek::Searching { rx, .. }) = &self.state else {
            return false;
        };
        match rx.try_recv() {
            Ok(mut result) => {
                crate::nav::locate_in_diff(&mut result, &self.r.files);
                let tab = if result.defs.is_empty() && !result.refs.is_empty() {
                    PeekTab::References
                } else {
                    PeekTab::Definitions
                };
                self.state = State::Peek(Peek::View {
                    tab,
                    selected: 0,
                    result,
                });
                true
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => false,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.state = State::Normal;
                self.error("symbol search failed".into());
                true
            }
        }
    }

    fn open_peek_picker(&mut self) {
        let Some((fi, hi)) = self.r.sel_pair() else {
            return;
        };
        let hunk = &self.r.files[fi].hunks[hi];
        let pref = self
            .r
            .lines
            .filter(|ls| ls.fi == fi && ls.hi == hi)
            .map(|ls| ls.cursor);
        let candidates = crate::nav::identifiers_in_hunk(hunk, pref);
        if candidates.is_empty() {
            self.info("no identifiers found in this hunk");
            return;
        }
        self.state = State::Peek(Peek::Pick {
            query: String::new(),
            selected: 0,
            candidates,
        });
    }

    fn peek_key(&mut self, k: KeyEvent) -> Action {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        let mut open_symbol: Option<String> = None;
        let mut jump_to: Option<(usize, usize)> = None;
        let mut open_editor: Option<(String, usize)> = None;
        let mut close = false;

        match &mut self.state {
            State::Peek(Peek::Pick {
                query,
                selected,
                candidates,
            }) => {
                let filtered: Vec<&String> = candidates
                    .iter()
                    .filter(|c| crate::nav::fuzzy_score(c, query).is_some())
                    .collect();
                let n = filtered.len();
                match k.code {
                    KeyCode::Esc => close = true,
                    KeyCode::Up => {
                        if n > 0 {
                            *selected = if *selected == 0 { n - 1 } else { *selected - 1 };
                        }
                    }
                    KeyCode::Down => {
                        if n > 0 {
                            *selected = (*selected + 1) % n;
                        }
                    }
                    KeyCode::Enter => {
                        if let Some(sym) = filtered.get(*selected) {
                            open_symbol = Some((*sym).clone());
                        } else if crate::nav::is_ident(query) {
                            open_symbol = Some(query.trim().to_owned());
                        }
                    }
                    KeyCode::Backspace => {
                        query.pop();
                        *selected = 0;
                    }
                    KeyCode::Char(c) if !ctrl => {
                        query.push(c);
                        *selected = 0;
                    }
                    _ => {}
                }
            }
            State::Peek(Peek::Searching { .. }) => {
                if matches!(k.code, KeyCode::Esc | KeyCode::Char('q')) {
                    close = true;
                }
            }
            State::Peek(Peek::View {
                tab,
                selected,
                result,
            }) => {
                let hits = match *tab {
                    PeekTab::Definitions => &result.defs,
                    PeekTab::References => &result.refs,
                };
                let n = hits.len();
                match k.code {
                    KeyCode::Esc | KeyCode::Char('q') => close = true,
                    KeyCode::Tab => {
                        *tab = match *tab {
                            PeekTab::Definitions => PeekTab::References,
                            PeekTab::References => PeekTab::Definitions,
                        };
                        *selected = 0;
                    }
                    KeyCode::Up | KeyCode::Char('k') => {
                        if n > 0 {
                            *selected = if *selected == 0 { n - 1 } else { *selected - 1 };
                        }
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        if n > 0 {
                            *selected = (*selected + 1) % n;
                        }
                    }
                    KeyCode::Char('e') => {
                        if let Some(hit) = hits.get(*selected) {
                            open_editor = Some((hit.path.clone(), hit.line));
                        }
                    }
                    KeyCode::Enter => {
                        if let Some(hit) = hits.get(*selected) {
                            if let Some((fi, hi, _li)) = hit.diff_loc {
                                jump_to = Some((fi, hi));
                                close = true;
                            } else {
                                open_editor = Some((hit.path.clone(), hit.line));
                            }
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }

        if close {
            self.state = State::Normal;
        }
        if let Some(sym) = open_symbol {
            let ext = self
                .r
                .cur_file()
                .and_then(|fi| self.r.files.get(fi))
                .map(|f| f.ext().to_owned());
            let rx = crate::nav::spawn_peek(self.repo.clone(), sym.clone(), ext);
            self.state = State::Peek(Peek::Searching { symbol: sym, rx });
        }
        if let Some((fi, hi)) = jump_to {
            self.r.select_hunk(fi, hi);
        }
        if let Some((path, line)) = open_editor {
            let abs = self.repo.join(&path);
            if abs.exists() {
                return self.editor_action_for(crate::nav::EditorTarget { path: abs, line });
            } else {
                self.error(format!("{path} is not in the working tree"));
            }
        }
        Action::None
    }
}

/// The shortcut key for a terminal key code, if it can be one.
fn key_of(code: KeyCode) -> Option<Key> {
    Some(match code {
        KeyCode::Char(c) => Key::Char(c),
        KeyCode::Enter => Key::Enter,
        KeyCode::Esc => Key::Esc,
        KeyCode::Tab => Key::Tab,
        KeyCode::BackTab => Key::BackTab,
        KeyCode::Up => Key::Up,
        KeyCode::Down => Key::Down,
        KeyCode::Left => Key::Left,
        KeyCode::Right => Key::Right,
        KeyCode::Home => Key::Home,
        KeyCode::End => Key::End,
        KeyCode::PageUp => Key::PageUp,
        KeyCode::PageDown => Key::PageDown,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::{FileDiff, compute_hunks, split_lines};
    use crate::draft::Drafts;
    use crate::git::{Source, Status};
    use crate::review::Review;
    use crate::ui::Mode;
    use std::path::PathBuf;
    use std::sync::mpsc;

    fn test_app() -> App {
        let old = "a\nb\nd\n";
        let new = "a\nc\nd\n";
        let o = split_lines(old);
        let n = split_lines(new);
        let f = FileDiff {
            path: "a.rs".into(),
            old_path: None,
            status: Status::Modified,
            mode: crate::git::Mode::Regular,
            binary: false,
            new_exists: true,
            old_bytes: old.into(),
            new_bytes: new.into(),
            hunks: compute_hunks(&o, &n),
            hl: None,
            file_mode: None,
            old_mode: None,
            note: String::new(),
            old: o,
            new: n,
        };
        let r = Review::new(vec![f], false, Source::Worktree);
        let (_tx, rx) = mpsc::channel();
        App {
            repo: PathBuf::new(),
            r,
            mode: Mode::Manual,
            state: State::Normal,
            scroll: 0,
            hscroll_left: 0,
            hscroll_right: 0,
            split_ratio: 0.5,
            flash: None,
            hl_rx: rx,
            result: None,
            quit: false,
            main_area: Rect::new(0, 2, 80, 10),
            list_area: Rect::default(),
            visible: vec![
                (0, Some(0), (Some(0), Some(0))),
                (0, Some(0), (Some(1), Some(1))),
                (0, Some(0), (Some(2), Some(2))),
                (0, Some(0), (Some(3), Some(3))),
            ],
            list_top: 0,
            drafts: Drafts::off(),
            rows_cache: Vec::new(),
            rows_key: None,
            line_drag: None,
        }
    }

    #[test]
    fn tui_gutter_drag_selects_down_and_up() {
        let mut app = test_app();
        // Press on line 1 (row 1 of main_area -> y = 3) in the gutter (x = 2).
        app.mouse(MouseEventKind::Down(MouseButton::Left), 2, 3, false);
        assert_eq!(app.r.lines.map(|l| l.range()), Some((1, 1)));
        assert!(app.line_drag.is_some());

        // Drag down to line 3 (y = 5), even after drifting right into code (x = 25).
        app.mouse(MouseEventKind::Drag(MouseButton::Left), 25, 5, false);
        assert_eq!(app.r.lines.map(|l| l.range()), Some((1, 3)));

        // Drag back up past the anchor to line 0 (y = 2).
        app.mouse(MouseEventKind::Drag(MouseButton::Left), 25, 2, false);
        assert_eq!(app.r.lines.map(|l| l.range()), Some((0, 1)));

        // Release ends the drag; subsequent drags do not change selection.
        app.mouse(MouseEventKind::Up(MouseButton::Left), 25, 2, false);
        assert!(app.line_drag.is_none());
        app.mouse(MouseEventKind::Drag(MouseButton::Left), 25, 5, false);
        assert_eq!(app.r.lines.map(|l| l.range()), Some((0, 1)));
    }
}
