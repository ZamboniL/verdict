---
title: "Watch mode"
slug: docs/watch
---

Watch mode keeps a review up to date while the agent is still working. Start it
with `--watch` (or `-w`):

```sh
verdict --watch
```

Once a second, verdict hashes the files under review and checks what its
[baseline](how-it-works.md) holds for them. Staging doesn't count as a change. When something changed, it reloads the diff. Decisions on hunks
whose lines are exactly the same as before carry over, and new or changed hunks
come in undecided. So you can approve what's settled, comment on what isn't, and
look at each new hunk as it arrives.

A reload keeps:

- each decision, note and comment on a hunk whose lines didn't change;
- whole-file comments, folded files and the selected file;
- your general message and the project rules you're writing.

If there's nothing to review yet, verdict waits for the first change:

```text
verdict: nothing to review yet; watching for changes
```

Notes the agent writes with `verdict note` show up live too, with or without
`--watch`. See [Agent notes](agent-notes.md#notes-in-an-open-review).

## What you can watch

`--watch` works for a plain `verdict` and for `--staged`. Commit ranges,
commits, stashes, pull requests and patches don't change, so verdict refuses:

```text
verdict: --watch follows the working tree or staged changes; HEAD~1.. doesn't change
```

To watch part of the repository, add paths after `--`. They're relative to the
current directory:

```sh
verdict --watch -- src/parser
```

## Reloading by hand

`Ctrl+R` reloads the diff at any time in a review of the working tree or the
index, with or without `--watch`. Use it after you fix a file yourself. Decisions
on unchanged hunks carry over the same way. In a review the Claude Code hook
opened, `Ctrl+R` only reloads that session's files.
