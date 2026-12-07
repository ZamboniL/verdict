---
title: "Files verdict keeps"
slug: docs/files
---

verdict stores repository-specific state inside the repository's `.git` folder
(or the worktree's git directory for linked worktrees), so it's never committed
and never shows up in a diff. All files are written atomically.

## In the repository

| Path | What it holds | Lifetime |
|---|---|---|
| `.git/verdict-feedback.md` | feedback from your latest manual or `verdict session` review | overwritten on the next review |
| `.git/verdict-review-N.json` | fallback payload when `verdict pr N --post` fails | kept until you delete it |
| `.git/verdict/approved.json` | hunks approved in plain `verdict` reviews | cleared by `verdict reset` or when `HEAD` changes for that file |
| `.git/verdict/notes.json` | pending [agent notes](agent-notes.md) | cleared per file on submit |
| `.git/verdict/draft.json` | [unsubmitted review drafts](how-it-works.md#unsubmitted-reviews) | cleared on submit or skip; expires after 14 days |

You can safely delete `.git/verdict/` whenever no review is open. Doing so
clears saved approvals, drafts, and pending agent notes for that repository.

## In your config directory and home folder

| Path | What it holds |
|---|---|
| [config directory](configuration.md) | `config.toml`, `trusted.json` (trusted repo checks), `window.json` (remembered window theme), custom grammars, themes, extensions, and [plugins](plugins.md) |
| `<config_dir>/sessions/<id>/` | per-session hook state (`state.json`, pre-edit snapshots in `blobs/`, queued `pending.md`, and long `feedback.md`); pruned after 14 days |
| `~/.claude/settings.json` | hooks and commit permission added by `verdict setup` (backup saved at `settings.json.bak-verdict`) |
| `~/.claude/skills/verdict/SKILL.md` | agent skill installed by `verdict setup` |
| system temp directory | short-lived files for external editor hand-off and tmux/terminal hook reviews |

With `verdict setup --project`, the hooks and skill go into the repository's
`.claude/` folder instead. Other agents (like Antigravity) use their own
folders as defined in their [agent pack](agent-packs.md).
