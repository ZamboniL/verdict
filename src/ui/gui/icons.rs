// SPDX-License-Identifier: GPL-3.0-or-later
//! Small line icons drawn with the painter, so they look the same on every system
//! and in any font. Each fits a 14×14 box around its center.

use eframe::egui::{self, Color32, Pos2, Rect, Shape, Stroke, vec2};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Icon {
    /// A speech bubble: a line comment.
    Bubble,
    /// A speech bubble with dots: what the agent said.
    Message,
    Trash,
    /// Read-only: you look, nothing changes.
    Eye,
    /// Linked to a sub-agent.
    Link,
    Warning,
    /// An arrow pointing left: where a renamed file came from.
    From,
    /// Lines with a bar beside them: picked lines.
    Lines,
    /// A circular arrow: what you said last time.
    Again,
    /// A checkmark: approve.
    Check,
    /// A gear: settings.
    Settings,
    /// A magnifying glass: search.
    Search,
    /// A cross: close modal or remove item.
    Close,
    /// Stacked rows: unified layout.
    Rows,
    /// Two side-by-side columns: split layout.
    Columns,
    /// Responsive frame: auto layout.
    AutoLayout,
    /// Crescent moon: Graphite dark theme.
    Moon,
    /// Sun with rays: Stone Light theme.
    Sun,
    /// Desktop display: System default theme.
    Monitor,
    /// Downward chevron: closed dropdown.
    ChevronDown,
    /// Upward chevron: open dropdown.
    ChevronUp,
}

