// SPDX-License-Identifier: GPL-3.0-or-later
mod brief;
mod checks;
mod commands;
mod config;
mod diff;
mod draft;
mod followup;
mod git;
mod github;
mod handoff;
mod highlight;
mod langs;
mod notes;
mod packs;
mod review;
mod risk;
mod rules;
mod session;
mod store;
#[cfg(test)]
mod testutil;
mod tm;
mod turn;
mod ui;
mod watch;

use commands::manual::{self, SessionArg};
use commands::sources::Input;
use commands::{hook, info, notes as notes_cmd};
use std::path::Path;
use std::process::ExitCode;

const HELP: &str = "\
verdict: hunk-by-hunk review of AI-written changes

USAGE:
  verdict [PATH]     Review unstaged changes in the repo containing PATH (default: .)
                     Feedback is printed to stdout and saved to .git/verdict-feedback.md
  verdict --staged [PATH]
                     Review staged changes (HEAD -> index). Feedback only: nothing in
                     git changes, and hunks can't be edited
  verdict RANGE [PATH]
                     Review a commit range, feedback only: A..B, A.. (to HEAD), or
                     A...B (from where B branched off A), e.g. HEAD~3.. or main...feature
  verdict setup      Connect verdict to Claude Code: add its hooks to
                     ~/.claude/settings.json (--project: this repo's) and install
                     the skill that teaches the agent `verdict note`
  verdict skill      Print that skill (instructions for agents)
  verdict show [REV] Review one commit against its parent (default HEAD), feedback only
  verdict stash [N]  Review a stash entry (default the latest), feedback only
  verdict pr N|OWNER/REPO#N|URL [--base BRANCH] [--post]
                     Review a GitHub pull request (or GitLab merge request): fetches
                     its head with plain git, no token or gh needed, and diffs it
                     from where it left its base. Feedback only, or with --post
                     posted to the pull request as a review (with gh): line
                     comments, and changes requested when you rejected something
  verdict patch [FILE|-]
                     Review a patch file, or one piped in. Feedback only
  verdict pager      Git's pager: `git config --global core.pager \"verdict pager\"`
                     reviews every `git diff`, `git show` and `git log -p` in the
                     terminal; other output goes to $PAGER (or less -R)
  verdict difftool LEFT RIGHT [NAME]
                     Review two files: `git config --global difftool.verdict.cmd
                     'verdict difftool \"$LOCAL\" \"$REMOTE\" \"$MERGED\"'`
  verdict jj [REV]   Review a Jujutsu revision (default @), feedback only
  ... -- PATH...     Only review files under these paths
  --watch, -w        Follow the diff while the review is open: as the agent keeps
                     working, new and changed hunks appear, and decisions on hunks
                     that didn't change are kept (Ctrl+R reloads by hand)
  verdict hook       Claude Code hook entry point (reads hook JSON on stdin)
                     for UserPromptSubmit, Stop and SessionEnd
  verdict note PATH[:LINE[-END]] SUMMARY [--why TEXT]
                     For agents: explain a change to the reviewer. The note shows
                     over its hunk, in an open review too (see verdict note --help)
  verdict notes      List the agent's notes (--json; --reviewer for the reviewer's
                     unsubmitted ones; `clear` removes them)
  verdict pack flags|command|output
                     What the language packs make of the unstaged changes, a
                     shell command or a check's output, printed plainly (see
                     verdict pack --help)
  verdict langs      List languages (builtin + yours) and grammar load warnings
  verdict themes     List syntax themes; the active one is marked with *
  verdict lang FILE  Show which language FILE is highlighted as
  verdict init       Create the config dir with an example config.toml

SESSIONS:
  When the changes came from a Claude Code session (with the hooks set up), a plain
  `verdict` reviews only that session's files and sends your feedback back to it:
  it resumes an ended session with `claude --resume`, or queues the feedback for
  the next prompt in a session that's still open.
  --session ID       Review the changes of this session (an id or the start of one)
  --no-session       Review every change and only print the feedback

