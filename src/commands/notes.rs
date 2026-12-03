// SPDX-License-Identifier: GPL-3.0-or-later
//! `verdict note` and `verdict notes`: the agent explains its changes to the
//! reviewer, and either side reads what the other wrote.

use crate::notes::{self, Note, NoteFile};
use crate::{draft, git};
use clap::{Args, Subcommand, ValueEnum, ValueHint};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum Confidence {
    Low,
    Medium,
    High,
}

/// Options for `verdict note`.
#[derive(Args, Debug)]
#[command(
    about = "Explain a change to the reviewer, next to the hunk it's about",
    after_long_help = "\
To answer a question from the reviewer's last review, write the answer as a note on
the same lines: it shows right under the question in the next review.

Notes are kept in .git/verdict/notes.json until a review of those files is
submitted. `verdict notes` lists them."
)]
pub struct NoteArgs {
    /// Reason shown after the summary
    #[arg(long, visible_alias = "rationale", value_name = "TEXT")]
    pub why: Option<String>,
    /// Author name (defaults to $VERDICT_AUTHOR, or Claude inside Claude Code)
    #[arg(long, env = "VERDICT_AUTHOR", value_name = "NAME")]
    pub author: Option<String>,
    /// Confidence level
    #[arg(long, value_enum)]
    pub confidence: Option<Confidence>,
    /// Attach the note to hunk N (starting at 1)
    #[arg(long, value_name = "N", conflicts_with = "old")]
    pub hunk: Option<std::num::NonZeroUsize>,
    /// Line numbers refer to the old (removed) version of the file
    #[arg(long)]
    pub old: bool,
    /// Set the overall summary of the change (shown in the turn panel)
    #[arg(long, conflicts_with_all = ["stdin", "file", "why", "confidence", "hunk", "old"])]
    pub summary: bool,
    /// Set the summary for a single file (shown at the top of its card)
    #[arg(long, conflicts_with_all = ["stdin", "summary", "why", "confidence", "hunk", "old"])]
    pub file: bool,
    /// Read a JSON batch of notes from stdin
    #[arg(long, conflicts_with_all = ["summary", "file", "why", "confidence", "hunk", "old", "pos"])]
    pub stdin: bool,
    /// Target (`PATH[:LINE[-END]]`) followed by the note summary
    #[arg(value_name = "ARGS")]
    pub pos: Vec<String>,
}

/// Options for `verdict notes`.
#[derive(Args, Debug)]
#[command(
    about = "List or clear notes from the agent or reviewer",
    args_conflicts_with_subcommands = true
)]
pub struct NotesArgs {
    /// Output as JSON
    #[arg(long)]
    pub json: bool,
    /// Show the reviewer's unsubmitted decisions and notes
    #[arg(long)]
    pub reviewer: bool,
    #[command(subcommand)]
    pub cmd: Option<NotesCommand>,
}

#[derive(Subcommand, Debug)]
pub enum NotesCommand {
    /// Remove agent notes (all, or only those about the given paths)
    Clear {
        /// Only clear notes for these paths
        #[arg(value_name = "PATH", value_hint = ValueHint::AnyPath)]
        paths: Vec<String>,
    },
}

fn repo_here() -> Result<(PathBuf, PathBuf), String> {
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let repo = git::toplevel(&cwd).ok_or("not inside a git repository")?;
    let repo = std::fs::canonicalize(&repo).unwrap_or(repo);
    Ok((repo, cwd))
}

fn default_author() -> String {
    if std::env::var_os("CLAUDECODE").is_some() {
        "Claude".into()
    } else {
        String::new()
    }
}

fn fail(e: impl std::fmt::Display) -> ExitCode {
    eprintln!("verdict note: {e}");
    ExitCode::FAILURE
}

/// `verdict note ...`.
pub fn note(args: NoteArgs) -> ExitCode {
    match note_inner(args) {
        Ok(msg) => {
            println!("{msg}");
            ExitCode::SUCCESS
        }
        Err(e) => fail(e),
    }
}

