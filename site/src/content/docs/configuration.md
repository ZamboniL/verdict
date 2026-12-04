---
title: "Configuration"
slug: docs/configuration
---

verdict reads `config.toml` from its config directory:

| System | Config directory |
|---|---|
| Linux, macOS | `$XDG_CONFIG_HOME/verdict` when `XDG_CONFIG_HOME` is set to an absolute path, else `~/.config/verdict` |
| Windows | `$XDG_CONFIG_HOME/verdict` when it's set, else `%APPDATA%\verdict` |

`verdict langs` prints the directory on its first line. `verdict init` creates it,
with an example `config.toml` and empty `grammars/`, `themes/`, `extensions/` and
`plugins/` folders. The [plugins](plugins.md) page covers `plugins/`. The window
also writes `window.json` there to remember its theme (see
[Reviewing](reviewing.md)). It never overwrites a `config.toml` you already have.

To set the common keys without editing the file, run
[`verdict setup`](cli.md#verdict-setup) in a terminal, or press `Ctrl+,` / `,`
(or click the gear icon in the top bar) in the window to open the Settings modal.
Both keep your comments and formatting intact, changing only the keys you edit.

Every setting is optional, and a key that takes a list also takes a single string.
A file that isn't valid TOML is ignored as a whole, and `verdict langs` prints the
parse error. Here's a config with every key set:

```toml
[ui]
mode = "auto"
layout = "unified"
tmux = "popup"
terminal = ["wezterm", "start", "--"]
editor = "code"

[review]
order = "risk"
noise = ["docs/api/**"]
noise_defaults = true
reasons = ["Needs a test", "Too clever: simplify it", "Out of scope for this task"]
checks = ["cargo test"]
rules_file = "CLAUDE.md"

[highlight]
theme = "dark-plus"
light_theme = "light-plus"

[languages]
"*.mdx" = "markdown"
"docker/**/*.env" = "shellscript"
```

## `[ui]`

### `mode`

Which interface reviews open in.

| Value | Interface |
|---|---|
| `"auto"` (default) | the window when there's a display, else the terminal |
| `"gui"` or `"window"` | the window |
| `"tui"` or `"terminal"` | the terminal |

On Linux, "a display" means `DISPLAY` or `WAYLAND_DISPLAY` is set. On macOS and
Windows, there's always one. `--gui` and `--tui` override `mode`, and so does the
`VERDICT_UI` environment variable, which takes the same values. An unknown value
counts as `"auto"`.

### `layout`

How hunks are drawn when a review opens.

| Value | Layout |
|---|---|
| `"unified"` (default) | one column, with removed and added lines interleaved |
| `"split"` | the old version and the new one side by side |
| `"auto"` | split when the window or terminal is wide enough, unified otherwise |

`s` switches between unified and split while you review.

### `tmux`

Where a review opened by the Claude Code hook shows the terminal interface when
Claude Code runs inside tmux.

| Value | Where |
|---|---|
| `"popup"` (default) | a popup over Claude Code's pane (tmux 3.2 or newer) |
| `"split"` | a new pane next to Claude Code's |
| `"window"` | a new tmux window |

See [Use the terminal interface from the
hook](claude-code.md#use-the-terminal-interface-from-the-hook).

### `terminal`

A command that opens a terminal emulator and runs the program appended to it. No
default. verdict uses it to show the terminal interface from the hook outside
tmux, and to resume a Claude Code session when it has no terminal of its own.

```toml
terminal = ["wezterm", "start", "--"]
# terminal = ["kitty"]
# terminal = ["gnome-terminal", "--wait", "--"]
```

A string is split on spaces, so `terminal = "wezterm start --"` works too. When
you press `e` in the window and your editor is a terminal editor (`nvim`, `vim`,
`hx`), verdict also uses `terminal` to launch it.

### `editor`

External editor used when you press `e` or `Ctrl+O` (outside a text box) to open
the current file at its exact line. Falls back to `$VISUAL`, then `$EDITOR`.

verdict automatically passes the right line-number flag for common editors
(`code`, `cursor`, `zed`, `subl`, `nvim`, `vim`, `hx`, `nano`, `emacs`, `idea`,
`rustrover`, and other JetBrains IDEs). You can also write a custom template
using `{file}` and `{line}`:

```toml
editor = "code"
# editor = "my-editor --open {file} --line {line}"
```

If your template has `{line}` but no `{file}`, verdict adds the file path as the
last argument.

verdict splits the command into words the way a shell does, without running a
shell. Quote a path with spaces in it, and use TOML's single-quoted string so
the double quotes reach verdict as they are:

```toml
editor = '"/opt/My Editor/bin/editor" --goto "{file}:{line}"'
```

On macOS and Linux a backslash escapes the next character, as in a shell. On
Windows it doesn't, so `C:\Tools\editor.exe` works without doubling the
backslashes.

On a removed line, the editor opens at the spot where that line used to be in
the current file, since the line itself no longer exists there.

## `[review]`

### `order`

The order of the files in a review. `"risk"` (default) puts files with [risk
flags](risk-flags.md) first, the most severe first, and noise last. `"path"` keeps
git's order. Any other value counts as `"risk"`.

### `noise`

Globs for more files to treat as noise. Default `[]`. Noise files start folded,
sort last, and `z` approves them. The globs match paths relative to the
repository root, and `**` crosses folders.

```toml
noise = ["docs/api/**", "**/*.snap"]
```

### `noise_defaults`

Whether the lockfiles, generated and vendored files that the [language
packs](language-packs.md) list count as noise too. Default `true`. With `false`,
only your `noise` globs count.

### `reasons`

Saved reasons and comments to pick from: chips in the window, `Ctrl+R` in the
terminal's text box. The default is six built-in reasons:

```text
Needs a test
Too clever: simplify it
Out of scope for this task
Don't change this
Match the existing style
Handle the error instead of ignoring it
```

Empty strings are dropped, so `reasons = []` turns the picks off.

### `checks`

Shell commands to run when a review of your working tree opens. Default `[]`.
`check` works as the key name too.

```toml
checks = ["cargo test", "cargo clippy -- -D warnings"]
```

verdict runs them one after another in the background, in the repository root,
through `sh -c` (`cmd /C` on Windows), on the agent's version of the code. Each
result shows in the [Turn overview](turn.md#the-turn-overview). A failed check's last 30
lines of output go in the feedback, if the review sends any. Other reviews, like
`--staged` or a commit range, don't run checks.

When the review ends, verdict stops any check that's still running and skips
the ones that haven't started. A stopped check isn't in the feedback.

### `rules_file`

The file the agent is asked to add rules made with `!` to, relative to the
repository root. Default `"CLAUDE.md"`. The feedback tells the agent to add them
under a `## Review rules` heading, creating it if it's missing. verdict doesn't
write the file itself. An empty value counts as the default.

### `commit_when_approved`

Whether to [ask the agent to commit](reviewing.md#asking-for-a-commit) on its own
when you approve every hunk and have nothing else to say. Default `false`.

With `true`, the commit request turns on once no hunk is left undecided and the
review has no rejection, comment, question, general message or project rule.
It turns off again as soon as one of those appears. Pressing `o` overrides it for
the rest of the review, in either direction.

```toml
commit_when_approved = true
```

## `[highlight]`

### `theme`

The syntax highlighting theme. Default `"dark-plus"`. It can be any theme that
`verdict themes` lists, including ones you added. An unknown theme falls back to
`dark-plus`, and `verdict themes` prints a warning about it. This theme applies in
the terminal and in the window's dark **Graphite** theme. See [Syntax
highlighting](highlighting.md).

### `light_theme`

The syntax highlighting theme used in the window's **Stone Light** theme. Default
`"light-plus"`. It can be any theme that `verdict themes` lists.

## `[languages]`

File associations, like VS Code's `files.associations`. Each key is a glob, and
each value is a language. A glob without `/` matches the file name. A glob with
`/` matches the path relative to the repository root.

```toml
[languages]
"*.mdx" = "markdown"
"Justfile" = "make"
"docker/**/*.env" = "shellscript"
```

When more than one glob matches a file, the longest one wins, as in VS Code.
Globs of the same length are tried in alphabetical order.

See [Syntax highlighting](highlighting.md#choose-a-files-language) for the values
you can use.

## `[update]`

### `check`

Whether to check GitHub Releases in the background and show update notifications
in the CLI and review interface. Default `true`.

```toml
[update]
check = false
```

Set `check = false` (or click **Stop seeing this** on the update banner, or
toggle **Automatic update checks** in Settings) to silence all update
notifications. `verdict update` and the **Check for updates** button in Settings
still work on demand.

## See also

- [Environment variables](environment.md), including `VERDICT_UI`, which
  overrides `mode`.
- [Files verdict keeps](files.md), for the state verdict writes in each
  repository.
