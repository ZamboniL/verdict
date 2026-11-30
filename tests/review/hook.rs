// SPDX-License-Identifier: GPL-3.0-or-later
//! The Claude Code hooks: what the Stop hook reviews after each turn, and where
//! the feedback goes.

use crate::harness::*;

#[test]
fn hook_reviews_only_the_files_the_turn_changed() {
    let w = World::with("hook-own", &[("a.txt", "a\n"), ("mine.txt", "m\n")]);
    // The user's own edit, there before the turn.
    w.write("mine.txt", "m edited by me\n");
    let agent = Agent::new(&w, "s1");
    agent.prompt("change a");
    agent.edit("a.txt", "a by agent\n");
    agent.edit("new.txt", "brand new\n");
    agent.says("Done.");
    let mut r = agent.stop();
    let s = r.open().unwrap();
    assert_eq!(s.files(), ["a.txt", "new.txt"]);
    assert_eq!(s.changes("a.txt"), ["-a", "+a by agent"]);
    assert_eq!(s.0["agent_message"], "Done.");
    r.approve_all();
    assert_eq!(r.submit(), None);
    assert_eq!(Agent::blocked(&r.finish()), None);
}

#[test]
fn hook_opens_nothing_for_a_turn_that_only_chatted() {
    let w = World::with("hook-chat", &[("a.txt", "a\n")]);
    w.write("a.txt", "left over\n");
    let agent = Agent::new(&w, "s1");
    agent.prompt("explain a");
    agent.tool("Read", json!({ "file_path": w.repo.join("a.txt") }));
    agent.says("It holds a.");
    let mut r = agent.stop();
    assert!(r.open().is_none());
    assert_eq!(Agent::blocked(&r.finish()), None);
}

#[test]
fn hook_opens_nothing_without_a_turn_start() {
    let w = World::with("hook-no-start", &[("a.txt", "a\n")]);
    let agent = Agent::new(&w, "s1");
    agent.edit("a.txt", "b\n");
    let mut r = agent.stop();
    assert!(r.open().is_none());
    r.finish();
}

#[test]
fn hook_keeps_the_agents_commits_in_review() {
    let w = World::with("hook-commit", &[("a.txt", "a\n")]);
    let agent = Agent::new(&w, "s1");
    agent.prompt("change a and commit");
    agent.edit("a.txt", "a\ncommitted\n");
    agent.git(&["commit", "-qam", "agent"]);
    agent.edit("b.txt", "b\n");
    agent.git(&["add", "b.txt"]);
    let mut r = agent.stop();
    let s = r.open().unwrap();
    assert_eq!(s.files(), ["a.txt", "b.txt"]);
    assert_eq!(s.changes("a.txt"), ["+committed"]);
    r.approve_all();
    r.submit();
    r.finish();
}

#[test]
fn hook_rejection_sends_the_agent_back_and_shows_its_fix_in_full() {
    let w = World::with("hook-reject", &[("a.txt", &ten())]);
    let agent = Agent::new(&w, "s1");
    agent.prompt("edit a");
    agent.edit("a.txt", &ten_with(&[(1, "first"), (10, "debug!")]));
    let mut r = agent.stop();
    let s = r.open().unwrap();
    assert_eq!(s.hunks("a.txt"), 2);
    r.approve("a.txt", 0);
    r.reject("a.txt", 1, "no debug output");
    r.submit();
    let reason = Agent::blocked(&r.finish()).expect("sent back to work");
    assert!(reason.contains("no debug output"), "{reason}");

    // Same turn: the agent fixes it, and the next Stop shows what's still
    // unapproved, against the approved version.
    agent.edit("a.txt", &ten_with(&[(1, "first"), (10, "last")]));
    let mut r = agent.stop();
    let s = r.open().unwrap();
    assert_eq!(s.changes("a.txt"), ["-line 10", "+last"]);
    assert_eq!(s.old("a.txt"), ten_with(&[(1, "first")]));
    r.approve_all();
    assert_eq!(r.submit(), None);
    assert_eq!(Agent::blocked(&r.finish()), None);
}

