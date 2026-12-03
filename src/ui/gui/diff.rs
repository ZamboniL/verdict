// SPDX-License-Identifier: GPL-3.0-or-later
//! The airy All-Files diff canvas: centered reading measure in unified view
//! (expanding cleanly to full width in split view), editorial file chapter
//! headings with generous vertical separation, and flat hunks with zero double
//! card framing.

use super::code::{HScrollCmd, find_char_matches, gap_ui, max_chars};
use super::hunk::{CardNote, HunkCtx, fold_arrow, hunk_ui, pinned_hunk_header, pinned_ui};
use super::icons::{self, Icon};
use super::theme::{Palette, mono_light, mono_medium, sans_light, sans_semibold};
use super::widgets::{
    fit_end, fit_start, line_stats, measure_width, note_box_id, pill, reason_chips, split_path,
    text_link, text_width,
};
use super::{App, ExpandDir, ExpandedGap, Focus};
use crate::diff::{DLine, Decision, FileDiff, Kind};
use crate::followup::{Asked, Linked};
use crate::notes::{Note, Placed};
use crate::review::{LineSel, Review};
use crate::risk::{Flag, Insight};
use eframe::egui::{
    self, Align, FontId, Rect, RichText, Sense, Stroke, TextFormat, TextStyle, pos2,
    text::LayoutJob, vec2,
};
use std::collections::{HashMap, HashSet};

/// What was clicked in the diff, applied to the review once it's drawn.
#[derive(Default)]
struct Clicks {
    select: Option<(usize, usize)>,
    decision: Option<Decision>,
    clear: Option<(usize, usize)>,
    file_action: Option<(usize, Decision)>,
    fold: Option<usize>,
    full: Option<usize>,
    toggle_notes: Option<(usize, usize)>,
    toggle_hunk_note_hide: Option<(usize, usize)>,
    toggle_file_note_hide: Option<usize>,
    /// File, hunk, line, and whether to extend the current range (Shift+click or drag).
    line: Option<(usize, usize, usize, bool)>,
    remove_comment: Option<(usize, usize, usize)>,
    split_ratio: Option<f32>,
    expand_gap: Option<(usize, usize, ExpandDir)>,
    ruler_jump: Option<(usize, usize)>,
}

/// Measurements and review state shared by every file section.
struct View<'a> {
    pal: &'a Palette,
    mono: FontId,
    row_h: f32,
    char_w: f32,
    content_w: f32,
    split: bool,
    split_ratio: f32,
    wrap: bool,
    sync_scroll: bool,
    hscroll_cmd: Option<HScrollCmd>,
    sel: Option<(usize, usize)>,
    lines: Option<LineSel>,
    search_query: Option<&'a str>,
    active_match: Option<(usize, usize, usize)>,
    scroll_to_match: bool,
}

/// One file's context in the review.
struct FileSection<'a> {
    fi: usize,
    collapsed: bool,
    selected: bool,
    gaps: Option<&'a Vec<Vec<DLine>>>,
    expanded_gaps: &'a HashMap<(usize, usize), ExpandedGap>,
    insight: Option<&'a Insight>,
    prior: &'a [Asked],
    linked: &'a Linked,
    notes: &'a Placed,
    reasons: &'a [String],
    expanded_notes: &'a HashSet<(usize, usize)>,
    hidden_hunk_notes: &'a HashSet<(usize, usize)>,
    file_note_hidden: bool,
}

fn flag_note(f: &Flag, pal: &Palette) -> CardNote {
    let more = f.detail.lines().nth(1).is_some();
    CardNote {
        icon: Icon::Warning,
        color: pal.severity_color(f.severity()),
        text: f.head(),
        tip: more.then(|| f.detail.clone()),
    }
}

fn agent_note(n: &Note, reply: bool, pal: &Palette) -> CardNote {
    let mut text = format!("{}{}", if reply { "↳ " } else { "" }, n.headline());
    if !n.rationale.trim().is_empty() {
        text.push_str(" — ");
        text.push_str(&n.rationale.split_whitespace().collect::<Vec<_>>().join(" "));
    }
    let place = n.place();
    CardNote {
        icon: Icon::Message,
        color: pal.muted,
        text,
        tip: Some(if place.is_empty() {
            "What the agent wrote about this change (verdict note)".to_owned()
        } else {
            format!("What the agent wrote about {place} (verdict note)")
        }),
    }
}

fn prior_note(a: &Asked, pal: &Palette) -> CardNote {
    CardNote {
        icon: Icon::Again,
        color: pal.violet,
        text: format!("{}: {}", a.kind.label(), a.note),
        tip: Some("What you said in your last review of this session".into()),
    }
}

impl FileSection<'_> {
    fn hunk_notes(&self, hi: usize, pal: &Palette) -> Vec<CardNote> {
        let mut v: Vec<CardNote> = self
            .linked
            .on_hunk(self.fi, hi)
            .map(|i| prior_note(&self.prior[i], pal))
            .collect();
        let reply = !v.is_empty();
        v.extend(
            self.notes
                .on_hunk(self.fi, hi)
                .map(|n| agent_note(n, reply, pal)),
        );
        if let Some(ins) = self.insight {
            v.extend(ins.hunk_flags(hi).map(|f| flag_note(f, pal)));
        }
        v
    }

    fn file_notes(&self, pal: &Palette) -> Vec<CardNote> {
        let mut v = Vec::new();
        if let Some(s) = self.notes.summary_of(self.fi) {
            v.push(CardNote {
                icon: Icon::Message,
                color: pal.muted,
                text: s.to_owned(),
                tip: Some("What the agent says it changed in this file, and why".into()),
            });
        }
        if let Some(ins) = self.insight {
            if let Some(a) = &ins.author {
                v.push(CardNote {
                    icon: Icon::Link,
                    color: pal.muted,
                    text: format!("Written by sub-agent: {a}"),
                    tip: None,
                });
            }
            v.extend(ins.file_flags().map(|f| flag_note(f, pal)));
        }
        let before = v.len();
        v.extend(
            self.linked
                .on_file(self.fi)
                .map(|i| prior_note(&self.prior[i], pal)),
        );
        let reply = v.len() > before;
        v.extend(
            self.notes
                .on_file(self.fi)
                .map(|n| agent_note(n, reply, pal)),
        );
        v
    }
}

