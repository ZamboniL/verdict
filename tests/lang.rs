// SPDX-License-Identifier: GPL-3.0-or-later
//! `verdict lang FILE` matches path associations however FILE is spelled, and
//! whether or not it exists.

use std::path::Path;
use std::process::Command;

fn lang(root: &Path, dir: &Path, file: &str) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_verdict"))
        .args(["lang", file])
        .current_dir(dir)
        .env("HOME", root)
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env("APPDATA", root.join("config"))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

#[test]
fn a_missing_file_matches_path_associations_however_it_is_spelled() {
    let root = std::env::temp_dir().join(format!("verdict-lang-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let repo = root.join("repo");
    std::fs::create_dir_all(repo.join("docker/a")).unwrap();
    std::fs::create_dir_all(repo.join("sub")).unwrap();
    std::fs::create_dir_all(root.join("config/verdict")).unwrap();
    std::fs::write(
        root.join("config/verdict/config.toml"),
        "[languages]\n\"docker/**/*.env\" = \"shellscript\"\n",
    )
    .unwrap();
    let ok = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&repo)
        .status()
        .unwrap();
    assert!(ok.success());
    assert_eq!(lang(&root, &repo, "docker/a/nonexist.env"), "shellscript");
    assert_eq!(lang(&root, &repo, "./docker/a/nonexist.env"), "shellscript");
    let abs = repo.join("docker/a/nonexist.env");
    assert_eq!(lang(&root, &repo, abs.to_str().unwrap()), "shellscript");
    assert_eq!(
        lang(&root, &repo.join("sub"), "../docker/a/nonexist.env"),
        "shellscript"
    );
    let _ = std::fs::remove_dir_all(&root);
}
