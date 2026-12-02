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
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Bounded cache of shaped diff-line galleys, stored in `egui::Context` temp data
/// and cleared on reload, theme toggle, full-file toggle, or highlight arrival.
#[derive(Clone, Default)]
struct GalleyCache(Arc<Mutex<HashMap<GalleyKey, Arc<egui::Galley>>>>);

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct GalleyKey {
    /// Address of the `DLine` in the active `Review` (invalidated whenever `files`
    /// or `full` gaps are replaced).
    line_ptr: usize,
    kind: u8,
    has_hl: bool,
    theme_tag: u8,
    font_bits: u32,
}

const GALLEY_CACHE_MAX: usize = 4096;

fn galley_cache_id() -> egui::Id {
    egui::Id::unique("verdict_galley_cache")
}

/// Clear all cached diff-line galleys (call when files, highlights, gaps, or theme change).
pub(super) fn clear_galley_cache(ctx: &egui::Context) {
    let cache = ctx.data_mut(|d| d.get_temp::<GalleyCache>(galley_cache_id()));
    if let Some(GalleyCache(m)) = cache
        && let Ok(mut map) = m.lock()
    {
        map.clear();
    }
}

fn galley_cache(ctx: &egui::Context) -> GalleyCache {
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<GalleyCache>(galley_cache_id())
            .clone()
    })
}

/// Default, minimum, and maximum fraction of the code surface width given to the
/// left pane in split view.
pub(super) const SPLIT_RATIO_DEFAULT: f32 = 0.5;
const SPLIT_RATIO_MIN: f32 = 0.15;
const SPLIT_RATIO_MAX: f32 = 0.85;
/// Half-width of the pointer hit target centered on the split divider line.
const DIVIDER_GRAB_HALF: f32 = 4.0;

