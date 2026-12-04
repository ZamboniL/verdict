// SPDX-License-Identifier: GPL-3.0-or-later
//! The terminal interface's colors.

use crate::diff::{Decision, Kind};
use crate::git::Status;
use ratatui::style::{Color, Style};

pub(super) mod pal {
    use ratatui::style::Color;
    /// Top bar, file list, bottom bar.
    pub const PANEL: Color = Color::Rgb(0x1a, 0x1d, 0x23);
    /// A file's header row.
    pub const FILE: Color = Color::Rgb(0x22, 0x26, 0x2e);
    /// The selected row.
    pub const SEL: Color = Color::Rgb(0x2e, 0x3a, 0x5c);
    /// Body text.
    pub const TEXT: Color = Color::Rgb(0xd4, 0xd7, 0xdd);
    /// Secondary text.
    pub const DIM: Color = Color::Rgb(0x7a, 0x80, 0x8c);
    /// Background of an added line.
    pub const ADD_BG: Color = Color::Rgb(0x1d, 0x33, 0x26);
    /// Background of a removed line.
    pub const DEL_BG: Color = Color::Rgb(0x3a, 0x20, 0x24);
    /// The words that changed inside an added / removed line.
    pub const ADD_EMPH: Color = Color::Rgb(0x2c, 0x5c, 0x3c);
    /// The words that changed inside a removed line.
    pub const DEL_EMPH: Color = Color::Rgb(0x6e, 0x2e, 0x37);
    /// Lines picked for a comment.
    pub const PICKED: Color = Color::Rgb(0x34, 0x40, 0x6b);
    /// Behind each occurrence of the highlighted identifier.
    pub const IDENT: Color = Color::Rgb(0x2a, 0x45, 0x6b);
    /// The empty side of a split row.
    pub const EMPTY: Color = Color::Rgb(0x1c, 0x1e, 0x24);
    /// Approved hunks, added files, good news.
    pub const GREEN: Color = Color::Rgb(0x5f, 0xc2, 0x7e);
    /// Rejected hunks, deleted files, high-severity flags.
    pub const RED: Color = Color::Rgb(0xe0, 0x6c, 0x75);
    /// Edits and renames.
    pub const BLUE: Color = Color::Rgb(0x61, 0xaf, 0xef);
    /// Comments, modified files, medium-severity flags and warnings.
    pub const AMBER: Color = Color::Rgb(0xe5, 0xc0, 0x7b);
    /// Selection and focus.
    pub const ACCENT: Color = Color::Rgb(0x8f, 0xa8, 0xff);
    /// Questions.
    pub const VIOLET: Color = Color::Rgb(0xc6, 0x78, 0xdd);
    /// What the agent says about its own change.
    pub const TEAL: Color = Color::Rgb(0x56, 0xc8, 0xb8);
}

/// The color of a risk flag.
pub(super) fn severity_color(s: crate::risk::Severity) -> Color {
    match s {
        crate::risk::Severity::High => pal::RED,
        crate::risk::Severity::Medium => pal::AMBER,
        crate::risk::Severity::Low => pal::DIM,
    }
}

/// The color of a line of the turn summary.
pub(super) fn tone_color(t: crate::brief::Tone) -> Color {
    use crate::brief::Tone;
    match t {
        Tone::Text => pal::TEXT,
        Tone::Dim | Tone::Code => pal::DIM,
        Tone::Good => pal::GREEN,
        Tone::Warn => pal::AMBER,
        Tone::Bad => pal::RED,
    }
}

pub(super) fn decision_color(d: Decision) -> Color {
    match d {
        Decision::Pending => pal::DIM,
        Decision::Approve => pal::GREEN,
        Decision::Reject => pal::RED,
        Decision::Comment => pal::AMBER,
        Decision::Ask => pal::VIOLET,
    }
}

pub(super) fn decision_label(d: Decision) -> &'static str {
    match d {
        Decision::Pending => "pending",
        Decision::Approve => "approved",
        Decision::Reject => "rejected",
        Decision::Comment => "commented",
        Decision::Ask => "asked",
    }
}

pub(super) fn fg(c: Color) -> Style {
    Style::new().fg(c)
}

pub(super) fn status_color(s: Status) -> Color {
    match s {
        Status::Modified => pal::AMBER,
        Status::Deleted => pal::RED,
        Status::Untracked => pal::GREEN,
        Status::Renamed => pal::BLUE,
    }
}

/// The background of an added or removed line.
pub(super) fn line_bg(k: Kind) -> Option<Color> {
    match k {
        Kind::Ctx => None,
        Kind::Add => Some(pal::ADD_BG),
        Kind::Del => Some(pal::DEL_BG),
    }
}
