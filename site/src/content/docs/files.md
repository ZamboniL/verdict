---
title: "Files verdict keeps"
slug: docs/files
---

verdict keeps its state for a repository inside the repository's git directory,
so it's never committed and never shows up in a review. In a linked worktree,
that's the worktree's own git directory. verdict writes each file through a
temporary file and a rename, so a reader never sees half a file.

## In the repository

| Path | What it holds | When it goes away |
|---|---|---|
| `.git/verdict-feedback.md` | the feedback from the last review you ran by hand | the next one overwrites it |
| `.git/verdict-review-N.json` | a review of pull request `N` that `--post` couldn't post, ready for `gh api` | never |
| `.git/verdict/notes.json` | the agent's [notes](agent-notes.md) | per file, when you submit a review of the working tree that covers it |
| `.git/verdict/notes.lock` | held while `verdict note` writes. A lock older than 10 seconds is taken over. | when the write finishes |
| `.git/verdict/draft.json` | [unsubmitted reviews](how-it-works.md#unsubmitted-reviews) | on submit or skip. Entries older than 14 days are dropped. |
| `.git/verdict/sessions/<id>.json` | the snapshot from the start of a session's current turn | after 7 days without activity |
| `.git/verdict/owners/<id>.json` | which files a session changed, the content it left them with, its transcript, and what your last review asked | after 14 days without activity |
| `.git/verdict/pending/<id>.md` | feedback queued for a session's next prompt | when it's delivered, or after 14 days |
| `.git/verdict/feedback/<id>.md` | feedback too long to pass to a session directly | never. The next long feedback for that session overwrites it. |

`<id>` is the Claude Code session id, with everything but letters, digits, `-` and
`_` removed. [Sessions and turns](sessions.md) explains how verdict uses the
session files.

You can delete any of these, or all of `.git/verdict`, while no review is open.
You lose the drafts, the agent's notes, and verdict's record of which session
changed what.

## Elsewhere

| Path | What it holds |
|---|---|
| the [config directory](configuration.md) | `config.toml`, your grammars, themes and extensions, and your [plugins](plugins.md) |
| `~/.claude/settings.json` | the hooks `verdict setup` adds. The old file is saved as `settings.json.bak-verdict`. |
| `~/.claude/skills/verdict/SKILL.md` | the skill `verdict setup` installs |
| the system's temporary directory | short-lived files: text you edit in your editor, and the hand-off between the hook and a terminal review it opens in tmux or another terminal |

With `verdict setup --project`, the settings and the skill go in the repository's
`.claude/` folder instead.
