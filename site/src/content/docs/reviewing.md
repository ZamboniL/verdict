---
title: "Reviewing a change"
slug: docs/reviewing
---

A review is a list of file cards. Each card holds the file's hunks, numbered `1/3`,
`2/3`, and so on, and shows the file's [risk flags](risk-flags.md) at the top. One
hunk at a time is selected, and the keys act on it. This page covers what you can
do in a review. [Keys](keys.md) lists every key.

## The order of files

Files with risk flags come first, the most severe first. Noise comes last: lockfiles,
minified bundles, generated and vendored files. Noise cards start folded. Set
`order = "path"` in [`[review]`](configuration.md#review) to keep git's order
instead. Noise is still folded then.

## Deciding on a hunk

| Key | Decision | What happens on submit |
|---|---|---|
| `a` | approve | the hunk is staged |
| `r` | reject, with a reason | the hunk is reverted, and the reason goes to the agent |
| `e` | edit | your version replaces the hunk, staged |
| `c` | comment | the hunk stays unstaged, and the comment goes to the agent |
| `w` | ask a question | the hunk stays unstaged, and the agent is asked to answer |
| `x` | clear the decision | the hunk stays undecided |

Pressing the key of the decision a hunk already has clears it. A hunk you leave
undecided stays unstaged, and shows up again in the next review. [Reviews and the
git index](how-it-works.md#what-submitting-does) explains what each decision does
in git.

A reason for a rejection is optional. Without one, the agent is told to reconsider
the approach.

## Deciding on a whole file

`A`, `R` and `C` approve, reject or comment on every hunk of the selected file at
once. Approving a file folds its card and moves on to the next undecided hunk.
Rejecting a file asks for one reason for the whole file. `z` approves the undecided
hunks of the noise files, and `Ctrl+A` approves every hunk that's still undecided.

## Writing reasons, comments and questions

In the window, `r`, `c` and `w` open a text box under the hunk. While the box is
empty, your saved reasons show as chips you can click. `Esc` leaves the box.

In the terminal, the text box is the bottom bar. `Enter` saves, `Esc` cancels, and
`Alt+Enter` starts a new line. `Ctrl+R` cycles through your saved reasons, and
`Ctrl+O` moves the text to your editor (`$VISUAL`, then `$EDITOR`, then `vi`, or
`notepad` on Windows). Press `Enter` or `i` on a hunk later to change what you
wrote.

The saved reasons come from `reasons` in [`[review]`](configuration.md#review).

## Editing a hunk

`e` starts from the hunk's new lines and lets you rewrite them. The window edits
them in place. The terminal opens them in your editor. Your version replaces the agent's on
submit, in the working tree and in the index, and the agent sees both versions in
the [feedback](feedback.md).

You can't edit binary files, or hunks in a feedback-only review.

## Commenting on lines

1. Press `v` on a hunk to start line mode on its first changed line, or click a
   line number to start on that line.
2. Move with `j` and `k`. These move line by line, across hunks. `J` and `K`
   extend the selection down or up. You can also Shift+click a second line
   number to pick a range.
3. Press `c` or `Enter`, type your comment, and save it.
4. Press `Esc` to leave line mode.

The agent gets your comment with the exact lines quoted. A line comment on an
undecided hunk marks it as commented, so it stays unstaged. A line comment on an
approved hunk keeps the approval, and the comment is still sent.

## Views

| Key | View |
|---|---|
| `f` | the whole file, including the unchanged lines between hunks |
| `s` | split view: the old version and the new one side by side |
| `Space` | fold or unfold the selected file |

Inside a changed line, the words that changed are highlighted.

![The split view](images/split.png)

To start in the split view, set `layout = "split"` in
[`[ui]`](configuration.md#ui). `layout = "auto"` uses the split view when the
window or terminal is wide enough.

## Messages and rules

The general message is for anything that isn't about one hunk. In the window, it's
the box at the bottom. In the terminal, press `m`. It goes first in the feedback.

`!` turns the selected hunk's reason, comment or question into a project rule. If
the hunk has none, verdict uses its last line comment, or the file's comment. You
can change the text before you submit. On submit, verdict appends the rules to
`CLAUDE.md` under a `## Review rules` heading, and the agent is told to follow
them from now on. Set `rules_file` in [`[review]`](configuration.md#review) to use
another file, such as `AGENTS.md`.

## Asking for a commit

`o` asks the agent to commit the work when you submit. Press it again to take the
request back. In the window, it's the commit button in the top bar, which stays
lit while the request is on. In the terminal, the status line shows "commit on
submit".

If you approved everything and wrote nothing else, the agent commits the staged
changes and doesn't touch the code. If there's other feedback, the agent addresses
it first and then commits everything, its fixes included. Those fixes go into the
commit without another review, so leave `o` off when you want to see them first.

To have the request turn on by itself when you approve everything, set
[`commit_when_approved`](configuration.md#commit_when_approved).

verdict doesn't commit anything itself. A [feedback-only
review](feedback.md#feedback-only-reviews) has nothing of the agent's to commit, so
`o` does nothing there.

## Submitting

| Interface | Submit | Submit after a confirmation | Leave without submitting |
|---|---|---|---|
| Window | `Ctrl+Enter`, or the **Submit** button | | the skip button, or close the window |
| Terminal | `Ctrl+S` or `Ctrl+Enter` | `S` | `q` or `Ctrl+C` |

On macOS, `Cmd` works in place of `Ctrl`. In a review the hook opened, the window's
button says **Send** when there's feedback or a commit request, and **Done** when
there's nothing to send.

Leaving without submitting changes nothing in git. Closing the window keeps your
decisions as a draft. The skip button throws the draft away. In the terminal, `q`
asks first when you've decided anything, and `y` throws the draft away. See
[Unsubmitted reviews](how-it-works.md#unsubmitted-reviews).
