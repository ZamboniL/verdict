---
title: "Reviews and the baseline"
slug: docs/how-it-works
---

verdict keeps its own record of the code you've reviewed, called the baseline. It's
a git index file in `.git/verdict/index`, separate from git's own index (the
staging area). A file's version in the baseline is the version you last accepted.
Once you see the baseline as the record of reviewed code, the rest of verdict's
behavior follows from it.

## What a review shows

A plain `verdict` compares the baseline with your working tree, and adds the files
the baseline doesn't have yet. Everything already in the baseline counts as
reviewed, so it isn't shown.

Only verdict writes the baseline, so what the agent does with git doesn't change
what you review. A change the agent stages with `git add`, or even commits, stays
in the review until you've decided on it. Coding agents run `git add` and
`git commit` often, and their changes would otherwise skip review.

The first time verdict runs in a repository, it starts the baseline as a copy of
git's index. Whatever was staged then counts as reviewed.

## What submitting does

A review never changes your files, git's index or your commits. Those belong to
the agent and to you. Submitting does two things:

| Decision | On submit | In the next review |
|---|---|---|
| Approved | the hunk goes into the baseline | gone, until its code changes again |
| Rejected | your reason goes to the agent | still there, unless the agent changed it |
| Commented or asked about | your note goes to the agent | still there |
| Undecided | nothing | still there |

The agent makes every change the review asks for. It undoes or redoes the hunks
you rejected, and the next review shows what it did. A rejected hunk the agent
left alone comes back in the next review, so you can tell whether your feedback
was acted on. If the agent had already committed a hunk you reject, the feedback
asks it to commit the fix too.

A line comment on an approved hunk doesn't undo the approval: the hunk goes into
the baseline, and the comment still goes to the agent.

Committing is up to the agent and to you. verdict never commits, though it can
ask the agent to (see [Asking for a commit](reviewing.md#asking-for-a-commit)).
Committing doesn't mark anything reviewed either: a change shows up in the review
whether it's committed or not, until you approve it.

## When HEAD moves

Commits made in the repository, amends included, leave the baseline alone, so
what they hold is still reviewed. When HEAD moves any other way (a checkout, a
pull, a merge, a reset or a rebase), the baseline moves with it. Each file the
move changed takes its new version, unless you'd approved a change to it that the
move didn't bring along. A file that ends up just as it is at the new HEAD takes
that version too, so a `git reset --hard` leaves nothing behind to review.

One case this gets wrong is a commit of your own: verdict can't tell it from the
agent's, so its changes show up for review. Mark them reviewed with
`verdict accept`.

## Marking changes as reviewed

`verdict accept` takes the working tree's version of every changed file as
reviewed, without opening a review. Give it paths to accept only some files:

```sh
verdict accept src/limiter.rs
```

It doesn't touch git's index. Staging a file with `git add` doesn't mark it
reviewed. See [`verdict accept`](cli.md#verdict-accept).

## Feedback-only reviews

Staged changes, commit ranges, single commits, stashes, pull requests, patches,
Jujutsu revisions and git's pager are reviewed the same way, but submitting only
builds the feedback message. Approvals aren't recorded anywhere, so the next review
of the same diff starts fresh. [Commits, ranges and stashes](sources.md) lists
these sources.

## Renamed files

Next to the baseline, a moved file looks like a deleted file and a new one.
verdict pairs a deleted file with an added one when at least half their lines
match, and shows the pair as one renamed file with only the edits made along with
the move. Approving any of its hunks approves the move too. Rejecting all of them
asks the agent to move the file back.

## Binary files, symlinks and submodules

A binary file shows as one hunk that you can approve or reject, but not comment on
line by line. Symlinks and submodules are left out of reviews.

## Unsubmitted reviews

verdict saves your decisions, comments and messages in
`.git/verdict/draft.json` as you go. If verdict closes before you submit (you
close the window, the terminal goes away, the hook times out), the next review of
the same files starts where you left off. A file's decisions only come back if its
content is exactly what you reviewed. Drafts older than 14 days are dropped.

Submitting removes the draft. So does skipping the review on purpose: the skip
button in the window, or `q` in the terminal followed by `y`.
