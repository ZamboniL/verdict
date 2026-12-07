// SPDX-License-Identifier: GPL-3.0-or-later
//! For tests: scratch directories and real git repositories to run against.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A new, empty directory in the system temp dir, unique to this call.
pub fn temp_dir(name: &str) -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "verdict-test-{name}-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A new git repository with no commits, on branch `main`.
///
/// A copy of one made once per test run: starting git is slow, on Windows above
/// all, and every test that wants a repository would otherwise start two.
pub fn repo(name: &str) -> PathBuf {
    static TEMPLATE: OnceLock<PathBuf> = OnceLock::new();
    let template = TEMPLATE.get_or_init(|| {
        let dir = temp_dir("template");
        git(&dir, &["init", "-q", "-b", "main"]);
        // Git for Windows turns on line-ending conversion system-wide; tests that
        // want it set it themselves. Disable background maintenance too.
        git(&dir, &["config", "core.autocrlf", "false"]);
        git(&dir, &["config", "gc.auto", "0"]);
        git(&dir, &["config", "maintenance.auto", "false"]);
        dir
    });
    let dir = temp_dir(name);
    copy_git_dir(&template.join(".git"), &dir.join(".git"));
    dir
}

/// Copy the `.git` directory `from` to `to`, without the sample hooks.
fn copy_git_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dest = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            if e.file_name() != "hooks" {
                copy_git_dir(&e.path(), &dest);
            }
        } else {
            std::fs::copy(e.path(), &dest).unwrap_or_else(|err| {
                panic!("copy {} to {}: {err}", e.path().display(), dest.display())
            });
        }
    }
}

/// Run git in `dir` as a test user. Panics with git's error if it fails; returns
/// its output.
pub fn git(dir: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}
