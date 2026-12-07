---
title: "verdict with other tools"
slug: docs/other-tools
---

## Other coding agents

`verdict setup` connects Claude Code, Antigravity and Codex through their hooks,
and a [plugin](plugins.md) can add an [agent pack](agent-packs.md) for another
agent with hooks. With any other agent, run
`verdict` yourself when the agent stops. The review works the same way, and the
feedback is printed and saved in `.git/verdict-feedback.md`, ready to paste into
the agent's chat. If the agent can run shell commands, it can also leave
[notes](agent-notes.md) with `verdict note`.

## Hunk

verdict reads the notes files written for the Hunk review tool's
`--agent-context`, and the batches of its live comments, as they are. A notes file
you already generate for Hunk works with `verdict --agent-context FILE`, and the
same JSON can be piped to `verdict note --stdin`. See [Notes file
format](notes-format.md).

## Diff pagers

If you use a pager to make `git diff` easier to read, verdict can take its place as
git's pager, and add decisions and feedback to every diff git shows. verdict
compares lines, the same way git does. See [git's pager](pager.md#gits-pager), and
the aliases there if you'd rather keep your pager and call verdict only when you
want it.

## Your editor

Approving a hunk in verdict doesn't stage it, so your editor's source control panel
shows the agent's changes as they are. Staging a hunk in the editor doesn't approve
it either: verdict keeps its own record of what you've reviewed. See
[Reviews and the base](how-it-works.md).

## GitHub

`verdict pr` reviews a GitHub pull request locally, and `--post` sends the review
back to GitHub as line comments with a verdict. See [Pull
requests](pull-requests.md).
