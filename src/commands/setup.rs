// SPDX-License-Identifier: GPL-3.0-or-later
//! `verdict setup` and `verdict skill`: ask for the reviewer's preferences, wire
//! verdict into Claude Code, and teach the agent to explain its changes.

use clap::{Args, Subcommand};
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// Options for `verdict setup`.
#[derive(Args, Debug)]
#[command(
    about = "Choose your preferences and connect verdict to Claude Code",
    long_about = "\
Choose your preferences and connect verdict to Claude Code.

In a terminal, asks for your preferences one question at a time (interface,
layout, syntax theme, file order, checks, rules file, commit-when-approved)
and writes them to config.toml, keeping other settings and comments intact.
Then asks whether to add verdict's Claude Code hooks and skill. Adding the hooks
also allows `verdict hook --commit` in the settings file, so the agent can commit
without a prompt when a review asks it to; it commits only after a review asks.

--project, --no-skill, --remove, or running without a terminal implies --hooks."
)]
pub struct SetupArgs {
    /// Skip the questions: add only the hooks and the skill
    #[arg(long)]
    pub hooks: bool,
    /// Use this repo's .claude/ instead of ~/.claude/
    #[arg(long)]
    pub project: bool,
    /// Print what would be written, and change nothing
    #[arg(long)]
    pub dry_run: bool,
    /// Add only the hooks, not the skill
    #[arg(long)]
    pub no_skill: bool,
    /// Remove verdict's hooks
    #[arg(long, conflicts_with = "no_skill")]
    pub remove: bool,
}

/// Options for `verdict skill`.
#[derive(Args, Debug)]
#[command(about = "Print the Claude Code skill that teaches an agent to work with verdict")]
pub struct SkillArgs {
    #[command(subcommand)]
    pub cmd: Option<SkillCommand>,
}

#[derive(Subcommand, Debug)]
pub enum SkillCommand {
    /// Print where `verdict setup` installs the skill
    Path {
        /// Use this repo's .claude/ instead of ~/.claude/
        #[arg(long)]
        project: bool,
    },
}

/// The skill: what an agent needs to know to work well under verdict.
pub const SKILL: &str = r##"---
name: verdict
description: Explain your code changes to the human reviewer with `verdict note`, and answer their review questions where they asked them. Use whenever you change code in a repository where verdict reviews your work (it opens when you finish a turn), and when a message starts with "# Code review of your changes".
---

# Working under verdict

verdict is the reviewer's tool. When you finish a turn, it shows them your
changes hunk by hunk. They approve, reject (with a reason), comment, or ask a
question. The review never changes your files or git's index: every change it
asks for is yours to make. Their decisions come back to you as a message starting
with "# Code review of your changes".

## Explain what isn't obvious

While you work, leave a note on anything the reviewer would otherwise have to
guess about: why you chose this approach, what a non-obvious line protects
against, what you deliberately left out, what you're unsure of. The note shows
over the hunk, next to verdict's own risk flags.

```sh
verdict note src/limiter.rs:31-33 "Refill by elapsed time, not all at once" \
  --why "A burst after a long idle period used to refill the whole bucket."
verdict note src/limiter.rs:18 "Temporary debug output, removed in the next step" --confidence low
verdict note --file src/limiter.rs "Proportional refill for the token bucket"
verdict note --summary "Proportional refill, plus tracing for the next step."
```

- `PATH:LINE` or `PATH:START-END` are lines of the file as you left it. Add
  `--old` for lines you removed, or use `--hunk N`, or no lines for the whole file.
- One headline per note, a short `--why` when the reason isn't in the headline.
- Don't narrate the obvious ("add import"). A handful of notes on the parts that
  need judgment beats one on every hunk.
- `--confidence low` tells the reviewer where to look hardest. Be honest.
- Many notes at once: `verdict note --stdin` with
  `{"files":[{"path":"a.rs","annotations":[{"newRange":[3,9],"summary":"...","rationale":"..."}]}]}`.

## When the review comes back

- **Approved** hunks are done. Leave them as they are.
- **Rejected** hunks are still in your code. Undo or redo each one as its reason
  says. If you already committed one, commit the fix too.
- **Comments**: adjust as asked.
- **Questions**: answer in your reply, and also put the answer on the question's
  lines with `verdict note PATH:LINE "answer"`, so it shows right under the
  question in the next review. Don't change the code for a question unless the
  answer shows it's wrong.
