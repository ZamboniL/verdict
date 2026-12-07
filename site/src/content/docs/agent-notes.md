---
title: "Agent notes"
slug: docs/agent-notes
---

An agent can explain its change while it works, by leaving notes on its own hunks
with `verdict note`. A note sits over the hunk it's about (inside a collapsible
context strip in the window), alongside verdict's risk flags and any earlier
feedback. The [verdict skill](claude-code.md#the-skill), which `verdict setup`
installs for the agent it connects, teaches the agent to do this.

![Agent notes over their hunks](images/agent-notes.png)

## Writing a note

The agent runs `verdict note` with a place and a one-line summary:

```sh
verdict note src/limiter.rs:30-33 "Refill by elapsed time instead of all at once" \
  --why "A burst right after a long idle period used to get the whole bucket back."
```

```text
verdict: note on src/limiter.rs, lines 30-33, saved
```

The place can be:

| Form | The note goes on |
|---|---|
| `PATH:LINE` or `PATH:START-END` | those lines of the new version of the file |
| `PATH:LINE --old` | those lines of the old version (removed code) |
| `PATH --hunk N` | hunk `N`, numbered as in the review |
| `PATH` | the whole file |
| `--file PATH` | the file's summary, under its file heading |
| `--summary` | the whole change, in the [Turn overview](turn.md) |

`--why TEXT` adds the reasoning under the summary. `--confidence low`, `medium`
or `high` shows how sure the agent is. `--author NAME` sets the label. It defaults
to `$VERDICT_AUTHOR`, then `Claude` inside Claude Code, and otherwise the note shows
as `Agent`. [`verdict note`](cli.md#verdict-note) lists every option, and
`verdict note --stdin` reads many notes at once in the [notes file
format](notes-format.md).

A note with lines goes on the hunk that shows those lines, or the nearest one. A
note on a file that isn't in the review is counted in the Turn overview instead.

## Notes in an open review

Notes are stored in `.git/verdict/notes.json`. An open review checks that file's
modification time once a second, so a new note appears while you're reading,
without a reload. With [watch mode](watch.md), you can review while the agent
works and explains.

`}` and `{` jump to the next and previous hunk with a note.

## Answers to your questions

When you ask about a hunk (`w`), the feedback asks the agent to put its answer on
the question's lines with `verdict note`. In the next review, your question shows
over that hunk (`↺ You asked: ...`) with the agent's answer right under it
(`↳ Claude: ...`; in the window, click the context strip to expand it when there is
more than one line). A note the agent leaves on a hunk you rejected or commented on
reads as its reply in the same way.

## Listing and clearing notes

Submitting a review of the working tree clears the notes about the files it
covered. To read or remove notes by hand:

```sh
verdict notes
```

```text
Summary: Refill in proportion to elapsed time, and add tracing.

src/limiter.rs
  Proportional refill for the token bucket
  [lines 30-33] Claude: Refill by elapsed time instead of all at once
      A burst right after a long idle period used to get the whole bucket back.
  [line 18] Claude: Temporary: shows the token count (low confidence)
```

`verdict notes --json` prints the same notes as JSON, `verdict notes clear`
removes all of them, and `verdict notes clear PATH...` removes the notes about
those files.

## Reading the reviewer's decisions

An agent can also read what you've decided so far, in a review that's open or one
you closed without submitting:

```sh
verdict notes --reviewer
```

```text
Cargo.toml:4 [approve]
src/limiter.rs:15 [reject]: No debug output
```

Each line is a file, the first line of the hunk, your decision and your note.
`--json` prints the same as JSON.

## Notes from a file

`--agent-context FILE` shows the notes in `FILE` in any review, alongside the
notes in `.git/verdict/notes.json`. `-` reads them from stdin. The file uses the
[notes file format](notes-format.md), which is the agent-context format of the
Hunk review tool, so a file written for Hunk's `--agent-context` works as it is.
