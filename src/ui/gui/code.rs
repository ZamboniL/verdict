// SPDX-License-Identifier: GPL-3.0-or-later
//! Painting diff rows: airy line numbers, subtle diff tints, and syntax
//! highlighting in unified and side-by-side layouts.

use super::hunk::HunkCtx;
use super::theme::{Palette, mono_light, tint};
use crate::diff::{self, DLine, Kind};
use crate::highlight::Span;
use eframe::egui::{
    self, Color32, FontId, Rect, Sense, Stroke, TextFormat, pos2, text::LayoutJob, vec2,
};

/// What a block of rows reports back.
#[derive(Default)]
pub(super) struct RowsOut {
    /// Clicked outside the line numbers.
    pub clicked: bool,
    /// Clicked a line number: that hunk line.
    pub line: Option<usize>,
}

/// Some rows of a hunk: `rows` index into `lines`, the same line twice in the unified
/// view, old and new side in the split view. `commented` flags lines with a comment.
pub(super) fn rows_ui(
    ui: &mut egui::Ui,
    lines: &[DLine],
    rows: &[diff::Pair],
    c: &HunkCtx,
    commented: &[bool],
) -> RowsOut {
    let (resp, rect, gutters) = if c.split {
        split_lines(ui, lines, rows, c, commented)
    } else {
        diff_lines(ui, lines, rows, c, commented)
    };
    let mut out = RowsOut::default();
    if !resp.clicked() {
        return out;
    }
    let Some(pos) = resp.interact_pointer_pos() else {
        return out;
    };
    let row = (((pos.y - rect.top()) / c.row_h) as usize).min(rows.len().saturating_sub(1));
    let (left, right) = rows.get(row).copied().unwrap_or_default();
    out.line = match gutters.iter().position(|g| g.contains(pos.x)) {
        Some(0) => left.or(right),
        Some(_) => right.or(left),
        None => None,
    }
    .filter(|&li| lines[li].is_code() && !c.gap);
    out.clicked = out.line.is_none();
    out
}

/// Unchanged lines shown between hunks in the full-file view.
pub(super) fn gap_ui(ui: &mut egui::Ui, lines: &[DLine], c: &HunkCtx) {
    if lines.is_empty() {
        return;
    }
    let pal = c.pal;
    egui::Frame::new()
        .fill(pal.gap)
        .stroke(Stroke::new(1.0, pal.border_soft))
        .corner_radius(7)
        .inner_margin(egui::Margin::same(1))
        .show(ui, |ui| {
            ui.set_width(c.content_w - 2.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add_space(4.0);
            egui::ScrollArea::horizontal()
                .id_salt(("gap_x", c.id_salt.0, c.id_salt.1))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    let rows: Vec<_> = (0..lines.len()).map(|i| (Some(i), Some(i))).collect();
                    rows_ui(ui, lines, &rows, c, &[]);
                });
            ui.add_space(4.0);
        });
}

/// The widest line, in characters, counting a tab as four.
pub(super) fn max_chars<'a>(lines: impl Iterator<Item = &'a DLine>) -> f32 {
    lines
        .map(|l| l.text.chars().count() + l.text.matches('\t').count() * 3)
        .max()
        .unwrap_or(0) as f32
}

/// The pointing hand and a hint over the line numbers, which pick lines.
fn gutter_hover(resp: egui::Response, gutters: &[egui::Rangef], gap: bool) -> egui::Response {
    let over = resp
        .hover_pos()
        .is_some_and(|p| !gap && gutters.iter().any(|g| g.contains(p.x)));
    if over {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("Click to comment on this line, Shift+click for a range")
    } else {
        resp.on_hover_cursor(egui::CursorIcon::Default)
    }
}

