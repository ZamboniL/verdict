// SPDX-License-Identifier: GPL-3.0-or-later
//! Drawing everything around the diff: the top and bottom bars, the file list,
//! and the help and agent-message boxes over the review.

use super::theme::{fg, pal, severity_color, status_color, tone_color};
use super::{App, Input, Peek, PeekTab, QuickOpen, State, Target, cells};
use crate::brief;
use crate::diff::Decision;
use crate::ui::keys::{HELP, Where};
use crate::ui::{Mode, REG};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Padding, Paragraph, Wrap};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

impl App {
    pub(super) fn draw(&mut self, f: &mut Frame) {
        // Room for two columns of code next to the file list.
        self.r.fit_layout(f.area().width >= 170);
        let area = f.area();
        let asked = brief::prompt_line(&self.r, area.width.saturating_sub(12) as usize);
        let [top, mid, bottom] = Layout::vertical([
            Constraint::Length(if asked.is_some() { 2 } else { 1 }),
            Constraint::Min(1),
            Constraint::Length(2),
        ])
        .areas(area);
        let [top, ask_row] =
            Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(top);
        self.top_bar(f, top);
        if let Some(p) = asked {
            f.buffer_mut()
                .set_style(ask_row, Style::new().bg(pal::PANEL));
            f.render_widget(
                Line::from(vec![
                    Span::styled(" Asked: ", fg(pal::ACCENT)),
                    Span::styled(p, fg(pal::TEXT)),
                ]),
                ask_row,
            );
        }
        let longest = self
            .r
            .files
            .iter()
            .map(|f| f.path.chars().count())
            .max()
            .unwrap_or(0);
        let list_w = cells(longest)
            .saturating_add(10)
            .min(area.width / 3)
            .min(48);
        if area.width >= 90 && self.r.files.len() > 1 {
            let [list, main] =
                Layout::horizontal([Constraint::Length(list_w), Constraint::Min(1)]).areas(mid);
            self.file_list(f, list);
            self.list_area = list;
            self.diff_view(f, main);
        } else {
            self.list_area = Rect::default();
            self.diff_view(f, mid);
        }
        self.bottom_bar(f, bottom);
        if matches!(self.state, State::Help) {
            help(f, area);
        }
        if let State::Agent(scroll) = &mut self.state {
            let sections = brief::sections(&self.r);
            turn_box(f, area, &sections, scroll);
        }
        if let State::QuickOpen(qo) = &self.state {
            quick_open_box(f, area, qo);
        }
        if let State::Peek(peek) = &self.state {
            peek_box(f, area, peek);
        }
    }