impl App {
    pub(super) fn diff_view(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        self.r.fit_layout(ui.available_width() >= 1360.0);
        if self.r.files.is_empty() {
            ui.centered_and_justified(|ui| {
                ui.label(
                    RichText::new("No changes to review.")
                        .font(sans_light(15.0))
                        .color(pal.muted),
                )
            });
            return;
        }
        let mono = TextStyle::Monospace.resolve(ui.style());
        let char_w = ui
            .painter()
            .layout_no_wrap("0".into(), mono.clone(), pal.text)
            .size()
            .x;
        let row_h = ui.text_style_height(&TextStyle::Monospace) + 7.5;
        let mut clicks = Clicks::default();

        // Collect in-diff search matches and render the search bar when open.
        let search_matches = if self.search.open && !self.search.query.is_empty() {
            collect_search_matches(&self.r.files, &self.search.query)
        } else {
            Vec::new()
        };
        if self.search.open {
            if !search_matches.is_empty() {
                self.search.current %= search_matches.len();
            } else {
                self.search.current = 0;
            }
            self.search_bar(ui, pal, search_matches.len());
            if self.search.jump
                && let Some(&(fi, hi, _)) = search_matches.get(self.search.current)
            {
                if self.r.collapsed.remove(&fi) {
                    self.r.touch_view();
                }
                self.r.select_quietly(fi, hi);
            }
        }
        let active_match = if self.search.open {
            search_matches.get(self.search.current).copied()
        } else {
            None
        };
        let scroll_to_match = std::mem::take(&mut self.search.jump);
        let search_query =
            (self.search.open && !self.search.query.is_empty()).then(|| self.search.query.clone());

        let sel_pair = self.r.sel_pair();
        let split_on = self.r.split;
        let split_ratio = self.split_ratio;
        let wrap = self.wrap;
        let sync_scroll = self.sync_scroll;
        let hscroll_cmd = self.hscroll_cmd.take();
        let line_sel = self.r.lines;

        // Reserve a slim 12px right-edge overview ruler when there is room.
        let show_ruler = ui.available_width() >= 520.0;
        let ruler_w = if show_ruler { 14.0 } else { 0.0 };
        let full_area = ui.available_rect_before_wrap();
        let scroll_rect = Rect::from_min_max(
            full_area.min,
            pos2(
                (full_area.right() - ruler_w).max(full_area.left() + 1.0),
                full_area.bottom(),
            ),
        );
        let mut scroll_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(scroll_rect)
                .layout(egui::Layout::top_down(Align::Min)),
        );

