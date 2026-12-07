---
title: "Command line"
slug: docs/cli
---

Every entry on this page has the same parts: the synopsis, what the command does,
its arguments and options, an example, and notes on edge cases.

`verdict --help` prints a summary of every command, and `verdict --version` (or
`-V`) prints the installed version. `note`, `notes`, `setup`,
`skill`, `pack` and `agent` print their own help with `--help` or `-h`. The review
commands (`show`, `pr`, `patch` and the rest) don't: `verdict show --help` looks
for a commit named `--help`.

## Reviews

### `verdict`

```text
verdict [OPTIONS] [PATH] [-- PATH...]
```

Reviews the changes you haven't reviewed yet in the repository that contains
`PATH`, new files included: what `git diff HEAD` shows, minus the hunks you've
already approved. Staged changes show up too. On submit, approved hunks are recorded as reviewed, and everything else
goes to the agent as feedback. Your files and git's index don't change. See
[Reviews and the base](how-it-works.md).

When the Claude Code hooks have recorded sessions in this repository, verdict
reviews the files of the session whose changes are still on disk, and sends the
feedback to that session. Otherwise it prints the feedback. Either way, it saves
the feedback in `.git/verdict-feedback.md`. See [Sessions and turns](sessions.md).

`PATH`
: Any path inside the repository. Defaults to `.`.

**Example**

```sh
verdict
```

```text
verdict: no unreviewed changes
```

### `verdict --staged`

```text
verdict --staged [OPTIONS] [PATH] [-- PATH...]
```

Reviews the staged changes, from `HEAD` to the index. `--cached` is the same.
Feedback only: nothing in git changes, and the feedback is printed.

### `verdict RANGE`

```text
verdict RANGE [OPTIONS] [PATH] [-- PATH...]
```

Reviews a commit range. Feedback only.

`RANGE`
: `A..B`, `A..` (from `A` to `HEAD`), `..B` (from `HEAD` to `B`), or `A...B`
  (from where `B` branched off `A`). An argument counts as a range when it
  contains `..` and isn't an existing path.

You can't combine a range with `--staged`, or give more than one range.

**Example**

```sh
verdict main...feature
```

See [Commits, ranges and stashes](sources.md).

### `verdict show`

```text
verdict show [REV] [OPTIONS] [-- PATH...]
```

Reviews one commit against its first parent. A root commit is compared with an
empty tree. Feedback only.

`REV`
: The commit, in any form `git rev-parse` accepts. Defaults to `HEAD`.

### `verdict stash`

```text
verdict stash [N] [OPTIONS] [-- PATH...]
```

Reviews a stash entry. Feedback only.

`N`
: A number for `stash@{N}`, or any revision. Defaults to `stash@{0}`, the latest
  entry.

### `verdict pr`

```text
verdict pr N|#N|OWNER/REPO#N|URL [--base BRANCH] [--post] [OPTIONS]
```

Fetches a GitHub pull request or GitLab merge request with `git fetch` and
reviews it from where it left its base branch. Feedback only. See [Pull
requests](pull-requests.md).

`N`, `#N`, `OWNER/REPO#N`, `URL`
: The pull request. A URL can be a GitHub `/pull/N` URL or a GitLab
  `/-/merge_requests/N` URL.

`--base BRANCH`
: The base branch to diff against. Without it, verdict asks `gh pr view`, then
  uses the remote's default branch.

`--post`
: Post the review to the GitHub pull request on submit, with `gh api`.

**Example**

```sh
verdict pr owner/repo#123 --post
```

### `verdict patch`

```text
verdict patch [FILE|-] [OPTIONS]
```