- **New project rules**: add them to the rules file the message names, under a
  "Review rules" heading, and follow them from now on.
- **Commit**: the reviewer wants the work committed. When the message gives a
  `verdict hook --commit` command, commit with that command and nothing else: it
  commits the files this session changed, so don't change them first. Run it
  as a Bash call of its own, never chained with `cd`, `&&`, `;` or other commands,
  so the permission rule that allows it applies. When it
  says not to commit yet, address everything else; the next review asks again.
  Otherwise commit once everything else in the review is addressed.

`verdict notes` lists the notes waiting for the next review, and
`verdict notes --reviewer --json` shows what the reviewer has decided so far in a
review that's open but not submitted yet.
"##;

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

/// `.claude` in the home directory, or in the repo with `project`.
fn claude_dir(project: bool) -> Result<PathBuf, String> {
    if project {
        let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
        let repo = crate::git::toplevel(&cwd).ok_or("--project needs a git repository")?;
        Ok(repo.join(".claude"))
    } else {
        Ok(home()
            .ok_or("no home directory (HOME is not set)")?
            .join(".claude"))
    }
}

/// The hook command: this program, by name when it's the one on `PATH`.
fn hook_command() -> String {
    let c = crate::notes::command();
    if c.contains(' ') {
        format!("\"{c}\" hook")
    } else {
        format!("{c} hook")
    }
}

/// verdict's hook entries: event, optional tool matcher, timeout in seconds.
const EVENTS: &[(&str, Option<&str>, u64)] = &[
    ("UserPromptSubmit", None, 30),
    (
        "PreToolUse",
        Some("Edit|Write|MultiEdit|NotebookEdit|Bash"),
        30,
    ),
    ("PostToolUse", Some("Bash"), 30),
    ("Stop", None, 86_400),
    ("SessionEnd", None, 30),
];

/// Whether one hook command is verdict's hook.
fn is_our_hook(h: &serde_json::Value) -> bool {
    h["command"].as_str().is_some_and(|c| {
        let c = c.trim().trim_end_matches(" hook").trim_matches('"');
        ["verdict", "verdict.exe"].contains(&c)
            || ["/verdict", "\\verdict", "/verdict.exe", "\\verdict.exe"]
                .iter()
                .any(|end| c.ends_with(end))
    })
}

/// Whether a hook entry runs verdict's hook.
fn is_ours(entry: &serde_json::Value) -> bool {
    entry["hooks"]
        .as_array()
        .is_some_and(|hs| hs.iter().any(is_our_hook))
}

/// `entry` without verdict's hook commands; `None` when nothing else is left in it.
fn without_ours(mut entry: serde_json::Value) -> Option<serde_json::Value> {
    let hs = entry["hooks"].as_array_mut()?;
    hs.retain(|h| !is_our_hook(h));
    (!hs.is_empty()).then_some(entry)
}

/// `settings` with verdict's hooks added (or, with `remove`, taken out). Returns
/// whether anything changed.
pub fn edit_settings(settings: &mut serde_json::Value, command: &str, remove: bool) -> bool {
    use serde_json::{Value, json};
    if !settings.is_object() {
        *settings = json!({});
    }
    let before = settings.clone();
    let hooks = settings
        .as_object_mut()
        .expect("an object")
        .entry("hooks")
        .or_insert_with(|| json!({}));
    if !hooks.is_object() {
        *hooks = json!({});
    }
    let hooks = hooks.as_object_mut().expect("an object");
    for (event, matcher, timeout) in EVENTS {
        let list = hooks.entry(*event).or_insert_with(|| json!([]));
        if !list.is_array() {
            *list = json!([]);
        }
        let list = list.as_array_mut().expect("an array");
        if remove {
            // Only verdict's commands go: an entry that also runs something else
            // keeps it.
            *list = std::mem::take(list)
                .into_iter()
                .filter_map(|e| {
                    if is_ours(&e) {
                        without_ours(e)
                    } else {
                        Some(e)
                    }
                })
                .collect();
        } else {
            // A hook added by hand or by an older version may point at a binary
            // that moved, or time out too soon: the first one becomes this
            // program with verdict's timeout, and any others go.
            let mut kept = false;
            *list = std::mem::take(list)
                .into_iter()
                .filter_map(|mut e| {
                    if !is_ours(&e) {
                        return Some(e);
                    }
                    let mut updated_here = false;
                    let hs = e["hooks"].as_array_mut()?;
                    hs.retain_mut(|h| {
                        if !is_our_hook(h) {
                            return true;
                        }
                        if kept {
                            return false;
                        }
                        kept = true;
                        updated_here = true;
                        h["type"] = json!("command");
                        h["command"] = json!(command);
                        h["timeout"] = json!(timeout);
                        true
                    });
                    let empty = hs.is_empty();
                    if updated_here && let Some(m) = matcher {
                        e["matcher"] = json!(m);
                    }
                    (!empty).then_some(e)
                })
                .collect();
            if !kept {
                let mut entry = json!({
                    "hooks": [{ "type": "command", "command": command, "timeout": timeout }]
                });
                if let Some(m) = matcher {
                    entry["matcher"] = json!(m);
                }
                list.push(entry);
            }
        }
        if list.is_empty() {
            hooks.remove(*event);
        }
    }
    if hooks.is_empty() {
        settings.as_object_mut().expect("an object").remove("hooks");
    }
    *settings != before && settings != &Value::Null
}

