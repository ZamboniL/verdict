// SPDX-License-Identifier: GPL-3.0-or-later
//! `verdict pack`: what the language packs make of a change, a command or a check's
//! output, printed plainly instead of shown in a review. For writing and testing
//! packs; `tests/packs.rs` drives the built-in ones through it.

use crate::{config, diff, git, packs, risk, turn};
use clap::{Args, Subcommand, ValueHint};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// Options for `verdict pack`.
#[derive(Args, Debug)]
#[command(about = "Inspect what language packs make of a change, command, or check output")]
pub struct PackArgs {
    #[command(subcommand)]
    pub cmd: PackCommand,
}

#[derive(Subcommand, Debug)]
pub enum PackCommand {
    /// Print risk flags raised on unreviewed changes (file<TAB>flag)
    Flags {
        /// Repository path (default: .)
        #[arg(value_name = "PATH", value_hint = ValueHint::DirPath)]
        path: Option<PathBuf>,
    },
    /// Classify a shell command as test, lint, build, or other
    Command {
        /// Shell command words
        #[arg(
            required = true,
            trailing_var_arg = true,
            allow_hyphen_values = true,
            value_hint = ValueHint::CommandWithArguments
        )]
        command: Vec<String>,
    },
    /// Classify a check's output on stdin as failed or passed
    Output,
}

/// `verdict pack ARGS...`.
pub fn run(args: PackArgs) -> ExitCode {
    match args.cmd {
        PackCommand::Flags { path } => {
            let path = path.as_deref().unwrap_or(Path::new("."));
            match flags(path) {
                Ok(lines) => {
                    for l in lines {
                        println!("{l}");
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("verdict: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        PackCommand::Command { command } => {
            println!("{}", name(turn::classify(&command.join(" "))));
            ExitCode::SUCCESS
        }
        PackCommand::Output => {
            let mut text = String::new();
            if let Err(e) = std::io::stdin().read_to_string(&mut text) {
                eprintln!("verdict: {e}");
                return ExitCode::FAILURE;
            }
            let failed = packs::shows_failure(&text);
            println!("{}", if failed { "failed" } else { "passed" });
            ExitCode::SUCCESS
        }
    }
}

/// `path<TAB>flag` for each flag on the unreviewed changes of the repo holding `path`,
/// analyzed as a review of them would be.
fn flags(path: &Path) -> Result<Vec<String>, String> {
    let repo = git::toplevel(path)
        .ok_or_else(|| format!("{} is not inside a git repository", path.display()))?;
    let files = diff::load(&repo, &git::Source::Worktree, None)?;
    let insight = risk::analyze(Some(&repo), &files, &config::load());
    Ok(files
        .iter()
        .zip(insight)
        .flat_map(|(f, ins)| {
            ins.flags
                .into_iter()
                .map(move |fl| format!("{}\t{}", f.path, name(fl.kind)))
        })
        .collect())
}

/// A kind by its serde name, the word the pack cases use (`escape_hatch`, `other`).
fn name(kind: impl serde::Serialize) -> String {
    match serde_json::to_value(kind) {
        Ok(serde_json::Value::String(s)) => s,
        _ => unreachable!("kinds serialize as strings"),
    }
}