    fn top_bar(&self, f: &mut Frame, area: Rect) {
        let c = self.r.counts();
        let name = self.repo.file_name().unwrap_or_default().to_string_lossy();
        let mut spans = vec![
            Span::styled(
                format!(" {name} "),
                Style::new().fg(pal::TEXT).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                if self.r.source.read_only() {
                    format!("{} · feedback only ", self.r.source.describe())
                } else {
                    String::new()
                },
                fg(pal::ACCENT),
            ),
            Span::styled(format!(" {} hunks", c.total), fg(pal::DIM)),
        ];
        spans.extend(super::render::stat_spans(self.r.line_stats()));
        for (n, label, col) in [
            (c.approve, "approved", pal::GREEN),
            (c.reject, "rejected", pal::RED),
            (c.comment, "commented", pal::AMBER),
            (c.ask, "asked", pal::VIOLET),
            (c.pending, "pending", pal::DIM),
        ] {
            if n > 0 {
                spans.push(Span::styled(format!(" · {n} {label}"), fg(col)));
            }
        }
        if let Some(reg) = REG.get().filter(|r| !r.warnings.is_empty()) {
            spans.push(Span::styled(
                format!(
                    " · {} highlight warning(s), see `verdict langs`",
                    reg.warnings.len()
                ),
                fg(pal::AMBER),
            ));
        }
        if let Some((tone, h)) = brief::headline(&self.r) {
            spans.push(Span::styled(format!(" · {h}"), fg(tone_color(tone))));
        }
        let unaddressed = self.r.linked.unaddressed.len();
        if unaddressed > 0 {
            spans.push(Span::styled(
                format!(" · {unaddressed} of your notes not addressed"),
                fg(pal::AMBER),
            ));
        }
        if let Some(s) = &self.r.session {
            spans.push(Span::styled(format!(" · session {s}"), fg(pal::ACCENT)));
        }
        if self.r.wants_commit() {
            spans.push(Span::styled(" · commit on submit (o)", fg(pal::GREEN)));
        }
        if !brief::sections(&self.r).is_empty() {
            spans.push(Span::styled(" · t: the turn", fg(pal::ACCENT)));
        }
        let submit = match (self.mode, self.r.will_send()) {
            (Mode::Hook, true) => " S send feedback ",
            (Mode::Hook, false) => " S let agent finish ",
            (Mode::Session, true) => " S send to agent ",
            (Mode::Session, false) | (Mode::Manual, _) => " S submit ",
        };
        f.buffer_mut().set_style(area, Style::new().bg(pal::PANEL));
        f.render_widget(Line::from(spans), area);
        f.render_widget(
            Line::from(Span::styled(
                submit,
                Style::new().fg(Color::Black).bg(pal::ACCENT),
            ))
            .right_aligned(),
            area,
        );
    }

    fn file_list(&mut self, f: &mut Frame, area: Rect) {
        let block = Block::new()
            .borders(Borders::RIGHT)
            .border_style(fg(pal::SEL));
        let inner = block.inner(area);
        f.render_widget(block, area);
        let cur = self.r.cur_file();
        let h = inner.height as usize;
        if let Some(c) = cur {
            if c < self.list_top {
                self.list_top = c;
            } else if h > 0 && c >= self.list_top + h {
                self.list_top = c + 1 - h;
            }
        }
        for (row, fi) in (self.list_top..self.r.files.len()).take(h).enumerate() {
            let file = &self.r.files[fi];
            let decided = file
                .hunks
                .iter()
                .filter(|h| h.decision != Decision::Pending)
                .count();
            let total = file.hunks.len();
            let prog_col = if file.hunks.iter().any(|h| h.decision == Decision::Reject) {
                pal::RED
            } else if decided == total {
                pal::GREEN
            } else {
                pal::DIM
            };
            let prog = format!(" {decided}/{total}");
            let room = (inner.width as usize).saturating_sub(4 + prog.chars().count());
            let ins = self.r.insight.get(fi);
            let (mark, mark_col) = match ins.and_then(|i| i.max()) {
                Some(s) => ("!", severity_color(s)),
                None => (" ", pal::DIM),
            };
            let path_col = if ins.is_some_and(|i| i.noise) {
                pal::DIM
            } else {
                pal::TEXT
            };
            let rect = Rect {
                y: inner.y.saturating_add(cells(row)),
                height: 1,
                ..inner
            };
            if cur == Some(fi) {
                f.buffer_mut().set_style(rect, Style::new().bg(pal::SEL));
            }
            f.render_widget(
                Line::from(vec![
                    Span::styled(mark, fg(mark_col).add_modifier(Modifier::BOLD)),
                    Span::styled(
                        format!("{} ", file.status.letter()),
                        fg(status_color(file.status)),
                    ),
                    Span::styled(truncate_left(&file.path, room), fg(path_col)),
                ]),
                rect,
            );
            f.render_widget(
                Line::from(Span::styled(prog, fg(prog_col))).right_aligned(),
                rect,
            );
        }
    }