/// The permission rule that lets the agent run `verdict hook --commit` without a
/// prompt. The command commits only after a review asked for a commit, so allowing
/// it allows no commit the reviewer didn't ask for.
fn commit_rule() -> String {
    format!("Bash({} hook --commit *)", crate::notes::command())
}

/// Whether `rule` is a `verdict hook --commit` allow rule, for any verdict binary.
fn is_commit_rule(rule: &str) -> bool {
    rule.strip_prefix("Bash(")
        .and_then(|r| r.strip_suffix(" hook --commit *)"))
        .is_some_and(|c| is_our_hook(&serde_json::json!({ "command": format!("{c} hook") })))
}

/// `settings` with the `verdict hook --commit` allow rule added as `rule` (or, with
/// `remove`, taken out). Returns whether anything changed.
pub fn edit_permission(settings: &mut serde_json::Value, rule: &str, remove: bool) -> bool {
    use serde_json::json;
    if !settings.is_object() {
        *settings = json!({});
    }
    let before = settings.clone();
    let obj = settings.as_object_mut().expect("an object");
    let perms = obj.entry("permissions").or_insert_with(|| json!({}));
    if !perms.is_object() {
        *perms = json!({});
    }
    let perms = perms.as_object_mut().expect("an object");
    let allow = perms.entry("allow").or_insert_with(|| json!([]));
    if !allow.is_array() {
        *allow = json!([]);
    }
    let list = allow.as_array_mut().expect("an array");
    // An older rule for a binary that moved goes; this one stays where it is.
    list.retain(|r| {
        r.as_str()
            .is_none_or(|r| !is_commit_rule(r) || (!remove && r == rule))
    });
    if !remove && !list.iter().any(|r| r.as_str() == Some(rule)) {
        list.push(json!(rule));
    }
    if list.is_empty() {
        perms.remove("allow");
    }
    if perms.is_empty() {
        obj.remove("permissions");
    }
    *settings != before
}

/// `verdict setup ...`.
pub fn setup(args: SetupArgs) -> ExitCode {
    let questions = !(args.hooks || args.project || args.no_skill || args.remove)
        && std::io::stdin().is_terminal();
    let done = if questions {
        super::wizard::run(args.dry_run)
    } else {
        run_setup(args.project, args.dry_run, args.no_skill, args.remove)
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("verdict setup: {e}");
            ExitCode::FAILURE
        }
    }
}