        egui::ScrollArea::vertical()
            .id_salt("diff_main_scroll")
            .auto_shrink(false)
            .show(&mut scroll_ui, |ui| {
                let avail = ui.available_width();
                // Airy centered reading measure in unified view; full width in split view.
                let gutter_pad = if avail >= 900.0 { 44.0 } else { 20.0 };
                let max_col = if split_on {
                    (avail - gutter_pad * 2.0).max(360.0)
                } else {
                    (avail - gutter_pad * 2.0).clamp(360.0, 1020.0)
                };
                let left_pad = ((avail - max_col) / 2.0).max(16.0);

                let view = View {
                    pal,
                    mono,
                    row_h,
                    char_w,
                    content_w: max_col,
                    split: split_on,
                    split_ratio,
                    wrap,
                    sync_scroll,
                    hscroll_cmd,
                    sel: sel_pair,
                    lines: line_sel,
                    search_query: search_query.as_deref(),
                    active_match,
                    scroll_to_match,
                };

                let Review {
                    files,
                    collapsed,
                    full,
                    insight,
                    prior,
                    linked,
                    cfg,
                    notes,
                    ..
                } = &mut self.r;
                let focus = &mut self.focus;
                let expanded_notes = &self.expanded_notes;
                let hidden_hunk_notes = &self.hidden_hunk_notes;
                let hidden_file_notes = &self.hidden_file_notes;
                let expanded_gaps = &self.expanded_gaps;

                ui.add_space(28.0);
                ui.horizontal(|ui| {
                    ui.add_space(left_pad);
                    ui.allocate_ui_with_layout(
                        vec2(max_col, 0.0),
                        egui::Layout::top_down(Align::Min),
                        |ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            for (fi, f) in files.iter_mut().enumerate() {
                                if fi > 0 {
                                    ui.add_space(42.0);
                                }
                                let sec = FileSection {
                                    fi,
                                    collapsed: collapsed.contains(&fi),
                                    selected: view.sel.map(|p| p.0) == Some(fi),
                                    gaps: full.get(&fi),
                                    expanded_gaps,
                                    insight: insight.get(fi),
                                    prior,
                                    linked,
                                    notes,
                                    reasons: &cfg.reasons,
                                    expanded_notes,
                                    hidden_hunk_notes,
                                    file_note_hidden: hidden_file_notes.contains(&fi),
                                };
                                file_section(ui, f, &sec, &view, focus, &mut clicks);
                            }
                            ui.add_space(56.0);
                        },
                    );
                });
            });

        if show_ruler {
            let ruler_rect =
                Rect::from_min_max(pos2(scroll_rect.right(), full_area.top()), full_area.max);
            let match_set: HashSet<(usize, usize)> =
                search_matches.iter().map(|&(fi, hi, _)| (fi, hi)).collect();
            if let Some(target) = diff_overview_ruler(
                ui,
                ruler_rect,
                &self.r.files,
                &self.r.collapsed,
                &match_set,
                pal,
            ) {
                clicks.ruler_jump = Some(target);
            }
        }

        self.apply(ui.ctx(), clicks);
    }

    /// Slim top bar for in-diff search (`Ctrl+F`).
    fn search_bar(&mut self, ui: &mut egui::Ui, pal: &Palette, match_count: usize) {
        let mut close = false;
        let mut step: isize = 0;
        egui::Frame::new()
            .fill(pal.sidebar)
            .inner_margin(egui::Margin::symmetric(18, 6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.label(
                        RichText::new("Find")
                            .font(sans_semibold(12.0))
                            .color(pal.muted),
                    );
                    let id = egui::Id::unique("diff_search_input");
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.search.query)
                            .id(id)
                            .hint_text("Search in diff…")
                            .desired_width(260.0)
                            .font(FontId::monospace(12.0)),
                    );
                    if self.search.focus_input {
                        resp.request_focus();
                        self.search.focus_input = false;
                    }
                    if resp.changed() {
                        self.search.current = 0;
                        self.search.jump = true;
                    }
                    if resp.has_focus() {
                        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            close = true;
                        } else if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            let back = ui.input(|i| i.modifiers.shift);
                            step = if back { -1 } else { 1 };
                        }
                    }

                    let count_text = if self.search.query.is_empty() {
                        String::new()
                    } else if match_count == 0 {
                        "No matches".into()
                    } else {
                        format!("{} / {match_count}", self.search.current + 1)
                    };
                    if !count_text.is_empty() {
                        let col = if match_count == 0 { pal.red } else { pal.muted };
                        ui.label(RichText::new(count_text).font(mono_light(11.5)).color(col));
                    }

                    if match_count > 0 {
                        if text_link(ui, "Prev", pal.muted, pal.text)
                            .on_hover_text("Previous match  (Shift+Enter)")
                            .clicked()
                        {
                            step = -1;
                        }
                        if text_link(ui, "Next", pal.muted, pal.text)
                            .on_hover_text("Next match  (Enter)")
                            .clicked()
                        {
                            step = 1;
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        if text_link(ui, "Close (Esc)", pal.faint, pal.text).clicked() {
                            close = true;
                        }
                    });
                });
            });
        let y = ui.cursor().top();
        ui.painter()
            .hline(ui.max_rect().x_range(), y, Stroke::new(1.0, pal.border));

        if close {
            self.search.open = false;
        } else if step != 0 && match_count > 0 {
            let len = match_count as isize;
            self.search.current = (self.search.current as isize + step).rem_euclid(len) as usize;
            self.search.jump = true;
        }
    }

    fn apply(&mut self, ctx: &egui::Context, c: Clicks) {
        if let Some(fi) = c.full {
            let e = self.r.toggle_full(fi);
            self.expanded_gaps.retain(|&(f2, _), _| f2 != fi);
            self.effect(e);
            super::code::clear_galley_cache(ctx);
        }
        if let Some((fi, gap_idx, dir)) = c.expand_gap
            && let Some(f) = self.r.files.get(fi)
        {
            const STEP: usize = 20;
            let total = f.gap_span(gap_idx).2;
            let entry = self.expanded_gaps.entry((fi, gap_idx)).or_default();
            let mut top_n = entry.top.len();
            let mut bot_n = entry.bottom.len();
            match dir {
                ExpandDir::Down => {
                    top_n = (top_n + STEP).min(total.saturating_sub(bot_n));
                }
                ExpandDir::Up => {
                    bot_n = (bot_n + STEP).min(total.saturating_sub(top_n));
                }
                ExpandDir::All => {
                    top_n = total;
                    bot_n = 0;
                }
            }
            if top_n + bot_n >= total {
                entry.top = f.gap_lines(gap_idx, 0, total);
                entry.bottom.clear();
            } else {
                entry.top = f.gap_lines(gap_idx, 0, top_n);
                entry.bottom = f.gap_lines(gap_idx, total - bot_n, bot_n);
            }
            super::code::clear_galley_cache(ctx);
        }
        if let Some((fi, hi)) = c.ruler_jump {
            if self.r.collapsed.remove(&fi) {
                self.r.touch_view();
            }
            self.r.select_quietly(fi, hi);
            self.focus.scroll_to_sel = true;
        }
        if let Some(fi) = c.fold {
            self.r.toggle_fold(fi);
        }
        if let Some(key) = c.toggle_notes
            && !self.expanded_notes.remove(&key)
        {
            self.expanded_notes.insert(key);
        }
        if let Some(key) = c.toggle_hunk_note_hide
            && !self.hidden_hunk_notes.remove(&key)
        {
            self.hidden_hunk_notes.insert(key);
        }
        if let Some(fi) = c.toggle_file_note_hide
            && !self.hidden_file_notes.remove(&fi)
        {
            self.hidden_file_notes.insert(fi);
        }
        if let Some((fi, d)) = c.file_action {
            if self.r.cur_file() != Some(fi) {
                self.r.select_quietly(fi, 0);
            }
            self.file_action(fi, d);
        }
        if let Some((fi, hi)) = c.select {
            self.r.select_quietly(fi, hi);
        }
        if let Some((fi, hi)) = c.clear {
            self.r.select_quietly(fi, hi);
            self.r.clear();
        }
        if let Some((fi, hi, li, extend)) = c.line {
            self.r.click_line(fi, hi, li, extend);
        }
        if let Some((fi, hi, ci)) = c.remove_comment {
            self.r.remove_comment(fi, hi, ci);
        }
        if let Some(d) = c.decision {
            self.set_decision(d);
        }
        if let Some(ratio) = c.split_ratio {
            self.split_ratio = ratio;
            self.split_ratio_dirty = true;
            ctx.request_repaint();
        }
        if self.split_ratio_dirty && !ctx.input(|i| i.pointer.any_down()) {
            self.split_ratio_dirty = false;
            if self.capture.is_none() {
                super::theme::save_split_ratio(self.split_ratio);
            }
        }
    }
}

