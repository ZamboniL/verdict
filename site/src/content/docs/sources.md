---
title: "Commits, ranges and stashes"
slug: docs/sources
---

Besides the changes you haven't reviewed yet, verdict reviews anything git can diff. These
reviews are feedback only: you decide on hunks and write comments as usual, but
submitting only builds the [feedback message](feedback.md#feedback-only-reviews).
Submitting builds the feedback message and records no approvals.

| Command | Reviews |
|---|---|
| `verdict --staged` | what's staged, from `HEAD` to the index (`--cached` works too) |
| `verdict HEAD~3..` | a commit range |
| `verdict show` | the last commit, against its parent |
| `verdict show a1b2c3d` | any commit |
| `verdict stash` | the latest stash entry |
| `verdict stash 2` | `stash@{2}` |

The feedback is printed to stdout and saved in `.git/verdict-feedback.md`.

## Ranges

Ranges work like they do for `git diff`:

| Range | Compares |
|---|---|
| `A..B` | `A` with `B` |
| `A..` | `A` with `HEAD` |
| `..B` | `HEAD` with `B` |
| `A...B` | the point where `B` branched off `A`, with `B` |

So `verdict main...feature` reviews a branch from where it left `main`. An
argument counts as a range when it contains `..` and isn't the name of an existing
file or folder.

## Commits and stashes

`verdict show REV` takes anything `git rev-parse` accepts as a commit, and
defaults to `HEAD`. It diffs the commit against its first parent, which for a
merge commit means everything the merge brought into that parent. A root commit
is shown against an empty tree.

`verdict stash N` reviews `stash@{N}`. Any other argument is passed on as a
revision, so `verdict stash stash@{1}` works too.

## Only some paths

Any review takes `-- PATH...` at the end to show only the files under those
paths. The paths are relative to the current directory:

```sh
verdict HEAD~5.. -- src/parser tests/parser.rs
```

## Other sources

- [Pull requests](pull-requests.md): `verdict pr 123`
- [Patches, git's pager and difftool](pager.md): `verdict patch`,
  `verdict pager`, `verdict difftool`
- [Jujutsu](jujutsu.md): `verdict jj`
