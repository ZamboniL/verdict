---
title: "Your first review"
slug: docs/quick-start
---

This walk-through reviews a small change by hand, without any agent connected. It
uses a repository where someone added a dependency, a debug `println!` and a new
refill rule to a rate limiter. Any repository with uncommitted changes works the same
way.

1. Check what's changed:

   ```sh
   git status --short
   ```

   ```text
    M Cargo.toml
    M src/limiter.rs
   ```

   verdict reviews every change you haven't reviewed yet, so both files show up.
   New files that git doesn't track yet show up too. The first time verdict runs
   in a repository, anything already staged counts as reviewed.

2. Start the review:

   ```sh
   verdict
   ```

   verdict opens a window when there's a display, and the terminal interface
   otherwise. Add `--gui` or `--tui` to pick one. Each changed file appears as a
   section with its hunks below it (numbered `1/2`, `2/2`, and so on when a file
   has more than one hunk). `Cargo.toml` comes first because it carries a risk flag:
   `dependencies changed: tracing = "0.1"`.

   ![verdict in the terminal](images/tui-demo.svg)

3. Move around. `j` and `k` go to the next and previous hunk, and `]` and `[` go
   to the next and previous file.

4. Approve the dependency. With `Cargo.toml` selected, press `A` to approve the
   whole file. The file folds, and verdict moves on to the next file.

5. Reject the debug output. On the hunk that adds `println!`, press `r`, type a
   reason, and press `Esc` in the window (or `Enter` in the terminal):

   ```text
   Remove the debug println, use the tracing crate if you need logs here.
   ```

   The hunk is now marked rejected, with your reason shown right above its code.

6. Ask about the refill rule. On the next hunk, press `w`, type a question, and
   press `Esc` in the window (or `Enter` in the terminal). A question keeps the code
   as it is, and the agent is asked to answer it.

7. Submit. In the window, press `Ctrl+Enter`, `Ctrl+S`, or click **Submit**. In the
   terminal, press `Ctrl+S` to submit at once, or `S` to be asked first.

8. Check git:

   ```sh
   git status --short
   ```

   ```text
    M Cargo.toml
    M src/limiter.rs
   ```

   Nothing changed. A review never touches your files or git's index. verdict
   recorded your approval of `Cargo.toml` in its own record, so the next
   `verdict` won't show it again. The `println!` line and the refill rule are
   still in `src/limiter.rs`, waiting for the agent: it removes the line you
   rejected and answers your question.

9. Read the feedback. verdict printed it when it closed, and saved a copy in
   `.git/verdict-feedback.md`. It starts like this:

   ```text
   # Code review of your changes

   The reviewer went through your diff hunk by hunk. The review changed nothing in your files or in git: every change it asks for is yours to make. Keep the approved hunks as they are. Undo or redo each rejected hunk as its reason says, and if you already committed it, commit the fix too. Address everything below.

   Summary: 1 approved, 1 rejected, 0 commented, 1 asked about, 0 not reviewed yet.
   ```

   Paste it into whichever agent made the change. [What the agent
   receives](feedback.md) shows the whole message.

If verdict closes before you submit, nothing changes in git, and your decisions
come back the next time you open the same review. To throw them away instead,
click the skip button in the window, or press `q` in the terminal and answer `y`.