    fn bottom_bar(&self, f: &mut Frame, area: Rect) {
        let [status, keys] =
            Layout::vertical([Constraint::Length(1), Constraint::Length(1)]).areas(area);
        f.buffer_mut().set_style(area, Style::new().bg(pal::PANEL));
        match &self.state {
            State::Input(inp) => {
                self.text_box(f, status, inp);
                let reasons = if inp.target.takes_reason() && !self.r.cfg.reasons.is_empty() {
                    " · Ctrl+R saved reasons"
                } else {
                    ""
                };
                f.render_widget(
                    hint(&format!(
                        " Enter save · Esc cancel · Alt+Enter newline · Ctrl+O open in $EDITOR{reasons}"
                    )),
                    keys,
                );
            }
            State::ConfirmQuit => {
                let what = if self.mode == Mode::Hook {
                    "let the agent finish"
                } else {
                    "quit"
                };
                let q = format!(" Discard your review and {what}? Nothing will be applied. (y/N)");
                f.render_widget(question(q, pal::AMBER), status);
            }
            State::ConfirmSubmit => {
                f.render_widget(question(self.submit_question(), pal::ACCENT), status);
            }
            State::Normal
            | State::Help
            | State::Agent(_)
            | State::QuickOpen(_)
            | State::Peek(_) => {
                f.render_widget(self.status_line(), status);
                f.render_widget(self.key_line(), keys);
            }
        }
    }

    /// The text box being typed in, after its prompt, with the cursor in it.
    fn text_box(&self, f: &mut Frame, area: Rect, inp: &Input) {
        let prompt = self.prompt(inp.target);
        let pw = cells(prompt.width()).saturating_add(1);
        // Newlines show as ↵; scroll sideways to keep the cursor in view. All of
        // it is measured in terminal cells, as wide characters take two.
        let shown: Vec<char> = inp
            .buf
            .iter()
            .map(|&c| if c == '\n' { '↵' } else { c })
            .collect();
        let cw = |c: &char| c.width().unwrap_or(0);
        let room = area.width.saturating_sub(pw + 1).max(1) as usize;
        let mut start = inp.cur;
        let mut before = 0;
        while start > 0 && before + cw(&shown[start - 1]) <= room {
            start -= 1;
            before += cw(&shown[start]);
        }
        let mut used = 0;
        let text: String = shown[start..]
            .iter()
            .take_while(|c| {
                used += cw(c);
                used <= room
            })
            .collect();
        f.render_widget(
            Line::from(vec![
                Span::styled(
                    format!(" {prompt}"),
                    Style::new().fg(pal::ACCENT).add_modifier(Modifier::BOLD),
                ),
                Span::styled(text, fg(pal::TEXT)),
            ]),
            area,
        );
        f.set_cursor_position(Position {
            x: area.x.saturating_add(pw).saturating_add(cells(before)),
            y: area.y,
        });
    }

    fn submit_question(&self) -> String {
        let what = match (self.mode, self.r.will_send()) {
            (Mode::Hook, true) => "apply it and send the feedback to the agent",
            (Mode::Hook, false) => "apply it and let the agent finish",
            (Mode::Session, true) => "apply it and send the feedback to the agent's session",
            (Mode::Session, false) | (Mode::Manual, _) => "apply it",
        };
        let what = if self.r.wants_commit() {
            format!("{what}, asking it to commit the work")
        } else {
            what.to_string()
        };
        let pending = self.r.counts().pending;
        let pending = if pending > 0 {
            format!(" ({pending} hunks still pending stay as they are)")
        } else {
            String::new()
        };
        format!(" Submit your review: {what}?{pending} (y/N)")
    }

