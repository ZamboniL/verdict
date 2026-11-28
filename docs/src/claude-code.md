# Claude Code integration

## One command

```sh
verdict setup
```

This adds verdict's three hooks to `~/.claude/settings.json` and installs the
verdict skill in `~/.claude/skills/verdict/`. Your other settings are kept, in
their order, and the old file is backed up next to it. Running it again changes
nothing.

| Option | Does |
|---|---|
| `--project` | use this repository's `.claude/` instead of your home's |
| `--dry-run` | print what would be written, change nothing |
| `--no-skill` | only the hooks |
| `--remove` | take verdict's hooks out again |

To turn verdict off for one session without touching settings, start Claude Code
with `VERDICT_DISABLE=1` in the environment.

## What the hooks do

The hooks verdict adds look like this, if you'd rather write them yourself:

```json
{
  "hooks": {
    "UserPromptSubmit": [
      { "hooks": [{ "type": "command", "command": "verdict hook", "timeout": 30 }] }
    ],
    "Stop": [
      { "hooks": [{ "type": "command", "command": "verdict hook", "timeout": 86400 }] }
    ],
    "SessionEnd": [
      { "hooks": [{ "type": "command", "command": "verdict hook", "timeout": 30 }] }
    ]
  }
}
```

1. **When you send a prompt**, verdict records a snapshot of the working tree for
   that session. It takes a few milliseconds and prints nothing.
2. **When the agent finishes its turn**, verdict works out which files that
   session changed during the turn, from the snapshot and the tools the session's
   transcript shows it used.
   - If nothing changed (the agent only answered a question), verdict stays
     closed.
   - Otherwise the review opens, showing only those files.
3. **When you submit:**
   - if you approved everything, the agent finishes normally;
   - otherwise your review becomes the agent's next instruction, and it keeps
     working on it. The next review shows only what it changed in response.

The long `Stop` timeout lets you take your time. `SessionEnd` is optional: it
tells verdict a session has closed, so a later review can resume it.

## The skill

The skill (print it with `verdict skill`) teaches the agent to work with verdict:

- leave [notes](agent-notes.md) on the parts of its change that need judgment,
  with `verdict note`;
- answer your questions on the lines you asked them about, so the answer shows
  under the question in the next review;
- read each part of your feedback correctly: rejected hunks are already reverted,
  edited hunks are your version, comments are still unstaged.

## Reviewing after the turn is over

You can skip the review, let the hook time out, or close Claude Code. verdict
still knows which session made which changes. Run `verdict` in the repo later and
it:

1. Finds the session whose changes are still on disk exactly as it left them, and
   reviews only those files. If several sessions left changes, it reviews the most
   recently active one and lists the others. `verdict --session ID` picks one (the
   start of the id is enough); `verdict --no-session` reviews everything and only
   prints the feedback.
2. On submit, sends the feedback back to that session:
   - **if the session has ended**, verdict runs `claude --resume <id> <feedback>`
     in this terminal (after the window closes, if you used the window), so you
     land in the resumed chat with your review sent;
   - **if the session may still be open**, the feedback is queued, and the
     `UserPromptSubmit` hook adds it to the next prompt you send there.

A long review isn't passed inline: it's saved to `.git/verdict/feedback/<id>.md`
and the agent is asked to read it. `VERDICT_CLAUDE` sets the command used instead
of `claude`.

## The terminal interface from a hook

Claude Code owns the terminal while the hook runs, so the terminal review opens
somewhere else:

- **inside tmux**, in a popup over the agent (tmux 3.2+), or next to it with
  `tmux = "split"` (or `"window"`) in `[ui]`;
- **otherwise**, in the terminal emulator you name:

  ```toml
  [ui]
  mode = "tui"
  terminal = ["wezterm", "start", "--"]   # or ["kitty"], ["gnome-terminal", "--wait", "--"]
  ```

If there's neither, verdict falls back to the window when it can open one.
