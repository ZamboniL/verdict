# Reviewing a change

Each changed file is a card. Its hunks are numbered (1/3, 2/3, ...) and joined in
the gutter. Flagged files come first, most severe first; lockfiles and generated
files come last, folded.

## Decisions

| Action | Hunk | Whole file |
|---|---|---|
| Approve (stage it) | `a` | `A` |
| Reject (revert it, with a reason) | `r` | `R` |
| Edit inline | `e` | — |
| Comment (keep it, send a note) | `c` | `C` |
| Ask (keep it, the agent answers) | `w` | — |
| Comment on lines | `v`, then `c` | — |
| Clear the decision | `x` | — |

Pressing an active decision again clears it. **Approve file** folds the card and
moves on to the next undecided file. Hunks you leave undecided stay as they are,
unstaged, and show up again in the next review. `Ctrl+A` approves every pending
hunk; `z` approves the lockfiles and generated files.

**Questions** (`w`) keep the hunk unstaged like a comment. The agent is told to
answer and leave the code alone, and to put its answer on the hunk's lines, where
it shows under your question next time (see [Agent notes](agent-notes.md)).

## Commenting on lines

Press **v** to pick lines in the selected hunk, or click a line number
(Shift+click for a range). In line mode `j` / `k` move line by line, across hunks,
and `J` / `K` extend the pick. **c** or **Enter** writes a comment on the picked
lines, **Esc** leaves line mode.

A line comment on an undecided hunk marks it as commented, so the change stays
unstaged. On an approved hunk it stays approved, and the comment is still sent.
The agent gets the exact lines quoted with it.

## Views

| Key | View |
|---|---|
| `f` | **full file**: the whole file, with unchanged code between the hunk cards |
| `s` | **split**: old and new side by side |
| `Space` | fold / unfold the file |

![The split view](images/split.png)

Inside a changed line, the words that actually changed are highlighted. Renamed
files are shown as renames, with only the edits made along with the move. Set
`layout = "split"` in `[ui]` to start in the split view, or `layout = "auto"` to
get it whenever the window or terminal is wide enough.

## Risk flags

Flags sit on the hunk or file they're about, colored by how much they matter (red,
amber, gray):

- tests deleted or skipped, assertions removed;
- errors swallowed; `unwrap`, `any`, `@ts-ignore` and similar escape hatches;
- TODOs, debug output, commented-out code;
- possible secrets;
- new dependencies, CI or tooling config edits, large deletions;
- **changed function signatures whose callers in other files weren't updated**;
- files your prompt doesn't name.

They're pattern matching, not analysis: a pointer to look closer, never sent to the
agent. Patterns about code only look at code: the file's own grammar tells
strings and comments apart, so a TODO counts only in a comment and an `unwrap()`
inside a string doesn't count.

What a language's code looks like comes from its **language pack**, and a pack's
patterns only run on that language's files: JavaScript's `.skip(` never flags a
Rust iterator. verdict has packs for Rust, JavaScript and TypeScript, Python, Go,
Java and Kotlin, PHP (with PHPUnit, Pest, and the Laravel and Symfony dump
helpers; Blade templates are left out), Ruby, shell and CSS. Files in other
languages still get the flags that don't depend on the language: secrets, TODO
markers in comments, config and dependency files, deleted tests and large
deletions, and files your prompt doesn't name.

## Project rules

`!` turns the selected note into a rule. Rules start from the hunk's note (or its
last line comment, or the file's note) and can be edited before you submit. On
submit they're appended to `CLAUDE.md` under `## Review rules` (`rules_file`
changes the file), and the agent is told to follow them from now on.

## Nothing gets lost

An unsubmitted review is saved as you go, in `.git/verdict/draft.json`, and comes
back after a crash, a closed window or a hook timeout, for files whose content is
exactly what you reviewed. Submitting removes the draft, and so do **Skip** in the
window and `q` in the terminal, since you're discarding the review on purpose.

## Submitting

**Ctrl+Enter** submits in the window. In the terminal, **S** asks first and
**Ctrl+S** submits at once. See [What the agent receives](feedback.md) for the
message it produces.