Reviews a unified diff from `FILE`, or from stdin with `-` or no argument. Works
outside a repository too. Feedback only. See [Patch files](pager.md#patch-files).

**Example**

```sh
git diff main | verdict patch
```

### `verdict pager`

```text
verdict pager [--gui]
```

Reviews a diff that git pipes in as its pager, in the terminal unless you add
`--gui`. Output that isn't a diff goes to `$VERDICT_TEXT_PAGER`, `$PAGER` or
`less -R`. Run from a terminal with nothing piped in, it prints how to set it up.
See [git's pager](pager.md#gits-pager).

**Example**

```sh
git config --global core.pager "verdict pager"
```

### `verdict difftool`

```text
verdict difftool LEFT RIGHT [NAME]
```

Reviews the difference between two files, for `git difftool`. `NAME` is the name
to show, and defaults to `RIGHT`'s file name. Feedback only.

**Example**

```sh
git config --global difftool.verdict.cmd 'verdict difftool "$LOCAL" "$REMOTE" "$MERGED"'
```

### `verdict jj`

```text
verdict jj [REV] [OPTIONS]
```

Reviews `jj diff --git -r REV` in the current Jujutsu workspace. Feedback only.
See [Jujutsu](jujutsu.md).

`REV`
: Any revision jj understands. Defaults to `@`.

### Options for any review

`--gui`
: Review in the window.

`--tui`
: Review in the terminal. It draws on `/dev/tty`, so you can redirect stdout:
  `verdict --tui > review.md`.

`--watch`, `-w`
: Follow the diff while the review is open. Only for a plain `verdict` and
  `--staged`. See [Watch mode](watch.md).

`-- PATH...`
: Only review files under these paths, relative to the current directory. It has
  to come last.

`--agent-context FILE`, `--agent-context=FILE`
: Show the notes in `FILE` over their hunks, in the [notes file
  format](notes-format.md). `-` reads stdin.

Without `--gui` or `--tui`, verdict uses `VERDICT_UI`, then `mode` in
[`[ui]`](configuration.md#ui), then the window when there's a display.

### `verdict session`

```text
verdict session [ID | --list] [--gui | --tui] [--agent-context FILE] [-- PATH...]
```

Review a Claude Code session's captured changes and send the feedback to it.

`ID`
: Review this session's changes. A unique prefix of the session id is enough.

`--list`, `-l`
: Show captured sessions in an interactive `ID  SUMMARY` table (navigate with
  `↑`/`↓`, type to filter, press `Enter` to open). When stdout is not a terminal,
  prints the table directly. Omitting `ID` implies `--list`.

## For agents

### `verdict note`

```text
verdict note PATH[:LINE[-END]] SUMMARY [--why TEXT] [--author NAME]
             [--old] [--hunk N] [--confidence low|medium|high]
verdict note --file PATH SUMMARY
verdict note --summary SUMMARY
verdict note --stdin
```

Saves a note for the reviewer in `.git/verdict/notes.json`. An open review shows
it within a second. See [Agent notes](agent-notes.md).

`PATH[:LINE[-END]]`
: The file, relative to the current directory, and optionally lines of its new
  version. Without lines, the note is about the whole file.

`SUMMARY`
: The note's headline. It can't be empty.

`--why TEXT`, `--rationale TEXT`
: The reasoning, shown under the summary.

`--author NAME`
: The note's label. Defaults to `$VERDICT_AUTHOR`, then `Claude` inside Claude
  Code. Otherwise the note shows as `Agent`.

`--old`
: The lines are lines of the old version (removed code).

`--hunk N`
: The note is about hunk `N`, numbered as in the review.

`--confidence low|medium|high`
: How sure the agent is.

`--file PATH SUMMARY`
: A summary of the file, shown under its file heading.

`--summary SUMMARY`
: A summary of the whole change, shown in the Turn overview (or turn panel in the
  terminal).

`--stdin`
: Read many notes as JSON, in the [notes file format](notes-format.md) or as a
  live-comment batch.

**Example**

```sh
verdict note src/limiter.rs:18 "Temporary: shows the token count" --confidence low
```

```text
verdict: note on src/limiter.rs, line 18, saved
```

**Notes**

A range whose end comes before its start is refused, with exit status 1. A note on
a file that isn't changed is still saved, and the Turn overview counts it.

### `verdict notes`

```text
verdict notes [--json]
verdict notes clear [PATH...]
verdict notes --reviewer [--json]
```

Lists the agent's notes waiting for the next review, as text or with `--json` as
JSON. `clear` removes all of them, or only the ones about `PATH`. `--reviewer`
lists the reviewer's decisions and notes from a review that's open, or was closed
without submitting.

**Example**

```sh
verdict notes --reviewer
```

```text
Cargo.toml:4 [approve]
src/limiter.rs:15 [reject]: No debug output
```

With nothing to show, it prints `verdict: no notes from the agent` or
`verdict: the reviewer has nothing unsubmitted`.

## Coding agents

### `verdict setup`

```text
verdict setup [--dry-run]
verdict setup --hooks [--agent AGENT] [--project] [--dry-run] [--no-skill]
verdict setup --remove [--agent AGENT] [--project]
```

Asks for your preferences one question at a time and writes them to
`config.toml`, then asks which coding agents to connect verdict to. Each question
shows what your config says now in brackets, and Enter keeps it. A choice takes
its number or its value. The questions, in order, set these keys:

| Question | Key |
|---|---|
| Which interface reviews open in | [`mode`](configuration.md#mode) |
| How hunks are drawn | [`layout`](configuration.md#layout) |
| Where the hook opens the terminal interface inside tmux | [`tmux`](configuration.md#tmux) |
| Which terminal emulator the hook opens outside tmux | [`terminal`](configuration.md#terminal) |
| Which syntax theme to use (`?` lists them) | [`theme`](configuration.md#theme) |
| The order of the files | [`order`](configuration.md#order) |
| Which checks run when a review opens, one per line | [`checks`](configuration.md#checks) |
| Where the agent adds project rules | [`rules_file`](configuration.md#rules_file) |
| Whether to ask for a commit when everything is approved | [`commit_when_approved`](configuration.md#commit_when_approved) |

It skips the two terminal questions when you pick `gui`, and the tmux question
when you're not inside tmux. For `terminal` and `checks`, `none` clears the value.

The last two questions are about your agents. The first asks which ones you use,
from the built-in [agent packs](agent-packs.md) (`claude`, `antigravity`, `codex`)
and any from your [plugins](plugins.md). Pick one or more by number or name,
separated by commas or spaces (`1,3` or `claude codex`). The default is every
agent whose folder (`~/.claude`, `~/.gemini/config`, `~/.codex`) exists, or
`claude` when none does. The second asks where to add their hooks: `user` for
every project, `project` for this repository only (it's offered inside a git
repository), or `no`.

For each agent you picked, verdict then adds its hooks to the agent's settings
file and installs the verdict skill where the agent reads skills. If one of them
fails, setup still sets up the others, and exits with status 1. For Claude Code, that's
`~/.claude/settings.json` (or the repository's `.claude/settings.json`) and
`~/.claude/skills/verdict/SKILL.md`, and setup also allows
`verdict hook --commit` there (see
[Committing from a review](claude-code.md#committing-from-a-review)). Your other
settings are kept, and the old file is saved with `.bak-verdict` added to its
name. See [Set up Claude Code](claude-code.md) and, for the other agents,
[The built-in packs](agent-packs.md#the-built-in-packs).

`--agent AGENT`
: Which [agent pack](agent-packs.md) to connect (default: `claude`; built-in: `claude`,
  `antigravity`, `codex`, plus any agent packs from [plugins](plugins.md)). Implies
  `--hooks`.

`--hooks`
: Skip the questions, and only add the hooks and the skill. `--agent`,
  `--project`, `--no-skill` and `--remove` skip the questions too, and so does
  running `setup` without a terminal, from a script for example.

`--project`
: Use this repository's agent directory (`.claude/`, `.agents/`, ...) instead of
  the user's.

`--dry-run`
: Print the `config.toml` and the settings file it would write, and change
  nothing.

`--no-skill`
: Add only the hooks.

`--remove`
: Take verdict's hooks and its `verdict hook --commit` permission out again.
  Other hooks, including other commands in the same entries, stay. The skill stays too. If another settings file still runs
  verdict's hook, setup names it.

**Example**

```text
$ verdict setup
verdict setup: a few questions about how you like to review.
Enter keeps the value in [brackets]. Ctrl+D stops without saving.
Your answers go in /home/you/.config/verdict/config.toml.

Which interface should reviews open in?
  1) auto     the window when there's a display, else the terminal
  2) gui      the native window
  3) tui      the terminal
> [auto] 3
...
Wrote /home/you/.config/verdict/config.toml.

Which coding agents do you use? Pick one or more, like 1,3.
  1) claude   Claude Code
  2) antigravity Antigravity
  3) codex    Codex
> [claude, codex]

Connect verdict to Claude Code and Codex, so a review opens when the agent finishes a turn?
  1) user     for every project (~/.claude/settings.json, ~/.codex/hooks.json)
  2) project  for this repository only (.claude/settings.json, .codex/hooks.json)
  3) no       not now
> [user]

verdict: added verdict's hooks to /home/you/.claude/settings.json
verdict: allowed `Bash(verdict hook --commit *)`, so the agent can commit when a review asks it to (it commits only after a review asks, and only the session's files)
verdict: installed the verdict skill in /home/you/.claude/skills/verdict/SKILL.md

verdict: added verdict's hooks to /home/you/.codex/hooks.json
verdict: installed the verdict skill in /home/you/.agents/skills/verdict/SKILL.md
```

**Notes**

If the settings file already runs verdict's hook for an event, from an older
version or one you added by hand, setup changes that hook's command to the
verdict you ran it with and sets verdict's timeout, and prints `updated
verdict's hooks in` instead of `added`. A second verdict hook for the same event
is dropped. Once the hooks match, adding them again changes nothing.

Claude Code runs the hooks from every settings file that applies, so verdict's
hook would run twice in a repository whose `.claude/settings.json` or
`.claude/settings.local.json` runs it as well as `~/.claude/settings.json`. Setup
checks those files and warns:

```text
verdict: /home/you/project/.claude/settings.local.json also has verdict's hooks, so the hook runs twice in this repo; edit it to take them out
```

For the other `settings.json`, the warning gives the `verdict setup --remove`
command that takes them out instead. Setup never writes `settings.local.json`.

`verdict update` replaces the binary but doesn't run setup again, so a new
version can find hooks, the commit permission or the skill left over from an
older one. Before a review starts, verdict checks `~/.claude/settings.json` and
the repository's `.claude/settings.json`. If one of them runs verdict's hook but
this version's setup would change it, verdict asks whether to update it. In a
terminal it asks on the command line:

```text
verdict: This verdict changed its Claude Code setup: ~/.claude/settings.json is missing newer hooks, the commit permission.
verdict: update it now? [Y/n]
```

In the window, the same question shows as a banner with **Update setup** and
**Not now**. Updating does what `verdict setup --hooks` does, but keeps the hook
command that's already in the file, and only refreshes the skill if it's
installed there. If you answer no, verdict doesn't ask again until the next
version. It never asks about a settings file without verdict's hooks, and it
doesn't ask when `VERDICT_NO_SETUP_CHECK` or `CI` is set.

verdict edits `config.toml` in place. It writes a key only when your answer
differs from what the config says, and your comments and the keys it doesn't ask
about (`noise`, `reasons`, `[languages]` and the rest) stay as they are. Without a
`config.toml`, it starts from the example that `verdict init` writes. Answering
`checks` replaces a `check` key with `checks`.

If `config.toml` isn't valid TOML, `setup` stops before asking anything. If
`settings.json` isn't valid JSON, it stops without writing it. Ctrl+D stops the
questions without writing anything. An unknown option prints the help and exits
with status 1.

### `verdict skill`

```text
verdict skill
verdict skill path [--agent AGENT] [--project]
```

Prints the skill that teaches an agent to use verdict, as a `SKILL.md`.
`verdict skill path` prints where `verdict setup` installs it.

### `verdict hook`

```text
verdict hook [--agent AGENT]
verdict hook --commit --session SESSION -m MESSAGE
```

Without `--commit`, it's the entry point for an agent's hooks (`--agent` selects
the agent pack; default: `claude`). It reads the hook's JSON on stdin and always
exits with status 0, so a problem in verdict never blocks the agent. With
`VERDICT_DISABLE` set, it does nothing. You don't run it yourself.

With `--commit`, it commits what a review of a Claude Code session asked to have
committed. The agent runs it when the review's feedback says to, and the feedback
gives the exact command. The agent should run it on its own: Claude Code applies
the `verdict hook --commit` permission rule only when every part of a command
line matches a rule, so chaining it after `cd` or with `&&` can send it to a
permission prompt or get it blocked in auto mode.

It runs only after a review of the session asked for a commit with nothing else
to address (see [Asking for a commit](reviewing.md#asking-for-a-commit)), and once
per request. It commits every file the session changed since its last
`verdict hook --commit`, as the files are now, including files from earlier
reviews and edits made after the review. Files the session never touched, such
as your own edits or another session's, stay out. It stages the session's files
and runs `git commit` on just them, so anything else you've staged stays staged,
and git's own hooks run. Files in several repositories get one commit in each.

`--commit`
: Commit the session's files. Needs `--session` and `-m`.

`--session SESSION`
: The Claude Code session whose review asked for the commit.

`-m MESSAGE`, `--message MESSAGE`
: The commit message.

**Example**

```text
$ verdict hook --commit --session 3f2a9c1e-... -m "Refill the token bucket by elapsed time"
verdict: committed 2 file(s) in /home/you/project as 8557df5
```

**Notes**

It refuses, prints why and exits with status 1 when the last review of the
session didn't ask for a commit, or the commit was already made.

A file outside any git repository is left out, and the output says so. If the
files already match `HEAD`, it prints `nothing to commit` and exits with 0.

## Setup and information

### `verdict init`

```text
verdict init
```

Creates the config directory with an example `config.toml` and empty `grammars/`,
`themes/`, `extensions/` and `plugins/` folders. An existing `config.toml` is left alone.

### `verdict langs`

```text
verdict langs
```

Prints the config directory, then every language with its aliases (yours are
marked `[user]`), then warnings about grammars and associations.

### `verdict themes`

```text
verdict themes
```

Lists the syntax themes, with `*` on the active one.

### `verdict lang`

```text
verdict lang FILE
```

Prints the language `FILE` is highlighted as, or
`plain text (no language matched)`. `FILE` doesn't have to exist. A relative
`FILE` starts from the current directory, and a [`[languages]`](configuration.md#languages)
glob with `/` in it matches `FILE`'s path from the repository root, so
`verdict lang ../docker/a/x.env` from a subdirectory and the same file given as an
absolute path get the same answer.

### `verdict plugins`

```text
verdict plugins
```

Prints the plugins folder, then each [plugin](plugins.md) with its description,
its folder and its language and agent packs, then warnings about plugins that
didn't load. A pack that replaces a built-in one is marked `[replaces built-in]`. With no
plugins, it prints `No plugins.`

### `verdict pack`

```text
verdict pack flags [PATH]
verdict pack command COMMAND...
verdict pack output
```

Shows what the [language packs](language-packs.md) make of the unreviewed changes,
a shell command, or a check's output on stdin. Any other subcommand prints the
help and exits with status 1.

### `verdict agent`

```text
verdict agent [--agent AGENT] read
verdict agent [--agent AGENT] reply block MESSAGE
verdict agent [--agent AGENT] reply context MESSAGE
verdict agent [--agent AGENT] reply allow EVENT
verdict agent [--agent AGENT] reply relay MESSAGE
verdict agent [--agent AGENT] relay COMMAND
verdict agent [--agent AGENT] resume SESSION MESSAGE
```

Shows what an [agent pack](agent-packs.md) reads from a hook's JSON input on
stdin, what it replies to the agent, which shell commands its hook runs for the
agent, and the command that resumes an ended session. It doesn't run a hook. What each one prints is in
[Try a pack](agent-packs.md#try-a-pack).

`--agent AGENT`
: The agent pack, built-in or from a [plugin](plugins.md). Defaults to `claude`.
  An unknown pack prints the known ones and exits with status 1.

`EVENT`
: One of `prompt`, `pre_tool`, `post_tool`, `stop` or `end`.

### `verdict reset`

```text
verdict reset [PATH]
```

Forgets the approvals that plain `verdict` reviews saved in the repository, so
the next `verdict` shows everything `git diff HEAD` shows. It prints how many
files had an approval. Hook sessions aren't affected.

`PATH`
: Any path inside the repository. Defaults to `.`.

### `verdict update`

```text
verdict update [--check]
```

Checks GitHub Releases for a newer version of verdict, downloads the release
archive for your platform, verifies its SHA-256 checksum, and replaces the
running binary in place.

`--check`
: Only check whether a newer release is available without downloading or
  installing it.

When [`[update] check`](configuration.md#update) is `true` (the default), verdict
checks in the background once every 24 hours, prints a one-line notice on stderr
for interactive CLI commands, and shows a bottom banner in the window with
**Update Now**, **Later**, and **Stop seeing this** actions.

### `verdict --version`

```text
verdict --version
verdict -V
```

Prints the installed version (for example, `verdict 0.5.0`) and exits with
status 0.

## Exit status

verdict exits with 0 when a review ends, whether you submitted it or not, and when
there's nothing to review. It exits with 1 when it can't start: outside a git
repository, an unknown commit, a missing argument, a bad combination of options.
`verdict hook` always exits with 0, except `verdict hook --commit`, which exits with
1 when it refuses to commit.