fn note_inner(args: NoteArgs) -> Result<String, String> {
    let why = args.why.unwrap_or_default();
    let author = args
        .author
        .filter(|a| !a.trim().is_empty())
        .unwrap_or_else(default_author);
    let confidence = args
        .confidence
        .and_then(|c| c.to_possible_value())
        .map(|v| v.get_name().to_owned())
        .unwrap_or_default();
    let (repo, cwd) = repo_here()?;
    if args.stdin {
        let mut text = String::new();
        std::io::stdin()
            .read_to_string(&mut text)
            .map_err(|e| e.to_string())?;
        let mut batch = notes::parse(&text)?;
        for f in &mut batch.files {
            // Paths in a batch are repo-relative already; tidy "./x" and "\" spellings.
            f.path = f.path.trim_start_matches("./").replace('\\', "/");
            for n in &mut f.annotations {
                if n.author.is_empty() {
                    n.author.clone_from(&author);
                }
            }
        }
        let n = batch.count();
        notes::update(&repo, |all| all.merge(batch))?;
        return Ok(format!("verdict: added {n} note(s)"));
    }
    if args.summary {
        let text = args.pos.join(" ");
        if text.trim().is_empty() {
            return Err("--summary needs the summary text".into());
        }
        notes::update(&repo, |n| n.summary = text.trim().to_owned())?;
        return Ok("verdict: summary saved".into());
    }
    let Some((target, rest)) = args.pos.split_first() else {
        return Err("which file? see `verdict note --help`".into());
    };
    let summary = rest.join(" ");
    if summary.trim().is_empty() {
        return Err("write the note after the file: verdict note PATH:LINE \"why\"".into());
    }
    let (path, lines) = notes::parse_target(&repo, &cwd, target)?;
    if args.file {
        notes::update(&repo, |n| n.set_file_summary(&path, &summary))?;
        return Ok(format!("verdict: summary of {path} saved"));
    }
    let note = Note {
        new_range: lines.filter(|_| !args.old),
        old_range: lines.filter(|_| args.old),
        hunk: if lines.is_some() {
            None
        } else {
            args.hunk.map(std::num::NonZeroUsize::get)
        },
        summary: summary.trim().to_owned(),
        rationale: why.trim().to_owned(),
        author,
        confidence,
    };
    let place = note.place();
    notes::update(&repo, |n| n.add(&path, note))?;
    Ok(if place.is_empty() {
        format!("verdict: note on {path} saved")
    } else {
        format!("verdict: note on {path}, {place}, saved")
    })
}

/// `verdict notes ...`.
pub fn notes(args: NotesArgs) -> ExitCode {
    let (repo, cwd) = match repo_here() {
        Ok(r) => r,
        Err(e) => return fail(e),
    };
    if let Some(NotesCommand::Clear { paths: raw_paths }) = args.cmd {
        let mut paths = Vec::new();
        for p in &raw_paths {
            match notes::parse_target(&repo, &cwd, p) {
                Ok((p, _)) => paths.push(p),
                Err(e) => return fail(e),
            }
        }
        let r = notes::update(&repo, |n| {
            if paths.is_empty() {
                *n = NoteFile::default();
            } else {
                n.forget(&paths.iter().map(String::as_str).collect::<Vec<_>>());
            }
        });
        return match r {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => fail(e),
        };
    }
    if args.reviewer {
        return print_reviewer(&repo, args.json);
    }
    let n = notes::load(&repo);
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&n).unwrap_or_else(|_| "{}".into())
        );
        return ExitCode::SUCCESS;
    }
    if n.is_empty() {
        eprintln!("verdict: no notes from the agent");
        return ExitCode::SUCCESS;
    }
    print!("{}", render(&n));
    ExitCode::SUCCESS
}

/// The notes as text.
pub fn render(n: &NoteFile) -> String {
    let mut s = String::new();
    if !n.summary.is_empty() {
        s.push_str(&format!("Summary: {}\n\n", n.summary));
    }
    for f in &n.files {
        s.push_str(&format!("{}\n", f.path));
        if !f.summary.is_empty() {
            s.push_str(&format!("  {}\n", f.summary));
        }
        for a in &f.annotations {
            let place = a.place();
            let place = if place.is_empty() {
                String::new()
            } else {
                format!("[{place}] ")
            };
            s.push_str(&format!("  {place}{}\n", a.headline()));
            for l in a.rationale.lines() {
                s.push_str(&format!("      {l}\n"));
            }
        }
    }
    s
}

fn print_reviewer(repo: &Path, json: bool) -> ExitCode {
    let items = draft::peek(repo);
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&items).unwrap_or_else(|_| "[]".into())
        );
        return ExitCode::SUCCESS;
    }
    if items.is_empty() {
        eprintln!("verdict: the reviewer has nothing unsubmitted");
        return ExitCode::SUCCESS;
    }
    for i in &items {
        let place = i.line.map(|l| format!(":{l}")).unwrap_or_default();
        let what = if i.path.is_empty() {
            "general".to_owned()
        } else {
            format!("{}{place}", i.path)
        };
        let note = if i.note.is_empty() {
            String::new()
        } else {
            format!(": {}", i.note)
        };
        println!("{what} [{}]{note}", i.decision);
    }
    ExitCode::SUCCESS
}
