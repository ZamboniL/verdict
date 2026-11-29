# Configuration

`verdict init` creates `~/.config/verdict` (or `$XDG_CONFIG_HOME/verdict`;
`%APPDATA%\verdict` on Windows) with an example `config.toml`. Every setting is
optional.

```toml
[ui]
# "gui", "tui" or "auto" (the window when there's a display). --gui / --tui and
# $VERDICT_UI override it.
mode = "auto"
# "unified", "split" (old | new side by side), or "auto" (split when the window or
# terminal is wide enough). Toggle with `s` while reviewing.
layout = "unified"
# From the Claude Code hook, inside tmux: "popup", "split" or "window".
tmux = "popup"
# From the hook, outside tmux: a command that opens a terminal emulator and runs
# the program appended to it.
# terminal = ["wezterm", "start", "--"]

[review]
# Riskiest files first ("risk"), or git's order ("path").
order = "risk"
# More globs for noise (folded, sorted last), on top of the lockfiles and generated
# files the language packs list. noise_defaults = false keeps only yours.
noise = ["docs/api/**"]
noise_defaults = true
# Quick picks for a reason or comment.
reasons = ["Needs a test", "Too clever: simplify it", "Out of scope for this task"]
# Run when a review of your working tree opens; failures go in the feedback.
checks = ["cargo test"]
# Where rules made with `!` are added.
rules_file = "CLAUDE.md"

[highlight]
theme = "dark-plus"

[languages]
"*.mdx" = "markdown"
"docker/**/*.env" = "shellscript"
```

## Environment

| Variable | Does |
|---|---|
| `VERDICT_UI` | `gui`, `tui` or `auto`, between the flags and `mode` |
| `VERDICT_DISABLE` | set in a Claude Code session to turn the hooks off |
| `VERDICT_CLAUDE` | the command used instead of `claude` to resume a session |
| `VERDICT_AUTHOR` | the default author of `verdict note` |
| `VERDICT_TEXT_PAGER` | the pager for non-diff text in pager mode |
| `VERDICT_GUI_BACKEND` | `x11` or `wayland` on Linux |
| `VERDICT_TITLE_BAR` | `system` for the system's title bar |

## Where verdict keeps state

Everything verdict writes about a repository lives in `.git/verdict/`:

| Path | What |
|---|---|
| `draft.json` | unsubmitted reviews |
| `notes.json` | the agent's notes |
| `owners/<session>.json` | which session changed which files |
| `pending/<session>.md` | feedback waiting for an open session |
| `feedback/<session>.md` | feedback too long to pass inline |
| `../verdict-feedback.md` | the last feedback message |
