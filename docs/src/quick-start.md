# Quick start

Run verdict in any git repository with uncommitted changes:

```sh
verdict
```

The review opens in a window when there's a display, in the terminal otherwise
(`--gui` and `--tui` pick one).

1. Move between hunks with `j` / `k` and between files with `]` / `[`.
2. Decide each hunk: `a` approve, `r` reject (type a reason), `e` edit, `c`
   comment, `w` ask a question. `A`, `R` and `C` act on the whole file.
3. Submit with **Ctrl+Enter** (**S** or **Ctrl+S** in the terminal).

On submit:

- approved hunks are staged,
- rejected hunks are reverted in your working tree,
- edited hunks get your version,
- undecided hunks stay as they are, unstaged.

The feedback message prints to stdout and is saved to `.git/verdict-feedback.md`,
so you can paste it into any agent: Claude Code, Codex, Aider, Cursor or anything
else. With the [Claude Code hooks](claude-code.md), it goes back to the agent by
itself.

## Other things to review

```sh
verdict --staged          # what's staged
verdict HEAD~3..          # the last three commits
verdict show              # the last commit
verdict pr 123            # a GitHub pull request
git diff | verdict patch  # any patch
verdict --watch           # follow the agent while it works
```

These are covered in [Diffs from anywhere](sources.md).

## In the terminal

```sh
verdict --tui
```

![verdict in the terminal](images/tui-demo.svg)

The terminal interface draws on `/dev/tty`, so `verdict --tui > review.md` still
works. Notes are typed in the bottom bar; **Ctrl+O** opens one in `$EDITOR`, and
**e** edits a hunk in `$EDITOR`. Press **?** for every key.
