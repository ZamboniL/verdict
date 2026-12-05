---
title: "Reviews and the base"
slug: docs/how-it-works
---

A plain `verdict` compares your working tree with a base: `HEAD`, plus the
versions of files you've approved. A file's old side in a review is the version
you last approved, or `HEAD`'s version when you haven't approved anything in it.
The only thing verdict saves between reviews is those approvals, so you can close
a review and pick it up again without losing your decisions.

Reviews started by the Claude Code hooks work differently: they track the files
each session changed, commits included. See [Sessions and turns](sessions.md).

## What a review shows

A plain `verdict` shows what `git diff HEAD` shows, new files included, minus the
changes you've approved. Staged changes stay in the review. Committed changes
leave it, because the commit becomes the new `HEAD`.

## What submitting does

A review never changes your files, git's index or your commits. Those belong to
the agent and to you. Submitting does two things:

| Decision | On submit | In the next review |
|---|---|---|
| Approved | the file's approved version gets the hunk | gone, until its code changes again |
| Rejected | your reason goes to the agent | still there, unless the agent changed it |
| Commented or asked about | your note goes to the agent | still there |
| Undecided | nothing | still there |

The agent makes every change the review asks for. It undoes or redoes the hunks
you rejected, and the next review shows what it did. A rejected hunk the agent
left alone comes back in the next review, so you can tell whether your feedback
was acted on. If the agent had already committed a hunk you reject, the feedback
asks it to commit the fix too.

A line comment on an approved hunk doesn't undo the approval: the hunk is
recorded as approved, and the comment still goes to the agent.

Committing is up to the agent and to you. verdict never commits, though it can
ask the agent to (see [Asking for a commit](reviewing.md#asking-for-a-commit)).

## How long an approval lasts

An approval stays as long as `HEAD` still holds what it held for that file when
you approved it. Once a commit, a reset, a rebase or a branch switch changes the
file in `HEAD`, the approval is dropped and the file is compared with `HEAD`
again. Committing the approved version therefore leaves nothing to review, and
committing something else shows the difference between that commit and your
working tree.

A `git reset --hard` that doesn't move `HEAD` looks the same as the agent undoing a
change you approved, so the next review shows the approved change being taken out.

To forget every approval and see all of `git diff HEAD` again, run
[`verdict reset`](cli.md#verdict-reset).

verdict keeps the approvals in `.git/verdict/approved.json`. Approved content
that isn't committed lives in git's object database with nothing pointing at it,
so `git gc` can prune it after two weeks. verdict then drops the approval and
shows the change again.

## Feedback-only reviews

Staged changes, commit ranges, single commits, stashes, pull requests, patches,
Jujutsu revisions and git's pager are reviewed the same way, but submitting only
builds the feedback message. Approvals aren't recorded anywhere, so the next review
of the same diff starts fresh. [Commits, ranges and stashes](sources.md) lists
these sources.

## Renamed files

Next to the base, a moved file looks like a deleted file and a new one.
verdict pairs a deleted file with an added one when at least half their lines
match, and shows the pair as one renamed file with only the edits made along with
the move. Approving any of its hunks approves the move too. Rejecting all of them
asks the agent to move the file back.

## Binary files, symlinks, modes and submodules

A binary file shows as one hunk that you can approve or reject, but not comment on
line by line.

A symlink is reviewed as a file whose content is its target, which is how git
stores it. Replacing a file with a symlink shows the old content removed and the
target added.

A change of mode, such as making a file executable or turning it into a symlink,
gets a hunk of its own at the top of the file, headed "mode changed". You can
reject it and still approve the content. An empty file that's created or deleted
shows as one hunk too, since it has no lines to show.

Submodules are left out of reviews.

## Unsubmitted reviews

verdict saves your decisions, comments and messages in
`.git/verdict/draft.json` as you go. If verdict closes before you submit (you
close the window, the terminal goes away, the hook times out), the next review of
the same files starts where you left off. A file's decisions only come back if its
content is exactly what you reviewed. Drafts older than 14 days are dropped.

Submitting removes the draft. So does skipping the review on purpose: the skip
button in the window, or `q` in the terminal followed by `y`.
