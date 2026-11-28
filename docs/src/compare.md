# verdict compared

Most diff tools are viewers: they make a diff easier to read. verdict is a review
loop: what you decide changes git and goes back to the agent that wrote the code.
That's the main difference from everything below, and the reason to pick it.

## verdict and Hunk

[Hunk](https://hunk.dev) is a review-first terminal diff viewer for agentic
coders, and the closest tool to verdict. Both show a whole changeset as a stream
of files and hunks, and both let an agent annotate its own changes.

| | verdict | Hunk |
|---|---|---|
| What a review does | approve stages, reject reverts, edit applies your version; comments and questions keep the hunk unstaged. All on submit | notes on lines; closing the window discards them |
| Feedback to the agent | delivered for you: the Stop hook's next instruction, a resumed session, or a queued prompt | the agent reads your notes as JSON from a running session |
| Agent notes | `verdict note` or a JSON file, shown live over the hunk next to verdict's risk flags; Hunk's sidecar and batch formats read as they are | `hunk session comment add/apply` into a running window, or a sidecar file |
| Threads | an answer noted on a question's lines shows under that question in the next review | replies under a note in the open window |
| Memory across rounds | earlier feedback reappears over the hunk that answers it; ignored notes are listed; notes can become `CLAUDE.md` rules | none |
| Checks on the agent | did tests run and pass after the last edit, risk flags, out-of-scope files, callers not updated | none; the agent's notes are the only commentary |
| Claude Code | hooks: opens when a turn ends, only that session's files; `verdict setup` installs them and a skill | a skill and shell commands |
| Sources | working tree, staged, ranges, commits, stashes, GitHub/GitLab pull requests, patches, git pager, difftool, Jujutsu | working tree, ranges, commits, stashes, GitHub pull requests, patches, git pager, difftool, Jujutsu, Sapling, history browser |
| Pull requests | fetched with plain git (full files, risk flags), and the review can be **posted back** to GitHub with line comments and a verdict | fetched snapshots, viewed |
| Watch mode | keeps decisions on unchanged hunks across reloads | reloads the view |
| Interface | native window and terminal, same keys | terminal, plus a browser view |
| Display | unified, split or auto by width; word-level highlights; full-file view; VS Code grammars, themes and extensions | unified, split or auto by width; ~70 themes; expandable context; file browser |
| Extending | config, VS Code grammars, themes and extensions | a TypeScript extension API (commands, themes, VCS backends, panes) |
| Built with | Rust, one native binary, GPL-3.0 | TypeScript on Bun, MIT |

**Pick Hunk** if you want the richest diff *viewer* (a history browser, a
browser view, Sapling, a plugin API), and you or your agent drive each session by
hand.

**Pick verdict** if you want reviewing to *do* something: decisions that land in
git, feedback that reaches the agent by itself, and checks that tell you whether
to trust what you're reading.

Using both? A notes file written for Hunk's `--agent-context` works with verdict's
`--agent-context`, and the same JSON can be piped to `verdict note --stdin`.

## verdict and delta, difftastic, diff-so-fancy

[delta](https://github.com/dandavison/delta),
[difftastic](https://difftastic.wilfred.me.uk/) and diff-so-fancy make `git diff`
output nicer to read in a pager; difftastic understands syntax trees. They don't
review: there's nothing to decide and nothing goes anywhere. verdict can take
their place as git's pager (`verdict pager`), with decisions and feedback on top,
though it diffs lines, not syntax trees.

## verdict and your editor or GitHub

An editor's source control panel can stage hunks, and GitHub's review UI can
request changes. Neither knows what the agent was asked, whether it ran its tests,
or which session to send the feedback to, and both are slow to open for a review
you do twenty times a day. verdict opens in a fraction of a second, shows only
what the turn changed, and can still post a pull request review to GitHub when
that's where it belongs.
