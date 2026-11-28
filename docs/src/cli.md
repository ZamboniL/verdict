# Command line

## Reviews

```
verdict [PATH]               uncommitted changes in the repo containing PATH
verdict --staged [PATH]      staged changes (feedback only)
verdict RANGE [PATH]         a commit range: A..B, A.., A...B (feedback only)
verdict show [REV]           one commit against its parent (default HEAD)
verdict stash [N]            a stash entry (default the latest)
verdict pr N|OWNER/REPO#N|URL [--base BRANCH] [--post]
                             a GitHub pull request or GitLab merge request
verdict patch [FILE|-]       a patch file, or stdin
verdict pager                git's pager: review diffs, page everything else
verdict difftool LEFT RIGHT [NAME]
                             two files, for git difftool
verdict jj [REV]             a Jujutsu revision (default @)
```

Options for any review:

| Option | Does |
|---|---|
| `--gui` / `--tui` | the window or the terminal |
| `--watch`, `-w` | follow the diff while the review is open ([watch mode](watch.md)) |
| `-- PATH...` | only files under these paths |
| `--agent-context FILE` | show the notes in FILE ([format](notes-format.md)); `-` for stdin |
| `--session ID` | review this Claude Code session's changes and send the feedback to it |
| `--no-session` | review every change, only print the feedback |

## For agents

```
verdict note PATH[:LINE[-END]] SUMMARY [--why TEXT] [--author NAME]
             [--old] [--hunk N] [--confidence low|medium|high]
verdict note --file PATH SUMMARY
verdict note --summary SUMMARY
verdict note --stdin
verdict notes [--json]               the notes waiting for the next review
verdict notes clear [PATH...]
verdict notes --reviewer [--json]    the reviewer's unsubmitted decisions
```

See [Agent notes](agent-notes.md).

## Setup and information

```
verdict setup [--project] [--dry-run] [--no-skill] [--remove]
                             connect verdict to Claude Code
verdict skill [path]         print the agent skill, or where it's installed
verdict hook                 the Claude Code hook entry point (reads JSON on stdin)
verdict init                 create the config directory with an example config.toml
verdict langs                list languages and grammar warnings
verdict themes               list syntax themes (* = active)
verdict lang FILE            which language FILE is highlighted as
verdict --help
```
