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
    /// Play-and-bar: skip the review.
    Skip,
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
    /// Switch to the light palette.
    Sun,
    /// Switch to the dark palette.
    Moon,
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
        Icon::Skip => {
            closed(&[(-4.5, -4.5), (2.0, 0.0), (-4.5, 4.5)]);
            line(&[(4.5, -4.5), (4.5, 4.5)]);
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
        Icon::Sun => {
            p.circle_stroke(c, 2.8, s);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                let (ca, sa) = (a.cos(), a.sin());
                line(&[(ca * 4.5, sa * 4.5), (ca * 6.2, sa * 6.2)]);
            }
        }
        Icon::Moon => {
            // A crescent: the part of a disc a second, offset disc doesn't cover.
            // The outline runs along the outer circle's uncovered side, then back
            // along the inner circle's edge between the two points they cross.
            use std::f32::consts::{PI, TAU};
            let (big, small, (dx, dy)) = (5.6_f32, 4.6_f32, (3.0_f32, -2.6_f32));
            let d = dx.hypot(dy);
            let toward = dy.atan2(dx);
            let a = (d * d + big * big - small * small) / (2.0 * d);
            let outer_half = (a / big).acos();
            let inner_half = ((d - a) / small).acos();
            let mut pts: Vec<(f32, f32)> = (0..=24)
                .map(|i| {
                    let t = toward + outer_half + (TAU - 2.0 * outer_half) * i as f32 / 24.0;
                    (big * t.cos(), big * t.sin())
                })
                .collect();
            pts.extend((1..16).map(|i| {
                let t = toward + PI + inner_half - 2.0 * inner_half * i as f32 / 16.0;
                (dx + small * t.cos(), dy + small * t.sin())
            }));
            closed(&pts);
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
