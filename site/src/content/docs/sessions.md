---
title: "Sessions and turns"
slug: docs/sessions
---

With the [Claude Code hooks](claude-code.md) installed, verdict tracks each
conversation separately. A session is one Claude Code conversation, and a turn
is everything the agent does between your prompt and its final reply. verdict
reviews one turn at a time and routes your feedback back to the session that
wrote the code, even if you review hours later.

## Which files a turn changed

Hook reviews are separate from plain `verdict` reviews and their saved
approvals. Each session keeps its own snapshot of every file before the agent
edits it:

- When you send a prompt, verdict starts tracking the turn and delivers any
  feedback queued from an earlier review.
- Before an edit tool modifies a file, verdict saves the file's original
  contents, even if it lives in a different repository or outside git.
- Around `Bash` commands, verdict checks what changed in known repositories so
  shell-driven edits (`cargo fmt`, codegen, `rm`, `chmod`) are captured too,
  without pulling in unrelated files from branch switches or merges.
- When the agent stops, verdict diffs each file's saved starting point against
  what's on disk now. Staging, committing, or amending mid-turn can't hide
  changes from the review.

If you send follow-up messages while the agent is still working, they stay part
of the same turn. When your review sends feedback, approved hunks are folded
into the session's baseline, so the next review shows only what's still
unapproved, with your earlier notes pinned above the hunks that answer them
(see [Follow-ups](turn.md#follow-ups)).

## Reviewing after the turn is over

You don't have to review immediately while the hook is waiting. You can close
the window, let the hook time out, or quit Claude Code and come back later.

A bare `verdict` command always runs a manual git diff and never attaches to a
hook session. To review a recorded session later, use `verdict session`:

```sh
verdict session --list      # interactive picker (↑/↓, type to filter, Enter to open)
verdict session 4f2a9c1e    # open by session id or unique prefix
```

Session records are kept for 14 days.

## Where late feedback goes

When you submit a `verdict session` review, verdict saves a copy in
`.git/verdict-feedback.md` and sends the message back to that session:

- If the session may still be open, verdict queues the feedback and attaches it
  to the next prompt you send in that session.
- If the session has already ended, verdict resumes it with
  `claude --resume <id> <feedback>`. From a terminal, the resumed session takes
  over that terminal; without one, verdict opens a tmux window or runs the
  `terminal` command from [`[ui]`](configuration.md#ui) (or queues the feedback
  if neither is available).

Set `VERDICT_CLAUDE` if you want verdict to run a different command instead of
`claude`. Very long feedback is saved to a file and the agent is asked to read
it from there.