AGENT NOTES:
  --agent-context FILE
                     Show the notes in FILE over their hunks: Hunk's agent-context
                     JSON, or a batch of its live comments. `-` reads stdin.
                     Notes agents write with `verdict note` show without it.

INTERFACE:
  --gui              Review in a native window
  --tui              Review in the terminal
  Without a flag: $VERDICT_UI (gui, tui or auto), then `mode` in the [ui] section of
  config.toml, then auto: the window when a display is available, else the terminal.
  From a hook, the terminal interface opens in tmux (a popup, or a split or window:
  `tmux` in [ui]), or in the terminal emulator set by `terminal` in [ui].

Syntax highlighting uses VS Code's grammars and themes and is extensible: drop
TextMate grammars into ~/.config/verdict/grammars (.tmLanguage, .tmLanguage.json),
themes into .../themes (VS Code .json, .tmTheme), or unpacked VS Code extensions
into .../extensions.

The git index is the 'approved' state: approving stages a hunk, rejecting reverts it
in the working tree. Nothing is written until you submit.
";

fn main() -> ExitCode {
    wslg_env();
    // Agent-facing commands take their own arguments, untouched.
    let raw: Vec<String> = std::env::args().skip(1).collect();
    match raw.first().map(String::as_str) {
        Some("note") => return notes_cmd::note(&raw[1..]),
        Some("notes") => return notes_cmd::notes(&raw[1..]),
        Some("setup") => return commands::setup::setup(&raw[1..]),
        Some("skill") => return commands::setup::skill(&raw[1..]),
        Some("pack") => return commands::pack::run(&raw[1..]),
        _ => {}
    }
    let mut opts = manual::Opts::default();
    let mut args: Vec<String> = Vec::new();
    let mut it = raw.into_iter();
    while let Some(a) = it.next() {
        if a == "--" {
            opts.pathspec.extend(it.by_ref());
            break;
        }
        let mut value = |name: &str| -> Result<String, ExitCode> {
            it.next().ok_or_else(|| {
                eprintln!("verdict: {name} needs a value");
                ExitCode::FAILURE
            })
        };
        if a == "--staged" || a == "--cached" {
            opts.staged = true;
        } else if a == "--no-session" {
            opts.sess = SessionArg::Off;
        } else if a == "--session" {
            match value("--session") {
                Ok(id) => opts.sess = SessionArg::Id(id),
                Err(c) => return c,
            }
        } else if let Some(id) = a.strip_prefix("--session=") {
            opts.sess = SessionArg::Id(id.to_owned());
        } else if a == "--agent-context" {
            match value("--agent-context") {
                Ok(p) => opts.agent_context = Some(p),
                Err(c) => return c,
            }
        } else if a == "--post" {
            opts.post = true;
        } else if a == "--watch" || a == "-w" {
            opts.watch = true;
        } else if a == "--base" {
            match value("--base") {
                Ok(b) => opts.base = Some(b),
                Err(c) => return c,
            }
        } else if let Some(p) = a.strip_prefix("--agent-context=") {
            opts.agent_context = Some(p.to_owned());
        } else if let Some(c) = ui::parse_flag(&a) {
            opts.flag = Some(c);
        } else {
            args.push(a);
        }
    }
    let flag = opts.flag;
    match args.first().map(String::as_str) {
        Some("-h" | "--help") => {
            print!("{HELP}");
            ExitCode::SUCCESS
        }
        Some("hook") => hook::run(flag),
        Some("__tui") => match (args.get(1), args.get(2)) {
            (Some(repo), Some(dir)) => ui::tui_child(Path::new(repo), Path::new(dir)),
            _ => ExitCode::FAILURE,
        },
        Some("langs") => info::langs(),
        Some("themes") => info::themes(),
        Some("lang") => {
            if let Some(f) = args.get(1) {
                info::lang(f)
            } else {
                eprintln!("usage: verdict lang FILE");
                ExitCode::FAILURE
            }
        }
        Some("init") => info::init(),
        Some(cmd @ ("show" | "stash" | "patch" | "jj" | "pr" | "difftool" | "pager")) => {
            let rest = &args[1..];
            let one = rest.first().cloned();
            opts.input = match cmd {
                "show" => Input::Show(one.unwrap_or_else(|| "HEAD".into())),
                "stash" => Input::Show(match one {
                    Some(n) if n.chars().all(|c| c.is_ascii_digit()) => format!("stash@{{{n}}}"),
                    Some(r) => r,
                    None => "stash@{0}".into(),
                }),
                "patch" => Input::Patch(one),
                "jj" => Input::Jj(one),
                "pr" => match one {
                    Some(s) => Input::Pr(s),
                    None => {
                        eprintln!("usage: verdict pr NUMBER|OWNER/REPO#N|URL [--base BRANCH]");
                        return ExitCode::FAILURE;
                    }
                },
                "difftool" => match rest {
                    [l, r, name @ ..] => Input::Pair {
                        left: l.into(),
                        right: r.into(),
                        name: name.first().cloned(),
                    },
                    _ => {
                        eprintln!("usage: verdict difftool LEFT RIGHT [NAME]");
                        return ExitCode::FAILURE;
                    }
                },
                _ => match pager_input() {
                    Some(i) => {
                        // A pager runs in a terminal: review there unless asked otherwise.
                        opts.flag = Some(opts.flag.unwrap_or(ui::Choice::Tui));
                        i
                    }
                    None => return ExitCode::SUCCESS,
                },
            };
            // Arguments after the subcommand's own are a path, like a plain review's.
            let keep = match cmd {
                "difftool" => 3,
                "pager" => 0,
                _ => 1,
            };
            let path: Vec<String> = rest.iter().skip(keep).cloned().collect();
            run_manual(&path, opts)
        }
        _ => run_manual(&args, opts),
    }
}

