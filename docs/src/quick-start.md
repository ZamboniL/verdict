# Your first review

This walk-through reviews a small change by hand, without any agent connected. It
uses a repository where someone added a dependency, a debug `println!` and a new
refill rule to a rate limiter. Any repository with unstaged changes works the same
way.

1. Check what's changed:

   ```sh
   git status --short
   ```

   ```text
    M Cargo.toml
    M src/limiter.rs
   ```

   verdict reviews the changes git hasn't staged yet, so both files show up. New
   files that git doesn't track yet show up too.

2. Start the review:

   ```sh
   verdict
   ```

   verdict opens a window when there's a display, and the terminal interface
   otherwise. Add `--gui` or `--tui` to pick one. Each changed file is a card, and
   each card lists its hunks, numbered `1/2`, `2/2`, and so on. `Cargo.toml` comes
   first because it carries a risk flag: `dependencies changed: tracing = "0.1"`.

   ![verdict in the terminal](images/tui-demo.svg)

3. Move around. `j` and `k` go to the next and previous hunk, and `]` and `[` go
   to the next and previous file.

4. Approve the dependency. With `Cargo.toml` selected, press `A` to approve the
   whole file. The card folds, and verdict moves on to the next file.

5. Reject the debug output. On the hunk that adds `println!`, press `r`, type a
   reason, and press `Enter`:

   ```text
   Remove the debug println, use the tracing crate if you need logs here.
   ```

   The hunk is now marked `rejected`, with your reason under it.

6. Ask about the refill rule. On the next hunk, press `w`, type a question, and
   press `Enter`. A question keeps the code as it is, and the agent is asked to
   answer it.

7. Submit. In the window, press `Ctrl+Enter` or click **Submit**. In the
   terminal, press `Ctrl+S` to submit at once, or `S` to be asked first.

8. Look at what happened in git:

   ```sh
   git status --short
   ```

   ```text
   M  Cargo.toml
    M src/limiter.rs
   ```

   `Cargo.toml` is staged, because you approved it. The `println!` line is gone
   from `src/limiter.rs`, because you rejected it. The refill rule is still there,
   unstaged, waiting for the agent's answer.

9. Read the feedback. verdict printed it when it closed, and saved a copy in
   `.git/verdict-feedback.md`. It starts like this:

   ```text
   # Code review of your changes

   The reviewer went through your diff hunk by hunk. Approved hunks are now staged in the git index: keep them as they are. Rejected hunks have been reverted in the working tree. Hunks the reviewer edited already contain their version, which is staged. Address everything below.

   Summary: 1 approved, 1 rejected, 0 edited by reviewer, 0 commented, 1 asked about, 0 not reviewed yet.
   ```

   Paste it into whichever agent made the change. [What the agent
   receives](feedback.md) shows the whole message.

If verdict closes before you submit, nothing changes in git, and your decisions
come back the next time you open the same review. To throw them away instead,
click the skip button in the window, or press `q` in the terminal and answer `y`.

## Next

- [Set up Claude Code](claude-code.md), so verdict opens when the agent stops and
  sends the feedback for you.
- [Reviewing a change](reviewing.md) covers edits, line comments, views and
  project rules.
- [Commits, ranges and stashes](sources.md) shows how to review things other than
  your working tree.
