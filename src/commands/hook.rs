// SPDX-License-Identifier: GPL-3.0-or-later
//! `verdict hook`: the Claude Code hook entry point.

use crate::ui::{self, Choice};
use crate::{config, git, hook_session, review, session, turn};
use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// `verdict hook` options. Claude Code runs the bare command as a hook; the agent
/// runs `verdict hook --commit` when a review asks it to commit.
#[derive(clap::Args, Debug, Default)]
pub struct HookArgs {
    /// Commit the files SESSION changed, once a review of it asked for a commit
    #[arg(long, requires_all = ["session", "message"])]
    pub commit: bool,
    /// The Claude Code session whose review asked for the commit
    #[arg(long, value_name = "SESSION", requires = "commit")]
    pub session: Option<String>,
    /// The commit message
    #[arg(short = 'm', long, value_name = "MESSAGE", requires = "commit")]
    pub message: Option<String>,
}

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

/// `verdict hook --commit --session ID -m MESSAGE`: commit the session's work once a
/// review asked for it. The permission comes from the review itself (see
/// [`hook_session::record_commit`]) and is used up by the commit. It commits the
/// files the session changed since its last commit, so another session's files and
/// the user's own edits stay out.
pub fn commit(session: &str, message: &str) -> ExitCode {
    match try_commit(session, message) {
        Ok(lines) => {
            for l in lines {
                println!("verdict: {l}");
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("verdict: {e}");
            ExitCode::FAILURE
        }
    }
}

fn try_commit(session: &str, message: &str) -> Result<Vec<String>, String> {
    if message.trim().is_empty() {
        return Err("the commit message is empty".into());
    }
    let files = hook_session::commit_files(session)?;
    // Group the files by repository; a deleted file's repository is its directory's.
    let mut repos: std::collections::BTreeMap<PathBuf, Vec<String>> = Default::default();
    let mut outside = Vec::new();
    for f in &files {
        let dir = f.ancestors().skip(1).find(|d| d.is_dir());
        let root = dir
            .and_then(git::toplevel)
            .map(|r| hook_session::normalize_path(&r));
        match root.and_then(|r| {
            let rel = f
                .strip_prefix(&r)
                .ok()?
                .to_string_lossy()
                .replace('\\', "/");
            Some((r, rel))
        }) {
            Some((r, rel)) => repos.entry(r).or_default().push(rel),
            None => outside.push(f.display().to_string()),
        }
    }
    let mut done = Vec::new();
    if !outside.is_empty() {
        done.push(format!(
            "left out, not in a git repository: {}",
            outside.join(", ")
        ));
    }
    let mut any = false;
    for (repo, paths) in &repos {
        let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
        let mut status = vec!["status", "--porcelain", "--"];
        status.extend(&refs);
        let st = git::run(repo, &status).map_err(|e| e.to_string())?;
        if st.trim_ascii().is_empty() {
            continue;
        }
        let mut add = vec!["add", "-A", "--"];
        add.extend(&refs);
        git::run(repo, &add).map_err(|e| e.to_string())?;
        // Only these paths: whatever else is staged stays staged. Git's own hooks run.
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(["commit", "-q", "-m", message, "--"])
            .args(&refs)
            .output()
            .map_err(|e| format!("could not run git: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "git commit failed in {}:\n{}{}",
                repo.display(),
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ));
        }
        any = true;
        let head = git::run(repo, &["rev-parse", "--short", "HEAD"])
            .map(|o| String::from_utf8_lossy(&o).trim().to_owned())
            .unwrap_or_default();
        done.push(format!(
            "committed {} file(s) in {} as {head}",
            paths.len(),
            repo.display()
        ));
    }
    // Files left out (outside git) stay waiting; the rest are committed or already
    // matched HEAD.
    let committed: Vec<PathBuf> = files
        .iter()
        .filter(|f| !outside.contains(&f.display().to_string()))
        .cloned()
        .collect();
    hook_session::commit_done(session, &committed);
    if !any {
        done.push("nothing to commit: the reviewed files already match HEAD".into());
    }
    Ok(done)
}
