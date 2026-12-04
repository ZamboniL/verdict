---
title: "Keys"
slug: docs/keys
---

The window and the terminal share their keys. Keys that only work in one of them
say so in the last column. Every action in the window also has a button, and `?`
shows the key list in both interfaces (as a drawer above the footer in the window).
On macOS, `Cmd` works in place of `Ctrl`.

## Moving

| Key | Does | Where |
|---|---|---|
| `j` / `k`, `↓` / `↑` | next / previous hunk | |
| `]` / `[`, `Tab` / `Shift+Tab` | next / previous file | |
| `g` / `G`, `Home` / `End` | first / last hunk | |
| `n` | next undecided hunk | |
| `}` / `{` | next / previous hunk with an agent note | |
| `h` / `l`, `←` / `→` | scroll sideways | |
| `0` | scroll back to the start of the lines | |
| `Ctrl+D` / `Ctrl+U`, `PageDown` / `PageUp` | scroll half a page | terminal |

## Deciding

| Key | Does | Where |
|---|---|---|
| `a` | approve the hunk | |
| `r` | reject the hunk and give a reason | |
| `c` | comment on the hunk | |
| `w` | ask about the hunk: the agent answers, and the code stays | |
| `x` | clear the hunk's decision | |
| `A` / `R` / `C` | approve / reject / comment on the whole file | |
| `z` | approve the undecided hunks of lockfiles and generated files | |
| `Ctrl+A` | approve every undecided hunk | |
| `!` | turn the hunk's reason, comment or question into a project rule | |
| `Enter`, `i` | write or change the reason, comment or question on the hunk or file | terminal |
| `m` | write the general message to the agent (opens the feedback drawer in the window) | |
| `o` | ask the agent to commit the work when you submit | |

Pressing the key of a hunk's current decision clears it.

## Commenting on lines

| Key | Does | Where |
|---|---|---|
| `v` | start or leave line mode | |
| click a line number | start line mode on that line | |
| Shift+click a line number | pick a range of lines | |
| `j` / `k`, `↓` / `↑` | move to the next / previous line, across hunks | in line mode |
| `J` / `K` | extend the picked lines down / up | in line mode |
| `h` / `l`, `←` / `→` | switch old / new side in split view | in line mode |
| `c`, `i`, `Enter` | comment on the picked lines | in line mode |
| `Esc` | leave line mode | in line mode |

## Views

| Key | Does | Where |
|---|---|---|
| `f` | show the whole file, including unchanged lines between hunks | |
| `s` | switch between the unified and split views | |
| `W` | wrap long lines instead of scrolling | window |
| `b` | ignore whitespace-only changes | |
| `<` / `>` | resize split view panes | |
| `Ctrl+F` | find text in the diff | window |
| `Ctrl+P` | quick-open a changed file, or type `@` and a name to go to the line where the diff defines that symbol, with the symbol highlighted | |
| `d` | peek at the highlighted identifier's definitions and references, or pick one from the hunk when nothing is highlighted (`Ctrl+Click` or right-click an identifier in the window). `Enter` goes to the hit's line and highlights the symbol when the hit is in the diff, and opens your editor when it isn't. `e` always opens your editor | |
| `e`, `Ctrl+O` | open the selected file and line in your external editor | |
| click an identifier | highlight it everywhere it appears in the file. Clicking code that isn't an identifier stops highlighting | |
| select an identifier | highlight it everywhere it appears in the file | window |
| `Esc` | stop highlighting | |
| `Space` | fold or unfold the file | |
| `t` | switch to the Turn overview tab (or open the turn panel in the terminal) | |
| `Ctrl+R` | reload the diff, keeping decisions on unchanged hunks | |
| `Ctrl+,`, `,` | open the settings modal | window |
| `?` | show the keys | |

## Submitting and leaving

| Key | Does | Where |
|---|---|---|
| `Ctrl+Enter`, `Ctrl+S` | submit | |
| `S` | submit, after a confirmation | terminal |
| `q`, `Ctrl+C` | leave without applying anything (asks first if you've decided anything) | terminal |

## In a text box

| Key | Does | Where |
|---|---|---|
| `Esc` | leave a text box, close a footer drawer, or return from the Turn tab | window |
| `Enter` | save the text | terminal |
| `Esc` | cancel | terminal |
| `Alt+Enter`, `Shift+Enter`, `Ctrl+J` | start a new line | terminal |
| `Ctrl+R` | put the next saved reason in the box | terminal |
| `Ctrl+O` | move the text to your editor | terminal |
| `Ctrl+A` / `Ctrl+E` | go to the start / end | terminal |
| `Ctrl+U` / `Ctrl+K` | delete to the start / end | terminal |
| `Ctrl+W` | delete the word before the cursor | terminal |