/// One file chapter: editorial heading + bottom hairline, optional file note, and
/// generously spaced hunks underneath. Both the file header and each hunk header
/// pin cleanly to the top while scrolling so actions stay one click away.
fn file_section(
    ui: &mut egui::Ui,
    f: &mut FileDiff,
    sec: &FileSection,
    view: &View,
    focus: &mut Focus,
    clicks: &mut Clicks,
) {
    let pal = view.pal;
    let fi = sec.fi;
    let mut head_row = Rect::NOTHING;

    let head_resp = ui
        .vertical(|ui| {
            ui.set_width(view.content_w);
            ui.spacing_mut().item_spacing.y = 4.0;

            head_row = file_header_row(ui, f, sec, view, clicks);

            // Calm file-level notes (summary, sub-agent, file flags, prior review)
            let notes = sec.file_notes(pal);
            for n in &notes {
                ui.horizontal(|ui| {
                    ui.add_space(24.0);
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if n.icon != Icon::Message {
                        icons::label(ui, n.icon, n.color);
                    }
                    let r = ui.add(
                        egui::Label::new(RichText::new(&n.text).size(12.0).color(n.color))
                            .wrap()
                            .selectable(true),
                    );
                    if let Some(t) = &n.tip {
                        r.on_hover_text(RichText::new(t).monospace().size(11.5));
                    }
                });
            }

            ui.add_space(6.0);
            let y = ui.cursor().top();
            ui.painter()
                .hline(ui.max_rect().x_range(), y, Stroke::new(1.0, pal.border));
        })
        .response;

    if sec.selected && sec.collapsed && focus.scroll_to_sel {
        ui.scroll_to_rect(head_resp.rect, Some(Align::Min));
        focus.scroll_to_sel = false;
    }

    let top = ui.clip_rect().top();
    let will_pin_file = !sec.collapsed && head_row.top() < top + 14.0;
    let show_file_note = f.file_mode.is_some() && !sec.file_note_hidden;
    let fn_h_id = egui::Id::unique(("file_note_h", fi));
    let cached_fn_h = ui
        .ctx()
        .data(|d| d.get_temp::<f32>(fn_h_id))
        .unwrap_or(114.0);

    if let Some(mode) = f.file_mode
        && !sec.file_note_hidden
    {
        ui.add_space(12.0);
        if will_pin_file {
            ui.allocate_space(vec2(view.content_w, cached_fn_h));
        } else {
            let nr = file_note(
                ui,
                fi,
                f,
                mode,
                focus.take_file_note(fi),
                view,
                sec.reasons,
                clicks,
            );
            ui.ctx().data_mut(|d| d.insert_temp(fn_h_id, nr.height()));
        }
    }

    if sec.collapsed {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_space(24.0);
            ui.label(
                RichText::new(format!(
                    "{} hunk{} folded — click filename or press Space to expand.",
                    f.hunks.len(),
                    if f.hunks.len() == 1 { "" } else { "s" }
                ))
                .font(sans_light(12.0))
                .color(pal.faint),
            );
        });
        return;
    }

    let pinned_file_h = head_row.height()
        + 24.0
        + if show_file_note {
            cached_fn_h + 12.0
        } else {
            0.0
        };
    ui.add_space(16.0);
    file_hunks(ui, f, sec, view, pinned_file_h, focus, clicks);
    let sec_bottom = ui.cursor().top();

    // Pin the file heading (and its whole-file note composer when active) cleanly
    // at the top while this file's hunks scroll underneath.
    if will_pin_file && sec_bottom > top {
        let y = top.min(sec_bottom - pinned_file_h);
        let backdrop = Rect::from_x_y_ranges(ui.clip_rect().x_range(), y..=y + pinned_file_h);
        let at = Rect::from_x_y_ranges(head_row.x_range(), y..=y + pinned_file_h);
        let mut pui = pinned_ui(ui, at, ("pinned_file", fi));
        pui.interact(backdrop, pui.scope_id().with("bg"), Sense::click());
        let p = pui.painter().clone();
        p.rect_filled(backdrop, 0, pal.canvas);
        p.hline(at.x_range(), at.bottom(), Stroke::new(1.0, pal.border));
        pui.add_space(14.0);
        file_header_row(&mut pui, f, sec, view, clicks);
        if let Some(mode) = f.file_mode
            && !sec.file_note_hidden
        {
            pui.add_space(8.0);
            let nr = file_note(
                &mut pui,
                fi,
                f,
                mode,
                focus.take_file_note(fi),
                view,
                sec.reasons,
                clicks,
            );
            ui.ctx().data_mut(|d| d.insert_temp(fn_h_id, nr.height()));
        }
    }
}

