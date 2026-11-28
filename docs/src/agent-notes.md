# Agent notes

The agent can explain its own change, hunk by hunk. verdict shows each note over
the hunk it's about, next to verdict's own checks, so you see the agent's claim
and the evidence side by side: "temporary, low confidence" on the hunk verdict
flags as debug output, or "refills by elapsed time" over code the agent never
tested.

![Agent notes over their hunks](images/agent-notes.png)

## Writing notes

The agent runs `verdict note` while it works:

```sh
verdict note src/limiter.rs:30-33 "Refill by elapsed time instead of all at once" \
  --why "A burst right after a long idle period used to get the whole bucket back."
verdict note src/limiter.rs:18 "Temporary: shows the token count" --confidence low
verdict note --file src/limiter.rs "Proportional refill for the token bucket"
verdict note --summary "Refill in proportion to elapsed time, and add tracing."
```

| Form | Anchors to |
|---|---|
| `PATH:LINE` or `PATH:START-END` | lines of the new version |
| `... --old` | lines of the old version (removed code) |
| `PATH --hunk N` | hunk N as numbered in the review |
| `PATH` | the whole file |
| `--file PATH TEXT` | the file's summary, at the top of its card |
| `--summary TEXT` | the whole change, in the turn panel |

Options: `--why TEXT` (the rationale, shown after the headline), `--author NAME`
(defaults to `Claude` inside Claude Code, or `$VERDICT_AUTHOR`), and
`--confidence low|medium|high`.

Many notes at once go through `verdict note --stdin`, as JSON in the
[notes file format](notes-format.md), which is Hunk's agent-context format.

With [`verdict setup`](claude-code.md), the agent learns all this from the
verdict skill.

## Live

Notes are written to `.git/verdict/notes.json`. An open review checks the file
every second, so a note appears while you're reading, without reloading. Together
with [watch mode](watch.md), you can review while the agent works and explains.

## Answers to your questions

When you ask about a hunk (`w`), the feedback tells the agent to put its answer on
the question's lines with `verdict note`. In the next review your question shows
again over that hunk (↺ You asked: ...), with the agent's answer right under it
(↳ Claude: ...). The same works for rejections and comments: whatever the agent
notes on a hunk you gave feedback on reads as its reply.

## Navigating

`}` and `{` jump to the next and previous hunk with a note. The turn panel (`t`)
shows the agent's summary and how many notes it left; notes about files that
aren't in this review are counted there too.

## Lifecycle

Notes describe one version of the change. Submitting a review of the working tree
clears the notes about the files it covered. To read or remove them by hand:

```sh
verdict notes            # list them
verdict notes --json     # as JSON
verdict notes clear      # remove all (or: verdict notes clear PATH...)
```

## The other direction: your unsubmitted review

An agent can read what you've decided so far in a review that's open, or was
closed without submitting:

```sh
verdict notes --reviewer          # path:line [decision]: note
verdict notes --reviewer --json
```

## Notes from a file

`--agent-context FILE` loads notes from a file in the same format (or `-` for
stdin), for any review, alongside the notes in `.git/verdict/notes.json`. A file
written for Hunk's `--agent-context` works as it is.
