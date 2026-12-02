---
title: "Patches, git's pager and difftool"
slug: docs/pager
---

These sources hand verdict a diff as text instead of letting it read the
repository. Reviews of them are feedback only.

## Patch files

```sh
verdict patch change.patch
git diff main | verdict patch
curl -sL https://github.com/owner/repo/pull/123.diff | verdict patch -
```

`verdict patch` reads a file, or stdin when you give `-` or nothing. It reads
git-style and plain unified diffs, colored or not, including quoted paths,
renames, copies, mode changes, symlinks, and new, deleted and binary files. The
feedback is printed when you submit.

A copy (`git diff -C`) shows as a new file, the same as in a review read from
git. When the patch only names the file it was copied from and holds none of its
content, the copy shows as one hunk naming that file.

When the repository you're in has the patch's old blobs (from the
`index abc123..def456` lines), verdict reads each whole old file and applies the
patch to it. Then the full-file view works and highlighting starts from the first
line. Otherwise verdict rebuilds each file from the patch alone, with blank lines
between hunks, so line numbers stay right.

You can review a patch outside any repository. There's no draft and no agent
notes then.

When a patch changes the same file more than once (`git log -p`, a patch series),
and each change follows on from the one before, the file shows once with the net
change, as `git diff` over those commits would show it. When the changes don't
follow on from each other, for example because a commit in between was left out,
each one shows on its own.

## git's pager

Set verdict as git's pager:

```sh
git config --global core.pager "verdict pager"
```

Now `git diff`, `git show`, `git log -p` and `git stash show -p` open in a
review. The pager review uses the terminal interface unless you add `--gui` to
the pager command. When you submit, the feedback is printed.

Output that isn't a diff (`git log` without `-p`, `git branch`) goes to your usual
pager as it comes: `$VERDICT_TEXT_PAGER`, else `$PAGER` (unless it's verdict),
else `less -R` (`more` on Windows). verdict decides from the first 256 KB of
output. A diff over 16 MB, such as an unlimited `git log -p` on a big repository,
goes to the usual pager too. git only uses a pager when its output goes to a
terminal.

Untracked files aren't in `git diff`'s output, so they aren't in a pager review. A
plain `verdict` includes them.

To keep your usual pager and use verdict only when you ask for it, add aliases:

```sh
git config --global alias.vdiff '-c core.pager="verdict pager" diff'
git config --global alias.vshow '-c core.pager="verdict pager" show'
```

To stop using verdict as the pager:

```sh
git config --global --unset core.pager
```

## git's difftool

```sh
git config --global diff.tool verdict
git config --global difftool.verdict.cmd 'verdict difftool "$LOCAL" "$REMOTE" "$MERGED"'
git config --global difftool.prompt false
git difftool
```

git runs verdict once per changed file, and each file opens in its own review,
named by its path in the repository. Without a name, verdict uses the right-hand
file's name.
