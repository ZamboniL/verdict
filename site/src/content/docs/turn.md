---
title: "Judging the turn"
slug: docs/turn
---

A diff doesn't tell you whether the agent did what you asked, or whether the code
you're reading was ever run. A review of a Claude Code turn also reads the
session's transcript, so it can show you the prompt, the commands the agent ran,
and what it said at the end. This works in reviews the hook opens and in
[reviews you run later](sessions.md#reviewing-after-the-turn-is-over).

## The top bar

The top bar shows your prompt and one status about the agent's checks:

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

## The turn panel

Press `t` (or click its button in the window's top bar) to open the turn panel. It has these sections, each only when there's something in it:

![The turn panel, with the agent's summary of its change](images/turn.png)

What you asked
: The prompt that started the turn. A turn the agent spent on your review
  feedback still shows your original prompt.

What the agent says it did
: The summary the agent left with `verdict note --summary`, and how many
  [notes](agent-notes.md) it left on hunks and files.

Did the agent check its work?
: Every test, build and lint the agent ran during the turn, including its
  sub-agents' runs, with whether each passed, and the end of the last failure's
  output.

Sub-agents
: The sub-agents that wrote files during the turn.

Your checks
: The commands you set in [`checks`](configuration.md#review), run on the
  agent's version while you review. Failures go in the feedback if you send any.

Your last review
: Things you rejected, commented on or asked in the last review, on files the
  agent hasn't changed since, and your general message from that review.

What the agent said
: The agent's last message of the turn.

The window opens the panel by itself when the status is a warning, or when the
agent left part of your last review unaddressed.

Here's the panel for a turn where the agent ran `cargo test` and then edited two
files:

```text
What you asked
Make the limiter refill in proportion to elapsed time

Did the agent check its work?
Files were edited after the last passing test: `cargo test`. What you're reviewing hasn't been checked.
passed test: cargo test

What the agent said
The limiter now refills in proportion to the time since the last refill.
```

## Follow-ups

When your review sends the agent back to work, the next review of that session
shows your earlier feedback again, over the hunk that answers it, marked `↺`:

```text
▌ ● 1/2 @@ -13,7 +13,7 @@                                              pending
▌    ↺ You rejected: Remove the debug println.
```

If the agent left a note on the same hunk, it shows right under yours, marked
`↳`, so the exchange reads as a thread. Feedback on files the agent didn't change
again is listed under "Your last review" in the turn panel. A new prompt of your
own starts fresh: the follow-ups from the last review are dropped.

## Files from sub-agents and files out of scope

A file a sub-agent wrote says which sub-agent wrote it. A file your prompt doesn't
name gets the `not named in your prompt` [flag](risk-flags.md#the-scope-check).