/// The single-line file heading row (fold arrow, path, badges, stats, quiet file actions).
fn file_header_row(
    ui: &mut egui::Ui,
    f: &FileDiff,
    sec: &FileSection,
    view: &View,
    clicks: &mut Clicks,
) -> Rect {
    let pal = view.pal;
    let fi = sec.fi;
    ui.horizontal(|ui| {
        ui.set_width(view.content_w);
        ui.spacing_mut().item_spacing.x = 8.0;

        let arrow = fold_arrow(ui, sec.collapsed, pal);
        let mut path_clicked = false;
        // The quiet whole-file links go in first, from the right, so the path
        // and its badges get only the room they leave.
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            for (d, label, on, col, tip) in [
                (
                    Decision::Comment,
                    "Comment",
                    f.file_mode == Some(Decision::Comment),
                    pal.amber,
                    "Comment on the whole file  (Shift+C)",
                ),
                (
                    Decision::Reject,
                    "Reject",
                    f.all(Decision::Reject),
                    pal.red,
                    "Reject the whole file, with one reason  (Shift+R)",
                ),
                (
                    Decision::Approve,
                    "Approve file",
                    f.all(Decision::Approve),
                    pal.green,
                    "Approve the whole file  (Shift+A)",
                ),
            ] {
                let fg = if on { col } else { pal.faint };
                if text_link(ui, label, fg, col).on_hover_text(tip).clicked() {
                    clicks.file_action = Some((fi, d));
                }
            }
            if !f.binary {
                ui.label(RichText::new("·").size(12.0).color(pal.border));
                let is_full = sec.gaps.is_some();
                let label = if is_full { "Diff only" } else { "Full file" };
                let col = if is_full { pal.text } else { pal.faint };
                if text_link(ui, label, col, pal.text)
                    .on_hover_text("Show or hide unchanged code around the hunks  (f)")
                    .clicked()
                {
                    clicks.full = Some(fi);
                }
            }
            if let Some(mode) = f.file_mode
                && sec.file_note_hidden
            {
                let col = pal.decision_color(mode);
                let label = if f.note.trim().is_empty() {
                    "Add note"
                } else {
                    "Show note"
                };
                if text_link(ui, label, col, pal.text)
                    .on_hover_text("Expand the whole-file note box")
                    .clicked()
                {
                    clicks.toggle_file_note_hide = Some(fi);
                }
            }
            ui.add_space(8.0);

            // Left of the links: the path, shortened to leave room for its badges.
            ui.with_layout(egui::Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let badges = |ui: &mut egui::Ui| {
                    if let Some(from) = &f.old_path {
                        let font = mono_light(11.5);
                        let from_fit =
                            fit_start(from, FROM_MAX_W, text_width(ui.painter(), font.clone()));
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            icons::label(ui, Icon::From, pal.faint);
                            ui.label(RichText::new(from_fit).font(font).color(pal.faint));
                        })
                        .response
                        .on_hover_text(format!("Renamed from {from}"));
                    }

                    if let Some(ins) = sec.insight
                        && ins.noise
                    {
                        pill(ui, None, "generated", pal.faint, pal.subtle, pal.border)
                            .on_hover_text("Lockfile or generated file: z approves them all");
                    }

                    line_stats(ui, f.line_stats(), 12.0, pal);

                    if let Some(hl) = &f.hl {
                        ui.label(
                            RichText::new(&hl.lang)
                                .font(mono_light(11.0))
                                .color(pal.faint),
                        );
                    }

                    if let Some(ins) = sec.insight {
                        for (sev, n) in ins.tally() {
                            let tip: Vec<String> = ins
                                .flags
                                .iter()
                                .filter(|fl| fl.severity() == sev)
                                .map(|fl| fl.head())
                                .collect();
                            let col = pal.severity_color(sev);
                            let (bg, bd) = match sev {
                                crate::risk::Severity::High => (pal.red_bg, pal.red_bd),
                                crate::risk::Severity::Medium => (pal.amber_bg, pal.amber_bd),
                                crate::risk::Severity::Low => (pal.subtle, pal.border),
                            };
                            pill(ui, Some(Icon::Warning), &n.to_string(), col, bg, bd)
                                .on_hover_text(format!(
                                    "{} risk:\n{}",
                                    sev.label(),
                                    tip.join("\n")
                                ));
                        }
                    }
                };
                let room = ui.available_width() - measure_width(ui, badges) - 8.0;
                let (job, cut) = path_job(ui.painter(), &f.path, room, pal);
                let mut path = ui
                    .add(egui::Label::new(job).sense(Sense::click()))
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if cut {
                    path = path.on_hover_text(&f.path);
                }
                path_clicked = path.clicked();
                badges(ui);
            });
        });
        if arrow.clicked() || path_clicked {
            clicks.fold = Some(fi);
        }
    })
    .response
    .rect
}

/// Widest a rename's old path gets in a file heading before it's shortened.
const FROM_MAX_W: f32 = 240.0;

/// The heading's path in `room` points wide: whole if it fits, else with the
/// directory cut from the left (`…/nested/main.rs`), else the file name alone,
/// cut at the end. Also says whether anything was cut.
fn path_job(p: &egui::Painter, path: &str, room: f32, pal: &Palette) -> (LayoutJob, bool) {
    let dir_font = mono_light(14.0);
    let name_font = mono_medium(14.5);
    let (dir, name) = split_path(path);
    let dir_w = text_width(p, dir_font.clone());
    let name_w = text_width(p, name_font.clone());
    let name_room = room - dir_w(if dir.is_empty() { "" } else { "…/" });
    let (fit_dir, fit_name) = if dir_w(dir) + name_w(name) <= room {
        (dir.to_owned(), name.to_owned())
    } else if name_w(name) <= name_room {
        (fit_start(dir, room - name_w(name), &dir_w), name.to_owned())
    } else {
        (String::new(), fit_end(name, room, &name_w))
    };
    let cut = fit_dir != dir || fit_name != name;
    let (dir, name) = (fit_dir, fit_name);
    let mut job = LayoutJob::default();
    job.append(
        &dir,
        0.0,
        TextFormat {
            font_id: dir_font,
            color: pal.faint,
            ..Default::default()
        },
    );
    job.append(
        &name,
        0.0,
        TextFormat {
            font_id: name_font,
            color: pal.text,
            ..Default::default()
        },
    );
    (job, cut)
}

