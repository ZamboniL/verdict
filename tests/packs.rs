// SPDX-License-Identifier: GPL-3.0-or-later
//! The language pack cases of `tests/packs/`, run against the built binary through
//! `verdict pack`, one test each: `cargo test --test packs php/var_dump` runs one.
//!
//! A `[[case]]` commits its `old` file to a new repository, writes `new` over it
//! (or deletes it) and asks `verdict pack flags` what a review would flag. A
//! `[[command]]` goes to `verdict pack command`, an `[[output]]` to
//! `verdict pack output`. See tests/packs/README.md for the format.

use libtest_mimic::{Arguments, Failed, Trial};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// A file of `tests/packs/`: one pack's cases.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct PackCases {
    pack: String,
    #[serde(default, rename = "case")]
    cases: Vec<Case>,
    #[serde(default, rename = "command")]
    commands: Vec<CommandCase>,
    #[serde(default, rename = "output")]
    outputs: Vec<OutputCase>,
}

/// A change to one file, and exactly the flags it should raise.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    name: String,
    path: String,
    #[serde(default)]
    old: String,
    #[serde(default)]
    new: String,
    /// The whole file was deleted (`old` is what it held).
    #[serde(default)]
    deleted: bool,
    flags: Vec<String>,
}

/// A shell command and what it should count as: `test`, `lint`, `build` or
/// `other` (an install is `other`).
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct CommandCase {
    run: String,
    kind: String,
}

/// A check's output and whether it shows a failure.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct OutputCase {
    text: String,
    failed: bool,
}

fn main() {
    let args = Arguments::from_args();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/packs");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "toml"))
        .collect();
    files.sort();
    let mut trials = Vec::new();
    for p in files {
        let shown = p.file_name().unwrap().to_string_lossy().into_owned();
        let set: PackCases = toml::from_str(&std::fs::read_to_string(&p).unwrap())
            .unwrap_or_else(|e| panic!("{shown}: {e}"));
        let pack = set.pack;
        for (i, c) in set.cases.into_iter().enumerate() {
            let scratch = format!("{pack}-{i}");
            trials.push(Trial::test(format!("{pack}/{}", c.name), move || {
                case(&scratch, &c)
            }));
        }
        for c in set.commands {
            trials.push(Trial::test(
                format!("{pack}/command {}", c.run),
                move || {
                    let got = verdict(&["pack", "command", &c.run], None, None)?;
                    check(&c.kind, got.trim())
                },
            ));
        }
        for (i, o) in set.outputs.into_iter().enumerate() {
            trials.push(Trial::test(format!("{pack}/output {}", i + 1), move || {
                let got = verdict(&["pack", "output"], None, Some(&o.text))?;
                let want = if o.failed { "failed" } else { "passed" };
                check(want, got.trim())
            }));
        }
    }
    libtest_mimic::run(&args, trials).exit();
}

/// Make the change of `c` in a new repository and compare the flags on it.
fn case(scratch: &str, c: &Case) -> Result<(), Failed> {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("packs")
        .join(scratch);
    let _ = std::fs::remove_dir_all(&root);
    let repo = root.join("repo");
    let file = repo.join(&c.path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    // No user or system git config, and no verdict config, so only the pack decides.
    std::fs::write(root.join("gitconfig"), "").unwrap();
    git(&root, &repo, &["init", "-q"])?;
    std::fs::write(&file, &c.old).unwrap();
    git(&root, &repo, &["add", "-A"])?;
    git(&root, &repo, &["commit", "-q", "-m", "old"])?;
    if c.deleted {
        std::fs::remove_file(&file).unwrap();
    } else {
        std::fs::write(&file, &c.new).unwrap();
    }
    let out = verdict(&["pack", "flags"], Some((&root, &repo)), None)?;
    let mut got: Vec<&str> = out
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .filter(|(path, _)| *path == c.path)
        .map(|(_, flag)| flag)
        .collect();
    got.sort();
    got.dedup();
    let mut want: Vec<&str> = c.flags.iter().map(String::as_str).collect();
    want.sort();
    want.dedup();
    check(&format!("{want:?}"), &format!("{got:?}"))
}

fn check(want: &str, got: &str) -> Result<(), Failed> {
    if want == got {
        Ok(())
    } else {
        Err(format!("want {want}, got {got}").into())
    }
}

/// Keep `cmd` away from the user's own config: git's and verdict's live in `root`.
fn isolate(cmd: &mut Command, root: &Path) {
    cmd.env("HOME", root)
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env("APPDATA", root.join("config"))
        .env("GIT_CONFIG_GLOBAL", root.join("gitconfig"))
        .env("GIT_CONFIG_NOSYSTEM", "1");
}

fn git(root: &Path, repo: &Path, args: &[&str]) -> Result<(), Failed> {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(repo).args([
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@t",
        "-c",
        "core.autocrlf=false",
    ]);
    isolate(&mut cmd, root);
    let out = cmd.args(args).output()?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!("git {args:?}: {}", String::from_utf8_lossy(&out.stderr)).into())
    }
}

/// Run the built verdict, in `repo` when given, with `stdin` piped in. Returns
/// what it printed.
fn verdict(
    args: &[&str],
    repo: Option<(&Path, &Path)>,
    stdin: Option<&str>,
) -> Result<String, Failed> {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_verdict"));
    cmd.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some((root, repo)) = repo {
        cmd.current_dir(repo);
        isolate(&mut cmd, root);
    }
    let mut child = cmd.spawn()?;
    {
        use std::io::Write;
        let mut pipe = child.stdin.take().unwrap();
        pipe.write_all(stdin.unwrap_or("").as_bytes())?;
    }
    let out = child.wait_with_output()?;
    if !out.status.success() {
        return Err(format!("verdict {args:?}: {}", String::from_utf8_lossy(&out.stderr)).into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}
