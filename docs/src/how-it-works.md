# How it works

**The git index is the "approved" state.** verdict compares the index with your
working tree. On submit:

- **Approved hunks** are written into the index.
- **Rejected hunks** are reverted in the working tree.
- **Edited hunks** get your version in both places.

Hunks you didn't decide on are left alone. There's no extra database: plain git
shows the outcome, and `git diff --cached` shows everything you've approved.

**Renames.** git doesn't track renames, and it can't see an unstaged one at all:
it sees a deleted file and an untracked file. verdict pairs a deleted file with an
added file when at least half their lines match, like git's own rename detection,
and shows the pair as one renamed file. Approving any of its hunks stages the move.
Rejecting all of them moves the file back.

**Unsubmitted reviews.** Your decisions, notes, edits and comments are saved in
`.git/verdict/draft.json` as you go. If verdict closes before you submit, the next
review of the same diff starts where you left off. A draft only comes back for
files whose content is exactly what you reviewed. Submitting removes the draft,
and so do **Skip** in the window and quitting with `q` in the terminal, since
you're discarding the review on purpose. Drafts older than 14 days are dropped.

**Sessions after their turn.** At `Stop`, verdict writes the files the session
changed, with the content it left them in, to `.git/verdict/owners/<id>.json`. A
later review matches files to sessions by that content, so a file you or another
session changed since doesn't match. An interrupted review's draft comes back for
the same files, so its feedback goes to the right session too. Feedback waiting
for an open session is kept in `.git/verdict/pending/<id>.md`. What a review asked
for is kept in the same owner record, so the session's next review can show it
again; a new prompt of your own clears it.

**Which session changed what.** Several agent sessions can work in the same repo,
or just chat, so verdict tracks changes per session. A snapshot of content hashes
taken at the start of each turn tells it what changed during that turn. A turn
runs from your prompt until the agent stops: prompts queued while it works (a
message you type meanwhile, a background task finishing) belong to the same turn,
and the changes of a turn you interrupt are shown with the next one. The
session's transcript tells it whether that session could have made the change:

- **The session only chatted:** no review.
- **It only used file-editing tools:** only the files it edited are shown.
- **It ran shell commands:** every file changed during the turn is shown.


**Agent notes.** `verdict note` writes `.git/verdict/notes.json`. An open review
looks at the file's modification time once a second and re-places the notes when
it changes, so no daemon or socket is involved: any process that can write the
file can talk to an open review. Submitting a review of the working tree removes
the notes about its files.

**Watch mode.** Once a second, verdict hashes the changed files (the same
snapshot the hooks take) and lists what the index holds for them. When that
changes, it reloads the diff and carries over every decision whose hunk has the
same lines as before.

**Diffs that aren't read from git.** Patches, pager input, difftool pairs and jj
diffs are parsed as unified diffs. When the repository has a file's old blob, the
whole old file is read and the patch applied to it; otherwise the file is rebuilt
from its hunks with blank lines in between, so line numbers stay right.