/// The background, line numbers, sign, code and markers of one line in `cell`.
fn paint_line(
    p: &mut egui::Painter,
    cell: Rect,
    nums: &[(f32, Option<usize>)],
    l: &DLine,
    li: usize,
    c: &HunkCtx,
    commented: &[bool],
) {
    let pal = c.pal;
    let num_w = nums.last().map_or(0.0, |n| n.0);
    let (gutter_bg, code_bg, num_col) = row_colors(l.kind, c.gap, pal);
    p.rect_filled(
        Rect::from_min_size(cell.min, vec2(num_w, c.row_h)),
        0,
        gutter_bg,
    );
    if let Some(bg) = code_bg {
        p.rect_filled(
            Rect::from_min_max(pos2(cell.left() + num_w, cell.top()), cell.max),
            0,
            bg,
        );
    }
    for &(x, no) in nums {
        p.text(
            pos2(cell.left() + x - 10.0, cell.center().y),
            egui::Align2::RIGHT_CENTER,
            no.map(|n| n.to_string()).unwrap_or_default(),
            mono_light(c.mono.size - 1.5),
            num_col,
        );
    }
    if c.gap {
        p.set_opacity(0.55);
    }
    let code_y = cell.center().y - c.mono.size * 0.62;
    paint_code(
        p,
        pos2(cell.left() + num_w + 10.0, code_y),
        c.char_w * 2.2,
        l,
        c,
    );
    p.set_opacity(1.0);
    if commented.get(li).copied().unwrap_or(false) {
        p.circle_filled(pos2(cell.left() + 8.0, cell.center().y), 3.0, pal.amber);
    }
    paint_pick(p, cell, c.is_picked(li), c.cursor == Some(li), pal);
}

/// Unified rows. Returns the response, the rect, and the x span of the line numbers.
fn diff_lines(
    ui: &mut egui::Ui,
    lines: &[DLine],
    rows: &[diff::Pair],
    c: &HunkCtx,
    commented: &[bool],
) -> (egui::Response, Rect, Vec<egui::Rangef>) {
    let num_w = c.digits as f32 * c.char_w + 18.0;
    let gutter = num_w * 2.0;
    let width =
        (gutter + 10.0 + c.char_w * 2.2 + c.widest * c.char_w + 24.0).max(ui.available_width());
    let (rect, resp) =
        ui.allocate_exact_size(vec2(width, c.row_h * rows.len() as f32), Sense::click());
    let gutters = vec![egui::Rangef::new(rect.left(), rect.left() + gutter)];
    let resp = gutter_hover(resp, &gutters, c.gap);
    if !ui.is_rect_visible(rect) {
        return (resp, rect, gutters);
    }
    let mut painter = ui.painter().clone();
    let clip = ui.clip_rect();
    for (i, &(li, _)) in rows.iter().enumerate() {
        let Some(li) = li else { continue };
        let l = &lines[li];
        let top = rect.top() + i as f32 * c.row_h;
        let row = Rect::from_min_size(pos2(rect.left(), top), vec2(width, c.row_h));
        if c.scroll_to_cursor && c.cursor == Some(li) {
            ui.scroll_to_rect(row.with_min_y(row.top() - c.pinned_h), None);
        }
        if !clip.intersects(row) {
            continue;
        }
        let nums = [(num_w, l.old_no), (gutter, l.new_no)];
        paint_line(&mut painter, row, &nums, l, li, c, commented);
    }
    (resp, rect, gutters)
}

/// Side-by-side rows: each half has its own line number, sign and code.
fn split_lines(
    ui: &mut egui::Ui,
    lines: &[DLine],
    pairs: &[diff::Pair],
    c: &HunkCtx,
    commented: &[bool],
) -> (egui::Response, Rect, Vec<egui::Rangef>) {
    let pal = c.pal;
    let num_w = c.digits as f32 * c.char_w + 16.0;
    let half = (num_w + 10.0 + c.char_w * 2.2 + c.widest * c.char_w + 20.0)
        .max(ui.available_width() / 2.0);
    let (rect, resp) = ui.allocate_exact_size(
        vec2(half * 2.0, c.row_h * pairs.len() as f32),
        Sense::click(),
    );
    let gutters = vec![
        egui::Rangef::new(rect.left(), rect.left() + num_w),
        egui::Rangef::new(rect.left() + half, rect.left() + half + num_w),
    ];
    let resp = gutter_hover(resp, &gutters, c.gap);
    if !ui.is_rect_visible(rect) {
        return (resp, rect, gutters);
    }
    let clip = ui.clip_rect();
    let painter = ui.painter().clone();
    for (i, &(left, right)) in pairs.iter().enumerate() {
        let top = rect.top() + i as f32 * c.row_h;
        if c.scroll_to_cursor && c.cursor.is_some() && [left, right].contains(&c.cursor) {
            let row = Rect::from_min_size(pos2(rect.left(), top), vec2(half * 2.0, c.row_h));
            ui.scroll_to_rect(row.with_min_y(top - c.pinned_h), None);
        }
        for (side, idx) in [(0.0, left), (1.0, right)] {
            let x0 = rect.left() + side * half;
            let cell = Rect::from_min_size(pos2(x0, top), vec2(half, c.row_h));
            if !clip.intersects(cell) {
                continue;
            }
            let Some(li) = idx else {
                painter.rect_filled(cell, 0, pal.empty);
                continue;
            };
            let l = &lines[li];
            let no = if side == 0.0 { l.old_no } else { l.new_no };
            let mut p = painter.with_clip_rect(cell.intersect(clip));
            paint_line(&mut p, cell, &[(num_w, no)], l, li, c, commented);
        }
    }
    let mid = rect.left() + half;
    painter.vline(mid, rect.y_range(), Stroke::new(1.0, pal.border));
    (resp, rect, gutters)
}

