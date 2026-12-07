---
title: "Limitations"
slug: docs/limitations
---

These are the rough edges we know about. Most of them are also mentioned on the
page of the feature they affect.

## Sessions that run shell commands

When two Claude Code sessions work in the same repository at the same time, and
one of them runs shell commands, verdict can't tell which session changed a file:
a shell command could have touched anything. The same goes for sub-agents, MCP
tools and any other tool verdict doesn't know to be read-only. The review of that
session's turn then shows every file that changed during the turn, including the
other session's edits. Sessions that only use file-editing tools don't have this problem. See
[Which files a turn changed](sessions.md#which-files-a-turn-changed).

## Risk flags are patterns

[Risk flags](risk-flags.md), including the scope check, come from patterns. They
miss things, and they flag some code that's fine. The callers check searches for a
function's name in files without uncommitted changes, so it misses calls made
another way, and skips a function entirely when another function has the same
name.

## Partial rejections

Rejecting part of a change can leave code that doesn't build. For example, you
might reject the hunk that removes a field and approve the hunks that stop using
it. The agent gets the rejection and can fix it, but verdict doesn't check that
the result builds.

## What you can comment on

Line comments can only point at lines inside a hunk, not at the unchanged lines
the full-file view shows between hunks. Binary files can be approved or rejected
as a whole, but not commented on line by line. Submodules aren't reviewed
at all.

## File names that aren't UTF-8

verdict skips a file whose name isn't valid UTF-8, which Linux allows. It prints
`verdict: skipping <name>: file name isn't valid UTF-8` and reviews the other
files. The skipped file stays as it is and never appears in a review.

## Pull requests

`verdict pr` fetches the head once, when it starts. Run it again to see new
commits. `--post` only works for GitHub and needs the GitHub CLI.

## Diffs without the old files

A patch reviewed outside a repository, or in one that doesn't have the patch's old
blobs, has no whole files. The full-file view shows blank lines between hunks, and
highlighting starts fresh at each hunk.

## git's pager

As git's pager, verdict only sees what git prints, so untracked files aren't in
the review.

## Agents

verdict connects to Claude Code, Antigravity and Codex through their hooks, and to
other agents through [agent packs](agent-packs.md) you add in a plugin, as long as
the agent has hooks that can block it from stopping. With an agent that has no
hooks, you run verdict and pass the feedback on yourself. See [Other coding
agents](other-tools.md#other-coding-agents).

Under Codex, the sandbox keeps `verdict note` and the review's commit command from
writing to `.git`. See [Codex](agent-packs.md#codex).