#[allow(clippy::too_many_arguments)]
fn file_note(
    ui: &mut egui::Ui,
    fi: usize,
    f: &mut FileDiff,
    mode: Decision,
    focus: bool,
    view: &View,
    reasons: &[String],
    clicks: &mut Clicks,
) -> Rect {
    let pal = view.pal;
    let (heading, hint, col, bd) = if mode == Decision::Reject {
        (
            "Whole-file rejection reason (covers all hunks)",
            "Why is the whole file rejected? Sent to the agent once, for all its hunks",
            pal.red,
            pal.red_bd,
        )
    } else {
        (
            "Comment on the whole file",
            "A comment on the whole file, sent to the agent",
            pal.amber,
            pal.amber_bd,
        )
    };
    egui::Frame::new()
        .fill(pal.subtle)
        .stroke(Stroke::new(1.0, bd))
        .corner_radius(7)
        .inner_margin(egui::Margin::symmetric(14, 11))
        .show(ui, |ui| {
            ui.set_width(view.content_w - 30.0);
            ui.spacing_mut().item_spacing.y = 7.0;
            ui.horizontal(|ui| {
                ui.label(RichText::new(heading).font(sans_semibold(12.0)).color(col));
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if text_link(ui, "Hide", pal.faint, pal.text)
                        .on_hover_text("Collapse this note box while reading")
                        .clicked()
                    {
                        clicks.toggle_file_note_hide = Some(fi);
                    }
                });
            });
            let id = egui::Id::unique(("file_note_edit", fi));
            let r = note_box_id(ui, id, &mut f.note, hint, pal.surface, pal.border, pal, 2);
            if focus {
                r.request_focus();
            }
            reason_chips(ui, reasons, &mut f.note, pal);
        })
        .response
        .rect
}

fn file_hunks(
    ui: &mut egui::Ui,
    f: &mut FileDiff,
    sec: &FileSection,
    view: &View,
    file_head_h: f32,
    focus: &mut Focus,
    clicks: &mut Clicks,
) {
    let fi = sec.fi;
    // Hunk headers stick directly below the pinned file header.
    let pin = ui.clip_rect().top() + file_head_h;
    let backdrop_x = ui.clip_rect().x_range();
    let total = f.hunks.len();
    let digits = f.old.len().max(f.new.len()).to_string().len().max(3);
    let file_reason = f.file_mode == Some(Decision::Reject);
    let gaps = sec.gaps;
    // Cache `widest` per file & full-file mode so we don't scan every character of
    // every unfolded file on every frame.
    let widest_id = egui::Id::unique(("verdict_widest", fi));
    let widest_key = (f.hunks.len(), gaps.is_some(), f.old.len(), f.new.len());
    let widest = ui
        .ctx()
        .data(|d| d.get_temp::<((usize, bool, usize, usize), f32)>(widest_id))
        .filter(|(k, _)| *k == widest_key)
        .map(|(_, w)| w)
        .unwrap_or_else(|| {
            let w = f
                .hunks
                .iter()
                .map(|h| max_chars(h.lines.iter()))
                .chain(gaps.into_iter().flatten().map(|g| max_chars(g.iter())))
                .fold(0.0, f32::max);
            ui.ctx()
                .data_mut(|d| d.insert_temp(widest_id, (widest_key, w)));
            w
        });
    let one_sided = f.is_one_sided();
    let gap_totals: Vec<usize> = if gaps.is_none() && !f.binary {
        (0..=f.hunks.len()).map(|i| f.gap_span(i).2).collect()
    } else {
        Vec::new()
    };
    let old_label = match &f.old_path {
        Some(from) => format!("Original · {from}"),
        None => "Original".into(),
    };
    let new_label = if f.old_path.is_some() {
        format!("Modified · {}", f.path)
    } else {
        "Modified".into()
    };
    let show_split_header = view.split && !one_sided && !f.binary && !f.hunks.is_empty();
    let FileDiff { hunks, hl, .. } = f;

    if show_split_header {
        super::code::split_pane_header(
            ui,
            view.content_w,
            digits,
            view.char_w,
            view.split_ratio,
            (&old_label, &new_label),
            view.pal,
        );
        ui.add_space(10.0);
    }

    let base_ctx = HunkCtx {
        pal: view.pal,
        hl: hl.as_ref(),
        selected: false,
        row_h: view.row_h,
        char_w: view.char_w,
        digits,
        widest,
        content_w: view.content_w,
        mono: &view.mono,
        label: None,
        file_reason,
        focus_note: false,
        split: view.split && !one_sided,
        split_ratio: view.split_ratio,
        wrap: view.wrap,
        sync_scroll: view.sync_scroll,
        hscroll_cmd: None,
        gap: true,
        picked: None,
        cursor: None,
        scroll_to_cursor: false,
        focus_comment: None,
        pinned_h: file_head_h,
        pin_y: pin,
        note_hidden: false,
        notes: Vec::new(),
        notes_expanded: false,
        reasons: sec.reasons,
        id_salt: (fi, 0),
        search_query: view.search_query,
        active_match: None,
        scroll_to_match: false,
    };

    for (hi, h) in hunks.iter_mut().enumerate() {
        if hi > 0 {
            ui.add_space(24.0);
        }
        if let Some(g) = gaps.and_then(|g| g.get(hi)) {
            let gap_ctx = HunkCtx {
                id_salt: (fi, 10_000 + hi),
                ..base_ctx.clone()
            };
            if let Some(ratio) = gap_ui(ui, g, &gap_ctx) {
                clicks.split_ratio = Some(ratio);
            }
            ui.add_space(12.0);
        } else if let Some(&gap_total) = gap_totals.get(hi)
            && gap_total > 0
        {
            expandable_gap_ui(
                ui,
                fi,
                hi,
                gap_total,
                hi > 0,
                true,
                sec.expanded_gaps.get(&(fi, hi)),
                &base_ctx,
                clicks,
            );
            ui.add_space(12.0);
        }
        let selected = view.sel == Some((fi, hi));
        let here = view.lines.filter(|l| (l.fi, l.hi) == (fi, hi));
        let scroll_to_cursor = here.is_some() && selected && focus.scroll_to_sel;
        let hunk_active_match = view
            .active_match
            .filter(|&(mf, mh, _)| (mf, mh) == (fi, hi))
            .map(|(_, _, ml)| ml);
        let focus_comment = match focus.line {
            Some((f2, h2, ci)) if (f2, h2) == (fi, hi) => {
                focus.line = None;
                Some(ci)
            }
            _ => None,
        };
        let label = if total > 1 {
            Some(format!("{}/{total}", hi + 1))
        } else {
            None
        };
        let ctx = HunkCtx {
            notes: sec.hunk_notes(hi, view.pal),
            notes_expanded: sec.expanded_notes.contains(&(fi, hi)),
            note_hidden: sec.hidden_hunk_notes.contains(&(fi, hi)),
            selected,
            label,
            focus_note: selected && std::mem::take(&mut focus.hunk_note),
            gap: false,
            picked: here.map(|l| l.range()),
            cursor: here.map(|l| l.cursor),
            scroll_to_cursor,
            focus_comment,
            id_salt: (fi, hi),
            hscroll_cmd: selected.then_some(view.hscroll_cmd).flatten(),
            active_match: hunk_active_match,
            scroll_to_match: view.scroll_to_match && hunk_active_match.is_some(),
            ..base_ctx.clone()
        };
        let out = hunk_ui(ui, h, ctx.clone());
        // Pin the hunk header (and its note composer when open) right below the
        // sticky file header while its code scrolls under it.
        if out.head.top() < pin + 8.0 && out.rect.bottom() > pin {
            let pinned = pinned_hunk_header(ui, h, &ctx, out.head, out.rect.bottom(), backdrop_x);
            if pinned.clicked || pinned.action.is_some() {
                clicks.select = Some((fi, hi));
            }
            if pinned.action.is_some() {
                clicks.decision = pinned.action;
            }
            if pinned.clear {
                clicks.clear = Some((fi, hi));
            }
            if pinned.toggle_note_hide {
                clicks.toggle_hunk_note_hide = Some((fi, hi));
            }
        }
        if scroll_to_cursor {
            focus.scroll_to_sel = false;
        }
        if out.clicked {
            clicks.select = Some((fi, hi));
        }
        if out.toggle_notes {
            clicks.toggle_notes = Some((fi, hi));
        }
        if out.toggle_note_hide {
            clicks.toggle_hunk_note_hide = Some((fi, hi));
        }
        if let Some((li, extend)) = out.line_click {
            clicks.line = Some((fi, hi, li, extend));
        }
        if let Some(ci) = out.remove_comment {
            clicks.remove_comment = Some((fi, hi, ci));
        }
        if let Some(ratio) = out.split_ratio {
            clicks.split_ratio = Some(ratio);
        }
        if out.clear {
            clicks.clear = Some((fi, hi));
        }
        if let Some(d) = out.action {
            clicks.select = Some((fi, hi));
            clicks.decision = Some(d);
        }
        if selected && focus.scroll_to_sel {
            let under_file = out.rect.with_min_y(out.rect.top() - file_head_h - 12.0);
            ui.scroll_to_rect(under_file, Some(Align::Min));
            focus.scroll_to_sel = false;
        }
    }
    if let Some(g) = gaps.and_then(|g| g.get(total)) {
        ui.add_space(12.0);
        let gap_ctx = HunkCtx {
            id_salt: (fi, 10_000 + total),
            ..base_ctx.clone()
        };
        if let Some(ratio) = gap_ui(ui, g, &gap_ctx) {
            clicks.split_ratio = Some(ratio);
        }
    } else if let Some(&gap_total) = gap_totals.get(total)
        && gap_total > 0
    {
        ui.add_space(12.0);
        expandable_gap_ui(
            ui,
            fi,
            total,
            gap_total,
            true,
            false,
            sec.expanded_gaps.get(&(fi, total)),
            &base_ctx,
            clicks,
        );
    }
}

