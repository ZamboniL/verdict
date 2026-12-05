---
title: "Reviews and the base"
slug: docs/how-it-works
---

verdict compares your working tree with a base: a commit, plus the versions of
files you've approved since. The base commit is where HEAD was when the agent's
turn started. A file's old side in a review is the version you last approved, or
the base commit's version when you haven't approved anything in it yet. Once you
see the base as the record of reviewed code, the rest of verdict's behavior
follows from it.

## What a review shows

A plain `verdict` shows every difference between the base and your working tree,
new files included. Changes you've approved aren't shown.

Commits made after the base commit stay in the review, so what the agent does
with git doesn't change what you review. A change the agent stages with
`git add`, or even commits, stays in the review until you've decided on it.
Coding agents run `git add` and `git commit` often, and their changes would
otherwise skip review.

The first time verdict runs in a repository, the base commit is HEAD, and nothing
is approved yet.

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
Committing doesn't mark anything reviewed either: a change shows up in the review
whether it's committed or not, until you approve it.

## When the base moves

The base commit moves in four cases. In the first three, it moves to HEAD:

1. A new turn starts, and the last review approved everything it showed. Commits
   made between turns, your own and the ones a `git pull` brings in, are taken as
   they are.
2. You submit a review that approves every hunk in it. Whatever is committed by
   then has been reviewed, except in files the review didn't show. A review limited
   with `-- PATH`, or to one session's files, leaves the other changes under
   review, and their commits stay in front of you after the move.
3. HEAD moves to another branch, or to a commit that doesn't have the base commit
   in its history (a reset or a rebase). What the move brings in isn't a change
   to review. This also holds in the middle of a turn: if the agent switches
   branches, the review shows its edits on top of the new branch, and leaves out
   the differences between the two branches.
4. Someone merges another branch in, as `git merge origin/main` does, or
   fast-forwards to a remote-tracking branch (`git pull --ff-only`). The base
   moves to that commit, so the review leaves out what came in from outside.
   You won't see how a merge resolved conflicts, or commits made before it.
5. You reset the base explicitly with `verdict reset`, or from the top bar /
   command palette (**Reset base to HEAD**) when the base is behind `HEAD`.

The fourth case applies when the merged branch came from a fetch, or doesn't
contain the base commit. A local branch the agent started during the review
stays under review when it's merged.

When the base commit is behind `HEAD`, the top bar shows a `base <sha> (-N)`
indicator so you can tell committed history is included in the diff (in the
window, click it to reset the base to `HEAD`).

While a review has left something unapproved, new turns keep the same base
commit, so a change the agent committed stays in front of you until you approve
it.

An approval stays as long as the base commit still holds what it held when you
approved. When the base commit moves and changes that file, the approval is
dropped and the file is compared with the new base commit. If the move left the
file just as the new commit has it, as `git reset --hard HEAD~1` does, there's
nothing left to review. Approved versions that are already committed are dropped
too.

A `git reset --hard` that doesn't move HEAD is different. It looks the same as the
agent undoing a change you approved, so the next review shows the approved change
being taken out.

Commits you make while a review is unfinished show up in the next reviews of the
files they touch, because verdict can't tell your commits from the agent's.
Approving them in a review, or approving everything once, clears them.

verdict keeps the base in `.git/verdict/base.json`, and the approvals in
`.git/verdict/approved.json`. Approved content that isn't committed lives in
git's object database with nothing pointing at it, so `git gc` can prune it after
two weeks. verdict then drops the approval and shows the change again.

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
