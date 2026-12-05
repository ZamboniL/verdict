---
title: "Sessions and turns"
slug: docs/sessions
---

With the [Claude Code hooks](claude-code.md) set up, verdict ties each change to
the session that made it. A session is one Claude Code conversation. A turn is
everything the agent does between your prompt and its reply. verdict reviews one
turn at a time, and sends the feedback to the session that wrote the code, even if
you review hours later.

## Which files a turn changed

Hook reviews are completely separate from plain `verdict` reviews and their saved
approvals in `.git/verdict/approved.json`.
Each session keeps its own state under `~/.config/verdict/sessions/<id>/` (or
`%APPDATA%\verdict\sessions\<id>\` on Windows):

- On `UserPromptSubmit`, verdict opens the turn (and delivers any queued feedback).
- On `PreToolUse` for `Edit`, `Write`, `MultiEdit`, and `NotebookEdit`, verdict
  snapshots the target file's pre-edit bytes the first time it is touched — even if
  the file lives in a different repository from where the conversation started, or
  outside git altogether.
- On `PreToolUse` and `PostToolUse` for `Bash`, verdict snapshots known repositories
  around the command so shell-driven edits (`cargo fmt`, `rm`, `chmod`, codegen) are
  captured too, while ignoring files brought in by branch switches or merges.
- On `Stop`, verdict diffs each file's saved pre-edit baseline against its current
  bytes on disk. Commits, amends, and staging cannot hide changes.

Prompts you send while the agent is still working belong to the same turn. If the
`Stop` hook finds no open turn for the session, it doesn't open a review.

When your review sends feedback, the agent keeps working in the same turn. Approved
hunks are folded into the session's baseline, so the next `Stop` shows only what is
still unapproved, and the hunks you rejected, commented on or asked about show again
over the code that answers them. [Judging the turn](turn.md#follow-ups) shows what
that looks like.

## Reviewing after the turn is over

You don't have to review while the hook waits. You can close the review, let the
hook time out, or quit Claude Code. Bare `verdict` is always a plain manual git
diff and never auto-attaches to a hook session. To review a session's captured
changes later, use `verdict session`:

```sh
verdict session --list      # interactive table (↑/↓, type to filter, Enter to open)
verdict session 4f2a9c1e    # open directly by id or unique prefix
```

Records older than 14 days are forgotten.

## Where late feedback goes

When you submit, verdict saves the message in `.git/verdict-feedback.md` and
sends it to the session. How depends on whether the session has ended:

- If the session may still be open, verdict queues the feedback in
  `.git/verdict/pending/<session>.md`. The next prompt you send in that session
  gets the feedback added to it:

  ```text
  verdict: session 4f2a9c1e may still be open, so the feedback is queued: it goes to session 4f2a9c1e with the next prompt you send there
  ```

- If the `SessionEnd` hook marked the session as ended, verdict resumes it with
  `claude --resume <id> <feedback>`. When you ran verdict in a terminal, the
  resumed session takes over that terminal. When there's no terminal (you started
  verdict from a launcher, say), verdict opens a new tmux window if you're in
  tmux, or runs the `terminal` command from [`[ui]`](configuration.md#ui). If it
  can't do either, it queues the feedback.

Set `VERDICT_CLAUDE` to run another command in place of `claude`. Feedback longer
than a command line can hold (100,000 bytes for a resume, 9,000 for a queued
prompt) goes in `.git/verdict/feedback/<session>.md`, and the agent is asked to
read it from there.
