---
title: "Judging the turn"
slug: docs/turn
---

A diff shows what changed, not whether it matches what you asked for or whether
anyone ran the tests. For a Claude Code turn, verdict also reads the session
transcript to show your prompt, the commands the agent ran, and its final
reply. This works both in hook reviews and when reviewing later with
[`verdict session`](sessions.md#reviewing-after-the-turn-is-over).

## Status at a glance

In the window, the top bar shows a **Review | Turn** switcher whenever turn
info is available. A colored dot on **Turn** summarizes the check status (green
when tests passed, amber when files were edited after the last check or earlier
feedback went unaddressed, red when a check failed). Hover over it for the full
status.

In the terminal, the top bar displays your prompt and the status directly:

```text
 ratelimit  3 hunks · +6 −2 · 3 pending · edited after last test · t: the turn
 Asked: Make the limiter refill in proportion to elapsed time
```

| Status | Meaning |
|---|---|
| `test passed` | a test ran after the agent's last edit and passed |
| `build passed, no tests run` | a build or lint passed after the last edit, with no tests run |
| `test failing` (or `build`, `lint`) | the last run of that check failed |
| `edited after last test` | the last check passed, but files were edited afterward |
| `no tests or builds run` | the agent edited files without running any test, build, or lint |

verdict recognizes test, build, and lint commands from its
[language packs](language-packs.md#commands). A command whose output shows a
failure counts as failed even if it exited 0 (for example, `cargo test | tail`).

## The turn overview

Press `t` (or click **Turn** in the top bar) to open the Turn overview, and
press `t` or `Esc` to return to the diff. Sections appear only when they have
content:

![The Turn overview tab, showing the prompt, agent summary, test run status, and final reply](images/turn.png)

What you asked
: The prompt that started the turn. Follow-up turns answering your review still
  show the original prompt.

What the agent says it did
: The summary left with `verdict note --summary`, plus a count of the
  [notes](agent-notes.md) the agent added.

Did the agent check its work?
: Every test, build, and lint run by the agent or its sub-agents, whether each
  passed, and the tail of the last failure's output.

Sub-agents
: Any sub-agents that edited files during the turn (those files are also
  labeled in the diff).

Your checks
: Your own [`checks`](configuration.md#checks), run in the background while you
  review. Failures are included in your feedback if you send any.

Your last review
: Earlier rejections, comments, and questions on files the agent hasn't touched
  since, plus your previous general message.

What the agent said
: The agent's final message for the turn.

## Follow-ups

When your review sends the agent back to work, the next review pins your
earlier feedback above the hunk that answers it:

```text
▌ ● 1/2 @@ -13,7 +13,7 @@                                              pending
▌    ↺ You rejected: Remove the debug println.
```

If the agent leaves a note on the same hunk, it appears right underneath yours
(`↳`), so the exchange reads like a thread. Feedback on files the agent didn't
touch again shows up under **Your last review** in the Turn overview. Starting
a new prompt of your own clears previous follow-ups.
