---
title: "Watch mode"
slug: docs/watch
---

Watch mode keeps a review updated while the agent (or you) is still editing
files:

```sh
verdict --watch
```

`-w` works as a short flag. Every second, verdict checks for file changes and
new approvals, reloading the diff whenever something changes (staging alone
doesn't trigger a reload). Any decision or note on a hunk whose lines didn't
change is preserved; new or edited hunks appear as undecided.

A reload keeps:

- your decisions, notes, and line comments on unchanged hunks;
- whole-file comments, folded files, and your current file selection;
- your general message and project rules.

If there's nothing to review yet, verdict waits for the first change:

```text
verdict: nothing to review yet; watching for changes
```

Agent notes written with `verdict note` also appear live, with or without
`--watch`. See [Agent notes](agent-notes.md#notes-in-an-open-review).

## What you can watch

`--watch` works for plain `verdict` reviews and `--staged`. Static sources like
commit ranges, commits, stashes, pull requests, and patches don't change, so
verdict rejects `--watch` for them.

To watch only part of a repository, pass paths after `--` (relative to your
current directory):

```sh
verdict --watch -- src/parser
```

## Reloading by hand

Press `Ctrl+R` at any time in a working-tree or staged review to reload the
diff manually, keeping your decisions on unchanged hunks. In a Claude Code hook
review, `Ctrl+R` reloads only that session's files.
