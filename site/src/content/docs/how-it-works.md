---
title: "Reviews and the git index"
slug: docs/how-it-works
---

verdict keeps no database of what you've approved. It uses the git index (the
staging area) for that. Once you see the index as the record of approved code, the
rest of verdict's behavior follows from it.

## What a review shows

A plain `verdict` compares the index with your working tree, the same as
`git diff`, and adds the files git doesn't track yet. Everything already in the
index counts as approved, so it isn't shown. That's why staging a file by hand
makes it disappear from the next review, and why `git diff --cached` lists
everything you've approved so far.

## What submitting does

Nothing changes on disk while you review. When you submit, verdict applies each
decision:

| Decision | Working tree | Index |
|---|---|---|
| Approved | unchanged | gets the hunk (it's staged) |
| Rejected | the hunk is reverted | unchanged |
| Edited | gets your version | gets your version |
| Commented or asked about | unchanged | unchanged |
| Undecided | unchanged | unchanged |

Commented, asked-about and undecided hunks stay unstaged, so they show up again in
the next review. A line comment on an approved hunk doesn't undo the approval: the
hunk is staged, and the comment still goes to the agent.

After the review in [Your first review](quick-start.md), the index holds the new
dependency and nothing else:

```sh
git diff --cached
```

```text
diff --git a/Cargo.toml b/Cargo.toml
index 7e7f911..b6a0c61 100644
--- a/Cargo.toml
+++ b/Cargo.toml
@@ -4,3 +4,4 @@ version = "0.1.0"
 edition = "2021"
 
 [dependencies]
+tracing = "0.1"
```

Committing is up to you. verdict never commits.

## Feedback-only reviews

Staged changes, commit ranges, single commits, stashes, pull requests, patches,
Jujutsu revisions and git's pager have nothing to stage or revert. verdict reviews
them the same way, but submitting only builds the feedback message: nothing in git
changes, and you can't edit hunks. [Commits, ranges and stashes](sources.md) lists
these sources.

## Renamed files

git sees an unstaged rename as a deleted file and an untracked file. verdict pairs
a deleted file with an added one when at least half their lines match, and shows
the pair as one renamed file with only the edits made along with the move.
Approving any of its hunks stages the move. Rejecting all of them moves the file
back to its old path.

## Binary files, symlinks and submodules

A binary file shows as one hunk that you can approve or reject, but not edit or
comment on line by line. Symlinks and submodules are left out of reviews.

## Unsubmitted reviews

verdict saves your decisions, edits, comments and messages in
`.git/verdict/draft.json` as you go. If verdict closes before you submit (you
close the window, the terminal goes away, the hook times out), the next review of
the same files starts where you left off. A file's decisions only come back if its
content is exactly what you reviewed. Drafts older than 14 days are dropped.

Submitting removes the draft. So does skipping the review on purpose: the skip
button in the window, or `q` in the terminal followed by `y`.
