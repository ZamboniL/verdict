---
title: "Reviewing a change"
slug: docs/reviewing
---

A review lists each changed file as a section with its hunks below it. When a file
has more than one hunk, the hunks are numbered `1/3`, `2/3`, and so on. The file
heading shows its [risk flags](risk-flags.md) and line counts, and the left file
rail lets you jump between files and see each hunk's decision at a glance. One hunk
at a time is selected, and the keys act on it. [Keys](keys.md) lists every key.

## The order of files

Files with risk flags come first, the most severe first. Noise comes last: lockfiles,
minified bundles, generated and vendored files. Noise files start folded and are
marked `generated` in the rail and heading. Set `order = "path"` in
[`[review]`](configuration.md#review) to keep git's order instead. Noise is still
folded then.

## Deciding on a hunk

| Key | Decision | What happens on submit |
|---|---|---|
| `a` | approve | the hunk leaves the review, until its code changes again |
| `r` | reject, with a reason | the reason goes to the agent, which undoes or redoes the hunk |
| `c` | comment | the hunk stays under review, and the comment goes to the agent |
| `w` | ask a question | the hunk stays under review, and the agent is asked to answer |
| `x` | clear the decision | the hunk stays undecided |

In the window, every hunk has a segmented bar on the right (`Approve`, `Reject`,
`Comment`, `Ask`) that you can click directly. Pressing the key of the decision a
hunk already has clears it. A hunk you leave undecided stays under review, and shows
up again in the next review. [Reviews and the
base](how-it-works.md#what-submitting-does) explains what each decision records.

A reason for a rejection is optional. Without one, the agent is told to reconsider
the approach.

## Deciding on a whole file

`A`, `R` and `C` approve, reject or comment on every hunk of the selected file at
once. Approving a file folds it and moves on to the next undecided hunk. Rejecting a
file asks for one reason for the whole file. `z` approves the undecided hunks of the
noise files, and `Ctrl+A` approves every hunk that's still undecided. In the window,
both bulk actions also sit at the bottom of the left file rail (**Approve
generated** and **Approve pending**).

## Writing reasons, comments and questions

In the window, `r`, `c` and `w` open a note box directly below the hunk header,
above the code, so you can type right away without scrolling. While the box is
empty, your saved reasons show as chips you can click. Click **Hide** to tuck the
box away while reading, and **Show note** or **Add note** in the hunk header to
bring it back. `Esc` leaves the box.

In the terminal, the text box is the bottom bar. `Enter` saves, `Esc` cancels, and
`Alt+Enter` starts a new line. `Ctrl+R` cycles through your saved reasons, and
`Ctrl+O` moves the text to your editor (`$VISUAL`, then `$EDITOR`, then `vi`, or
`notepad` on Windows). Press `Enter` or `i` on a hunk later to change what you
wrote.

The saved reasons come from `reasons` in [`[review]`](configuration.md#review).

verdict has no way to edit a hunk yourself. To get different code, reject the
hunk or comment on its lines and say what you want: the agent writes it, and you
review the result next time.

## Commenting on lines

1. Press `v` on a hunk to start line mode on its first changed line, or click a
   line number to start on that line.
2. Move with `j` and `k`. These move line by line, across hunks. `J` and `K`
   extend the selection down or up. You can also Shift+click a second line
   number to pick a range.
3. Press `c` or `Enter`, type your comment, and save it.
4. Press `Esc` to leave line mode.

The agent gets your comment with the exact lines quoted. A line comment on an
undecided hunk marks it as commented, so it stays under review. A line comment on an
approved hunk keeps the approval, and the comment is still sent.

## Views

| Key | View |
|---|---|
| `f` | the whole file, including the unchanged lines between hunks |
| `s` | split view: the old version and the new one side by side |
| `Space` | fold or unfold the selected file |

Inside a changed line, the words that changed are highlighted. In the window, the
unified view centers the diff at a comfortable reading width, and split view expands
to fill the window.

![The split view](images/split.png)

To start in the split view, set `layout = "split"` in
[`[ui]`](configuration.md#ui). `layout = "auto"` uses the split view when the
window or terminal is wide enough.

In the window, the sun/moon button in the top bar switches between the dark
**Graphite** theme and the light **Stone Light** theme, and the syntax
highlighting changes to match. The next window opens in the theme you picked
last. verdict keeps that choice in `window.json` in the
[config directory](configuration.md). Delete the file to go back to Graphite.

## Messages and rules

The general message is for anything that isn't about one hunk. Press `m` in either
interface, or click **General note & rules** in the window's footer bar, to open the
feedback drawer. It goes first in the feedback.

`!` turns the selected hunk's reason, comment or question into a project rule (and
opens the feedback drawer in the window, where you can also click **+ Add rule**).
If the hunk has no note, verdict uses its last line comment, or the file's comment.
You can change the text before you submit. On submit, the feedback asks the agent to
add the rules to `CLAUDE.md` under a `## Review rules` heading and to follow them
from now on. verdict doesn't write the file itself, so the change shows up in your
next review like any other. Set `rules_file` in
[`[review]`](configuration.md#review) to use another file, such as `AGENTS.md`.

## Asking for a commit

`o` asks the agent to commit the work when you submit. Press it again to take the
request back. In the window, it's the **Commit after** checkbox in the footer bar.
In the terminal, the status line shows "commit on submit".

If you approved everything and wrote nothing else, the agent commits the work and
doesn't touch the code. If there's other feedback, the agent addresses
it first and then commits everything, its fixes included. The fixes are committed
before you've seen them, but committing doesn't mark them reviewed: they show up in
your next review like any other change.

To have the request turn on by itself when you approve everything, set
[`commit_when_approved`](configuration.md#commit_when_approved).

verdict doesn't commit anything itself. A [feedback-only
review](feedback.md#feedback-only-reviews) has nothing of the agent's to commit, so
`o` does nothing there.

## Submitting

| Interface | Submit | Submit after a confirmation | Leave without submitting |
|---|---|---|---|
| Window | `Ctrl+Enter`, `Ctrl+S`, or the primary button in the top bar | | the skip button, or close the window |
| Terminal | `Ctrl+S` or `Ctrl+Enter` | `S` | `q` or `Ctrl+C` |

On macOS, `Cmd` works in place of `Ctrl`. In a review connected to an agent session
or opened by the hook, the window's button says **Send review** when there's
feedback or a commit request, and **Done** in a hook review when there's nothing to
send. In a manual review it says **Submit**.

Leaving without submitting changes nothing in git. Closing the window keeps your
decisions as a draft. The skip button throws the draft away. In the terminal, `q`
asks first when you've decided anything, and `y` throws the draft away. See
[Unsubmitted reviews](how-it-works.md#unsubmitted-reviews).
