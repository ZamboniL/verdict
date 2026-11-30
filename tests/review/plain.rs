// SPDX-License-Identifier: GPL-3.0-or-later
//! `verdict` run by hand: what it shows, and what submitting records.

use crate::harness::*;

#[test]
fn plain_shows_edits_new_and_deleted_files_with_their_content() {
    let w = World::with(
        "plain-basic",
        &[("a.txt", "one\ntwo\n"), ("gone.txt", "bye\n")],
    );
    w.write("a.txt", "one\nTWO\n");
    w.write("b.txt", "fresh\n");
    w.remove("gone.txt");
    let mut r = w.review(&[]);
    let s = r.open().unwrap();
    assert_eq!(s.files(), ["a.txt", "b.txt", "gone.txt"]);
    assert_eq!(s.status("a.txt"), "M");
    assert_eq!(s.old("a.txt"), "one\ntwo\n");
    assert_eq!(s.new_side("a.txt").as_deref(), Some("one\nTWO\n"));
    assert_eq!(s.changes("a.txt"), ["-two", "+TWO"]);
    assert_eq!(s.status("b.txt"), "A");
    assert_eq!(s.changes("b.txt"), ["+fresh"]);
    assert_eq!(s.status("gone.txt"), "D");
    assert_eq!(s.new_side("gone.txt"), None);
    assert_eq!(s.changes("gone.txt"), ["-bye"]);
    // Nothing decided, nothing to send.
    assert_eq!(r.submit(), None);
    r.finish();
}

#[test]
fn plain_with_nothing_changed_opens_nothing() {
    let w = World::with("plain-empty", &[("a.txt", "one\n")]);
    let out = w.verdict_quiet(&[]);
    assert!(String::from_utf8_lossy(&out.stderr).contains("no unreviewed changes"));
}

#[test]
fn ignored_files_and_unchanged_touches_are_left_out() {
    let w = World::with(
        "plain-ignored",
        &[(".gitignore", "*.log\n"), ("a.txt", "one\n")],
    );
    w.write("debug.log", "noise\n");
    // Same content, new modification time: git's stat data is stale.
    let f = std::fs::File::options()
        .write(true)
        .open(w.repo.join("a.txt"))
        .unwrap();
    f.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(5))
        .unwrap();
    w.verdict_quiet(&[]);
}

#[test]
fn an_approved_hunk_leaves_and_the_rest_stays_with_the_approval_as_old_side() {
    let w = World::with("plain-partial", &[("a.txt", &ten())]);
    w.write("a.txt", &ten_with(&[(1, "first"), (10, "last")]));
    let mut r = w.review(&[]);
    let s = r.open().unwrap();
    assert_eq!(s.hunks("a.txt"), 2);
    r.approve("a.txt", 0);
    r.reject("a.txt", 1, "keep line 10");
    let msg = r.submit().unwrap();
    assert!(msg.contains("keep line 10"), "{msg}");
    r.finish();

    let mut r = w.review(&[]);
    let s = r.open().unwrap();
    assert_eq!(s.hunks("a.txt"), 1);
    assert_eq!(s.changes("a.txt"), ["-line 10", "+last"]);
    // The approved hunk is part of the old side now.
    assert_eq!(s.old("a.txt"), ten_with(&[(1, "first")]));
    r.quit();
    r.finish();
}

#[test]
fn a_later_edit_to_an_approved_file_shows_only_the_new_change() {
    let w = World::with("plain-later", &[("a.txt", "one\n")]);
    w.write("a.txt", "one\ntwo\n");
    w.write("new.txt", &ten());
    let mut r = w.review(&[]);
    r.open().unwrap();
    r.approve_all();
    r.submit();
    r.finish();
    w.verdict_quiet(&[]);

    w.write("a.txt", "one\ntwo\nthree\n");
    w.write("new.txt", &ten_with(&[(5, "five")]));
    let mut r = w.review(&[]);
    let s = r.open().unwrap();
    assert_eq!(s.changes("a.txt"), ["+three"]);
    assert_eq!(s.old("a.txt"), "one\ntwo\n");
    // A new file approved whole shows only the edit, not the file again.
    assert_eq!(s.status("new.txt"), "M");
    assert_eq!(s.changes("new.txt"), ["-line 5", "+five"]);
    r.quit();
    r.finish();
}

