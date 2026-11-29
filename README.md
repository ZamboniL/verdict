# verdict

**Code review for AI-written changes, hunk by hunk, fed straight back to the agent.**

verdict is a small native app, written in Rust, that opens when your coding agent
finishes a turn. It runs as a native window (egui) or right in your terminal
(ratatui). It shows exactly what changed. You approve, reject, edit or
comment on each hunk or each whole file. Your verdict goes back to the agent as its
next instruction.

![verdict reviewing a change: one file approved, a debug println rejected with a reason](docs/screenshot.png)

**[Documentation](https://zambonil.github.io/verdict/docs/)** ·
[How it compares to Hunk and others](docs/src/compare.md)

## Why

With an AI agent writing the code, most of the work is reading and judging its
diffs. General-purpose editors aren't built for that loop. They're heavy, they're
slow to start, and they leave you to type the feedback out yourself.

verdict does one job:

- **It starts fast.** It's a native binary with no runtime, and the window opens
  in a fraction of a second.
- **Decisions are real git operations.** Approving stages the hunk. Rejecting
  reverts it in your working tree. Nothing changes on disk until you submit.
- **Feedback is structured.** Each rejected hunk carries your reason, and each
  edit is shown to the agent as its version next to yours. The agent gets one
  clear message instead of a vague "that's wrong".
- **It stays out of the way.** It only opens when the session that just stopped
  changed something, and it only shows the files that session changed.

## Features

- **The agent explains, verdict checks.** The agent leaves notes on its own hunks
  with `verdict note src/a.rs:12-20 "why"` (rationale, confidence). They show
  over the hunk, next to verdict's risk flags, and appear in an open review
  within a second. Answers to your questions land under the question in the next
  review. Hunk's agent-context files work as they are (`--agent-context`).
- **One-command setup**: `verdict setup` adds the Claude Code hooks and a skill
  that teaches the agent to write notes and read your feedback.
- **Watch mode**: `verdict --watch` follows the agent while it works; decisions on
  hunks that didn't change are kept across reloads (Ctrl+R reloads by hand).
- **Any diff**: single commits (`verdict show`), stashes, GitHub and GitLab pull
  requests (`verdict pr 123`, fetched with plain git, and `--post` sends your
  review back to GitHub as line comments), patch files, Jujutsu (`verdict jj`),
  and every `git diff` when verdict is git's pager or difftool.
- Approve, reject, edit or comment on each **hunk**, or **ask** about it: the
  agent answers the question without touching the code.
- **Did the agent check its work?** verdict reads the session's transcript and
  shows the tests, builds and lints it ran, whether they passed, and warns when
  files were **edited after the last passing test** or no test ran at all.
- **Risk flags** on the usual AI mistakes: tests deleted or skipped, assertions
  removed, errors swallowed, `unwrap`/`any`/`@ts-ignore` escape hatches, TODOs,
  debug output, commented-out code, possible secrets, new dependencies, CI or
  tooling config edits, large deletions, and **changed function signatures whose
  callers in other files weren't updated**. Flagged files come first.
- **What you asked, next to what it did**: your prompt stays in the top bar, and
  files your prompt doesn't name are flagged.
- **Follow-ups remember your last review**: what you rejected or commented on is
  shown again over the hunk that answers it, and notes the agent didn't address
  are listed.
- **Noise folded away**: lockfiles, minified bundles, snapshots, vendored and
  generated files are folded and sorted last; `z` approves them all.
- **Make a comment a lasting rule**: `!` adds a note to `CLAUDE.md` under "Review
  rules", so the agent follows it in every later session.
- **Saved reasons** to pick from instead of typing the same ones again.
- **Your own checks** (`checks = ["cargo test"]`) run when the review opens, with
  failures added to the feedback.
- **Sub-agents**: files written by a sub-agent say which one.
- **Comment on single lines or line ranges.** The comment sits under its lines,
  and the agent gets the exact lines quoted with it.
- Approve, reject or comment on a **whole file**. A whole-file rejection carries
  one reason for all its hunks.
- Edit hunks inline. The agent sees exactly what you changed.
- **Full file** view: show the whole file, with unchanged code between the hunk
  cards, when 3 lines of context aren't enough.
- **Split view**: old and new side by side, in the window and in the terminal, or
  `layout = "auto"` to get it whenever there's room.
- **Word-level highlighting**: inside a changed line, the words that actually
  changed are marked.
- **Renames** are shown as renames, with only the edits made along with the move,
  instead of a whole file deleted and another added.
- **Nothing gets lost**: an unsubmitted review is saved as you go and comes back
  after a crash, a closed window or a hook timeout.
- **Review later, still reach the agent**: run `verdict` after the session's turn
  is over and your feedback still goes back to the session that made the changes.
  verdict resumes it if it has ended.
- Each file is a card with its hunks numbered (1/3, 2/3, ...) and joined in the
  gutter. Cards fold away when you're done with them.
- Syntax highlighting for about 200 languages out of the box. You can add more
  with **VS Code extensions**, TextMate grammars, Sublime syntaxes and VS Code
  themes.
- Files are highlighted from their first line, so a hunk that starts inside a
  multi-line comment or string still renders correctly.
- Keyboard-driven, but every action is also a button.
- **Window or terminal**: the same review as a native window or a terminal UI.
  It works over SSH and in tmux.
- **Claude Code** integration through hooks. It works standalone with any agent.

## Install

The [docs](https://zambonil.github.io/verdict/docs/) cover everything below in
more depth.

Prebuilt binaries for Linux (x86_64, arm64), macOS (Intel, Apple silicon) and
Windows (x86_64) are on the
[releases page](https://github.com/ZamboniL/verdict/releases). Unpack the archive
and put `verdict` (`verdict.exe` on Windows) somewhere on your `PATH`.

To build from source, verdict needs `git`, a Rust toolchain (1.95+, edition
2024) and a C compiler. The C compiler builds Oniguruma, the regex engine VS
Code grammars are written for.

```sh
git clone https://github.com/ZamboniL/verdict
cd verdict
cargo install --path .
```

This installs the `verdict` binary into `~/.cargo/bin`.

**Platforms**

- **Linux:** tested, including **WSL2**. On WSL2 it runs as a Linux GUI app
  through WSLg, so it reads your repo at native speed without going through the
  slow Windows-to-WSL file bridge.
  The window uses whichever of X11 and Wayland is available. When both are, it
  uses Wayland only if `XDG_SESSION_TYPE=wayland`. WSLg offers both and sets no
  session type, so verdict uses X11 there, which also avoids a WSLg compositor
  crash when a Wayland window is resized. X11 needs
  `libxkbcommon-x11-0` (`sudo apt install libxkbcommon-x11-0`); without it,
  verdict warns and uses Wayland. `VERDICT_GUI_BACKEND=wayland` or `x11`
  overrides the choice.
- **macOS:** expected to work, but not tested yet.
- **Windows:** runs natively. The window is the default interface, the terminal
  UI works in the console, and config lives in `%APPDATA%\verdict`. WSL2 works
  too, as above.

The window draws its own title bar, the same on every system: drag the top bar
to move it, double-click it to maximize, and resize from the edges. On macOS
the system's window buttons stay, at the top bar's left.
`VERDICT_TITLE_BAR=system` uses the system's title bar instead.

## Quick start

Run it inside any git repository that has uncommitted changes:

```sh
verdict
```

Review, then press **Ctrl+Enter** to submit (**S** or **Ctrl+S** in the terminal). The feedback message prints to stdout
and is also saved to `.git/verdict-feedback.md`, so you can paste it into any
agent: Claude Code, Codex, Aider, Cursor, or anything else.

### Staged changes and commits

verdict also reviews changes that are already staged or committed:

```sh
verdict --staged          # what's staged (HEAD -> index)
verdict HEAD~3..          # the last three commits
verdict main...feature    # a branch, from where it left main
```

These reviews are **feedback only**: approving, rejecting and commenting build
the feedback message, but nothing in git changes and hunks can't be edited.
Ranges work like `git diff`: `A..B`, `A..` (up to `HEAD`) and `A...B` (from the
point where `B` branched off `A`).

## Window or terminal

![verdict reviewing in the terminal: approve a file, reject a debug println with a reason, comment on a test, submit](docs/tui-demo.svg)

```sh
verdict --gui     # native window
verdict --tui     # terminal interface
```

Without a flag, verdict uses `$VERDICT_UI` (`gui`, `tui` or `auto`), then `mode` in
the `[ui]` section of `config.toml`, then **auto**: the window when a display is
available, otherwise the terminal.

The terminal interface draws on `/dev/tty`, so `verdict --tui > review.md` still
works. Notes are typed in the bottom bar. **Ctrl+O** opens a note in `$EDITOR`
instead, and **e** edits a hunk in `$EDITOR`. Press **?** for every key.

**From the hook**, Claude Code owns the terminal, so the terminal interface opens
somewhere else:

- **Inside tmux**, it opens in a popup over the agent (tmux 3.2+). To keep the
  agent's pane visible while you review, open it next to the agent instead:

  ```toml
  [ui]
  tmux = "split"    # or "window" for a new tmux window; default "popup"
  ```
- **Otherwise**, set a command that opens a terminal emulator. verdict appends its
  own command to it:

  ```toml
  [ui]
  mode = "tui"
  terminal = ["wezterm", "start", "--"]   # or ["kitty"], ["gnome-terminal", "--wait", "--"]
  ```

  If there's neither, verdict falls back to the window when it can open one.

To leave the window out of the build, for example on a server:
`cargo install --path . --no-default-features --features tui`.

## Claude Code integration

```sh
verdict setup            # or: verdict setup --project, for this repo only
```

This adds the hooks below to `~/.claude/settings.json` (keeping everything else,
with a backup) and installs the verdict skill, which teaches the agent to explain
its changes with `verdict note`. `verdict setup --remove` takes the hooks out. To
add them by hand instead:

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
   that session. This takes a few milliseconds and prints nothing.
2. **When the agent finishes its turn**, verdict works out which files that
   session changed during the turn. It compares against the snapshot and checks
   the session's transcript for the tools it used.
   - If nothing changed, for example because the session was only answering a
     question, verdict stays closed.
   - Otherwise the review window opens, showing only those files.
   - Press **t** to read what the agent said at the end of its turn (the
     **Agent's message** button in the window).
3. **When you submit:**
   - If you approved everything, the agent finishes normally.
   - Otherwise your review becomes the agent's next instruction, and it keeps
     working on your feedback. The next review shows only what it changed in
     response.

The long `Stop` timeout lets you take your time reviewing. Set `VERDICT_DISABLE=1`
in the environment to turn verdict off for a session. `SessionEnd` is optional. It
tells verdict a session has closed, so a later review can resume it (see below).

### Agent notes

The agent can explain its change while it works:

```sh
verdict note src/limiter.rs:30-33 "Refill by elapsed time" --why "Bursts after idle refilled everything"
verdict note --file src/limiter.rs "Proportional refill"
verdict note --summary "Proportional refill, plus tracing"
```

Each note shows over its hunk, next to the risk flags; `{` and `}` jump between
them, and the turn panel shows the summary. Notes live in
`.git/verdict/notes.json` (Hunk's agent-context format) until a review of those
files is submitted. `verdict notes` lists them, and `verdict notes --reviewer`
shows an agent what you've decided so far in a review that isn't submitted yet.
See [Agent notes](docs/src/agent-notes.md).

### Reviewing after the turn is over

You can skip the review when it opens, let the hook time out, or close Claude
Code. verdict still remembers which session made which changes. Run `verdict` in
the repo later and it:

1. Finds the session whose changes are still on disk exactly as it left them, and
   reviews only those files. The session is shown in the top bar, and **t** shows
   its last message. If several sessions left changes, it reviews the most
   recently active one and lists the others. `verdict --session ID` picks one (the
   start of the id is enough). `verdict --no-session` reviews every change and
   only prints the feedback.
2. When you submit, sends the feedback back to that session:
   - **If the session has ended**, verdict runs `claude --resume <id> <feedback>`,
     in the same terminal (after the window closes, if you used the window). You
     land in the resumed chat with your review already sent. Without a terminal,
     it opens one in tmux or with the `terminal` command from `[ui]`.
   - **If the session may still be open**, or resuming fails, the feedback is
     queued. The `UserPromptSubmit` hook adds it to the next prompt you send in
     that session.

A long review isn't passed inline. It's saved to `.git/verdict/feedback/<id>.md`
and the agent is asked to read it. `VERDICT_CLAUDE` sets the command used instead
of `claude`.

## Reviewing

| Action | Hunk | Whole file |
|---|---|---|
| Approve (stage it) | `a` | `Shift+A` |
| Reject (revert it, with a reason) | `r` | `Shift+R` |
| Edit inline | `e` | — |
| Comment (keep it, send a note) | `c` | `Shift+C` |
| Ask (keep it, the agent answers) | `w` | — |
| Comment on lines | `v`, then `c` | — |

| Key | Does |
|---|---|
| `j` / `k` | next / previous hunk |
| `]` / `[` | next / previous file |
| `g` / `G` | first / last hunk |
| `n` | jump to the next undecided hunk |
| `x` | clear the hunk's decision |
| `v` | line mode: pick lines to comment on |
| `f` | show the whole file around its hunks |
| `s` | split view: old and new side by side |
| `t` | the turn: what you asked, what the agent ran and said, your checks |
| `}` / `{` | next / previous hunk with an agent note |
| `Ctrl+R` | reload the diff, keeping decisions on unchanged hunks |
| `!` | make the selected note a project rule (added to `CLAUDE.md`) |
| `z` | approve the lockfiles and generated files |
| `Space` | fold / unfold the current file |
| `Esc` | leave a text box |
| `Ctrl+Enter` | submit (in the terminal: `S`, which asks first, or `Ctrl+S`) |

The terminal interface adds `Enter` (write the note), `m` (general message) and
`q` (quit), and `Ctrl+R` in a note cycles through your saved reasons. `?` lists
them all. To start in the split view, set `layout = "split"`
in the `[ui]` section of `config.toml`.

### Commenting on lines

Press **v** to pick lines in the selected hunk, or click a line number (Shift+click
for a range). In line mode, `j` / `k` move line by line, across hunks, and
`J` / `K` extend the selection. Press **c** or **Enter** to write a comment on the
picked lines, and **Esc** to leave line mode. Picking a single line inside an
existing comment opens that comment again.

A line comment on an undecided hunk marks it as commented, so the change stays
unstaged. On an approved hunk it stays approved, and the comment is still sent.
Comments you leave empty are dropped.

### Decisions

Pressing an active decision again clears it. **Approve file** folds the card and
moves on to the next undecided file. Hunks you leave undecided stay as they are,
unstaged, and show up again in the next review.

### Judging the turn, not just the diff

Reviews of a Claude Code session know the turn behind the diff. The top bar shows
what you asked and one status, and **t** opens the whole turn:

- **What you asked**: the prompt that started the turn. A turn the agent spent on
  your review feedback still shows the original request.
- **Did the agent check its work?** Every test, build and lint command it ran
  (its sub-agents' too), passed or failed, with the end of the last failure's
  output. The status warns when the last check **failed**, when files were
  **edited after the last passing check** (what you're reading was never run),
  or when **nothing was run**.
- **Your checks**: the `checks` you configured, run on the agent's version as the
  review opens.
- **Your last review**: notes the agent didn't act on, and your general message.
- **What the agent said.**

The window opens this panel by itself when there's a warning.

**Risk flags** sit on the hunk or file they're about, colored by how much they
matter (red, amber, gray), and the file list marks flagged files. They're
pattern matching, not analysis: a pointer to look closer, never sent to the
agent. Patterns about code only look at code: the file's own grammar, the one
that highlights it, tells strings and comments apart (even across lines), so a
TODO counts only in a comment and an `unwrap()` inside a string doesn't count.
Test code gets lighter rules, and prose files are only checked for secrets. **Ordering**: flagged files come first, most severe first, and noise last
(`order = "path"` in `[review]` keeps git's order).

**Questions** (`w`) keep the hunk unstaged like a comment, and the agent is told
to answer in its reply and leave the code alone.

**Rules** (`!`) start from the selected hunk's note (or its last line comment, or
the file's note) and can be edited before you submit, in the bar at the bottom of
the window or in the terminal's text box (one rule per line). On submit they're
appended to `CLAUDE.md` under `## Review rules` (`rules_file` changes the file)
and listed in the feedback. A rule that's already there isn't added twice.

All of this is set in the `[review]` section of `config.toml`; `verdict init`
writes an example.

### What the agent receives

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

A line comment is quoted with its lines:

````markdown
**On line 16:** This can underflow when `rate` is 0.
```diff
+        self.tokens -= self.rate;
```
````

## How it works

**The git index is the "approved" state.** verdict compares the index with your
working tree. On submit:

- **Approved hunks** are written into the index.
- **Rejected hunks** are reverted in the working tree.
- **Edited hunks** get your version in both places.

Hunks you didn't decide on are left alone. There's no extra database: plain git
shows the outcome, and `git diff --cached` shows everything you've approved.

**Renames.** git doesn't track renames, and it can't see an unstaged one at all:
it sees a deleted file and an untracked file. verdict pairs a deleted file with an
added file when at least half their lines match, like git's own rename detection,
and shows the pair as one renamed file. Approving any of its hunks stages the move.
Rejecting all of them moves the file back.

**Unsubmitted reviews.** Your decisions, notes, edits and comments are saved in
`.git/verdict/draft.json` as you go. If verdict closes before you submit, the next
review of the same diff starts where you left off. A draft only comes back for
files whose content is exactly what you reviewed. Submitting removes the draft,
and so do **Skip** in the window and quitting with `q` in the terminal, since
you're discarding the review on purpose. Drafts older than 14 days are dropped.

**Sessions after their turn.** At `Stop`, verdict writes the files the session
changed, with the content it left them in, to `.git/verdict/owners/<id>.json`. A
later review matches files to sessions by that content, so a file you or another
session changed since doesn't match. An interrupted review's draft comes back for
the same files, so its feedback goes to the right session too. Feedback waiting
for an open session is kept in `.git/verdict/pending/<id>.md`. What a review asked
for is kept in the same owner record, so the session's next review can show it
again; a new prompt of your own clears it.

**Which session changed what.** Several agent sessions can work in the same repo,
or just chat, so verdict tracks changes per session. A snapshot of content hashes
taken at the start of each turn tells it what changed during that turn. A turn
runs from your prompt until the agent stops: prompts queued while it works (a
message you type meanwhile, a background task finishing) belong to the same turn,
and the changes of a turn you interrupt are shown with the next one. The
session's transcript tells it whether that session could have made the change:

- **The session only chatted:** no review.
- **It only used file-editing tools:** only the files it edited are shown.
- **It ran shell commands:** every file changed during the turn is shown.

## Syntax highlighting

verdict highlights with [giallo](https://github.com/getzola/giallo), which runs
VS Code's TextMate grammars and themes as they are, so code looks the way it does
in VS Code. Its 220+ grammars and ~65 themes come from shiki's curated set. Run
`verdict langs` and `verdict themes` to see what's available.

### Extending it

Run `verdict init` to create `~/.config/verdict` (or `$XDG_CONFIG_HOME/verdict`):

| Path | Accepts |
|---|---|
| `config.toml` | interface choice, theme and file associations |
| `grammars/` | TextMate grammars: `.tmLanguage`, `.tmLanguage.json` |
| `themes/` | VS Code color themes (`.json`), `.tmTheme` |
| `extensions/` | unpacked VS Code extensions |

Grammars and themes load without any conversion. JSON may have comments and
trailing commas, themes may `include` another, and a grammar may embed any other
language by its scope (`source.js`). Sublime's `.sublime-syntax` format isn't
supported.

**VS Code extensions.** A `.vsix` file is a zip archive. Unzip it into
`extensions/`:

```sh
unzip svelte-vscode.vsix -d ~/.config/verdict/extensions/svelte
verdict langs | grep user
```

verdict reads the `contributes` section of each extension's `package.json`:

- `grammars`: the TextMate grammars
- `languages`: the extensions, filenames and first-line patterns that decide
  which files a grammar applies to
- `themes`: color themes

**config.toml**

```toml
[highlight]
theme = "one-dark-pro"

[languages]                          # like VS Code's files.associations
"*.mdx" = "markdown"                 # no "/": matches the file name
"Justfile" = "make"
"docker/**/*.env" = "shellscript"    # with "/": repo-relative path
```

Association values can be a language name or alias from `verdict langs`, an
extension (`ts`), or the scope of a grammar you added (`source.svelte`).
`verdict langs` warns about values that match nothing.

**How a language is chosen:**

1. Your associations.
2. File names declared by extensions.
3. The file extension. The longest match wins, so `d.ts` beats `ts`.
4. The first line, for shebangs and similar.

Languages you add take priority over builtin ones.

`verdict lang path/to/file` shows which language a file gets.

**Known limits:**

- A grammar you add replaces a builtin one for its own files, but builtin
  grammars that embed that language keep using the builtin version.
- Vue templates aren't fully highlighted: `{{ }}` and directive values like
  `:class="…"` show as plain text and strings. The Vue grammars as packaged
  target a scope name the main Vue grammar doesn't use.

Compiled user grammars are cached in `~/.cache/verdict` and rebuild automatically
when a file changes.

## Command reference

```
verdict [PATH]     review uncommitted changes in the repo containing PATH
verdict --staged   review staged changes (feedback only)
verdict RANGE      review a commit range such as HEAD~3.. (feedback only)
verdict show [REV] review one commit (feedback only)
verdict stash [N]  review a stash entry (feedback only)
verdict pr N|OWNER/REPO#N|URL [--base B] [--post]
                   review a pull request; --post sends the review to GitHub
verdict patch [FILE|-]   review a patch (feedback only)
verdict pager      git's pager: review diffs, page everything else
verdict difftool LEFT RIGHT [NAME]   for git difftool
verdict jj [REV]   review a Jujutsu revision (feedback only)
  --watch          follow the diff while the review is open
  -- PATH...       only files under these paths
  --agent-context FILE   show the notes in FILE over their hunks
verdict --session ID   review a session's changes and send the feedback back to it
verdict --no-session   review every change, only print the feedback
verdict note PATH[:LINE[-END]] TEXT [--why TEXT]   for agents: explain a change
verdict notes      list the agent's notes (--json, --reviewer, clear)
verdict setup      connect verdict to Claude Code (hooks + skill)
verdict skill      print the agent skill
verdict hook       Claude Code hook entry point (UserPromptSubmit, Stop, SessionEnd)
verdict langs      list languages and grammar warnings
verdict themes     list syntax themes (* = active)
verdict lang FILE  show which language FILE is highlighted as
verdict init       create the config directory with an example config.toml
```

## Limitations

- **Two sessions running shell commands in the same repo at the same time** can
  still see each other's edits. A shell command could have touched any file, so
  verdict can't attribute those edits to one session.
- **Risk flags and the scope check are heuristics.** They miss things and flag
  some that are fine; callers are found by searching for the function's name, in
  files with no uncommitted changes, and not at all when another function shares
  that name.
- **Line comments** can only point at lines inside a hunk, not at the unchanged
  code shown by the full-file view.
- **Symlinks and submodules** are skipped. **Binary files** can be approved or
  rejected as a whole, but not edited.
- **Rejecting part of a change can leave code that doesn't build.** For example,
  rejecting the hunk that removes a field while keeping the hunks that stop using
  it. The agent gets the rejection and usually fixes it, but verdict doesn't
  check.

## Roadmap

- Commit approved changes from inside verdict.
- Integrations for other agents beyond Claude Code's hooks.

## Contributing

Issues and pull requests are welcome. The code is small and split by concern,
and `cargo test` runs the tests against real git repos in a temp dir.
[CONTRIBUTING.md](CONTRIBUTING.md) explains how to report bugs, how the code is
laid out, what a pull request needs, and how to script the window to take
screenshots.

## License

Copyright (C) 2026 the verdict contributors.

verdict is free software: you can redistribute it and/or modify it under the terms
of the **GNU General Public License, version 3 or (at your option) any later
version**. See [LICENSE](LICENSE) for the full text.

In short:
- You may use, study, modify and sell verdict.
- If you **distribute** it, modified or not, you must make the complete source
  available under the same license.
