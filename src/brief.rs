// SPDX-License-Identifier: GPL-3.0-or-later
//! The turn at a glance, for both interfaces: what was asked, whether the agent
//! checked its work, the reviewer's own checks, earlier feedback it didn't
//! address, and what it said. Built as plain sections so the window and the
//! terminal show the same thing.

use crate::checks::State;
use crate::review::Review;
use crate::turn::Verify;

/// How a line should look.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Text,
    Dim,
    Good,
    Warn,
    Bad,
    /// Code or command output, in a monospace font where there is one.
    Code,
}

/// One section of the turn panel: a title and its lines, each with a tone.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub title: &'static str,
    pub lines: Vec<(Tone, String)>,
}

/// The status in one short phrase, for the top bar: the most important warning,
/// else the best news. `None` when nothing's known.
pub fn headline(r: &Review) -> Option<(Tone, String)> {
    let failed = r.checks.failed().count();
    if failed > 0 {
        return Some((Tone::Bad, format!("{failed} check(s) failed")));
    }
    let verify = r.turn.as_ref().map(|t| t.verify());
    match &verify {
        Some(v @ Verify::Failing(_)) => return Some((Tone::Bad, v.short())),
        Some(v @ (Verify::Stale(_) | Verify::Nothing)) => return Some((Tone::Warn, v.short())),
        _ => {}
    }
    if r.checks.running() {
        return Some((Tone::Dim, "checks running…".into()));
    }
    if !r.checks.list.is_empty() {
        return Some((Tone::Good, "checks passed".into()));
    }
    match verify {
        Some(v @ Verify::Passed { tests: true, .. }) => Some((Tone::Good, v.short())),
        Some(v @ Verify::Passed { .. }) => Some((Tone::Warn, v.short())),
        _ => None,
    }
}

/// The prompt on one line, cut to `max` characters.
#[cfg_attr(not(feature = "tui"), allow(dead_code))]
pub fn prompt_line(r: &Review, max: usize) -> Option<String> {
    let p = r.turn.as_ref()?.prompt.as_deref()?;
    let one = p.split_whitespace().collect::<Vec<_>>().join(" ");
    Some(if one.chars().count() > max {
        one.chars().take(max.saturating_sub(1)).collect::<String>() + "…"
    } else {
        one
    })
}