#[test]
fn undoing_an_approved_change_shows_the_undo() {
    let w = World::with("plain-undo", &[("a.txt", "one\n")]);
    w.write("a.txt", "one\ntwo\n");
    w.write("other.txt", "x\n");
    let mut r = w.review(&[]);
    r.open().unwrap();
    r.approve("a.txt", 0);
    r.submit();
    r.finish();

    w.write("a.txt", "one\n");
    let mut r = w.review(&[]);
    let s = r.open().unwrap();
    assert_eq!(s.files(), ["a.txt", "other.txt"]);
    assert_eq!(s.changes("a.txt"), ["-two"]);
    r.quit();
    r.finish();
}

#[test]
fn staged_and_committed_changes_stay_until_reviewed() {
    let w = World::with("plain-staged", &[("a.txt", "one\n"), ("b.txt", "b\n")]);
    // The base is set the first time verdict looks.
    w.verdict_quiet(&[]);
    w.write("a.txt", "one\nstaged\n");
    w.git(&["add", "a.txt"]);
    w.write("b.txt", "b\ncommitted\n");
    w.git(&["commit", "-qam", "agent work"]);
    let mut r = w.review(&[]);
    let s = r.open().unwrap();
    assert_eq!(s.files(), ["a.txt", "b.txt"]);
    assert_eq!(s.changes("a.txt"), ["+staged"]);
    assert_eq!(s.changes("b.txt"), ["+committed"]);
    assert_eq!(s.old("b.txt"), "b\n");
    // Leaving one unreviewed keeps the commit in review.
    r.approve("a.txt", 0);
    r.submit();
    r.finish();
    let mut r = w.review(&[]);
    let s = r.open().unwrap();
    assert_eq!(s.files(), ["b.txt"]);
    // Approving everything takes it out for good.
    r.approve_all();
    r.submit();
    r.finish();
    w.verdict_quiet(&[]);
    assert_eq!(w.read("b.txt"), "b\ncommitted\n");
}

#[test]
fn a_review_changes_nothing_in_the_tree_or_in_git() {
    let w = World::with("plain-untouched", &[("a.txt", &ten())]);
    w.write("a.txt", &ten_with(&[(1, "first"), (10, "last")]));
    w.write("b.txt", "new\n");
    let index = std::fs::read(w.repo.join(".git/index")).unwrap();
    let head = w.git(&["rev-parse", "HEAD"]);
    let status = w.git(&["status", "--porcelain"]);
    let mut r = w.review(&[]);
    r.open().unwrap();
    r.approve("a.txt", 0);
    r.reject("a.txt", 1, "no");
    r.reject("b.txt", 0, "drop it");
    r.submit();
    r.finish();
    assert_eq!(w.read("a.txt"), ten_with(&[(1, "first"), (10, "last")]));
    assert_eq!(w.read("b.txt"), "new\n");
    assert_eq!(std::fs::read(w.repo.join(".git/index")).unwrap(), index);
    assert_eq!(w.git(&["rev-parse", "HEAD"]), head);
    assert_eq!(w.git(&["status", "--porcelain"]), status);
}

#[test]
fn renames_show_as_one_file_and_approving_takes_the_move() {
    let body = lines(&["alpha", "beta", "gamma", "delta", "epsilon", "zeta"]);
    let w = World::with("plain-rename", &[("old.txt", &body)]);
    w.remove("old.txt");
    w.write("sub/new.txt", &body.replace("delta", "DELTA"));
    let mut r = w.review(&[]);
    let s = r.open().unwrap();
    assert_eq!(s.files(), ["sub/new.txt"]);
    assert_eq!(s.status("sub/new.txt"), "R");
    assert_eq!(s.file("sub/new.txt")["old_path"], "old.txt");
    assert_eq!(s.changes("sub/new.txt"), ["-delta", "+DELTA"]);
    r.approve_all();
    r.submit();
    r.finish();
    w.verdict_quiet(&[]);
}

#[test]
fn binary_files_show_as_one_hunk() {
    let w = World::with("plain-binary", &[("a.txt", "x\n")]);
    std::fs::write(w.repo.join("img.bin"), [0u8, 159, 146, 150, 0, 1]).unwrap();
    let mut r = w.review(&[]);
    let s = r.open().unwrap();
    assert!(s.file("img.bin")["binary"].as_bool().unwrap());
    assert_eq!(s.hunks("img.bin"), 1);
    r.approve_all();
    r.submit();
    r.finish();
    w.verdict_quiet(&[]);
}