/// Gutter background, code background and line-number color for a row.
fn row_colors(k: Kind, gap: bool, pal: &Palette) -> (Color32, Option<Color32>, Color32) {
    if gap {
        return (pal.gap, Some(pal.gap), pal.faint);
    }
    match k {
        Kind::Ctx => (pal.gutter, None, pal.faint),
        Kind::Add => (
            pal.add_gutter,
            Some(pal.add_bg),
            tint(pal.add_gutter, pal.green, 0.58),
        ),
        Kind::Del => (
            pal.del_gutter,
            Some(pal.del_bg),
            tint(pal.del_gutter, pal.red, 0.58),
        ),
    }
}

/// Subtle shading over a picked line, and the line cursor's bar at its left edge.
fn paint_pick(p: &egui::Painter, row: Rect, picked: bool, cursor: bool, pal: &Palette) {
    if picked {
        let tint_col = if pal.is_light {
            Color32::from_rgba_unmultiplied(0x1d, 0x4e, 0xd8, 22)
        } else {
            Color32::from_rgba_unmultiplied(0x6c, 0xb4, 0xf5, 28)
        };
        p.rect_filled(row, 0, tint_col);
    }
    if cursor {
        p.rect_filled(
            Rect::from_min_size(row.min, vec2(3.0, row.height())),
            0,
            pal.blue,
        );
    }
}

/// How a highlighted span is drawn.
fn span_format(sp: &Span, font: &FontId, background: Color32) -> TextFormat {
    let color = Color32::from_rgb(sp.rgb[0], sp.rgb[1], sp.rgb[2]);
    TextFormat {
        font_id: font.clone(),
        color,
        background,
        italics: sp.italic,
        underline: if sp.underline {
            Stroke::new(1.0, color)
        } else {
            Stroke::NONE
        },
        ..Default::default()
    }
}

/// The +/- sign at `at`, then the highlighted code `code_dx` further right.
fn paint_code(painter: &egui::Painter, at: egui::Pos2, code_dx: f32, l: &DLine, c: &HunkCtx) {
    let pal = c.pal;
    let (sign, sign_col) = match l.kind {
        Kind::Ctx => (" ", pal.muted),
        Kind::Add => ("+", pal.green),
        Kind::Del => ("−", pal.red),
    };
    painter.text(at, egui::Align2::LEFT_TOP, sign, c.mono.clone(), sign_col);
    let spans = c.hl.and_then(|hl| match l.kind {
        Kind::Del => hl.old.get(l.old_no? - 1),
        _ => hl.new.get(l.new_no? - 1),
    });
    let [r, g, b, _] = pal.text.to_array();
    let plain = Span {
        rgb: [r, g, b],
        italic: false,
        underline: false,
        text: l.text.clone(),
    };
    let segs: Vec<(&str, &Span)> = match spans {
        Some(spans) if !spans.is_empty() => spans.iter().map(|s| (s.text.as_str(), s)).collect(),
        _ => vec![(plain.text.as_str(), &plain)],
    };
    let emph = match l.kind {
        Kind::Add => pal.add_emph,
        _ => pal.del_emph,
    };
    let mut job = LayoutJob::default();
    for (text, sp, inside) in diff::cut_emph(segs, &l.emph) {
        let bg = if inside { emph } else { Color32::TRANSPARENT };
        job.append(
            &text.replace('\t', "    "),
            0.0,
            span_format(sp, c.mono, bg),
        );
    }
    let galley = painter.layout_job(job);
    painter.galley(at + vec2(code_dx, 0.0), galley, pal.text);
}
