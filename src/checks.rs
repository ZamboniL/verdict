// SPDX-License-Identifier: GPL-3.0-or-later
//! Checks the reviewer configured (`checks` in the `[review]` table), run in the
//! background when a review of the working tree opens. They test the agent's
//! version, before any of the reviewer's decisions are applied. A failure is shown
//! in the review and added to the feedback.

use std::path::Path;
use std::sync::mpsc;
use std::time::Instant;

/// Where a check is: still running, or done with its result and output.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Running,
    Done { ok: bool, output: String, secs: f32 },
}

/// One of the reviewer's `checks` and its state.
#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    pub command: String,
    pub state: State,
}

impl Check {
    /// Whether the check finished and failed.
    pub fn failed(&self) -> bool {
        matches!(self.state, State::Done { ok: false, .. })
    }
}

/// The checks of one review and where their results come in.
#[derive(Default)]
pub struct Checks {
    pub list: Vec<Check>,
    rx: Option<mpsc::Receiver<(usize, bool, String, f32)>>,
}

impl Checks {
    /// Start every command, one after another, on a background thread. `wake` is
    /// called as each finishes, so a window can redraw.
    pub fn start(repo: &Path, commands: &[String], wake: impl Fn() + Send + 'static) -> Checks {
        if commands.is_empty() {
            return Checks::default();
        }
        let (tx, rx) = mpsc::channel();
        let repo = repo.to_path_buf();
        let cmds = commands.to_vec();
        std::thread::spawn(move || {
            for (i, c) in cmds.iter().enumerate() {
                let t = Instant::now();
                let (ok, out) = run(&repo, c);
                if tx.send((i, ok, out, t.elapsed().as_secs_f32())).is_err() {
                    return;
                }
                wake();
            }
        });
        Checks {
            list: commands
                .iter()
                .map(|c| Check {
                    command: c.clone(),
                    state: State::Running,
                })
                .collect(),
            rx: Some(rx),
        }
    }

    /// Take in results that arrived. Returns whether any did.
    pub fn poll(&mut self) -> bool {
        let Some(rx) = &self.rx else { return false };
        let mut any = false;
        while let Ok((i, ok, output, secs)) = rx.try_recv() {
            if let Some(c) = self.list.get_mut(i) {
                c.state = State::Done { ok, output, secs };
                any = true;
            }
        }
        any
    }

    /// Whether any check is still running.
    pub fn running(&self) -> bool {
        self.list.iter().any(|c| c.state == State::Running)
    }

    /// The checks that finished and failed.
    pub fn failed(&self) -> impl Iterator<Item = &Check> {
        self.list.iter().filter(|c| c.failed())
    }
}

/// Run `command` in a shell at `repo`; whether it passed, and the end of what it
/// printed.
fn run(repo: &Path, command: &str) -> (bool, String) {
    let mut cmd = if cfg!(windows) {
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", command]);
        c
    } else {
        let mut c = std::process::Command::new("sh");
        c.args(["-c", command]);
        c
    };
    cmd.current_dir(repo)
        .stdin(std::process::Stdio::null())
        .env("VERDICT_DISABLE", "1");
    match cmd.output() {
        Ok(o) => {
            let mut text = String::from_utf8_lossy(&o.stdout).into_owned();
            let err = String::from_utf8_lossy(&o.stderr);
            if !err.trim().is_empty() {
                if !text.is_empty() && !text.ends_with('\n') {
                    text.push('\n');
                }
                text.push_str(&err);
            }
            let lines: Vec<&str> = text.trim_end().lines().collect();
            let tail = lines[lines.len().saturating_sub(30)..].join("\n");
            (o.status.success(), tail)
        }
        Err(e) => (false, format!("could not run it: {e}")),
    }
}

// The test runs shell commands, so it's Unix only.
#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn runs_checks_in_the_background() {
        let dir = crate::testutil::temp_dir("checks");
        let mut c = Checks::start(
            &dir,
            &["echo hi".into(), "echo bad >&2; exit 3".into()],
            || {},
        );
        assert!(c.running());
        let t = Instant::now();
        while c.running() && t.elapsed().as_secs() < 10 {
            c.poll();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(matches!(&c.list[0].state, State::Done { ok: true, output, .. } if output == "hi"));
        assert!(c.list[1].failed());
        assert_eq!(c.failed().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