    /// A message, else the general message to the agent, else how to write one.
    fn status_line(&self) -> Line<'static> {
        if let Some((msg, col)) = &self.flash {
            Line::from(Span::styled(format!(" {msg}"), fg(*col)))
        } else if self.r.rules.iter().any(|r| !r.trim().is_empty()) {
            let rules: Vec<&str> = self
                .r
                .rules
                .iter()
                .map(|r| r.trim())
                .filter(|r| !r.is_empty())
                .collect();
            Line::from(vec![
                Span::styled(
                    format!(" Rules for {} (! edits): ", self.r.cfg.rules_file),
                    fg(pal::VIOLET),
                ),
                Span::styled(rules.join(" · "), fg(pal::TEXT)),
            ])
        } else if !self.r.general.is_empty() {
            Line::from(vec![
                Span::styled(" Message to agent: ", fg(pal::ACCENT)),
                Span::styled(self.r.general.replace('\n', " ↵ "), fg(pal::TEXT)),
            ])
        } else {
            hint(" m: write a general message to the agent (optional)")
        }
    }

    /// The keys that work now: line mode's, or the usual ones.
    fn key_line(&self) -> Line<'static> {
        let Some(l) = self.r.lines else {
            return hint(
                " j/k move · Ctrl+P jump · d peek · e editor · a/r/c/w hunk · A/R/C file · x clear · v lines · f full · s split · t turn · ? help · S submit · q quit",
            );
        };
        let (a, b) = l.range();
        let what = self.r.files[l.fi].hunks[l.hi].lines_label(a, b);
        Line::from(vec![
            Span::styled(
                format!(" LINES {what} "),
                Style::new().fg(Color::Black).bg(pal::ACCENT),
            ),
            Span::styled(
                " j/k move · J/K extend · c/Enter comment · Esc done · a/r hunk",
                fg(pal::DIM),
            ),
        ])
    }

    fn prompt(&self, t: Target) -> String {
        match t {
            Target::General => "Message to the agent: ".into(),
            Target::Rules => format!("Rules for {}, one per line: ", self.r.cfg.rules_file),
            Target::File(fi) => match self.r.files[fi].file_mode {
                Some(Decision::Reject) => "Why reject the whole file? ".into(),
                _ => "Comment on the file: ".into(),
            },
            Target::Line(fi, hi, ci) => {
                let h = &self.r.files[fi].hunks[hi];
                let c = &h.comments[ci];
                format!("Comment on {}: ", h.lines_label(c.first, c.last))
            }
            Target::Hunk(fi, hi) => {
                let f = &self.r.files[fi];
                let n = if f.hunks.len() > 1 {
                    format!(" {}/{}", hi + 1, f.hunks.len())
                } else {
                    String::new()
                };
                match f.hunks[hi].decision {
                    Decision::Reject if f.file_mode == Some(Decision::Reject) => {
                        format!("Extra detail for hunk{n} (optional): ")
                    }
                    Decision::Reject => format!("Why reject hunk{n}? "),
                    Decision::Ask => format!("Question about hunk{n}: "),
                    _ => format!("Comment on hunk{n}: "),
                }
            }
        }
    }
}

fn hint(s: &str) -> Line<'static> {
    Line::from(Span::styled(s.to_owned(), fg(pal::DIM)))
}

fn question(q: String, col: Color) -> Line<'static> {
    Line::from(Span::styled(
        q,
        Style::new().fg(col).add_modifier(Modifier::BOLD),
    ))
}

/// `s` cut to its last `room` terminal cells, behind an ellipsis.
fn truncate_left(s: &str, room: usize) -> String {
    use unicode_truncate::UnicodeTruncateStr;
    if s.width() <= room {
        return s.to_owned();
    }
    let (tail, _) = s.unicode_truncate_start(room.saturating_sub(1));
    format!("…{tail}")
}

