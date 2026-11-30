// SPDX-License-Identifier: GPL-3.0-or-later
//! `verdict [--staged | RANGE] [PATH]`: a review started by hand, of a session's
//! changes when it can tell whose they are.

use super::sources::{self, Input};
use crate::diff::FileDiff;
use crate::ui::{self, Choice};
use crate::watch::{self, Watch};
use crate::{config, diff, git, handoff, review, session, turn};
use std::collections::HashSet;
use std::path::Path;

/// How a review by hand was asked for, besides its range and path.
#[derive(Default)]
pub struct Opts {
    pub staged: bool,
    pub flag: Option<Choice>,
    pub sess: SessionArg,
    /// A file of notes about the change (`--agent-context`), `-` for stdin.
    pub agent_context: Option<String>,
    /// What to review, when it's not the working tree, the index or a range.
    pub input: Input,
    /// Only files under these paths (`-- PATH...`).
    pub pathspec: Vec<String>,
    /// The base branch of a pull request (`--base`).
    pub base: Option<String>,
    /// Follow the diff while the review is open (`--watch`).
    pub watch: bool,
    /// Post the review to the pull request (`verdict pr N --post`).
    pub post: bool,
}

/// `verdict accept --help`.
pub const ACCEPT_HELP: &str = "\
verdict accept: mark changes as reviewed without reviewing them

USAGE:
  verdict accept [PATH...]
      Take the working tree's version of every changed file under PATH (default:
      the current directory) as reviewed. They leave the review until they change
      again. Git's index isn't touched.

verdict compares the working tree with a baseline of its own, in
.git/verdict/index, not with git's index, so staging or committing a change
doesn't take it out of review. Use this for changes you've checked another way,
such as your own commits.
";

/// `verdict accept [PATH...]`: paths are relative to the current directory.
pub fn accept(args: &[String]) -> Result<(), String> {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("{ACCEPT_HELP}");
        return Ok(());
    }
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let repo = git::toplevel(&cwd).ok_or("not inside a git repository")?;
    let prefix = git::run(&cwd, &["rev-parse", "--show-prefix"])?;
    let prefix = String::from_utf8_lossy(&prefix).trim().to_owned();
    let paths: Vec<String> = if args.is_empty() {
        vec![if prefix.is_empty() {
            ".".into()
        } else {
            prefix
        }]
    } else {
        args.iter().map(|a| format!("{prefix}{a}")).collect()
    };
    crate::baseline::accept(&repo, &paths)?;
    Ok(())
}

/// Which session a review by hand sends its feedback to.
#[derive(Default)]
pub enum SessionArg {
    /// The session whose changes are on disk, if any.
    #[default]
    Auto,
    /// This one (an id or the start of one).
    Id(String),
    /// None: review everything and print the feedback.
    Off,
}

/// The session whose changes a review by hand is about, and the files it changed.
fn pick_session(
    repo: &Path,
    arg: SessionArg,
) -> Result<Option<(String, handoff::Owner, HashSet<String>)>, String> {
    if matches!(arg, SessionArg::Off) {
        return Ok(None);
    }
    let now = session::snapshot(repo)?;
    let mut found = handoff::attribute(repo, &now);
    if let SessionArg::Id(id) = arg {
        let Some((id, _)) = handoff::find(repo, &id) else {
            return Err(format!("no session matching {id} has changes in this repo"));
        };
        return match found.into_iter().find(|f| f.id == id) {
            Some(f) => Ok(Some((f.id, f.owner, f.files))),
            None => Err(format!(
                "session {id} has no changes left on disk as it made them"
            )),
        };
    }
    if found.is_empty() {
        return Ok(None);
    }
    let f = found.remove(0);
    let others = now.len() - f.files.len();
    eprintln!(
        "verdict: reviewing the changes of session {}",
        f.owner.label(&f.id)
    );
    for o in &found {
        eprintln!(
            "  also changed by session {}: verdict --session {}",
            o.owner.label(&o.id),
            o.id
        );
    }
    if others > 0 && found.is_empty() {
        eprintln!(
            "  {others} other changed file(s) not from this session: verdict --no-session reviews everything"
        );
    }
    Ok(Some((f.id, f.owner, f.files)))
}