#[test]
fn hook_rejected_hunk_left_alone_comes_back() {
    let w = World::with("hook-ignored", &[("a.txt", "a\n"), ("b.txt", "b\n")]);
    let agent = Agent::new(&w, "s1");
    agent.prompt("edit");
    agent.edit("a.txt", "a2\n");
    let mut r = agent.stop();
    r.open().unwrap();
    r.reject("a.txt", 0, "revert this");
    r.submit();
    assert!(Agent::blocked(&r.finish()).is_some());
    // The agent edits another file and ignores the rejection.
    agent.edit("b.txt", "b2\n");
    let mut r = agent.stop();
    let s = r.open().unwrap();
    // Only b changed this round, so only b is reviewed.
    assert_eq!(s.files(), ["b.txt"]);
    r.approve_all();
    r.submit();
    r.finish();
    // A plain review still shows the ignored change.
    let mut r = w.review(&["--no-session"]);
    let s = r.open().unwrap();
    assert_eq!(s.files(), ["a.txt"]);
    assert_eq!(s.changes("a.txt"), ["-a", "+a2"]);
    r.quit();
    r.finish();
}

#[test]
fn hook_approved_work_committed_next_turn_isnt_shown_again() {
    let w = World::with("hook-next-turn", &[("a.txt", "a\n")]);
    let agent = Agent::new(&w, "s1");
    agent.prompt("edit a");
    agent.edit("a.txt", "a2\n");
    let mut r = agent.stop();
    r.open().unwrap();
    r.approve_all();
    r.submit();
    r.finish();

    agent.prompt("commit that, then add b");
    agent.git(&["commit", "-qam", "a2"]);
    agent.edit("b.txt", "b\n");
    let mut r = agent.stop();
    let s = r.open().unwrap();
    assert_eq!(s.files(), ["b.txt"]);
    r.approve_all();
    r.submit();
    r.finish();
}

#[test]
fn hook_unapproved_commit_stays_into_the_next_turn() {
    let w = World::with("hook-pending", &[("a.txt", &ten())]);
    let agent = Agent::new(&w, "s1");
    agent.prompt("edit and commit");
    agent.edit("a.txt", &ten_with(&[(1, "first"), (10, "last")]));
    agent.git(&["commit", "-qam", "agent"]);
    let mut r = agent.stop();
    r.open().unwrap();
    r.approve("a.txt", 0);
    // The reviewer leaves hunk 1 undecided and closes without feedback.
    assert_eq!(r.submit(), None);
    r.finish();

    // A new turn: the committed, unreviewed hunk is still there.
    agent.prompt("touch a again");
    agent.edit(
        "a.txt",
        &ten_with(&[(1, "first"), (5, "five"), (10, "last")]),
    );
    let mut r = agent.stop();
    let s = r.open().unwrap();
    assert_eq!(
        s.changes("a.txt"),
        ["-line 5", "+five", "-line 10", "+last"]
    );
    assert_eq!(s.old("a.txt"), ten_with(&[(1, "first")]));
    r.quit();
    r.finish();
}

#[test]
fn hook_users_commits_between_turns_are_taken_as_they_are() {
    let w = World::with("hook-user-commit", &[("a.txt", "a\n")]);
    let agent = Agent::new(&w, "s1");
    agent.prompt("edit a");
    agent.edit("a.txt", "a2\n");
    let mut r = agent.stop();
    r.open().unwrap();
    r.approve_all();
    r.submit();
    r.finish();
    // The user commits their own work between turns.
    w.write("a.txt", "a2\nby the user\n");
    w.commit_all("mine");
    agent.prompt("edit a again");
    agent.edit("a.txt", "a2\nby the user\nby the agent\n");
    let mut r = agent.stop();
    let s = r.open().unwrap();
    assert_eq!(s.changes("a.txt"), ["+by the agent"]);
    r.quit();
    r.finish();
}