/// The turn summary in a scrollable box over the review.
fn turn_box(f: &mut Frame, area: Rect, sections: &[brief::Section], scroll: &mut u16) {
    let w = (area.width * 9 / 10).clamp(20.min(area.width), 110);
    let h = area.height.saturating_sub(4).max(3).min(area.height);
    let rect = Rect {
        x: area.x + (area.width - w) / 2,
        y: area.y + (area.height - h) / 2,
        width: w,
        height: h,
    };
    let mut lines: Vec<Line> = Vec::new();
    for (i, s) in sections.iter().enumerate() {
        if i > 0 {
            lines.push(Line::from(""));
        }
        lines.push(Line::from(Span::styled(
            s.title,
            Style::new().fg(pal::ACCENT).add_modifier(Modifier::BOLD),
        )));
        for (tone, l) in &s.lines {
            let text = if *tone == brief::Tone::Code {
                format!("  {l}")
            } else {
                l.clone()
            };
            lines.push(Line::from(Span::styled(text, fg(tone_color(*tone)))));
        }
    }
    if lines.is_empty() {
        lines.push(Line::from(Span::styled(
            "Nothing is known about this turn.",
            fg(pal::DIM),
        )));
    }
    let para = Paragraph::new(lines).wrap(Wrap { trim: false });
    // Keep the last screenful reachable, and no further. (Borders and padding take 4
    // columns and 2 rows.)
    let wrapped = para.line_count(w.saturating_sub(4).max(1));
    let max = cells(wrapped.saturating_sub(usize::from(h.saturating_sub(2))));
    *scroll = (*scroll).min(max);
    let more = if max > 0 { " · j/k scroll" } else { "" };
    f.render_widget(Clear, rect);
    f.render_widget(
        para.scroll((*scroll, 0)).block(
            Block::bordered()
                .title(format!(" The turn (t closes{more}) "))
                .border_style(fg(pal::ACCENT))
                .padding(Padding::horizontal(1))
                .style(Style::new().bg(pal::PANEL)),
        ),
        rect,
    );
}

fn help(f: &mut Frame, area: Rect) {
    // The shortcuts, then the text box's own keys.
    const TEXT_BOX: &[(&str, &str)] = &[
        ("", ""),
        ("In a text box:", ""),
        ("Enter / Esc", "save / cancel"),
        ("Alt+Enter, Ctrl+J", "new line"),
        ("Ctrl+O", "write it in $EDITOR instead"),
    ];
    let keys = HELP
        .iter()
        .filter(|r| r.on != Where::Gui)
        .map(|r| (r.keys, r.what))
        .chain(TEXT_BOX.iter().copied());
    let lines: Vec<Line> = keys
        .map(|(k, d)| {
            Line::from(vec![
                Span::styled(
                    format!(" {k:<20}"),
                    Style::new().fg(pal::ACCENT).add_modifier(Modifier::BOLD),
                ),
                Span::styled(d, fg(pal::TEXT)),
            ])
        })
        .collect();
    let w = 72.min(area.width);
    let h = cells(lines.len()).saturating_add(2).min(area.height);
    let rect = Rect {
        x: area.x + (area.width - w) / 2,
        y: area.y + (area.height - h) / 2,
        width: w,
        height: h,
    };
    f.render_widget(Clear, rect);
    f.render_widget(
        Paragraph::new(lines).wrap(Wrap { trim: false }).block(
            Block::bordered()
                .title(" verdict keys (any key closes) ")
                .border_style(fg(pal::ACCENT))
                .style(Style::new().bg(pal::PANEL)),
        ),
        rect,
    );
}

