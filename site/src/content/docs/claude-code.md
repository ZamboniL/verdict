---
title: "Set up Claude Code"
slug: docs/claude-code
---

verdict connects to Claude Code through three hooks and a skill. The hooks
open the review when the agent finishes a turn and send your feedback back. The
skill teaches the agent to explain its changes with `verdict note` and to read your
feedback.

## Install the hooks and the skill

1. Run `setup`:

   ```sh
   verdict setup
   ```

   It first asks about your preferences, like which interface reviews open in
   and which checks to run. Enter keeps each default. Then it asks where to add
   the hooks. Answer `user` for every project, and it prints:

   ```text
   verdict: saved the old settings to /home/you/.claude/settings.json.bak-verdict
   verdict: added verdict's hooks to /home/you/.claude/settings.json
   verdict: allowed `Bash(verdict hook --commit *)`, so the agent can commit when a review asks it to (it commits only after a review asks, and only the session's files)
   verdict: installed the verdict skill in /home/you/.claude/skills/verdict/SKILL.md
   ```

   Your other settings stay as they were. The backup line only shows when a
   `settings.json` already existed.

2. Start Claude Code in a git repository and ask the agent for a change. verdict
   starts tracking a turn when you send the prompt, so a turn that was already
   running when you installed the hooks doesn't get a review.

3. When the agent finishes its turn, the review opens with the files it changed.
   Press `t` (or click **Turn** in the window's top bar) to see the prompt you gave
   and the checks the agent ran. In the terminal, the prompt also shows in the top
   bar.

4. Review and submit. If you didn't reject, comment, ask or write anything,
   the agent finishes its turn as usual. Otherwise the agent gets your review as
   its next instruction and keeps working. When it stops again, the next review
   shows only the files it changed in response.

If you added verdict's hooks by hand before, setup points them at the verdict
you're running and prints `updated verdict's hooks in` instead. It also warns
when another settings file runs them, since the hook would then run twice (see
[`verdict setup`](cli.md#verdict-setup)). Adding the hooks again changes nothing.
To skip the questions, run `verdict setup --hooks`:

```text
verdict: /home/you/.claude/settings.json already has verdict's hooks
```

After `verdict update`, a version that changed the setup offers to update
your settings the first time you open a review (see
[`verdict setup`](cli.md#verdict-setup)).

To see what it would write without changing anything, run
`verdict setup --dry-run`. [`verdict setup`](cli.md#verdict-setup) lists every
option, including `--project` (this repository's `.claude/` instead of your home's)
and `--remove`.

## What the hooks are

`verdict setup` adds these entries under `hooks` in `settings.json`. You can add
them by hand instead:

```json
{
  "hooks": {
    "UserPromptSubmit": [
      { "hooks": [{ "type": "command", "command": "verdict hook", "timeout": 30 }] }
    ],
    "PreToolUse": [
      {
        "matcher": "Edit|Write|MultiEdit|NotebookEdit|Bash",
        "hooks": [{ "type": "command", "command": "verdict hook", "timeout": 30 }]
      }
    ],
    "PostToolUse": [
      {
        "matcher": "Bash",
        "hooks": [{ "type": "command", "command": "verdict hook", "timeout": 30 }]
      }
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

`setup` writes `verdict hook` when the `verdict` on your `PATH` is the program you
ran. Otherwise it writes that program's full path, so the hook runs the same
build.

| Event | What verdict does |
|---|---|
| `UserPromptSubmit` | Opens a turn for the session and adds any queued feedback to your prompt. |
| `PreToolUse` | Snapshots a file's pre-edit bytes before `Edit`/`Write`/`MultiEdit`/`NotebookEdit`, or snapshots known repositories before `Bash`. |
| `PostToolUse` | Diffs known repositories after `Bash` so shell-driven edits (`cargo fmt`, codegen, `rm`, `chmod`) are captured too. |
| `Stop` | Opens the review of the files the session changed during the turn, if there are any, and replies with your feedback. |
| `SessionEnd` | Marks the session as ended, so a later `verdict session` resumes it with `claude --resume`. |

The `Stop` timeout is 24 hours, so the hook doesn't cut your review short.
`SessionEnd` is optional. Without it, verdict queues late feedback instead of
resuming the session. [Sessions and turns](sessions.md) explains how verdict
decides which files belong to a session and where feedback goes.

## Committing from a review

When you ask for a commit in a review (`o`, see
[Asking for a commit](reviewing.md#asking-for-a-commit)), the agent commits with
`verdict hook --commit`, not with `git commit`. In auto mode, Claude Code treats
the hook's message as information from a tool, not as a request from you, so a
`git commit` the review asked for gets blocked. `verdict hook --commit` checks
your request itself: it commits only after a review asks for it, once per request,
and only the files the session changed. `setup` adds this rule under `permissions` so
the command runs without a prompt:

```json
{
  "permissions": {
    "allow": ["Bash(verdict hook --commit *)"]
  }
}
```

The rule matches only when the agent runs the command on its own, which the
feedback and the skill tell it to do. Without the rule, Claude Code handles the
command like any other: depending on
your permission mode, it asks you first, or auto mode may block it. `verdict setup --remove` takes the rule out with the
hooks.

## The skill

`setup` writes the skill to `~/.claude/skills/verdict/SKILL.md`
(`verdict skill path` prints the location, and `verdict skill` prints the text).
It tells the agent to:

- leave [notes](agent-notes.md) on the parts of its change that need explaining,
  with `verdict note`;
- answer your questions by noting the answer on the lines you asked about, so it
  shows under the question in your next review;
- read your feedback correctly: approved hunks stay as they are, and the agent
  undoes or redoes rejected hunks and adjusts commented ones itself, since the
  review changes nothing on disk.

Pass `--no-skill` to `setup` to install only the hooks.

## Turn verdict off

To turn verdict off for one session, start Claude Code with `VERDICT_DISABLE` set
to any value:

```sh
VERDICT_DISABLE=1 claude
```

The hooks then do nothing. To remove the hooks for good, run
`verdict setup --remove`. The skill stays. Delete the folder that
`verdict skill path` names to remove it too.

## Use the terminal interface from the hook

The hook opens the window when there's a display. If you've chosen the terminal
interface (`mode = "tui"` in [`config.toml`](configuration.md#ui),
`VERDICT_UI=tui`, or there's no display), verdict can't draw in Claude Code's
terminal, because Claude Code is using it. It opens the review somewhere else:

- Inside tmux, it opens a popup over Claude Code's pane. Set `tmux = "split"` in
  `[ui]` for a pane next to it, or `tmux = "window"` for a new tmux window. The
  popup needs tmux 3.2 or newer.
- Outside tmux, it runs the command you set in `terminal`, with the review
  appended to it:

  ```toml
  [ui]
  mode = "tui"
  terminal = ["wezterm", "start", "--"]
  ```

  `["kitty"]` and `["gnome-terminal", "--wait", "--"]` work the same way.

If verdict has neither and there's a display, it opens the window. Otherwise the
hook prints an error, and the agent finishes its turn.