#[test]
fn hook_branch_switch_mid_turn_shows_only_the_agents_edits() {
    let w = World::with("hook-switch", &[("a.txt", "a\n"), ("b.txt", "b\n")]);
    w.git(&["checkout", "-qb", "feature"]);
    w.write("a.txt", "a on feature\n");
    w.write("f.txt", "feature file\n");
    w.commit_all("feature work");
    w.git(&["checkout", "-q", "main"]);
    let agent = Agent::new(&w, "s1");
    agent.prompt("move to feature and edit b");
    agent.edit("b.txt", "b by agent\n");
    agent.git(&["checkout", "-q", "feature"]);
    let mut r = agent.stop();
    let s = r.open().unwrap();
    assert_eq!(s.files(), ["b.txt"]);
    assert_eq!(s.changes("b.txt"), ["-b", "+b by agent"]);
    r.approve_all();
    r.submit();
    r.finish();
}

#[test]
fn hook_asks_for_a_commit_when_told_to() {
    let w = World::with("hook-commit-ask", &[("a.txt", "a\n")]);
    let agent = Agent::new(&w, "s1");
    agent.prompt("edit a");
    agent.edit("a.txt", "a2\n");
    let mut r = agent.stop();
    r.open().unwrap();
    r.approve_all();
    r.send(json!({ "do": "commit" }));
    r.submit().expect("a commit request");
    let reason = Agent::blocked(&r.finish()).unwrap();
    assert!(reason.to_lowercase().contains("commit"), "{reason}");
}

#[test]
fn hook_closed_review_can_be_finished_by_hand_and_reaches_the_session() {
    let w = World::with("hook-later", &[("a.txt", "a\n")]);
    w.write("other.txt", "not the agent's\n");
    let agent = Agent::new(&w, "s1");
    agent.prompt("edit a");
    agent.edit("a.txt", "a2\n");
    agent.says("Changed a.");
    let mut r = agent.stop();
    r.open().unwrap();
    r.quit();
    assert_eq!(Agent::blocked(&r.finish()), None);

    // Later, by hand: verdict finds the session and shows only its files.
    let mut r = w.review(&[]);
    let s = r.open().unwrap();
    assert_eq!(s.files(), ["a.txt"]);
    assert!(s.0["session"].as_str().is_some());
    r.reject("a.txt", 0, "use a3");
    r.submit();
    r.finish();
    // The session is still open, so the feedback waits for its next prompt.
    let printed = agent.prompt("anything new?");
    assert!(printed.contains("use a3"), "{printed}");
}

#[test]
fn hook_two_sessions_each_see_their_own_files() {
    let w = World::with("hook-two", &[("a.txt", "a\n"), ("b.txt", "b\n")]);
    let one = Agent::new(&w, "one");
    let two = Agent::new(&w, "two");
    one.prompt("edit a");
    two.prompt("edit b");
    one.edit("a.txt", "a by one\n");
    two.edit("b.txt", "b by two\n");
    let mut r = one.stop();
    assert_eq!(r.open().unwrap().files(), ["a.txt"]);
    r.approve_all();
    r.submit();
    r.finish();
    let mut r = two.stop();
    assert_eq!(r.open().unwrap().files(), ["b.txt"]);
    r.approve_all();
    r.submit();
    r.finish();
}

#[test]
fn hook_reviews_what_a_shell_command_changed() {
    let w = World::with("hook-bash", &[("a.txt", "a\n")]);
    let agent = Agent::new(&w, "s1");
    agent.prompt("rename a");
    agent.git(&["mv", "a.txt", "b.txt"]);
    let mut r = agent.stop();
    let s = r.open().unwrap();
    assert_eq!(s.files(), ["b.txt"]);
    assert_eq!(s.status("b.txt"), "R");
    r.approve_all();
    r.submit();
    r.finish();
}