fn quick_open_box(f: &mut Frame, area: Rect, qo: &QuickOpen) {
    use crate::nav::QuickItem;
    let w = 74.min(area.width.saturating_sub(2)).max(24).min(area.width);
    let h = 18
        .min(area.height.saturating_sub(2))
        .max(8)
        .min(area.height);
    let rect = Rect {
        x: area.x + (area.width.saturating_sub(w)) / 2,
        y: area.y + (area.height.saturating_sub(h)) / 4,
        width: w,
        height: h,
    };
    f.render_widget(Clear, rect);
    let is_sym = qo.query.trim_start().starts_with('@');
    let title = if is_sym {
        " Quick Open: @symbol (↑↓ move · Enter jump · Esc close) "
    } else {
        " Quick Open: file or @symbol (↑↓ move · Enter jump · Esc close) "
    };
    let block = Block::bordered()
        .title(title)
        .border_style(fg(pal::ACCENT))
        .style(Style::new().bg(pal::PANEL));
    let inner = block.inner(rect);
    f.render_widget(block, rect);

    let [input_row, list_area] =
        Layout::vertical([Constraint::Length(1), Constraint::Min(1)]).areas(inner);
    f.render_widget(
        Line::from(vec![
            Span::styled(
                " > ",
                Style::new().fg(pal::ACCENT).add_modifier(Modifier::BOLD),
            ),
            Span::styled(&qo.query, fg(pal::TEXT)),
        ]),
        input_row,
    );
    f.set_cursor_position(Position {
        x: input_row
            .x
            .saturating_add(3)
            .saturating_add(cells(qo.query.width()))
            .min(input_row.right().saturating_sub(1)),
        y: input_row.y,
    });

    let filtered = crate::nav::filter_quick_items(&qo.items, &qo.query);
    if filtered.is_empty() {
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " No matching files or symbols in this diff.",
                fg(pal::DIM),
            ))),
            list_area,
        );
        return;
    }
    let visible_rows = list_area.height as usize;
    let sel = qo.selected.min(filtered.len() - 1);
    let start = sel.saturating_sub(visible_rows.saturating_sub(1));
    for (row, (item, _pos)) in filtered.iter().skip(start).take(visible_rows).enumerate() {
        let idx = start + row;
        let row_rect = Rect {
            y: list_area.y.saturating_add(cells(row)),
            height: 1,
            ..list_area
        };
        if idx == sel {
            f.buffer_mut()
                .set_style(row_rect, Style::new().bg(pal::SEL));
        }
        let max_w = row_rect.width.saturating_sub(2) as usize;
        let line = match item {
            QuickItem::File {
                path,
                added,
                removed,
                ..
            } => {
                let stats = format!(" +{added} -{removed}");
                let room = max_w.saturating_sub(stats.len());
                Line::from(vec![
                    Span::styled(format!(" {}", truncate_left(path, room)), fg(pal::TEXT)),
                    Span::styled(format!(" +{added}"), fg(pal::GREEN)),
                    Span::styled(format!(" -{removed}"), fg(pal::RED)),
                ])
            }
            QuickItem::Symbol {
                name,
                kind,
                path,
                line_no,
                ..
            } => {
                let loc = match line_no {
                    Some(n) => format!(" {path}:{n}"),
                    None => format!(" {path}"),
                };
                Line::from(vec![
                    Span::styled(format!(" {kind:<6} "), fg(pal::ACCENT)),
                    Span::styled(
                        name.as_str(),
                        Style::new().fg(pal::TEXT).add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        truncate_left(&loc, max_w.saturating_sub(name.len() + 9)),
                        fg(pal::DIM),
                    ),
                ])
            }
        };
        f.render_widget(line, row_rect);
    }
}

