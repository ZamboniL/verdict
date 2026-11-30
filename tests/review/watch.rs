// SPDX-License-Identifier: GPL-3.0-or-later
//! `--watch` and reloading by hand: the review follows the tree while it's open.

use crate::harness::*;

#[test]
fn watch_picks_up_new_changes_and_keeps_decisions() {
    let w = World::with("watch-basic", &[("a.txt", &ten())]);
    w.write("a.txt", &ten_with(&[(1, "first")]));
    let mut r = w.review(&["--watch"]);
    let s = r.open().unwrap();
    assert_eq!(s.files(), ["a.txt"]);
    r.approve("a.txt", 0);
    // The agent keeps working while the review is open.
    w.write("a.txt", &ten_with(&[(1, "first"), (10, "last")]));
    w.write("b.txt", "b\n");
    let s = r.expect("reload");
    assert_eq!(s.files(), ["a.txt", "b.txt"]);
    assert_eq!(s.hunks("a.txt"), 2);
    assert_eq!(s.decision("a.txt", 0), "approve");
    assert_eq!(s.decision("a.txt", 1), "pending");
    // Editing a decided hunk clears its decision.
    w.write("a.txt", &ten_with(&[(1, "FIRST"), (10, "last")]));
    let s = r.expect("reload");
    assert_eq!(s.decision("a.txt", 0), "pending");
    assert_eq!(s.changes("a.txt")[..2], ["-line 1", "+FIRST"]);
    r.approve_all();
    r.submit();
    r.finish();
    w.verdict_quiet(&[]);
}

#[test]
fn watch_starts_empty_and_waits() {
    let w = World::with("watch-empty", &[("a.txt", "a\n")]);
    let mut r = w.review(&["--watch"]);
    let s = r.open().unwrap();
    assert!(s.files().is_empty());
    w.write("a.txt", "a2\n");
    let s = r.expect("reload");
    assert_eq!(s.changes("a.txt"), ["-a", "+a2"]);
    r.quit();
    r.finish();
}

#[test]
fn watch_ignores_staging_and_commits() {
    let w = World::with("watch-git", &[("a.txt", "a\n")]);
    w.write("a.txt", "a2\n");
    let mut r = w.review(&["--watch"]);
    r.open().unwrap();
    w.git(&["add", "a.txt"]);
    w.git(&["commit", "-qm", "agent"]);
    r.send(json!({ "do": "wait_reload", "timeout_ms": 2500 }));
    let s = r.expect("timeout");
    assert_eq!(s.changes("a.txt"), ["-a", "+a2"]);
    r.quit();
    r.finish();
}

#[test]
fn watch_drops_files_that_go_back_to_the_base() {
    let w = World::with("watch-revert", &[("a.txt", "a\n"), ("b.txt", "b\n")]);
    w.write("a.txt", "a2\n");
    w.write("b.txt", "b2\n");
    let mut r = w.review(&["--watch"]);
    assert_eq!(r.open().unwrap().files(), ["a.txt", "b.txt"]);
    w.write("a.txt", "a\n");
    let s = r.expect("reload");
    assert_eq!(s.files(), ["b.txt"]);
    r.quit();
    r.finish();
}

#[test]
fn reload_by_hand_reads_the_tree_again() {
    let w = World::with("watch-manual", &[("a.txt", "a\n")]);
    w.write("a.txt", "a2\n");
    // Without --watch, the review only reloads when asked.
    let mut r = w.review(&[]);
    r.open().unwrap();
    w.write("a.txt", "a3\n");
    r.send(json!({ "do": "reload" }));
    let s = r.expect("reload");
    assert_eq!(s.changes("a.txt"), ["-a", "+a3"]);
    r.quit();
    r.finish();
}
