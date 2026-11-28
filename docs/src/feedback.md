# What the agent receives

Submitting turns your review into one Markdown message. With the Claude Code
hooks it becomes the agent's next instruction; otherwise it prints to stdout and
is saved to `.git/verdict-feedback.md`.

If you approved everything and wrote nothing, there's no message, and the agent
finishes normally.

````markdown
# Code review of your changes
Summary: 2 approved, 1 rejected, 0 edited by reviewer, 0 commented, 0 not reviewed yet.

## Rejected (reverted in the working tree)

### `src/limiter.rs` (1 of 2 hunks)

Hunk 1/2 @@ -15,6 +15,7 @@
```diff
     pub fn try_acquire(&mut self) -> bool {
+        println!("acquire: {} tokens left", self.tokens);
         self.refill();
```

**Why it was rejected:** Remove the debug println, use the tracing crate if you need logs here.
````

The message has, in order and only when there's something in it:

1. **General feedback**: your message to the agent.
2. **New project rules** added to `CLAUDE.md` with `!`.
3. **Rejected** hunks, already reverted, each with its diff and your reason.
4. **Edited by the reviewer**: the agent's version next to yours, already applied.
5. **Comments**: the change is kept, unstaged; adjust as asked.
6. **Questions**: answer without changing the code, and note the answer on the
   question's lines (`verdict note PATH:LINE "answer"`) so it shows in the next
   review.
7. **Checks that failed**: your configured checks, with the end of their output.

A line comment is quoted with its lines:

````markdown
**On line 16:** This can underflow when `rate` is 0.
```diff
+        self.tokens -= self.rate;
```
````

Reviews of staged changes, commits, pull requests and patches are **feedback
only**: nothing in git changes, and the message says so.

## For a pull request

`verdict pr N --post` also posts the review to GitHub. See
[Pull requests](pull-requests.md).
