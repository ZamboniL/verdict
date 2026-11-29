---
title: "What the agent receives"
slug: docs/feedback
---

When you submit, verdict turns your review into one Markdown message addressed to
the agent. Each decision that needs the agent's attention appears with the hunk it
was about, so the agent sees the code and your words together.

Where the message goes depends on how the review started:

| Review | The message |
|---|---|
| Opened by the Claude Code `Stop` hook | becomes the agent's next instruction |
| `verdict` run by hand, matched to a session | is sent to that session ([how](sessions.md#where-late-feedback-goes)) and saved in `.git/verdict-feedback.md` |
| Anything else | is printed to stdout and saved in `.git/verdict-feedback.md` |

If the review has nothing for the agent to act on, there's no message, and with
the hook the agent finishes its turn. That's the case when you only approved
hunks or left them undecided, wrote no comment, question, reason, file note,
general message or project rule, and didn't [ask for a commit](reviewing.md#asking-for-a-commit).

## An example

This review approved `Cargo.toml`, rejected a debug `println!`, asked a question
about the refill rule, added a line comment to it, and left a general message:

````markdown
# Code review of your changes

The reviewer went through your diff hunk by hunk. Approved hunks are now staged in the git index: keep them as they are. Rejected hunks have been reverted in the working tree. Hunks the reviewer edited already contain their version, which is staged. Address everything below.

Summary: 1 approved, 1 rejected, 0 edited by reviewer, 0 commented, 1 asked about, 0 not reviewed yet.

## General feedback

Add a test for the proportional refill.

## Rejected (reverted in the working tree)

### `src/limiter.rs` (1 of 2 hunks)

Hunk 1/2 @@ -15,6 +15,7 @@

```diff
 
     /// Try to take one token.
     pub fn try_acquire(&mut self) -> bool {
+        println!("acquire: {} tokens left", self.tokens);
         self.refill();
         if self.tokens > 0 {
             self.tokens -= 1;
```

**Why it was rejected:** Remove the debug println, use the tracing crate if you need logs here.

## Questions (answer them in your reply; don't change the code for these unless the answer shows it's wrong)

### `src/limiter.rs` (1 of 2 hunks)

Hunk 2/2 @@ -26,8 +27,10 @@

```diff
 
     fn refill(&mut self) {
         let elapsed = self.last.elapsed();
-        if elapsed >= self.refill_every {
-            self.tokens = self.capacity;
+        // Refill proportionally instead of all at once.
+        let earned = (elapsed.as_millis() / self.refill_every.as_millis().max(1)) as u32;
+        if earned > 0 {
+            self.tokens = (self.tokens + earned).min(self.capacity);
             self.last = Instant::now();
         }
     }
```

**Question:** Why milliseconds rather than the Duration itself?

**On line 33:** This can overflow when tokens is near u32::MAX.
```diff
+            self.tokens = (self.tokens + earned).min(self.capacity);
```

To show an answer right under its question in the reviewer's next review, also record it on the question's lines: `verdict note PATH:LINE "your answer"`.
````

The summary line counts every hunk by its decision. "Asked about" only appears
when there's a question.

## The sections

The message has these sections, in this order, and leaves out any that would be
empty:

`## General feedback`
: The message you wrote for the agent as a whole (`m` in the terminal, the box at
  the bottom of the window).

`## New project rules`
: The rules you made with `!`, which verdict added to `CLAUDE.md` (or your
  `rules_file`). The agent is told to follow them from now on. If verdict couldn't
  write the file, this section asks the agent to add the rules itself.

`## Rejected (reverted in the working tree)`
: Each rejected hunk, with your reason. A rejected hunk with no reason gets
  "(no reason given; reconsider the approach)". A file you rejected as a whole
  shows your reason once, as "Why the file was rejected".

`## Edited by the reviewer (already applied)`
: Each hunk you edited: the agent's version, then "Replaced by the reviewer
  with:" and yours, plus your note if you wrote one.

`## Comments (kept changes are still unstaged; adjust as asked)`
: Hunks you commented on, whole-file comments, and line comments on hunks you
  approved or left undecided. Those hunks are marked "(approved and staged)" or
  "(not reviewed yet)".

`## Questions (...)`
: Hunks you asked about. The agent is told to answer and leave the code alone
  unless the answer shows it's wrong. A line after the section tells it how to
  note its answer on the question's lines with `verdict note`, so the answer
  shows under your question in the next review.

`## Checks that failed`
: Your configured [`checks`](configuration.md#review) that failed, with the last
  30 lines of their output. Failed checks are only added to a message that exists
  for another reason. On their own, they don't send the agent back to work.

`## Commit`
: Added when you pressed `o`. With nothing else in the message, it tells the
  agent to commit the staged changes now and leave the code alone. Otherwise it
  tells the agent to address everything above first, then stage its fixes and
  commit all of the work.

Every hunk is headed by its file, how much of the file the section covers (such as
`(1 of 2 hunks)` or `(whole file)`), its number and its `@@` line. A line comment
quotes the lines it's about, as in the example above.

## Feedback-only reviews

A review of anything other than your working tree changes nothing in git, and its
message says so. It starts with `# Code review of` and what you reviewed, such as
`# Code review of staged changes`, `# Code review of HEAD~3..` or
`# Code review of a patch from stdin`:

```text
# Code review of a patch from stdin

The reviewer went through this diff hunk by hunk. Nothing was changed in git: this is feedback only. Address the rejected hunks and the comments below.

Summary: 0 approved, 1 rejected, 0 commented, 1 not reviewed.
```

Its sections are named `## Rejected`, `## Comments` and `## Questions`, and there's
no edited section, since you can't edit hunks in these reviews.

For a pull request, `verdict pr N --post` also posts the review to GitHub. See
[Pull requests](pull-requests.md#post-the-review-to-github).