pub(super) fn run_setup(
    project: bool,
    dry: bool,
    no_skill: bool,
    remove: bool,
) -> Result<(), String> {
    let dir = claude_dir(project)?;
    let file = dir.join("settings.json");
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    let mut settings: serde_json::Value = if text.trim().is_empty() {
        serde_json::json!({})
    } else {
        serde_json::from_str(&text).map_err(|e| {
            format!(
                "{} isn't valid JSON ({e}); fix it first, verdict won't overwrite it",
                file.display()
            )
        })?
    };
    let hooks = edit_settings(&mut settings, &hook_command(), remove);
    let rule = commit_rule();
    let allowed = edit_permission(&mut settings, &rule, remove);
    let changed = hooks || allowed;
    let out = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())? + "\n";
    if dry {
        println!("# {}", file.display());
        print!("{out}");
    } else if changed {
        if file.exists() {
            let backup = file.with_extension("json.bak-verdict");
            std::fs::copy(&file, &backup).map_err(|e| format!("{}: {e}", backup.display()))?;
            eprintln!("verdict: saved the old settings to {}", backup.display());
        }
        crate::store::write_atomic(&file, &out).map_err(|e| format!("{}: {e}", file.display()))?;
        eprintln!(
            "verdict: {} {}",
            if remove {
                "removed verdict's hooks from"
            } else if runs_our_hook(&text) {
                "updated verdict's hooks in"
            } else {
                "added verdict's hooks to"
            },
            file.display()
        );
        if allowed && !remove {
            eprintln!(
                "verdict: allowed `{rule}`, so the agent can commit when a review asks it to \
                 (it commits only after a review asks, and only the session's files)"
            );
        }
    } else {
        eprintln!(
            "verdict: {} already {} verdict's hooks",
            file.display(),
            if remove { "has none of" } else { "has" }
        );
    }
    warn_elsewhere(&file, remove);
    if remove || no_skill {
        return Ok(());
    }
    let skill = skill_path(&dir);
    if dry {
        println!("# {}\n(the output of `verdict skill`)", skill.display());
        return Ok(());
    }
    if std::fs::read_to_string(&skill).ok().as_deref() == Some(SKILL) {
        return Ok(());
    }
    crate::store::write_atomic(&skill, SKILL).map_err(|e| format!("{}: {e}", skill.display()))?;
    eprintln!(
        "verdict: installed the verdict skill in {}",
        skill.display()
    );
    Ok(())
}

/// Whether the settings in `text` run verdict's hook for any event.
fn runs_our_hook(text: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|s| s["hooks"].as_object().cloned())
        .is_some_and(|hooks| {
            hooks
                .values()
                .filter_map(serde_json::Value::as_array)
                .any(|list| list.iter().any(is_ours))
        })
}

/// Tell the reviewer about verdict's hooks in a settings file other than
/// `file`: with both, Claude Code runs the hook twice in this repo, and after
/// `--remove` the other file still runs it.
fn warn_elsewhere(file: &Path, remove: bool) {
    let mut others = Vec::new();
    if let Ok(user) = claude_dir(false) {
        others.push((user.join("settings.json"), "verdict setup --remove"));
    }
    if let Some(repo) = std::env::current_dir()
        .ok()
        .and_then(|d| crate::git::toplevel(&d))
    {
        let dir = repo.join(".claude");
        others.push((
            dir.join("settings.json"),
            "verdict setup --remove --project",
        ));
        // Claude Code's own file for one person's settings in a repo; setup
        // never writes it.
        others.push((dir.join("settings.local.json"), ""));
    }
    for (other, how) in others {
        if other == file || !std::fs::read_to_string(&other).is_ok_and(|t| runs_our_hook(&t)) {
            continue;
        }
        let fix = if how.is_empty() {
            "edit it to take them out".to_owned()
        } else {
            format!("run `{how}` to take them out")
        };
        if remove {
            eprintln!(
                "verdict: {} still has verdict's hooks; {fix}",
                other.display()
            );
        } else {
            eprintln!(
                "verdict: {} also has verdict's hooks, so the hook runs twice in this repo; {fix}",
                other.display()
            );
        }
    }
}

fn skill_path(claude: &Path) -> PathBuf {
    claude.join("skills").join("verdict").join("SKILL.md")
}

