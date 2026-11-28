# Commits, ranges and stashes

Besides uncommitted changes, verdict reviews anything git can diff. These
reviews are **feedback only**: approving, rejecting and commenting build the
feedback message, but nothing in git changes and hunks can't be edited.

```sh
verdict --staged          # what's staged (HEAD -> index)
verdict HEAD~3..          # the last three commits
verdict main...feature    # a branch, from where it left main
verdict show              # the last commit, against its parent
verdict show a1b2c3d      # any commit
verdict stash             # the latest stash entry
verdict stash 2           # stash@{2}
```

Ranges work like `git diff`: `A..B`, `A..` (up to `HEAD`) and `A...B` (from the
point where `B` branched off `A`). A root commit is shown against nothing.

## Limiting to some paths

Any review takes `-- PATH...` to show only files under those paths, relative to
the current directory:

```sh
verdict HEAD~5.. -- src/parser tests/parser.rs
```

## More sources

- [Pull requests](pull-requests.md): `verdict pr 123`, with `--post` to send the
  review back to GitHub.
- [Patches, git's pager and difftool](pager.md): `verdict patch`, `verdict pager`,
  `verdict difftool`.
- [Jujutsu](jujutsu.md): `verdict jj`.
