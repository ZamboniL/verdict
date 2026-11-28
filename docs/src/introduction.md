# verdict

**Code review for AI-written changes, hunk by hunk, fed straight back to the agent.**

verdict opens when your coding agent finishes a turn. It shows exactly what the
agent changed, next to what you asked for and whether it checked its own work.
You approve, reject, edit, comment on or ask about each hunk. Your decisions are
real git operations, and your review becomes the agent's next instruction.

![verdict reviewing a change: agent notes over the hunks, a debug println rejected with a reason](images/agent-notes.png)

## What makes it different

**A review has consequences.** Approving a hunk stages it. Rejecting it reverts it
in your working tree. Editing it applies your version. Nothing changes until you
submit, and then git shows the outcome: `git diff --cached` is everything you
approved.

**The loop closes by itself.** With the Claude Code hooks set up, verdict opens
when the agent stops, shows only the files that session changed, and sends your
review back as the agent's next instruction. Review later and it still reaches
the right session, resuming it if it has ended.

**The agent explains, verdict checks.** The agent can leave a note on any hunk:
why it made the change, how sure it is. verdict shows that claim next to its own
checks: risk flags for the usual AI mistakes, files your prompt never mentioned,
callers that weren't updated, and whether the agent's tests ran and passed
*after* its last edit.

**It remembers.** What you rejected or asked last time shows over the hunk that
answers it, with the agent's reply right under it. Notes the agent ignored are
listed. A comment can become a lasting project rule in `CLAUDE.md`.

**Any diff, not just the agent's.** The same review works on staged changes,
commit ranges, single commits, stashes, GitHub pull requests (and can post your
review back to them), patch files, Jujutsu revisions, and every `git diff` when
verdict is your git pager.

## Two interfaces, one review

verdict runs as a native window (egui) or in your terminal (ratatui), over SSH and
in tmux too. Both show the same review with the same keys. It's a single Rust
binary with no runtime, and it starts in a fraction of a second.

## Where to go next

- [Install](install.md) it, then follow the [quick start](quick-start.md).
- Connect it to Claude Code with one command: [`verdict setup`](claude-code.md).
- See how it stacks up against other tools in [verdict compared](compare.md).
