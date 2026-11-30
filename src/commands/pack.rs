// SPDX-License-Identifier: GPL-3.0-or-later
//! `verdict pack`: what the language packs make of a change, a command or a check's
//! output, printed plainly instead of shown in a review. For writing and testing
//! packs; `tests/packs.rs` drives the built-in ones through it.

use crate::{config, diff, git, packs, risk, turn};
use std::io::Read;
use std::path::Path;
use std::process::ExitCode;

/// `verdict pack --help`, also printed on a usage error.
pub const PACK_HELP: &str = "\
verdict pack: what the language packs make of a change, a command or an output

USAGE:
  verdict pack flags [PATH]
      The flags a review would raise on the unreviewed changes of the repo holding
      PATH (default .), one per line: the file, a tab, the flag (escape_hatch,
      test_removed, ...). A file with no flags prints nothing.
  verdict pack command COMMAND...
      What a shell command counts as when the agent runs it: test, lint, build
      or other.
  verdict pack output
      Whether a check's output on stdin shows a failure: failed or passed.
";

/// `verdict pack ARGS...`.
pub fn run(args: &[String]) -> ExitCode {
    let usage = || {
        eprint!("{PACK_HELP}");
        ExitCode::FAILURE
    };
    match args.first().map(String::as_str) {
        Some("-h" | "--help") => {
            print!("{PACK_HELP}");
            ExitCode::SUCCESS
        }
        Some("flags") if args.len() <= 2 => {
            let path = Path::new(args.get(1).map_or(".", String::as_str));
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
        Some("command") if args.len() > 1 => {
            println!("{}", name(turn::classify(&args[1..].join(" "))));
            ExitCode::SUCCESS
        }
        Some("output") if args.len() == 1 => {
            let mut text = String::new();
            if let Err(e) = std::io::stdin().read_to_string(&mut text) {
                eprintln!("verdict: {e}");
                return ExitCode::FAILURE;
            }
            let failed = packs::shows_failure(&text);
            println!("{}", if failed { "failed" } else { "passed" });
            ExitCode::SUCCESS
        }
        _ => usage(),
    }
}

/// `path<TAB>flag` for each flag on the unreviewed changes of the repo holding `path`,
/// analyzed as a review of them would be.
fn flags(path: &Path) -> Result<Vec<String>, String> {
    let repo = git::toplevel(path)
        .ok_or_else(|| format!("{} is not inside a git repository", path.display()))?;
    let files = diff::load(&repo, &git::Source::Worktree, None)?;
    let insight = risk::analyze(Some(&repo), &files, &config::load(), None);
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
