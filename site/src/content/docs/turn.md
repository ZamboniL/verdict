---
title: "Judging the turn"
slug: docs/turn
---

A diff doesn't tell you whether the agent did what you asked, or whether the code
you're reading was ever run. A review of a Claude Code turn also reads the
session's transcript, so it can show you the prompt, the commands the agent ran,
and what it said at the end. This works in reviews the hook opens and in
[reviews you run later](sessions.md#reviewing-after-the-turn-is-over).

## Status at a glance

In the window, the top bar has a centered **Review | Turn** switcher whenever the
turn has information to show. A colored dot on **Turn** summarizes the check status
(green when tests passed, amber when files were edited after the last check or
earlier feedback went unaddressed, red when a check failed), and hovering shows the
full phrase.

In the terminal, the top bar shows your prompt and the status phrase directly:

```text
 ratelimit  3 hunks · +6 −2 · 3 pending · edited after last test · t: the turn
 Asked: Make the limiter refill in proportion to elapsed time
```

| Status | Meaning |
|---|---|
| `test passed` | a test ran after the agent's last edit, and passed |
| `build passed, no tests run` | a build or lint passed after the last edit, but no tests ran |
| `test failing` (or `build`, `lint`) | the last check of the strongest kind it ran failed |
| `edited after last test` | the last check passed, but the agent edited files after it, so what you're reading hasn't been run |
| `no tests or builds run` | the agent edited files and ran no test, build or lint |

verdict decides what counts as a test, a build or a lint from the commands in its
[language packs](language-packs.md#commands). A check whose output shows a failure
counts as failed even if it exited with 0, as `cargo test | tail` does.

## The turn overview

Press `t` (or click **Turn** in the window's top bar) to open the Turn overview tab
in the window, or the turn panel in the terminal. Press `t` or `Esc` to go back to
the diff.

![The Turn overview tab, showing the prompt, agent summary, test run status, and final reply](images/turn.png)

The overview starts with a row of short phrases giving the state of the turn,
worst first: whether the agent's checks back up the diff (and how many files it
edited after the last one passed), whether your own checks passed, how many things
from your last review weren't addressed, and how many hunks you've decided. Below
that come these sections, each only when there's something in it:

What you asked
: The prompt that started the turn. A turn the agent spent on your review
  feedback still shows your original prompt.

What the agent says it did
: The summary the agent left with `verdict note --summary`, then each
  [note](agent-notes.md) it left on a hunk or file.

Your last review
: Things you rejected, commented on or asked in the last review, on files the
  agent hasn't changed since, and your general message from that review.

Files
: Every file in the review, with its added and removed lines, how many of its
  hunks you've decided, the sub-agent that wrote it, and whether the agent edited
  it after its last passing test, build or lint.

Did the agent check its work?
: What the agent did during the turn, in order: the files it edited and every
  command it ran, including its sub-agents' edits and commands. Each test, build
  and lint says whether it passed. Three or more other commands in a row, such as
  reading or searching files, are folded into one line. An edit made after the
  last passing check is marked "not checked after". The window shows the last
  three checks, the failure the first sentence is about, and the edits no check
  covers. Click **Show everything** under them for the rest.

Your checks
: The commands you set in [`checks`](configuration.md#review), run on the
  agent's version while you review. Failures go in the feedback if you send any.

Sub-agents
: The sub-agents that wrote files during the turn.

What the agent said
: The agent's last message of the turn.

In the window, a line with an arrow (`→`), such as a file, a note or an item from
your last review, opens the Review tab at that file or hunk when you click it. A
command with a triangle opens its output when you click it, with a **Copy output**
link under it. The failure that the "Did the agent check its work?" sentence is
about, and failures of your own checks, start open. The prompt and the agent's
messages are shown as Markdown. When the window is at least 1120 pixels wide, the
Files, "Did the agent check its work?", Your checks and Sub-agents sections move to
a column on the right.

The terminal shows the same row and sections as plain text, with every step of the
timeline and the last 12 lines of each open failure's output under it. Its lines
don't link anywhere.

Here's the turn panel for a turn where the agent ran `cargo test` and then edited a
file:

```text
1 file(s) edited after the last test · 0/1 hunks decided

What you asked
Make the limiter refill in proportion to elapsed time

Files
src/limiter.rs  +6 −2 · 0/1 decided · edited after the last check

Did the agent check its work?
Files were edited after the last passing test: `cargo test`. What you're reviewing hasn't been checked.
passed test: cargo test
edited src/limiter.rs  not checked after

What the agent said
The limiter now refills in proportion to the time since the last refill.
```

## Follow-ups

When your review sends the agent back to work, the next review of that session
shows your earlier feedback again, over the hunk that answers it:

```text
▌ ● 1/2 @@ -13,7 +13,7 @@                                              pending
▌    ↺ You rejected: Remove the debug println.
```

In the window, prior feedback sits in the hunk's collapsible context strip above the
code. If the agent left a note on the same hunk, expanding the strip shows its reply
right under yours, marked `↳`, so the exchange reads as a thread. Feedback on files
the agent didn't change again is listed under "Your last review" in the Turn
overview (and flagged by the amber dot on **Turn**). A new prompt of your own starts
fresh: the follow-ups from the last review are dropped.

## Files from sub-agents

A file a sub-agent wrote says which sub-agent wrote it.
