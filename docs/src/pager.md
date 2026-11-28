# Patches, git's pager and difftool

## Patch files

```sh
verdict patch change.patch
git diff main | verdict patch
curl -sL https://github.com/owner/repo/pull/123.diff | verdict patch -
```

verdict reads git-style and plain unified diffs: colored or not, with quoted
paths, renames, mode changes, new, deleted and binary files.

Inside a repository that has the patch's old blobs (the `index abc123..def456`
line), verdict reads the whole old file and applies the patch to it, so the
review has full files: the full-file view works and highlighting starts from line
1. Otherwise it rebuilds each file from the patch alone, with correct line
numbers. A patch can be reviewed anywhere, even outside a repository (there's
just no draft or notes then).

When a patch changes the same file more than once (`git log -p`, a patch series),
and each change follows on from the one before, the file shows once, with the net
change, as `git diff` over those commits would show it. When they don't follow on
(a commit filtered out in between, or no whole files to check against), each
change shows on its own, one after the other.

## As git's pager

```sh
git config --global core.pager "verdict pager"
```

Now `git diff`, `git show`, `git log -p` and `git stash show -p` open in the
terminal review. Output that isn't a diff (`git log` without `-p`,
`git branch`, ...) goes to the usual pager as it comes: `$VERDICT_TEXT_PAGER`,
else `$PAGER` (unless it's verdict), else `less -R`, run through the shell like
git runs it. verdict decides from the first 256 KB of output. A diff over 16 MB
(an unlimited `git log -p` on a big repository, say) is more than a review can
hold, so it goes to the usual pager too.

To keep your usual pager and use verdict only when you ask for it:

```sh
git config --global alias.vdiff '-c core.pager="verdict pager" diff'
git config --global alias.vshow '-c core.pager="verdict pager" show'
```

The pager review is in the terminal unless you set `--gui` in the pager command.
It's feedback only: the feedback prints when you submit. Untracked files aren't
in `git diff`'s output, so they aren't in a pager review; plain `verdict`
includes them.

To undo: `git config --global --unset core.pager`.

## As git's difftool

```sh
git config --global diff.tool verdict
git config --global difftool.verdict.cmd 'verdict difftool "$LOCAL" "$REMOTE" "$MERGED"'
git config --global difftool.prompt false
git difftool
```

Each file opens in its own review, named by its path in the repository.