/// Draw `icon` centered at `c`, in `color`.
pub(super) fn paint(p: &egui::Painter, c: Pos2, icon: Icon, color: Color32) {
    let s = Stroke::new(1.4, color);
    let at = |x: f32, y: f32| c + vec2(x, y);
    let line = |pts: &[(f32, f32)]| {
        p.add(Shape::line(pts.iter().map(|&(x, y)| at(x, y)).collect(), s));
    };
    let closed = |pts: &[(f32, f32)]| {
        p.add(Shape::closed_line(
            pts.iter().map(|&(x, y)| at(x, y)).collect(),
            s,
        ));
    };
    let rect = |x0: f32, y0: f32, x1: f32, y1: f32, r: f32| {
        p.rect_stroke(
            Rect::from_min_max(at(x0, y0), at(x1, y1)),
            r,
            s,
            egui::StrokeKind::Middle,
        );
    };
    let bubble = || {
        rect(-5.5, -5.0, 5.5, 2.5, 2.5);
        line(&[(-2.5, 2.5), (-3.5, 5.5), (0.5, 2.5)]);
    };
    match icon {
        Icon::Bubble => bubble(),
        Icon::Message => {
            bubble();
            for x in [-2.75, 0.0, 2.75] {
                p.circle_filled(at(x, -1.25), 0.9, color);
            }
        }
        Icon::Trash => {
            line(&[(-5.5, -3.5), (5.5, -3.5)]);
            line(&[(-1.75, -3.5), (-1.5, -5.5), (1.5, -5.5), (1.75, -3.5)]);
            line(&[(-4.0, -3.5), (-3.25, 5.5), (3.25, 5.5), (4.0, -3.5)]);
            line(&[(0.0, -1.0), (0.0, 3.0)]);
        }
        Icon::Eye => {
            let lens: Vec<(f32, f32)> = (0..=16)
                .map(|i| {
                    let t = i as f32 / 16.0 * std::f32::consts::TAU;
                    (6.0 * t.cos(), 3.75 * t.sin() * (1.0 - 0.25 * t.cos().abs()))
                })
                .collect();
            closed(&lens);
            p.circle_stroke(c, 1.75, s);
        }
        Icon::Link => {
            rect(-6.5, -2.5, 1.0, 2.5, 2.5);
            rect(-1.0, -2.5, 6.5, 2.5, 2.5);
        }
        Icon::Warning => {
            closed(&[(0.0, -5.5), (6.0, 5.0), (-6.0, 5.0)]);
            line(&[(0.0, -1.5), (0.0, 1.5)]);
            p.circle_filled(at(0.0, 3.3), 0.85, color);
        }
        Icon::From => {
            line(&[(5.5, 0.0), (-5.0, 0.0)]);
            line(&[(-1.5, -3.5), (-5.0, 0.0), (-1.5, 3.5)]);
        }
        Icon::Lines => {
            line(&[(-5.5, -5.0), (-5.5, 5.0)]);
            for y in [-3.5, 0.0, 3.5] {
                line(&[(-2.5, y), (5.5, y)]);
            }
        }
        Icon::Again => {
            let arc: Vec<(f32, f32)> = (0..=12)
                .map(|i| {
                    let t = (0.15 + 0.7 * i as f32 / 12.0) * std::f32::consts::TAU;
                    (5.0 * t.cos(), 5.0 * t.sin())
                })
                .collect();
            line(&arc);
            let (ex, ey) = arc[arc.len() - 1];
            line(&[(ex - 3.0, ey - 0.5), (ex, ey), (ex + 0.5, ey - 3.0)]);
        }
        Icon::Check => {
            line(&[(-4.2, 0.3), (-1.2, 3.3), (4.3, -3.2)]);
        }
        Icon::Settings => {
            p.circle_stroke(c, 2.2, s);
            p.circle_stroke(c, 4.6, s);
            for i in 0..6 {
                let a = i as f32 * std::f32::consts::TAU / 6.0;
                let (dx, dy) = (a.cos(), a.sin());
                line(&[(dx * 4.6, dy * 4.6), (dx * 6.3, dy * 6.3)]);
            }
        }
        Icon::Search => {
            p.circle_stroke(at(-1.2, -1.2), 4.0, s);
            line(&[(1.8, 1.8), (5.5, 5.5)]);
        }
        Icon::Close => {
            line(&[(-4.0, -4.0), (4.0, 4.0)]);
            line(&[(4.0, -4.0), (-4.0, 4.0)]);
        }
        Icon::Rows => {
            rect(-5.5, -5.0, 5.5, 5.0, 1.8);
            line(&[(-3.2, -1.8), (3.2, -1.8)]);
            line(&[(-3.2, 1.8), (3.2, 1.8)]);
        }
        Icon::Columns => {
            rect(-5.5, -5.0, 5.5, 5.0, 1.8);
            line(&[(0.0, -5.0), (0.0, 5.0)]);
        }
        Icon::AutoLayout => {
            rect(-5.5, -5.0, 5.5, 5.0, 1.8);
            line(&[(0.0, -5.0), (0.0, 5.0)]);
            line(&[(-3.5, 0.0), (-1.8, 0.0)]);
            line(&[(1.8, 0.0), (3.5, 0.0)]);
        }
        Icon::Moon => {
            // Exact circle-circle intersection for a smooth crescent moon:
            // outer circle at (0, 0) with radius R, inner cutout circle offset
            // toward top-right (-45 deg) by distance d with radius r.
            let big_r = 5.3_f32;
            let small_r = 4.3_f32;
            let d = 3.5_f32;
            let axis = -std::f32::consts::FRAC_PI_4;
            let a = (big_r * big_r - small_r * small_r + d * d) / (2.0 * d);
            let h = (big_r * big_r - a * a).max(0.0).sqrt();
            let alpha1 = h.atan2(a);
            let alpha2 = h.atan2(a - d);
            let cx = d * axis.cos();
            let cy = d * axis.sin();
            let mut pts = Vec::with_capacity(28);
            for i in 0..=16 {
                let t =
                    (axis + alpha1) + (i as f32 / 16.0) * (std::f32::consts::TAU - 2.0 * alpha1);
                pts.push((big_r * t.cos(), big_r * t.sin()));
            }
            for i in 1..10 {
                let t = (axis + std::f32::consts::TAU - alpha2)
                    - (i as f32 / 10.0) * (std::f32::consts::TAU - 2.0 * alpha2);
                pts.push((cx + small_r * t.cos(), cy + small_r * t.sin()));
            }
            closed(&pts);
        }
        Icon::Sun => {
            p.circle_stroke(c, 2.8, s);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let (dx, dy) = (a.cos(), a.sin());
                line(&[(dx * 4.5, dy * 4.5), (dx * 6.2, dy * 6.2)]);
            }
        }
        Icon::Monitor => {
            rect(-5.5, -4.5, 5.5, 2.5, 1.5);
            line(&[(0.0, 2.5), (0.0, 5.0)]);
            line(&[(-3.0, 5.0), (3.0, 5.0)]);
        }
        Icon::ChevronDown => {
            line(&[(-3.5, -1.5), (0.0, 2.0), (3.5, -1.5)]);
        }
        Icon::ChevronUp => {
            line(&[(-3.5, 1.5), (0.0, -2.0), (3.5, 1.5)]);
        }
    }
}

/// Allocate room for `icon` in the layout and draw it, a little smaller than a
/// button's. The response carries hover, for a tooltip.
pub(super) fn label(ui: &mut egui::Ui, icon: Icon, color: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(16.0, 16.0), egui::Sense::hover());
    if ui.is_rect_visible(rect) {
        paint(ui.painter(), rect.center(), icon, color);
    }
    resp
}
