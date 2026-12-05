---
title: "Environment variables"
slug: docs/environment
---

These are the variables verdict defines. Each entry says what it does, its values,
and what happens when it isn't set.

## `VERDICT_UI`

Picks the interface reviews open in: `gui` (or `window`), `tui` (or `terminal`),
or `auto`. Case doesn't matter.

It overrides [`mode`](configuration.md#mode) in `config.toml`, and `--gui` and
`--tui` override it. An unknown value is ignored, so verdict falls back to
`mode`.

```sh
VERDICT_UI=tui verdict
```

## `VERDICT_DISABLE`

Turns the Claude Code hooks off. When it's set to any value, including `0` or an
empty string, `verdict hook` exits at once and does nothing, so Claude Code runs
as if verdict weren't installed.

```sh
VERDICT_DISABLE=1 claude
```

verdict sets it for the [`checks`](configuration.md#checks) it runs, so a check
that starts Claude Code doesn't open another review.

## `VERDICT_AUTHOR`

The label `verdict note` puts on a note when there's no `--author`. Without it,
notes written inside Claude Code (where `CLAUDECODE` is set) are labeled `Claude`,
and others show as `Agent`.

## `VERDICT_CLAUDE`

The command verdict runs in place of `claude` when it [resumes an ended
session](sessions.md#where-late-feedback-goes). It runs as
`$VERDICT_CLAUDE --resume <session id> <feedback>`.

## `VERDICT_TEXT_PAGER`

The pager that [`verdict pager`](pager.md#gits-pager) hands output to when it
isn't a diff. It runs through the shell, so it can carry options. Without it,
verdict uses `$PAGER` (unless that's verdict itself), then `less -R` (`more` on
Windows).

## `VERDICT_GUI_BACKEND`

On Linux, makes the window open through `x11` or `wayland`. Without it, verdict
picks one as described in [Platforms](install.md#platforms).

## `VERDICT_TITLE_BAR`

Who draws the window's frame. On Linux and Windows, verdict draws its own title
bar by default. `system` uses the system's title bar and border instead. On
macOS, the default keeps the system's window buttons in verdict's top bar, and
only `system` changes it. `own` asks for verdict's frame, and has no effect on
macOS.

## `VERDICT_NO_UPDATE_CHECK`

Disables automatic background update checks and update notifications for that
invocation (same effect as [`[update] check = false`](configuration.md#update)).
Any non-empty value enables it.

## `VERDICT_NO_SETUP_CHECK`

Stops verdict from offering to update an older Claude Code setup before a review
(see [`verdict setup`](cli.md#verdict-setup)). Any non-empty value turns the
offer off. verdict also skips it when `CI` is set.

## `VERDICT_SCREENSHOT` and `VERDICT_KEYS`

Make the window drive itself and save a screenshot, for development and the docs.
With `VERDICT_SCREENSHOT=out.png`, verdict opens the review in the window, presses
the keys in `VERDICT_KEYS`, saves the window as a PNG and closes without
submitting. Nothing in git changes, no draft is saved or restored, and your checks
don't run. The key format is in
[CONTRIBUTING.md](https://github.com/ZamboniL/verdict/blob/main/CONTRIBUTING.md#scripted-screenshots).

## Other variables verdict reads

| Variable | What verdict uses it for |
|---|---|
| `XDG_CONFIG_HOME` | the [config directory](configuration.md), as `$XDG_CONFIG_HOME/verdict` |
| `APPDATA` | the config directory on Windows, when `XDG_CONFIG_HOME` isn't set |
| `HOME` | the default config directory, and where `~/.claude` is for `verdict setup` |
| `USERPROFILE` | where `.claude` is for `verdict setup`, when `HOME` isn't set |
| `VISUAL`, `EDITOR` | the editor the terminal interface opens for `e` and `Ctrl+O`. It runs through the shell, so a value like `code --wait` works. Without either, verdict uses `vi`, or `notepad` on Windows. |
| `PAGER` | the pager for output that isn't a diff, in `verdict pager` |
| `TMUX`, `TMUX_PANE` | whether verdict runs inside tmux, and the agent's pane, for the hook's terminal review and for resuming sessions |
| `DISPLAY`, `WAYLAND_DISPLAY` | whether there's a display on Linux |
| `XDG_SESSION_TYPE`, `WAYLAND_SOCKET`, `XDG_RUNTIME_DIR` | which display server the window uses on Linux |
| `CLAUDECODE` | whether `verdict note` runs inside Claude Code |
| `PATH` | whether the `verdict` on your `PATH` is the program that's running, which decides how `verdict setup` writes the hook command |