/// What a block of rows reports back.
#[derive(Default)]
pub(super) struct RowsOut {
    /// Clicked outside the line numbers.
    pub clicked: bool,
    /// Clicked a line number: that hunk line.
    pub line: Option<usize>,
    /// Dragged or double-clicked the split-view divider to a new left-pane ratio.
    pub split_ratio: Option<f32>,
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
    let (resp, rect, gutters, split_ratio) = if c.split {
        split_lines(ui, lines, rows, c, commented)
    } else {
        let (resp, rect, gutters) = diff_lines(ui, lines, rows, c, commented);
        (resp, rect, gutters, None)
    };
    let mut out = RowsOut {
        split_ratio,
        ..Default::default()
    };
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
pub(super) fn gap_ui(ui: &mut egui::Ui, lines: &[DLine], c: &HunkCtx) -> Option<f32> {
    if lines.is_empty() {
        return None;
    }
    let pal = c.pal;
    let mut split_ratio = None;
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
                    split_ratio = rows_ui(ui, lines, &rows, c, &[]).split_ratio;
                });
            ui.add_space(4.0);
        });
    split_ratio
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
#[allow(clippy::too_many_arguments)]
fn paint_line(
    p: &mut egui::Painter,
    cell: Rect,
    nums: &[(f32, Option<usize>)],
    l: &DLine,
    li: usize,
    c: &HunkCtx,
    commented: &[bool],
    cache: &GalleyCache,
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
    let num_font = mono_light(c.mono.size - 1.5);
    for &(x, no) in nums {
        if let Some(n) = no {
            p.text(
                pos2(cell.left() + x - 10.0, cell.center().y),
                egui::Align2::RIGHT_CENTER,
                n.to_string(),
                num_font.clone(),
                num_col,
            );
        }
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
        cache,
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
    if c.scroll_to_cursor
        && let Some(cur) = c.cursor
        && let Some(i) = rows.iter().position(|&(li, _)| li == Some(cur))
    {
        let top = rect.top() + i as f32 * c.row_h;
        let row = Rect::from_min_size(pos2(rect.left(), top), vec2(width, c.row_h));
        ui.scroll_to_rect(row.with_min_y(row.top() - c.pinned_h), None);
    }
    let first = ((clip.top() - rect.top()) / c.row_h).floor().max(0.0) as usize;
    let last = (((clip.bottom() - rect.top()) / c.row_h).ceil().max(0.0) as usize).min(rows.len());
    let cache = galley_cache(ui.ctx());
    for (i, &(li, _)) in rows.iter().enumerate().take(last).skip(first) {
        let Some(li) = li else { continue };
        let l = &lines[li];
        let top = rect.top() + i as f32 * c.row_h;
        let row = Rect::from_min_size(pos2(rect.left(), top), vec2(width, c.row_h));
        let nums = [(num_w, l.old_no), (gutter, l.new_no)];
        paint_line(&mut painter, row, &nums, l, li, c, commented, &cache);
    }
    (resp, rect, gutters)
}

/// Compute `(left_w, right_w)` for a split diff block inside a `view_w`-wide
/// code surface, keeping both gutters visible and letting the right pane grow
/// to `content_needed` so long lines stay reachable by horizontal scrolling.
fn split_widths(view_w: f32, num_w: f32, content_needed: f32, ratio: f32) -> (f32, f32) {
    let view_w = view_w.max(1.0);
    let min_side = (num_w + 24.0).min(view_w * 0.45);
    let max_left = (view_w - min_side).max(min_side);
    let clamped = ratio.clamp(SPLIT_RATIO_MIN, SPLIT_RATIO_MAX);
    let left_w = (view_w * clamped).clamp(min_side, max_left).round();
    let right_w = (view_w - left_w).max(content_needed);
    (left_w, right_w)
}

/// Side-by-side rows: each half has its own line number, sign and code, with a
/// draggable divider between them.
fn split_lines(
    ui: &mut egui::Ui,
    lines: &[DLine],
    pairs: &[diff::Pair],
    c: &HunkCtx,
    commented: &[bool],
) -> (egui::Response, Rect, Vec<egui::Rangef>, Option<f32>) {
    let pal = c.pal;
    let num_w = c.digits as f32 * c.char_w + 16.0;
    let content_needed = num_w + 10.0 + c.char_w * 2.2 + c.widest * c.char_w + 20.0;
    let view_w = (c.content_w - 2.0).max(ui.available_width()).max(1.0);
    let (left_w, right_w) = split_widths(view_w, num_w, content_needed, c.split_ratio);
    let total_w = left_w + right_w;
    let (rect, resp) =
        ui.allocate_exact_size(vec2(total_w, c.row_h * pairs.len() as f32), Sense::click());
    let gutters = vec![
        egui::Rangef::new(rect.left(), rect.left() + num_w),
        egui::Rangef::new(rect.left() + left_w, rect.left() + left_w + num_w),
    ];
    let mid = rect.left() + left_w;
    let divider_rect = Rect::from_x_y_ranges(
        (mid - DIVIDER_GRAB_HALF)..=(mid + DIVIDER_GRAB_HALF),
        rect.y_range(),
    );
    let divider_id = ui.make_persistent_id((
        "split_divider",
        c.id_salt.0,
        c.id_salt.1,
        pairs.first().copied(),
    ));
    let divider_resp = ui
        .interact(divider_rect, divider_id, Sense::click_and_drag())
        .on_hover_text("Drag to resize · Double-click to reset");
    let divider_active = divider_resp.hovered() || divider_resp.dragged();
    if divider_active {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    let new_ratio = if divider_resp.double_clicked() {
        Some(SPLIT_RATIO_DEFAULT)
    } else if divider_resp.dragged() {
        divider_resp
            .interact_pointer_pos()
            .map(|pos| ((pos.x - rect.left()) / view_w).clamp(SPLIT_RATIO_MIN, SPLIT_RATIO_MAX))
    } else {
        None
    };
    let resp = if divider_active {
        resp
    } else {
        gutter_hover(resp, &gutters, c.gap)
    };
    if !ui.is_rect_visible(rect) {
        return (resp, rect, gutters, new_ratio);
    }
    let clip = ui.clip_rect();
    let painter = ui.painter().clone();
    if c.scroll_to_cursor
        && let Some(cur) = c.cursor
        && let Some(i) = pairs
            .iter()
            .position(|&(left, right)| left == Some(cur) || right == Some(cur))
    {
        let top = rect.top() + i as f32 * c.row_h;
        let row = Rect::from_min_size(pos2(rect.left(), top), vec2(total_w, c.row_h));
        ui.scroll_to_rect(row.with_min_y(top - c.pinned_h), None);
    }
    let first = ((clip.top() - rect.top()) / c.row_h).floor().max(0.0) as usize;
    let last = (((clip.bottom() - rect.top()) / c.row_h).ceil().max(0.0) as usize).min(pairs.len());
    let cache = galley_cache(ui.ctx());
    for (i, &(left, right)) in pairs.iter().enumerate().take(last).skip(first) {
        let top = rect.top() + i as f32 * c.row_h;
        for (is_right, x0, w, idx) in [
            (false, rect.left(), left_w, left),
            (true, rect.left() + left_w, right_w, right),
        ] {
            let cell = Rect::from_min_size(pos2(x0, top), vec2(w, c.row_h));
            if !clip.intersects(cell) {
                continue;
            }
            let Some(li) = idx else {
                painter.rect_filled(cell, 0, pal.empty);
                continue;
            };
            let l = &lines[li];
            let no = if is_right { l.new_no } else { l.old_no };
            let mut p = painter.with_clip_rect(cell.intersect(clip));
            paint_line(&mut p, cell, &[(num_w, no)], l, li, c, commented, &cache);
        }
    }
    let divider_stroke = if divider_resp.dragged() {
        Stroke::new(2.0, pal.blue)
    } else if divider_resp.hovered() {
        Stroke::new(2.0, pal.muted)
    } else {
        Stroke::new(1.0, pal.border)
    };
    painter.vline(mid, rect.y_range(), divider_stroke);
    (resp, rect, gutters, new_ratio)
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
fn paint_code(
    painter: &egui::Painter,
    at: egui::Pos2,
    code_dx: f32,
    l: &DLine,
    c: &HunkCtx,
    cache: &GalleyCache,
) {
    let pal = c.pal;
    let (sign, sign_col) = match l.kind {
        Kind::Ctx => (" ", pal.muted),
        Kind::Add => ("+", pal.green),
        Kind::Del => ("−", pal.red),
    };
    painter.text(at, egui::Align2::LEFT_TOP, sign, c.mono.clone(), sign_col);
    let key = GalleyKey {
        line_ptr: std::ptr::from_ref(l) as usize,
        kind: l.kind as u8,
        has_hl: c.hl.is_some(),
        theme_tag: pal.canvas.r(),
        font_bits: c.mono.size.to_bits(),
    };
    if let Ok(map) = cache.0.lock()
        && let Some(galley) = map.get(&key)
    {
        painter.galley(at + vec2(code_dx, 0.0), galley.clone(), pal.text);
        return;
    }
    let spans = c.hl.and_then(|hl| match l.kind {
        Kind::Del => hl.old.get(l.old_no? - 1),
        _ => hl.new.get(l.new_no? - 1),
    });
    let [r, g, b, _] = pal.text.to_array();
    let plain;
    let segs: Vec<(&str, &Span)> = match spans {
        Some(spans) if !spans.is_empty() => spans.iter().map(|s| (s.text.as_str(), s)).collect(),
        _ => {
            plain = Span {
                rgb: [r, g, b],
                italic: false,
                underline: false,
                text: String::new(),
            };
            vec![(l.text.as_str(), &plain)]
        }
    };
    let emph = match l.kind {
        Kind::Add => pal.add_emph,
        _ => pal.del_emph,
    };
    let mut job = LayoutJob::default();
    for (text, sp, inside) in diff::cut_emph(segs, &l.emph) {
        let bg = if inside { emph } else { Color32::TRANSPARENT };
        let expanded: Cow<'_, str> = if text.as_bytes().contains(&b'\t') {
            Cow::Owned(text.replace('\t', "    "))
        } else {
            Cow::Borrowed(text)
        };
        job.append(&expanded, 0.0, span_format(sp, c.mono, bg));
    }
    let galley = painter.layout_job(job);
    if let Ok(mut map) = cache.0.lock() {
        if map.len() >= GALLEY_CACHE_MAX {
            map.clear();
        }
        map.insert(key, galley.clone());
    }
    painter.galley(at + vec2(code_dx, 0.0), galley, pal.text);
}

#[cfg(test)]
mod tests {
    use super::{SPLIT_RATIO_DEFAULT, SPLIT_RATIO_MAX, SPLIT_RATIO_MIN, split_widths};

    #[test]
    fn split_widths_centers_at_default_ratio() {
        assert_eq!(
            split_widths(1000.0, 40.0, 400.0, SPLIT_RATIO_DEFAULT),
            (500.0, 500.0)
        );
    }

    #[test]
    fn split_widths_moves_divider_and_preserves_right_scroll_room() {
        assert_eq!(split_widths(1000.0, 40.0, 700.0, 0.5), (500.0, 700.0));
        assert_eq!(split_widths(1000.0, 40.0, 700.0, 0.25), (250.0, 750.0));
        assert_eq!(split_widths(1000.0, 40.0, 700.0, 0.8), (800.0, 700.0));
    }

    #[test]
    fn split_widths_clamps_ratio_and_keeps_gutters_visible() {
        let (left_lo, right_lo) = split_widths(1000.0, 40.0, 400.0, 0.0);
        assert_eq!(left_lo, (1000.0 * SPLIT_RATIO_MIN).round());
        assert_eq!(right_lo, 1000.0 - left_lo);

        let (left_hi, right_hi) = split_widths(1000.0, 40.0, 400.0, 1.0);
        assert_eq!(left_hi, (1000.0 * SPLIT_RATIO_MAX).round());
        assert_eq!(right_hi, 400.0);

        let (left_narrow, _) = split_widths(100.0, 40.0, 200.0, 0.0);
        assert!(left_narrow >= 45.0);
    }
}
