---
title: "Introduction"
slug: docs
---

verdict is a code review tool for changes an AI agent wrote. It shows you the
agent's diff one hunk at a time (a hunk is one block of changed lines), and you
approve, reject, comment on or ask about each one. When you submit, verdict turns
your review into a message for the agent, which makes the changes you asked for.

![verdict reviewing a change: agent notes over the hunks, a debug println rejected with a reason](images/agent-notes.png)

verdict compares the working tree with a base: the commit HEAD was on when the
agent's turn started, plus the hunks you've approved since. Changes the agent
stages or commits stay in the review until you decide on them. Approving a hunk
takes it out of the review until its code changes again.
Rejecting a hunk sends your reason to the agent, which undoes or redoes it, and the
next review shows what it did. Comments and questions go to the agent too. A review
never changes your files, git's index or your commits. [Reviews and the
base](how-it-works.md) explains this model, and most of verdict follows from
it.

With the Claude Code hooks set up, verdict opens on its own when the agent finishes
a turn. It shows only the files that session changed, with your prompt and the tests
the agent ran in the [Turn overview](turn.md). When you submit, your review goes back
to the agent as its next instruction. You can also review later, after the session
has closed, and the feedback still reaches the session that made the change.
[Sessions and turns](sessions.md) describes how.

verdict also reviews diffs that no agent wrote: staged changes, commit ranges,
stashes, pull requests, patch files and Jujutsu revisions. Those reviews are
feedback only. They build the message, but approving a hunk there doesn't mark it
reviewed, and you can't ask the agent to commit.

The same review runs as a native window or in your terminal, with the same keys.

## Where to go next

- [Install](install.md) verdict, then do [your first review](quick-start.md).
- [Set up Claude Code](claude-code.md) so verdict opens when the agent stops.
- [Reviewing a change](reviewing.md) covers everything you can do in a review.
- If something doesn't work, see [Troubleshooting](troubleshooting.md).