/// Every section that has something in it.
pub fn sections(r: &Review) -> Vec<Section> {
    let mut out = Vec::new();
    if let Some(p) = r.turn.as_ref().and_then(|t| t.prompt.as_deref()) {
        out.push(Section {
            title: "What you asked",
            lines: p.lines().map(|l| (Tone::Text, l.to_owned())).collect(),
        });
    }
    let notes = r.notes.total();
    if !r.notes.summary.is_empty() || notes > 0 {
        let mut lines: Vec<(Tone, String)> = r
            .notes
            .summary
            .lines()
            .map(|l| (Tone::Text, l.to_owned()))
            .collect();
        if notes > 0 {
            lines.push((
                Tone::Dim,
                format!(
                    "{notes} note(s) from the agent on its hunks and files: {{ and }} jump between them"
                ),
            ));
        }
        if r.notes.elsewhere > 0 {
            lines.push((
                Tone::Dim,
                format!(
                    "{} more about files not in this review (verdict notes lists them)",
                    r.notes.elsewhere
                ),
            ));
        }
        out.push(Section {
            title: "What the agent says it did",
            lines,
        });
    }
    if let Some(t) = &r.turn {
        let v = t.verify();
        let tone = match &v {
            Verify::Failing(_) => Tone::Bad,
            Verify::Stale(_) | Verify::Nothing => Tone::Warn,
            Verify::Passed { tests: false, .. } => Tone::Warn,
            Verify::Passed { .. } => Tone::Good,
            Verify::NoEdits => Tone::Dim,
        };
        let mut lines = vec![(tone, v.long())];
        let checks: Vec<_> = t
            .commands
            .iter()
            .filter(|c| c.kind != crate::turn::CmdKind::Other)
            .collect();
        let others = t.commands.len() - checks.len();
        for c in checks.iter().rev().take(10).rev() {
            let (mark, tone) = match c.ok {
                Some(true) => ("passed", Tone::Good),
                Some(false) => ("failed", Tone::Bad),
                None => ("no result", Tone::Dim),
            };
            let by =
                c.by.as_deref()
                    .map(|b| format!("  ({b})"))
                    .unwrap_or_default();
            lines.push((
                tone,
                format!(
                    "{mark} {}: {}{by}",
                    c.kind.label(),
                    one_line(&c.command, 100)
                ),
            ));
        }
        if let Some(c) = checks.iter().rev().find(|c| c.ok == Some(false))
            && !c.output.trim().is_empty()
        {
            lines.push((Tone::Dim, format!("End of `{}`:", one_line(&c.command, 60))));
            for l in c
                .output
                .lines()
                .rev()
                .take(8)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
            {
                lines.push((Tone::Code, l.to_owned()));
            }
        }
        if others > 0 {
            lines.push((Tone::Dim, format!("…and {others} other command(s)")));
        }
        out.push(Section {
            title: "Did the agent check its work?",
            lines,
        });
        if !t.subagents.is_empty() {
            out.push(Section {
                title: "Sub-agents",
                lines: t
                    .subagents
                    .iter()
                    .map(|s| (Tone::Text, format!("• {s}")))
                    .collect(),
            });
        }
    }
    if !r.checks.list.is_empty() {
        let mut lines = Vec::new();
        for c in &r.checks.list {
            match &c.state {
                State::Running => lines.push((Tone::Dim, format!("running: {}", c.command))),
                State::Done { ok: true, secs, .. } => {
                    lines.push((Tone::Good, format!("passed: {} ({secs:.1}s)", c.command)));
                }
                State::Done { output, secs, .. } => {
                    lines.push((Tone::Bad, format!("failed: {} ({secs:.1}s)", c.command)));
                    for l in output
                        .lines()
                        .rev()
                        .take(12)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                    {
                        lines.push((Tone::Code, l.to_owned()));
                    }
                }
            }
        }
        lines.push((
            Tone::Dim,
            "Run on the agent's version. Failures go in the feedback if you send any.".into(),
        ));
        out.push(Section {
            title: "Your checks",
            lines,
        });
    }
    let general: Vec<_> = r
        .prior
        .iter()
        .filter(|a| a.kind == crate::followup::AskKind::General)
        .collect();
    if !r.linked.unaddressed.is_empty() || !general.is_empty() {
        let mut lines = Vec::new();
        for &i in &r.linked.unaddressed {
            let a = &r.prior[i];
            lines.push((
                Tone::Warn,
                format!("{}: {} ({})", a.kind.label(), a.note, a.path),
            ));
        }
        if !r.linked.unaddressed.is_empty() {
            lines.push((
                Tone::Dim,
                "The agent didn't change these files again since your last review.".into(),
            ));
        }
        for a in general {
            lines.push((Tone::Text, format!("{}: {}", a.kind.label(), a.note)));
        }
        out.push(Section {
            title: "Your last review",
            lines,
        });
    }
    if let Some(m) = &r.agent_message {
        out.push(Section {
            title: "What the agent said",
            lines: m.lines().map(|l| (Tone::Text, l.to_owned())).collect(),
        });
    }
    out
}

fn one_line(s: &str, max: usize) -> String {
    let one = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() > max {
        one.chars().take(max - 1).collect::<String>() + "…"
    } else {
        one
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Source;
    use crate::turn::{Cmd, CmdKind, TurnInfo};

    #[test]
    fn summarizes_the_turn() {
        let mut r = Review::new(Vec::new(), false, Source::Worktree);
        assert!(sections(&r).is_empty());
        assert_eq!(headline(&r), None);
        r.turn = Some(TurnInfo {
            prompt: Some("fix   the\nlimiter".into()),
            commands: vec![Cmd {
                command: "cargo test".into(),
                kind: CmdKind::Test,
                ok: Some(true),
                output: String::new(),
                seq: 1,
                by: None,
            }],
            edits: vec![2],
            ..TurnInfo::default()
        });
        r.agent_message = Some("Done.".into());
        let s = sections(&r);
        let titles: Vec<_> = s.iter().map(|s| s.title).collect();
        assert_eq!(
            titles,
            [
                "What you asked",
                "Did the agent check its work?",
                "What the agent said"
            ]
        );
        assert_eq!(
            headline(&r),
            Some((Tone::Warn, "edited after last test".into()))
        );
        assert_eq!(prompt_line(&r, 8).as_deref(), Some("fix the…"));
    }
}
