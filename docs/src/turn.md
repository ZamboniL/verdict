# Judging the turn

A diff alone doesn't tell you whether the agent did what you asked, or whether
what you're reading was ever run. Reviews of a Claude Code session know the turn
behind the diff. The top bar shows what you asked and one status, and **t** (the
speech-bubble button in the window) opens the whole turn:

![The turn panel, with the agent's summary of its change](images/turn.png)

- **What you asked**: the prompt that started the turn. A turn the agent spent on
  your review feedback still shows the original request.
- **What the agent says it did**: its summary and how many [notes](agent-notes.md)
  it left (`{` and `}` jump between them).
- **Did the agent check its work?** Every test, build and lint command it ran (its
  sub-agents' too), passed or failed, with the end of the last failure's output.
  The status warns when the last check **failed**, when files were **edited after
  the last passing check** (what you're reading was never run), or when **nothing
  was run**.
- **Your checks**: commands you configure with `checks = ["cargo test"]` in
  `[review]`, run on the agent's version as the review opens. Failures ride along
  with your feedback.
- **Your last review**: notes the agent didn't act on, and your general message.
- **What the agent said** at the end of its turn.

The window opens this panel by itself when there's a warning.

## Follow-ups

What you rejected, commented on or asked in the session's last review shows again
over the hunk that answers it, marked ↺. If the agent left a note on the same
hunk, it shows right under yours, marked ↳, so the exchange reads as a thread.
Items whose file the agent never touched again are listed as not addressed.

## Scope

Files the prompt doesn't name are flagged, so an agent wandering outside the task
stands out. Files written by a sub-agent say which one.