fn run_manual(args: &[String], opts: manual::Opts) -> ExitCode {
    match manual::run(args, opts) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("verdict: {e}");
            ExitCode::FAILURE
        }
    }
}

/// `verdict pager`: git's output on stdin. A diff is reviewed; anything else (a log
/// without patches, `git branch`, ...) goes to the usual pager as it comes.
fn pager_input() -> Option<Input> {
    use commands::sources::{PAGER_MAX, PAGER_SNIFF, Paged, page_text, read_pager};
    use std::io::IsTerminal;
    if std::io::stdin().is_terminal() {
        eprintln!(
            "verdict pager reads a diff on stdin. Set it as git's pager:\n  git config --global core.pager \"verdict pager\""
        );
        return None;
    }
    let mut stdin = std::io::stdin().lock();
    match read_pager(&mut stdin, PAGER_SNIFF, PAGER_MAX) {
        Paged::Diff(text) => Some(Input::Text {
            text,
            label: "git output (pager)".into(),
        }),
        Paged::Text {
            head,
            done,
            too_big,
        } => {
            if too_big {
                eprintln!(
                    "verdict: git's output is over {} MB, more than a review can hold; showing it in your usual pager",
                    PAGER_MAX / (1024 * 1024)
                );
            }
            let _ = page_text(
                &head,
                (!done).then_some(&mut stdin as &mut dyn std::io::Read),
            );
            None
        }
    }
}

/// Hook processes may be spawned without the WSLg display variables; fill them in.
fn wslg_env() {
    let has = |k: &str| std::env::var_os(k).is_some_and(|v| !v.is_empty());
    if Path::new("/mnt/wslg").exists() && !has("WAYLAND_DISPLAY") && !has("DISPLAY") {
        // SAFETY: called first thing in main, before any other thread exists.
        unsafe {
            std::env::set_var("DISPLAY", ":0");
            std::env::set_var("WAYLAND_DISPLAY", "wayland-0");
            if !has("XDG_RUNTIME_DIR") {
                std::env::set_var("XDG_RUNTIME_DIR", "/mnt/wslg/runtime-dir");
            }
        }
    }
}
