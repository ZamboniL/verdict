# Watch mode

```sh
verdict --watch
```

The review follows the diff while it's open. Once a second, verdict checks whether
the changes under review moved (the changed files' content, and what the index
holds for them). When they did, it reloads, and keeps:

- every decision, note, edit and comment on a hunk whose lines are exactly the
  same as before;
- whole-file notes, folds, and which file is selected;
- your general message and the project rules you're writing.

New and changed hunks come in undecided, so you only look at what's new. A
review that starts with nothing to show waits for the first change.

Use it to review while an agent works: approve what's settled, comment on what
isn't, and let the rest arrive. Combined with [agent notes](agent-notes.md), which
also show up live, it's a running conversation about the change.

`--watch` works for the working tree and for `--staged`. Commit ranges, pull
requests and patches don't change, so they can't be watched.

## Reloading by hand

**Ctrl+R** reloads at any time, in any review of the working tree or the index,
even without `--watch`, for example after you fixed a file yourself. In a review
the Claude Code hook opened, it reloads only that session's files.

## Limiting what's watched

`-- PATH...` limits the review, and what it follows, to files under those paths:

```sh
verdict --watch -- src/parser
```