/// `verdict skill ...`.
pub fn skill(args: SkillArgs) -> ExitCode {
    match args.cmd {
        None => {
            print!("{SKILL}");
            ExitCode::SUCCESS
        }
        Some(SkillCommand::Path { project }) => match claude_dir(project) {
            Ok(d) => {
                println!("{}", skill_path(&d).display());
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("verdict skill: {e}");
                ExitCode::FAILURE
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn allows_verdict_hook_commit_once_and_removes_it() {
        let rule = "Bash(verdict hook --commit *)";
        let mut s = json!({ "permissions": { "allow": ["Bash(ls)", "Bash(/old/verdict hook --commit *)"] } });
        // An old binary's rule is replaced; other rules stay.
        assert!(edit_permission(&mut s, rule, false));
        assert_eq!(s["permissions"]["allow"], json!(["Bash(ls)", rule]));
        assert!(!edit_permission(&mut s, rule, false));
        assert!(edit_permission(&mut s, rule, true));
        assert_eq!(s, json!({ "permissions": { "allow": ["Bash(ls)"] } }));
        // Nothing else there: no empty permissions are left behind.
        let mut s = json!({});
        assert!(edit_permission(&mut s, rule, false));
        assert!(edit_permission(&mut s, rule, true));
        assert_eq!(s, json!({}));
    }

    #[test]
    fn adds_hooks_once_and_keeps_other_settings() {
        let mut s = json!({
            "theme": "dark",
            "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "other" }] }] }
        });
        assert!(edit_settings(&mut s, "verdict hook", false));
        assert_eq!(s["theme"], "dark");
        assert_eq!(s["hooks"]["Stop"].as_array().unwrap().len(), 2);
        assert_eq!(s["hooks"]["Stop"][1]["hooks"][0]["timeout"], 86_400);
        assert_eq!(
            s["hooks"]["UserPromptSubmit"][0]["hooks"][0]["command"],
            "verdict hook"
        );
        // Again: nothing changes.
        assert!(!edit_settings(&mut s, "verdict hook", false));
        // Remove: only ours go.
        assert!(edit_settings(&mut s, "verdict hook", true));
        assert_eq!(
            s,
            json!({
                "theme": "dark",
                "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "other" }] }] }
            })
        );
    }

    #[test]
    fn recognizes_absolute_and_quoted_commands() {
        let e = |c: &str| json!({ "hooks": [{ "type": "command", "command": c }] });
        assert!(is_ours(&e("verdict hook")));
        assert!(is_ours(&e("/home/u/.cargo/bin/verdict hook")));
        assert!(is_ours(&e(
            "\"C:\\Program Files\\verdict\\verdict.exe\" hook"
        )));
        assert!(!is_ours(&e("verdictish hook")));
        assert!(!is_ours(&e("other")));
    }

    #[test]
    fn removing_keeps_other_commands_in_the_same_entry() {
        let mut s = json!({
            "hooks": { "Stop": [{
                "matcher": "",
                "hooks": [
                    { "type": "command", "command": "verdict hook" },
                    { "type": "command", "command": "notify-send done" }
                ]
            }] }
        });
        assert!(edit_settings(&mut s, "verdict hook", true));
        assert_eq!(
            s["hooks"]["Stop"],
            json!([{
                "matcher": "",
                "hooks": [{ "type": "command", "command": "notify-send done" }]
            }])
        );
        // Adding again: the entry with the other command isn't verdict's any more.
        assert!(edit_settings(&mut s, "verdict hook", false));
        assert_eq!(s["hooks"]["Stop"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn rewrites_old_hooks_to_this_program_and_drops_duplicates() {
        let mut s = json!({
            "hooks": {
                "Stop": [
                    { "hooks": [
                        { "type": "command", "command": "/old/bin/verdict hook", "timeout": 600 },
                        { "type": "command", "command": "notify-send done" }
                    ] },
                    { "hooks": [{ "type": "command", "command": "verdict hook" }] }
                ],
                "UserPromptSubmit": [
                    { "hooks": [{ "type": "command", "command": "verdict hook", "timeout": 30 }] }
                ]
            }
        });
        assert!(edit_settings(&mut s, "/new/bin/verdict hook", false));
        assert_eq!(
            s["hooks"]["Stop"],
            json!([{ "hooks": [
                { "type": "command", "command": "/new/bin/verdict hook", "timeout": 86_400 },
                { "type": "command", "command": "notify-send done" }
            ] }])
        );
        assert_eq!(
            s["hooks"]["UserPromptSubmit"][0]["hooks"][0]["command"],
            "/new/bin/verdict hook"
        );
        assert_eq!(s["hooks"]["SessionEnd"].as_array().unwrap().len(), 1);
        assert!(!edit_settings(&mut s, "/new/bin/verdict hook", false));
    }

    #[test]
    fn finds_our_hook_in_any_event() {
        assert!(runs_our_hook(
            r#"{"hooks":{"Notification":[{"hooks":[{"command":"verdict hook"}]}]}}"#
        ));
        assert!(!runs_our_hook(
            r#"{"hooks":{"Stop":[{"hooks":[{"command":"other"}]}]}}"#
        ));
        assert!(!runs_our_hook("not json"));
        assert!(!runs_our_hook("{}"));
    }

    #[test]
    fn removing_everything_leaves_no_empty_hooks() {
        let mut s = json!({});
        edit_settings(&mut s, "verdict hook", false);
        edit_settings(&mut s, "verdict hook", true);
        assert_eq!(s, json!({}));
    }
}
