// SPDX-License-Identifier: GPL-3.0-or-later
mod baseline;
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
mod plugins;
mod review;
mod risk;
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
verdict: review AI-written changes hunk by hunk, and send the review to the agent

USAGE:
  verdict [PATH]     Review the changes not reviewed yet (new files included) in the
                     repo containing PATH (default: .), staged and committed ones
                     too. On submit, approved hunks are marked reviewed; nothing in
                     your files or in git changes. The feedback is printed to stdout
                     and saved to .git/verdict-feedback.md
  verdict accept [PATH...]
                     Mark changes as reviewed without a review (see
                     verdict accept --help)
  verdict --staged [PATH]
                     Review staged changes (HEAD -> index; --cached works too)
  verdict RANGE [PATH]
                     Review a commit range: A..B, A.. (to HEAD), ..B (from HEAD),
                     or A...B (from where B branched off A), e.g. HEAD~3..
  verdict show [REV] Review one commit against its parent (default HEAD)
  verdict stash [N]  Review a stash entry (default the latest)
  verdict pr N|OWNER/REPO#N|URL [--base BRANCH] [--post]
                     Review a GitHub pull request or GitLab merge request. Its head
                     is fetched with plain git (no token or gh needed) and diffed
                     from where it left its base branch (--base picks the branch).
                     --post posts the review to GitHub on submit, with gh: line
                     comments, and changes requested when you rejected something
  verdict patch [FILE|-]
                     Review a patch file, or one on stdin
  verdict pager      Review diffs as git's pager:
                       git config --global core.pager \"verdict pager\"
                     Output that isn't a diff goes to $VERDICT_TEXT_PAGER, $PAGER
                     or less -R
  verdict difftool LEFT RIGHT [NAME]
                     Review two files, as git's difftool:
                       git config --global difftool.verdict.cmd \\
                         'verdict difftool \"$LOCAL\" \"$REMOTE\" \"$MERGED\"'
  verdict jj [REV]   Review a Jujutsu revision (default @)

  Every review except a plain `verdict` is feedback only: nothing in git changes,
  and hunks can't be edited.

OPTIONS FOR ANY REVIEW:
  --gui              Review in the native window
  --tui              Review in the terminal
  --watch, -w        Follow the diff while the review is open: new and changed
                     hunks appear, and decisions on unchanged hunks are kept
                     (Ctrl+R reloads by hand)
  -- PATH...         Only review files under these paths
  --agent-context FILE
                     Show the notes in FILE over their hunks: Hunk's agent-context
                     JSON, or a batch of its live comments. `-` reads stdin. Notes
                     written with `verdict note` show without it
  --session ID       Review the changes of this Claude Code session (an id or the
                     start of one) and send the feedback to it
  --no-session       Review every change, and only print the feedback

  Without --gui or --tui: $VERDICT_UI (gui, tui or auto), then `mode` in the [ui]
  section of config.toml, then auto: the window when a display is available, else
  the terminal.

CLAUDE CODE:
  verdict setup      Add verdict's hooks to ~/.claude/settings.json (--project:
                     this repo's .claude/settings.json) and install the skill that
                     teaches the agent `verdict note` (see verdict setup --help)
  verdict hook       The hook entry point for UserPromptSubmit, Stop and
                     SessionEnd (reads the hook's JSON on stdin)
  verdict skill      Print the skill (see verdict skill --help)

  With the hooks set up, a plain `verdict` reviews only the files of the session
  that changed them and sends the feedback back to it: it resumes an ended session
  with `claude --resume`, or queues the feedback for the next prompt in a session
  that's still open.

FOR AGENTS:
  verdict note PATH[:LINE[-END]] SUMMARY [--why TEXT]
                     Explain a change to the reviewer. The note shows over its
                     hunk, in an open review too (see verdict note --help)
  verdict notes      List the agent's notes (--json; --reviewer for the reviewer's
                     unsubmitted decisions; `clear` removes them)

SETUP AND INFORMATION:
  verdict init       Create the config directory with an example config.toml
  verdict langs      List languages (built-in and yours) and grammar warnings
  verdict themes     List syntax themes; * marks the active one
  verdict lang FILE  Show which language FILE is highlighted as
  verdict plugins    List your plugins, what they add, and why any didn't load
  verdict pack flags|command|output
                     What the language packs make of the unreviewed changes, a
                     shell command, or a check's output (see verdict pack --help)

Config lives in ~/.config/verdict (or $XDG_CONFIG_HOME/verdict; %APPDATA%\\verdict
on Windows). Add TextMate grammars to its grammars/ folder, VS Code themes to
themes/, unpacked VS Code extensions to extensions/, and plugins to plugins/: a
folder with a plugin.toml whose language packs add to or replace the built-in
ones.

Documentation: https://zambonil.github.io/verdict/docs/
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
        Some("accept") => {
            return match manual::accept(&raw[1..]) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("verdict: {e}");
                    ExitCode::FAILURE
                }
            };
        }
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
        Some("plugins") => info::plugins(),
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
                        eprintln!(
                            "usage: verdict pr NUMBER|OWNER/REPO#N|URL [--base BRANCH] [--post]"
                        );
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