#[test]
fn a_pathspec_limits_the_review() {
    let w = World::with(
        "plain-pathspec",
        &[("src/a.rs", "a\n"), ("docs/b.md", "b\n")],
    );
    w.write("src/a.rs", "a2\n");
    w.write("docs/b.md", "b2\n");
    let mut r = w.review(&["--", "src"]);
    assert_eq!(r.open().unwrap().files(), ["src/a.rs"]);
    r.quit();
    r.finish();
}

#[test]
fn an_unsubmitted_review_comes_back() {
    let w = World::with("plain-draft", &[("a.txt", &ten())]);
    w.write("a.txt", &ten_with(&[(1, "first"), (10, "last")]));
    let mut r = w.review(&[]);
    r.open().unwrap();
    r.approve("a.txt", 0);
    r.reject("a.txt", 1, "not this");
    r.quit();
    r.finish();
    let mut r = w.review(&[]);
    let s = r.open().unwrap();
    assert_eq!(s.decision("a.txt", 0), "approve");
    assert_eq!(s.decision("a.txt", 1), "reject");
    r.quit();
    r.finish();
    // Decisions come back only for a file whose content is what was reviewed.
    w.write("a.txt", &ten_with(&[(1, "first"), (10, "LAST")]));
    let mut r = w.review(&[]);
    let s = r.open().unwrap();
    assert_eq!(s.decision("a.txt", 0), "pending");
    assert_eq!(s.decision("a.txt", 1), "pending");
    r.quit();
    r.finish();
}

#[test]
fn switching_branches_shows_only_the_carried_edits() {
    let w = World::with("plain-switch", &[("a.txt", "one\n"), ("b.txt", "b\n")]);
    w.git(&["checkout", "-qb", "side"]);
    w.write("a.txt", "side\n");
    w.write("c.txt", "c\n");
    w.commit_all("on side");
    w.git(&["checkout", "-q", "main"]);
    w.verdict_quiet(&[]);
    w.write("b.txt", "b edited\n");
    // side has main in its history: only the branch name tells a switch apart.
    w.git(&["checkout", "-q", "side"]);
    let mut r = w.review(&[]);
    let s = r.open().unwrap();
    assert_eq!(s.files(), ["b.txt"]);
    assert_eq!(s.changes("b.txt"), ["-b", "+b edited"]);
    r.quit();
    r.finish();
}

#[test]
fn a_hard_reset_to_another_commit_leaves_nothing_behind() {
    let w = World::with("plain-reset", &[("a.txt", "one\n")]);
    w.write("a.txt", "one\ntwo\n");
    w.commit_all("two");
    w.write("a.txt", "one\ntwo\nthree\n");
    w.write("b.txt", "b\n");
    let mut r = w.review(&[]);
    r.open().unwrap();
    r.approve("a.txt", 0);
    r.submit();
    r.finish();
    // Back to before the commit: the base follows, and the approval goes too.
    w.git(&["reset", "-q", "--hard", "HEAD~1"]);
    w.remove("b.txt");
    w.verdict_quiet(&[]);
}

#[test]
fn a_hard_reset_in_place_shows_the_approved_change_undone() {
    // HEAD doesn't move, so verdict can't tell this from the agent undoing
    // approved work, which is worth seeing.
    let w = World::with("plain-reset-here", &[("a.txt", "one\n")]);
    w.write("a.txt", "one\ntwo\n");
    w.write("b.txt", "b\n");
    let mut r = w.review(&[]);
    r.open().unwrap();
    r.approve("a.txt", 0);
    r.submit();
    r.finish();
    w.git(&["reset", "-q", "--hard"]);
    w.remove("b.txt");
    let mut r = w.review(&[]);
    let s = r.open().unwrap();
    assert_eq!(s.files(), ["a.txt"]);
    assert_eq!(s.changes("a.txt"), ["-two"]);
    r.quit();
    r.finish();
}

#[test]
fn feedback_is_saved_and_printed() {
    let w = World::with("plain-feedback", &[("a.txt", "one\n")]);
    w.write("a.txt", "one\ntwo\n");
    let mut r = w.review(&[]);
    r.open().unwrap();
    r.decide("ask", "a.txt", 0, "why two?");
    let msg = r.submit().unwrap();
    let out = r.finish();
    assert_eq!(String::from_utf8_lossy(&out.stdout), msg);
    let saved = std::fs::read_to_string(w.repo.join(".git/verdict-feedback.md")).unwrap();
    assert_eq!(saved, msg);
    assert!(msg.contains("why two?"));
}