fn peek_box(f: &mut Frame, area: Rect, peek: &Peek) {
    match peek {
        Peek::Searching { symbol, .. } => {
            let w = 52.min(area.width.saturating_sub(2)).max(24).min(area.width);
            let h = 3.min(area.height);
            let rect = Rect {
                x: area.x + (area.width.saturating_sub(w)) / 2,
                y: area.y + (area.height.saturating_sub(h)) / 4,
                width: w,
                height: h,
            };
            f.render_widget(Clear, rect);
            f.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    format!(" searching for `{symbol}`…"),
                    fg(pal::DIM),
                )))
                .block(
                    Block::bordered()
                        .title(" Peek (Esc cancel) ")
                        .border_style(fg(pal::ACCENT))
                        .style(Style::new().bg(pal::PANEL)),
                ),
                rect,
            );
        }
        Peek::Pick {
            query,
            selected,
            candidates,
        } => {
            let w = 52.min(area.width.saturating_sub(2)).max(24).min(area.width);
            let h = 16
                .min(area.height.saturating_sub(2))
                .max(7)
                .min(area.height);
            let rect = Rect {
                x: area.x + (area.width.saturating_sub(w)) / 2,
                y: area.y + (area.height.saturating_sub(h)) / 4,
                width: w,
                height: h,
            };
            f.render_widget(Clear, rect);
            let block = Block::bordered()
                .title(" Peek symbol (Enter lookup · Esc close) ")
                .border_style(fg(pal::ACCENT))
                .style(Style::new().bg(pal::PANEL));
            let inner = block.inner(rect);
            f.render_widget(block, rect);
            let [input_row, list_area] =
                Layout::vertical([Constraint::Length(1), Constraint::Min(1)]).areas(inner);
            f.render_widget(
                Line::from(vec![
                    Span::styled(
                        " ? ",
                        Style::new().fg(pal::ACCENT).add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(query.as_str(), fg(pal::TEXT)),
                ]),
                input_row,
            );
            f.set_cursor_position(Position {
                x: input_row
                    .x
                    .saturating_add(3)
                    .saturating_add(cells(query.width()))
                    .min(input_row.right().saturating_sub(1)),
                y: input_row.y,
            });
            let filtered: Vec<&String> = candidates
                .iter()
                .filter(|c| crate::nav::fuzzy_score(c, query).is_some())
                .collect();
            let visible_rows = list_area.height as usize;
            let sel = if filtered.is_empty() {
                0
            } else {
                (*selected).min(filtered.len() - 1)
            };
            let start = sel.saturating_sub(visible_rows.saturating_sub(1));
            for (row, sym) in filtered.iter().skip(start).take(visible_rows).enumerate() {
                let row_rect = Rect {
                    y: list_area.y.saturating_add(cells(row)),
                    height: 1,
                    ..list_area
                };
                if start + row == sel {
                    f.buffer_mut()
                        .set_style(row_rect, Style::new().bg(pal::SEL));
                }
                f.render_widget(
                    Line::from(Span::styled(format!(" {sym}"), fg(pal::TEXT))),
                    row_rect,
                );
            }
        }
        Peek::View {
            tab,
            selected,
            result,
        } => {
            let w = (area.width * 9 / 10).clamp(40, 110).min(area.width);
            let h = (area.height * 4 / 5).clamp(10, 28).min(area.height);
            let rect = Rect {
                x: area.x + (area.width.saturating_sub(w)) / 2,
                y: area.y + (area.height.saturating_sub(h)) / 2,
                width: w,
                height: h,
            };
            f.render_widget(Clear, rect);
            let active = match tab {
                PeekTab::Definitions => format!(
                    " [Defs: {}]  Refs: {} ",
                    result.defs.len(),
                    result.refs.len()
                ),
                PeekTab::References => format!(
                    " Defs: {}  [Refs: {}] ",
                    result.defs.len(),
                    result.refs.len()
                ),
            };
            let title = format!(
                " Peek `{}`{active}(Tab switch · e editor · Enter open · Esc close) ",
                result.symbol
            );
            let block = Block::bordered()
                .title(title)
                .border_style(fg(pal::ACCENT))
                .style(Style::new().bg(pal::PANEL));
            let inner = block.inner(rect);
            f.render_widget(block, rect);

            let hits = match tab {
                PeekTab::Definitions => &result.defs,
                PeekTab::References => &result.refs,
            };
            if hits.is_empty() {
                f.render_widget(
                    Paragraph::new(Line::from(Span::styled(
                        format!(" No matches for `{}` in this tab.", result.symbol),
                        fg(pal::DIM),
                    ))),
                    inner,
                );
                return;
            }
            let sel = (*selected).min(hits.len() - 1);
            let [list_area, preview_area] =
                Layout::vertical([Constraint::Percentage(45), Constraint::Percentage(55)])
                    .areas(inner);

            let visible_rows = list_area.height as usize;
            let start = sel.saturating_sub(visible_rows.saturating_sub(1));
            for (row, hit) in hits.iter().skip(start).take(visible_rows).enumerate() {
                let row_rect = Rect {
                    y: list_area.y.saturating_add(cells(row)),
                    height: 1,
                    ..list_area
                };
                if start + row == sel {
                    f.buffer_mut()
                        .set_style(row_rect, Style::new().bg(pal::SEL));
                }
                let loc = format!(" {}:{} ", hit.path, hit.line);
                let tag = if hit.diff_loc.is_some() {
                    "[diff] "
                } else {
                    ""
                };
                f.render_widget(
                    Line::from(vec![
                        Span::styled(loc, fg(pal::ACCENT)),
                        Span::styled(tag, fg(pal::GREEN)),
                        Span::styled(hit.text.trim(), fg(pal::TEXT)),
                    ]),
                    row_rect,
                );
            }

            if let Some(hit) = hits.get(sel) {
                let preview_lines: Vec<Line> = hit
                    .snippet
                    .iter()
                    .map(|(lno, text)| {
                        let is_target = *lno == hit.line;
                        let style = if is_target {
                            Style::new()
                                .fg(pal::TEXT)
                                .bg(pal::SEL)
                                .add_modifier(Modifier::BOLD)
                        } else {
                            fg(pal::DIM)
                        };
                        Line::from(vec![
                            Span::styled(
                                format!("{lno:>5} │ "),
                                fg(if is_target { pal::ACCENT } else { pal::DIM }),
                            ),
                            Span::styled(text.as_str(), style),
                        ])
                    })
                    .collect();
                f.render_widget(
                    Paragraph::new(preview_lines).block(
                        Block::bordered()
                            .title(format!(" {}:{} ", hit.path, hit.line))
                            .border_style(fg(pal::DIM)),
                    ),
                    preview_area,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncate_keeps_the_tail() {
        assert_eq!(truncate_left("src/deep/file.rs", 8), "…file.rs");
        assert_eq!(truncate_left("a.rs", 8), "a.rs");
        // Wide (2-cell) characters are measured by cell width, not char count.
        assert_eq!(truncate_left("あいうえお", 7), "…うえお");
    }

    /// Wide characters: the end of the text, where you type, stays in view and the
    /// cursor sits right after the last character.
    #[test]
    fn text_box_keeps_wide_text_in_view() {
        use crate::git::Source;
        use crate::review::Review;
        use ratatui::Terminal;
        use ratatui::backend::{Backend, TestBackend};
        let dir = crate::testutil::temp_dir("tui-textbox");
        let mut r = Review::new(Vec::new(), false, Source::Worktree);
        let (drafts, _) = crate::draft::Drafts::open(&dir, &mut r);
        let buf: Vec<char> = format!("{}終", "あ".repeat(61)).chars().collect();
        let inp = Input {
            target: Target::General,
            cur: buf.len(),
            buf,
            reason: None,
        };
        let app = App {
            repo: dir,
            r,
            mode: Mode::Manual,
            state: State::Normal,
            scroll: 0,
            hscroll_left: 0,
            hscroll_right: 0,
            split_ratio: 0.5,
            flash: None,
            hl_rx: std::sync::mpsc::channel().1,
            result: None,
            quit: false,
            main_area: Rect::default(),
            list_area: Rect::default(),
            visible: Vec::new(),
            list_top: 0,
            drafts,
            rows_cache: Vec::new(),
            rows_key: None,
            line_drag: None,
        };
        let mut term = Terminal::new(TestBackend::new(60, 1)).unwrap();
        term.draw(|f| app.text_box(f, Rect::new(0, 0, 60, 1), &inp))
            .unwrap();
        let shown = term.backend().buffer().clone();
        let end = (0..60u16).find(|&x| shown[(x, 0)].symbol() == "終");
        let cursor = term.backend_mut().get_cursor_position().unwrap();
        assert!(end.is_some(), "last character not shown: {shown:?}");
        assert_eq!(cursor.x, end.unwrap() + 2);
    }
}
