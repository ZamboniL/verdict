# Keys

The window and the terminal share their keys. Every action in the window is also a
button. Press `?` in the terminal for this list.

## Moving

| Key | Does |
|---|---|
| `j` / `k`, `↓` / `↑` | next / previous hunk |
| `]` / `[`, `Tab` | next / previous file |
| `g` / `G` | first / last hunk |
| `n` | next undecided hunk |
| `}` / `{` | next / previous hunk with an agent note |

## Deciding

| Key | Does |
|---|---|
| `a` | approve the hunk (stage it) |
| `r` | reject the hunk (revert it) and give a reason |
| `e` | edit the hunk |
| `c` | comment on the hunk |
| `w` | ask about the hunk: the agent answers, the code stays |
| `x` | clear the hunk's decision |
| `A` / `R` / `C` | approve / reject / comment on the whole file |
| `z` | approve the lockfiles and generated files |
| `Ctrl+A` | approve every pending hunk |
| `!` | make the note a project rule (added to `CLAUDE.md`) |

## Line comments

| Key | Does |
|---|---|
| `v` | line mode: pick lines (or click a line number) |
| `j` / `k` | move to the next / previous line |
| `J` / `K` | extend the pick down / up |
| `c`, `Enter` | comment on the picked lines |
| `Esc` | leave line mode |

## Views

| Key | Does |
|---|---|
| `f` | full file: unchanged code between the hunks |
| `s` | split view: old and new side by side |
| `Space` | fold / unfold the file |
| `t` | the turn: what you asked, what the agent ran, said and noted |
| `Ctrl+R` | reload the diff, keeping decisions on unchanged hunks |

## Submitting

| Key | Does |
|---|---|
| `Ctrl+Enter`, `Ctrl+S` | submit |
| `S` | submit, asking first (terminal) |
| `q`, `Ctrl+C` | quit without applying anything (terminal) |

## Terminal only

| Key | Does |
|---|---|
| `Enter`, `i` | write or change the note for the hunk or file |
| `m` | general message to the agent |
| `Ctrl+O` | open the note in `$EDITOR` |
| `Ctrl+R` (in a note) | cycle through your saved reasons |
| `h` / `l`, `←` / `→`, `0` | scroll sideways / back |
| `Ctrl+D` / `Ctrl+U` | scroll half a page |