/// `verdict [--staged] [RANGE] [PATH]`: an argument that isn't an existing path and
/// contains ".." is a range.
pub fn run(args: &[String], opts: Opts) -> Result<(), String> {
    let Opts {
        staged,
        flag,
        sess,
        agent_context,
        input,
        pathspec,
        base,
        watch,
        post,
    } = opts;
    if post && !matches!(input, Input::Pr(_)) {
        return Err("--post only works with verdict pr".into());
    }
    let extra_notes = match agent_context.as_deref() {
        None => crate::notes::NoteFile::default(),
        Some(p) => {
            let text = if p == "-" {
                let mut t = String::new();
                std::io::Read::read_to_string(&mut std::io::stdin(), &mut t)
                    .map_err(|e| format!("--agent-context: {e}"))?;
                t
            } else {
                std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"))?
            };
            crate::notes::parse(&text).map_err(|e| format!("{p}: {e}"))?
        }
    };
    let (ranges, paths): (Vec<&String>, Vec<&String>) = args
        .iter()
        .partition(|a| a.contains("..") && !Path::new(a.as_str()).exists());
    if ranges.len() > 1
        || paths.len() > 1
        || (staged && !ranges.is_empty())
        || (input != Input::Default && (staged || !ranges.is_empty()))
    {
        return Err("usage: verdict [--staged | RANGE] [PATH]   (see verdict --help)".into());
    }
    let path = Path::new(paths.first().map_or(".", |p| p.as_str()));
    let mut github = None;
    let (repo, source, files, picked) = match sources::resolve(&input, path, base.as_deref())? {
        Some(r) => {
            github = r.github;
            if let SessionArg::Id(_) = sess {
                return Err("--session only works for unreviewed changes".into());
            }
            let files = match r.files {
                Some(f) => f,
                None => diff::load(&r.repo, &r.source, None)?,
            };
            (r.repo, r.source, files, None)
        }
        None => {
            let repo = git::toplevel(path)
                .ok_or_else(|| format!("{} is not inside a git repository", path.display()))?;
            let source = match ranges.first() {
                Some(r) => git::parse_range(&repo, r)?,
                None if staged => git::Source::Staged,
                None => git::Source::Worktree,
            };
            let picked = if source == git::Source::Worktree {
                pick_session(&repo, sess)?
            } else if let SessionArg::Id(_) = sess {
                return Err("--session only works for the working tree's changes".into());
            } else {
                None
            };
            let only = picked.as_ref().map(|(_, _, files)| files);
            let files = diff::load(&repo, &source, only)?;
            (repo, source, files, picked)
        }
    };
    let only = picked.as_ref().map(|(_, _, files)| files.clone());
    let follow = Watch::new(&repo, &source, only, repo_paths(&pathspec, &repo));
    let files: Vec<FileDiff> = files
        .into_iter()
        .filter(|f| follow.wants(&f.path, f.old_path.as_deref()))
        .collect();
    if watch && !watch::watchable(&source) {
        return Err(format!(
            "--watch follows the working tree or staged changes; {} doesn't change",
            source.describe()
        ));
    }
    if files.is_empty() && watch {
        eprintln!("verdict: nothing to review yet; watching for changes");
    } else if files.is_empty() {
        match &source {
            git::Source::Worktree => eprintln!("verdict: no unreviewed changes"),
            git::Source::Range { label, .. } => {
                eprintln!("verdict: no changes in {label} to review");
            }
            s => eprintln!("verdict: no {} to review", s.describe()),
        }
        return Ok(());
    }
    let cfg = ui::ui_config();
    let choice = ui::choice(flag, &cfg);
    let mut review = review::Review::new(files, cfg.split, source);
    review.auto_split = cfg.auto_split;
    review.cfg = config::load();
    review.extra_notes = extra_notes;
    if post {
        review.github = Some(github.ok_or(
            "can't tell which GitHub repository the pull request is in; use OWNER/REPO#N",
        )?);
    }
    if watch::watchable(&review.source) {
        review.watch = Some(follow);
        review.auto_reload = watch;
    }
    let mode = match &picked {
        Some((id, owner, _)) => {
            review.session = Some(owner.label(id));
            review.agent_message = owner.last_reply();
            review.turn = owner
                .transcript
                .as_deref()
                .and_then(|t| turn::read(Path::new(t), &repo, owner.turn_from, owner.turn_to));
            review.prior = owner.asked.clone();
            ui::Mode::Session
        }
        None => ui::Mode::Manual,
    };
    review.prepare(&repo);
    let review_target = review.github.clone();
    let outcome = ui::run(repo.clone(), review, mode, choice, &cfg)?;
    // The review changed files: keep what's left of them as the session's.
    if let (Some((id, _, files)), Some(_)) = (&picked, &outcome)
        && let Ok(snap) = session::snapshot(&repo)
    {
        handoff::update(&repo, id, |o| o.track(files, &snap));
    }
    if let Some(Some(gh)) = outcome.as_ref().map(|o| o.github.as_ref()) {
        let t = review_target.as_ref().expect("set with --post");
        match crate::github::post(t, gh) {
            Ok(url) => eprintln!("verdict: review posted to {}#{} {url}", t.slug, t.number),
            Err(e) => {
                eprintln!("verdict: {e}");
                // Keep the review, so the work isn't lost and can be posted again.
                let dir = git::git_dir(&repo).unwrap_or_else(|| repo.clone());
                match crate::github::save_unposted(&dir, t, gh) {
                    Ok((file, cmd)) => eprintln!(
                        "verdict: the review is saved in {}; to post it again:\n  {cmd}",
                        file.display()
                    ),
                    Err(e) => eprintln!("verdict: could not save the review: {e}"),
                }
            }
        }
    }
    let Some(ui::Outcome {
        message: Some(m),
        asked,
        ..
    }) = outcome
    else {
        return Ok(());
    };
    if let Some(p) = git::git_dir(&repo) {
        let saved = p.join("verdict-feedback.md");
        if let Err(e) = std::fs::write(&saved, &m) {
            eprintln!("verdict: could not save {}: {e}", saved.display());
        }
    }
    match &picked {
        Some((id, owner, _)) => {
            handoff::update(&repo, id, |o| o.asked = asked);
            // Doesn't return when it resumes the session in this terminal.
            let said = handoff::deliver(&repo, id, owner, &m, &cfg.terminal);
            eprintln!("verdict: {said}");
        }
        None => print!("{m}"),
    }
    Ok(())
}

/// `pathspec` (paths relative to the current directory) as repo paths.
fn repo_paths(pathspec: &[String], repo: &Path) -> Vec<String> {
    let cwd = std::env::current_dir().unwrap_or_else(|_| repo.to_path_buf());
    let repo = std::fs::canonicalize(repo).unwrap_or_else(|_| repo.to_path_buf());
    pathspec
        .iter()
        .map(|p| {
            crate::session::repo_path(&repo, &cwd.join(p))
                .unwrap_or_else(|| p.trim_start_matches("./").to_owned())
        })
        .collect()
}