/// Render incrementally revealed unchanged lines and an expansion fold bar for
/// any remaining hidden lines in gap `gap_idx`.
#[allow(clippy::too_many_arguments)]
fn expandable_gap_ui(
    ui: &mut egui::Ui,
    fi: usize,
    gap_idx: usize,
    gap_total: usize,
    has_above: bool,
    has_below: bool,
    expanded: Option<&ExpandedGap>,
    base_ctx: &HunkCtx,
    clicks: &mut Clicks,
) {
    let top_lines = expanded.map_or(&[][..], |e| e.top.as_slice());
    let bot_lines = expanded.map_or(&[][..], |e| e.bottom.as_slice());
    let remaining = gap_total.saturating_sub(top_lines.len() + bot_lines.len());

    if !top_lines.is_empty() {
        let gap_ctx = HunkCtx {
            id_salt: (fi, 20_000 + gap_idx * 2),
            ..base_ctx.clone()
        };
        if let Some(ratio) = gap_ui(ui, top_lines, &gap_ctx) {
            clicks.split_ratio = Some(ratio);
        }
        if remaining > 0 {
            ui.add_space(6.0);
        }
    }

    if remaining > 0 {
        let pal = base_ctx.pal;
        egui::Frame::new()
            .fill(pal.subtle)
            .stroke(Stroke::new(1.0, pal.border_soft))
            .corner_radius(5)
            .inner_margin(egui::Margin::symmetric(12, 4))
            .show(ui, |ui| {
                ui.set_width(base_ctx.content_w - 24.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    ui.label(
                        RichText::new(format!(
                            "{remaining} unchanged line{}",
                            if remaining == 1 { "" } else { "s" }
                        ))
                        .font(mono_light(11.0))
                        .color(pal.faint),
                    );
                    if remaining <= 20 {
                        if text_link(ui, &format!("Expand {remaining}"), pal.muted, pal.text)
                            .clicked()
                        {
                            clicks.expand_gap = Some((fi, gap_idx, ExpandDir::All));
                        }
                    } else {
                        if has_above
                            && text_link(ui, "↓ 20 down", pal.muted, pal.text)
                                .on_hover_text("Reveal 20 unchanged lines below the hunk above")
                                .clicked()
                        {
                            clicks.expand_gap = Some((fi, gap_idx, ExpandDir::Down));
                        }
                        if has_below
                            && text_link(ui, "↑ 20 up", pal.muted, pal.text)
                                .on_hover_text("Reveal 20 unchanged lines above the hunk below")
                                .clicked()
                        {
                            clicks.expand_gap = Some((fi, gap_idx, ExpandDir::Up));
                        }
                        if text_link(ui, &format!("Show all {remaining}"), pal.faint, pal.text)
                            .clicked()
                        {
                            clicks.expand_gap = Some((fi, gap_idx, ExpandDir::All));
                        }
                    }
                });
            });
        if !bot_lines.is_empty() {
            ui.add_space(6.0);
        }
    }

    if remaining > 0 && !bot_lines.is_empty() {
        let gap_ctx = HunkCtx {
            id_salt: (fi, 20_000 + gap_idx * 2 + 1),
            ..base_ctx.clone()
        };
        if let Some(ratio) = gap_ui(ui, bot_lines, &gap_ctx) {
            clicks.split_ratio = Some(ratio);
        }
    }
}

