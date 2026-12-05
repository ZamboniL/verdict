// SPDX-License-Identifier: GPL-3.0-or-later
//! `verdict hook`: the Claude Code hook entry point.

use crate::ui::{self, Choice};
use crate::{config, git, hook_session, review, session, turn};
use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// Claude Code hook entry point, for five events:
///
/// - `UserPromptSubmit`: open a turn for this session (unless one is already open).
///   Prints nothing unless feedback from a `verdict --session` review is waiting.
/// - `PreToolUse`:
///   - `Edit|Write|MultiEdit|NotebookEdit`: snapshot the file's pre-edit bytes before
///     the agent writes to it, regardless of which repository (if any) it lives in.
///   - `Bash`: snapshot `HEAD` and dirty files of repositories known to this session.
/// - `PostToolUse`:
///   - `Bash`: diff known repositories against the pre-Bash snapshot so shell-driven
///     edits (`cargo fmt`, codegen, `sed -i`, ...) are captured too.
/// - `Stop`: review only the files this session changed during the turn. Exit 0 with
///   no output lets the agent stop; printing `{"decision":"block","reason":...}` makes
///   it continue with `reason` as instructions.
/// - `SessionEnd`: mark the session as ended, so `verdict --session` resumes it.
///
/// Hook reviews are completely separate from manual `verdict` and `.git/verdict/base.json`.
/// Any failure on our side must never wedge the agent, so every error path exits 0 silently.
pub fn run(flag: Option<Choice>) -> ExitCode {
    let mut input = String::new();
    let _ = std::io::stdin().read_to_string(&mut input);
    if std::env::var_os("VERDICT_DISABLE").is_some() {
        return ExitCode::SUCCESS;
    }
    let v: serde_json::Value = serde_json::from_str(&input).unwrap_or_default();
    let Some(h) = Hook::from_json(&v) else {
        return ExitCode::SUCCESS;
    };
    match v["hook_event_name"].as_str() {
        Some("UserPromptSubmit") => h.prompt_submit(v["prompt"].as_str().unwrap_or("")),
        Some("PreToolUse") => h.pre_tool_use(&v),
        Some("PostToolUse") => h.post_tool_use(&v),
        Some("SessionEnd") => hook_session::session_end(h.session),
        _ => h.stop(&v, flag),
    }
    ExitCode::SUCCESS
}

/// What every event says: the session, its working directory, and its transcript.
struct Hook<'a> {
    cwd: PathBuf,
    session: &'a str,
    transcript: Option<&'a str>,
}

impl<'a> Hook<'a> {
    fn from_json(v: &'a serde_json::Value) -> Option<Hook<'a>> {
        let cwd = v["cwd"]
            .as_str()
            .map(PathBuf::from)
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        Some(Hook {
            cwd,
            session: v["session_id"].as_str()?,
            transcript: v["transcript_path"].as_str(),
        })
    }

    fn transcript_path(&self) -> Option<&Path> {
        self.transcript.map(Path::new)
    }

    fn prompt_submit(&self, prompt: &str) {
        if let Some(feedback) =
            hook_session::prompt_submit(self.session, &self.cwd, self.transcript, prompt)
        {
            println!("{feedback}");
        }
    }

    fn pre_tool_use(&self, v: &serde_json::Value) {
        let Some(tool) = v["tool_name"].as_str() else {
            return;
        };
        match tool {
            "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => {
                let path = v["tool_input"]["file_path"]
                    .as_str()
                    .or_else(|| v["tool_input"]["notebook_path"].as_str());
                if let Some(p) = path {
                    hook_session::pre_edit(self.session, &self.cwd, p);
                }
            }
            "Bash" => {
                let command = v["tool_input"]["command"].as_str().unwrap_or("");
                hook_session::pre_bash(self.session, &self.cwd, command);
            }
            _ => {}
        }
    }

    fn post_tool_use(&self, v: &serde_json::Value) {
        if v["tool_name"].as_str() == Some("Bash") {
            hook_session::post_bash(self.session);
        }
    }

    fn stop(&self, v: &serde_json::Value, flag: Option<Choice>) {
        let sess = self.session;
        // Without a turn opened by `UserPromptSubmit`, stay out of the way.
        let Some(state) = hook_session::load(sess) else {
            return;
        };
        if !state.open {
            return;
        }
        let turn_to = self
            .transcript_path()
            .and_then(|t| std::fs::metadata(t).ok())
            .map(|m| m.len());
        let Some((review_root, files)) = hook_session::load_diffs(sess, true, None) else {
            hook_session::finish_stop(sess, false, None, None);
            return;
        };
        if files.is_empty() {
            hook_session::finish_stop(sess, false, None, None);
            return;
        }
        let shown: HashSet<String> = files
            .iter()
            .flat_map(|f| std::iter::once(f.path.clone()).chain(f.old_path.clone()))
            .collect();
        let cfg = ui::ui_config();
        let choice = ui::choice(flag, &cfg);
        let source = git::Source::Session {
            id: sess.to_owned(),
        };
        let mut review = review::Review::new(files, cfg.split, source);
        review.auto_split = cfg.auto_split;
        review.agent_message = v["last_assistant_message"]
            .as_str()
            .filter(|m| !m.trim().is_empty())
            .map(String::from)
            .or_else(|| session::last_reply(self.transcript_path()?, None));
        review.turn = self
            .transcript_path()
            .and_then(|t| turn::read(t, &review_root, state.turn_from, turn_to));
        review.prior = state.asked;
        review.cfg = config::load();
        // Ctrl+R reads this session's files again, e.g. after you fixed one by hand.
        review.watch = Some(crate::watch::Watch::lazy(
            &review_root,
            Some(shown),
            Vec::new(),
        ));
        review.prepare_fast(&review_root);
        let outcome = ui::run(review_root, review, ui::Mode::Hook, choice, &cfg);
        let continues = matches!(
            &outcome,
            Ok(Some(ui::Outcome {
                message: Some(_),
                ..
            }))
        );
        let asked = match &outcome {
            Ok(Some(o)) => Some(if continues {
                o.asked.clone()
            } else {
                Vec::new()
            }),
            _ => None,
        };
        hook_session::finish_stop(sess, continues, asked, turn_to);
        match outcome {
            Ok(Some(ui::Outcome {
                message: Some(m), ..
            })) => {
                println!(
                    "{}",
                    serde_json::json!({ "decision": "block", "reason": m })
                );
            }
            Ok(_) => {}
            Err(e) => eprintln!("verdict: could not open the review: {e}"),
        }
    }
}
