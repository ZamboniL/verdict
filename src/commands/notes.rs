// SPDX-License-Identifier: GPL-3.0-or-later
//! `verdict note` and `verdict notes`: the agent explains its changes to the
//! reviewer, and either side reads what the other wrote.

use crate::notes::{self, Note, NoteFile};
use crate::{draft, git};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// `verdict note --help`.
pub const NOTE_HELP: &str = "\
verdict note: explain a change to the reviewer, next to the hunk it's about

USAGE:
  verdict note PATH[:LINE[-END]] SUMMARY [--why TEXT] [--author NAME]
                                 [--old] [--hunk N] [--confidence low|medium|high]
      A note on lines of PATH (of its new version; --old for removed lines), on
      hunk N, or on the whole file. The reviewer sees it over the hunk, next to
      verdict's risk flags, in an open review within a second.
      --why TEXT (or --rationale) is the reason, shown after the summary.
      --author defaults to $VERDICT_AUTHOR, or Claude inside Claude Code.
  verdict note --file PATH SUMMARY
      What changed in PATH and why, shown at the top of its card.
  verdict note --summary SUMMARY
      What the whole change is about, shown in the review's turn panel.
  verdict note --stdin
      Many notes at once, as JSON: Hunk's agent-context file
      ({\"files\":[{\"path\",\"summary\",\"annotations\":[{\"newRange\":[a,b],\"summary\",
      \"rationale\",\"author\"}]}]}) or its live-comment batch
      ({\"comments\":[{\"filePath\",\"newLine\",\"summary\",\"rationale\"}]}).

To answer a question from the reviewer's last review, write the answer as a note on
the same lines: it shows right under the question in the next review.

Notes are kept in .git/verdict/notes.json until a review of those files is
submitted. `verdict notes` lists them.
";

/// `verdict notes --help`.
pub const NOTES_HELP: &str = "\
verdict notes: what the agent and the reviewer wrote

USAGE:
  verdict notes [--json]       The agent's notes waiting for the next review
  verdict notes clear [PATH...]
                               Remove them (all, or only those about PATH)
  verdict notes --reviewer [--json]
                               The reviewer's unsubmitted decisions and notes, from
                               the review that's open (or was closed unsubmitted)
";

fn repo_here() -> Result<(PathBuf, PathBuf), String> {
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let repo = git::toplevel(&cwd).ok_or("not inside a git repository")?;
    let repo = std::fs::canonicalize(&repo).unwrap_or(repo);
    Ok((repo, cwd))
}

fn default_author() -> String {
    if let Ok(a) = std::env::var("VERDICT_AUTHOR")
        && !a.trim().is_empty()
    {
        return a;
    }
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
pub fn note(args: &[String]) -> ExitCode {
    match note_inner(args) {
        Ok(msg) => {
            println!("{msg}");
            ExitCode::SUCCESS
        }
        Err(e) => fail(e),
    }
}

fn note_inner(args: &[String]) -> Result<String, String> {
    let mut why = String::new();
    let mut author = default_author();
    let mut confidence = String::new();
    let mut old = false;
    let mut hunk = None;
    let mut summary_mode = false;
    let mut file_mode = false;
    let mut stdin = false;
    let mut pos: Vec<&str> = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut val = |name: &str| {
            it.next()
                .map(String::as_str)
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match a.as_str() {
            "-h" | "--help" => return Ok(NOTE_HELP.trim_end().to_owned()),
            "--why" | "--rationale" => why = val(a)?.to_owned(),
            "--author" => author = val(a)?.to_owned(),
            "--confidence" => {
                confidence = val(a)?.to_owned();
                if !["low", "medium", "high"].contains(&confidence.as_str()) {
                    return Err("--confidence is low, medium or high".into());
                }
            }
            "--hunk" => {
                hunk = Some(
                    val(a)?
                        .parse::<usize>()
                        .ok()
                        .filter(|n| *n > 0)
                        .ok_or("--hunk needs a hunk number, from 1")?,
                )
            }
            "--old" => old = true,
            "--summary" => summary_mode = true,
            "--file" => file_mode = true,
            "--stdin" => stdin = true,
            s if s.starts_with("--") => return Err(format!("unknown option {s}")),
            s => pos.push(s),
        }
    }
    let (repo, cwd) = repo_here()?;
    if stdin {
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
    if summary_mode {
        let text = pos.join(" ");
        if text.trim().is_empty() {
            return Err("--summary needs the summary text".into());
        }
        notes::update(&repo, |n| n.summary = text.trim().to_owned())?;
        return Ok("verdict: summary saved".into());
    }
    let Some((target, rest)) = pos.split_first() else {
        return Err(format!(
            "which file? see verdict note --help\n\n{NOTE_HELP}"
        ));
    };
    let summary = rest.join(" ");
    if summary.trim().is_empty() {
        return Err("write the note after the file: verdict note PATH:LINE \"why\"".into());
    }
    let (path, lines) = notes::parse_target(&repo, &cwd, target)?;
    if file_mode {
        notes::update(&repo, |n| n.set_file_summary(&path, &summary))?;
        return Ok(format!("verdict: summary of {path} saved"));
    }
    let note = Note {
        new_range: lines.filter(|_| !old),
        old_range: lines.filter(|_| old),
        hunk: if lines.is_some() { None } else { hunk },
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
pub fn notes(args: &[String]) -> ExitCode {
    let json = args.iter().any(|a| a == "--json");
    let reviewer = args.iter().any(|a| a == "--reviewer");
    let rest: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("{NOTES_HELP}");
        return ExitCode::SUCCESS;
    }
    let (repo, cwd) = match repo_here() {
        Ok(r) => r,
        Err(e) => return fail(e),
    };
    if rest.first().map(|s| s.as_str()) == Some("clear") {
        let mut paths = Vec::new();
        for p in &rest[1..] {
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
    if reviewer {
        return print_reviewer(&repo, json);
    }
    let n = notes::load(&repo);
    if json {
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