/// Collect `(fi, hi, li)` for every diff line matching `query` (case-insensitive).
fn collect_search_matches(files: &[FileDiff], query: &str) -> Vec<(usize, usize, usize)> {
    let mut out = Vec::new();
    if query.is_empty() {
        return out;
    }
    for (fi, f) in files.iter().enumerate() {
        for (hi, h) in f.hunks.iter().enumerate() {
            for (li, l) in h.lines.iter().enumerate() {
                if !find_char_matches(&l.text, query).is_empty() {
                    out.push((fi, hi, li));
                }
            }
        }
    }
    out
}

/// Slim vertical diff overview ruler on the right edge of the diff canvas:
/// green/red ticks for changes, amber ticks for comments or search matches.
/// Clicking jumps straight to that hunk.
fn diff_overview_ruler(
    ui: &mut egui::Ui,
    rect: Rect,
    files: &[FileDiff],
    collapsed: &HashSet<usize>,
    search_hunks: &HashSet<(usize, usize)>,
    pal: &Palette,
) -> Option<(usize, usize)> {
    if rect.height() < 24.0 || files.is_empty() {
        return None;
    }
    let resp = ui
        .interact(
            rect,
            ui.make_persistent_id("diff_overview_ruler"),
            Sense::click(),
        )
        .on_hover_text("Diff overview · Click to jump")
        .on_hover_cursor(egui::CursorIcon::PointingHand);

    // Build weighted spans per hunk so ticks match relative vertical position.
    let mut total_w = 0usize;
    let mut spans: Vec<(usize, usize, usize, usize, bool, bool, bool)> = Vec::new();
    for (fi, f) in files.iter().enumerate() {
        if collapsed.contains(&fi) {
            let start = total_w;
            total_w += 3;
            if !f.hunks.is_empty() {
                let has_add = f.line_stats().added > 0;
                let has_del = f.line_stats().removed > 0;
                let has_mark = f
                    .hunks
                    .iter()
                    .enumerate()
                    .any(|(hi, h)| !h.comments.is_empty() || search_hunks.contains(&(fi, hi)));
                spans.push((fi, 0, start, total_w, has_add, has_del, has_mark));
            }
            continue;
        }
        for (hi, h) in f.hunks.iter().enumerate() {
            let start = total_w;
            let weight = h.lines.len().max(2);
            total_w += weight;
            let has_add = h.lines.iter().any(|l| l.kind == Kind::Add);
            let has_del = h.lines.iter().any(|l| l.kind == Kind::Del);
            let has_mark = !h.comments.is_empty() || search_hunks.contains(&(fi, hi));
            spans.push((fi, hi, start, total_w, has_add, has_del, has_mark));
        }
    }
    if total_w == 0 {
        return None;
    }

    let p = ui.painter();
    p.vline(
        rect.left(),
        rect.y_range(),
        Stroke::new(1.0, pal.border_soft),
    );
    let h = rect.height();
    for &(fi, hi, start, end, has_add, has_del, has_mark) in &spans {
        let _ = (fi, hi);
        let y0 = rect.top() + (start as f32 / total_w as f32) * h;
        let y1 = (rect.top() + (end as f32 / total_w as f32) * h).max(y0 + 2.0);
        if has_del {
            let r = Rect::from_min_max(pos2(rect.left() + 2.0, y0), pos2(rect.left() + 6.0, y1));
            p.rect_filled(r, 1.0, pal.red);
        }
        if has_add {
            let r = Rect::from_min_max(pos2(rect.left() + 7.0, y0), pos2(rect.left() + 11.0, y1));
            p.rect_filled(r, 1.0, pal.green);
        }
        if has_mark {
            let ym = (y0 + y1) * 0.5;
            p.rect_filled(
                Rect::from_min_max(
                    pos2(rect.left() + 2.0, ym - 1.5),
                    pos2(rect.right() - 2.0, ym + 1.5),
                ),
                1.0,
                pal.amber,
            );
        }
    }

    if resp.clicked()
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let frac = ((pos.y - rect.top()) / h).clamp(0.0, 1.0);
        let target_w = (frac * total_w as f32) as usize;
        let hit = spans
            .iter()
            .find(|&&(_, _, s, e, ..)| target_w >= s && target_w < e)
            .or_else(|| spans.last());
        return hit.map(|&(fi, hi, ..)| (fi, hi));
    }
    None
}
