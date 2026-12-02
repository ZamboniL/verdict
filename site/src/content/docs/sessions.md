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

When you send a prompt, the `UserPromptSubmit` hook records a snapshot: the
content hash of every file that differs from what you've
[reviewed](how-it-works.md), new files that git doesn't ignore included. Staging or
committing a file doesn't change this. When the agent stops, the `Stop` hook takes a new snapshot and
compares the two. A file whose hash changed was changed during the turn.

Several sessions can work in the same repository, so verdict also reads the
session's transcript to check what that session could have touched:

| The session... | The review shows |
|---|---|
| only replied, or only used tools that can't change files (`Read`, `Grep`, `Glob`, `WebFetch`, `WebSearch`, `TodoWrite` and the like) | nothing, and verdict stays closed |
| only used file-editing tools (`Edit`, `Write`, `MultiEdit`, `NotebookEdit`) | the files it edited that changed during the turn |
| used any other tool, such as a shell command (`Bash`, `PowerShell`), a sub-agent or an MCP tool | every file that changed during the turn |

Prompts you send while the agent is still working belong to the same turn. If the
`Stop` hook finds no snapshot for the session, for example because the hooks were
installed during the turn, it doesn't open a review.

When your review sends feedback, the agent keeps working in the same turn. The
next `Stop` shows only the files it changed in response, and the hunks you
rejected, commented on or asked about show again over the code that answers them.
[Judging the turn](turn.md#follow-ups) shows what that looks like.

## Reviewing after the turn is over

You don't have to review while the hook waits. You can close the review, let the
hook time out, or quit Claude Code. At `Stop`, before the review opens, verdict
writes down which files the session changed and the content it left them with, in
`.git/verdict/owners/<session>.json`.

Later, run `verdict` in the repository:

```sh
verdict
```

```text
verdict: reviewing the changes of session 4f2a9c1e · Make the limiter refill in proportion to elapsed time
  1 other changed file(s) not from this session: verdict --no-session reviews everything
```

verdict looks for a session whose files are still exactly as it left them, and
reviews only those files. A file you or another session changed since then no
longer matches. If several sessions match, verdict reviews the one active most
recently and prints a `verdict --session ID` line for each of the others.

- `verdict --session ID` reviews that session's changes. The start of the id is
  enough when only one session starts with it.
- `verdict --no-session` reviews every unreviewed change and prints the feedback
  instead of sending it anywhere.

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
