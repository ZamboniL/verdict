---
title: "Troubleshooting"
slug: docs/troubleshooting
---

## verdict doesn't open when the agent stops

Go through these in order:

1. Check that the hooks are installed. `verdict setup --hooks --dry-run` prints the
   settings file it would write. If running `verdict setup --hooks` says the file already
   has verdict's hooks, they're in place. Hooks installed with `--project` only
   apply in that repository.
2. Check that Claude Code can run verdict. If the hook command is `verdict hook`,
   `verdict` has to be on the `PATH` Claude Code sees. Run `which verdict` in the
   shell you start Claude Code from.
3. Check that `VERDICT_DISABLE` isn't set in Claude Code's environment. Any value
   turns the hooks off, including `0`.
4. Check that the session changed files during the turn. A turn spent answering a
   question has nothing to review.
5. Check that the session works inside a git repository. Outside one, the hooks do
   nothing.
6. If you installed the hooks in the middle of a turn, that turn has no snapshot
   to compare with. The next prompt starts a turn verdict can review.

## The review is empty, or a change is missing

- A plain `verdict` only shows changes you haven't reviewed. A change you
  approved stays out until it changes again. Commits made before the current
  turn started count as reviewed when the last review approved everything.
  `verdict --staged` reviews everything staged, and `verdict HEAD~3..` reviews
  recent commits. See [Reviews and the base](how-it-works.md).
- After a Claude Code session, `verdict` only shows the files that session
  changed. `verdict --no-session` shows every change.
- `-- PATH...` only shows files under those paths, relative to the current
  directory.
- Submodules aren't reviewed.

## The window doesn't open

- On Linux, verdict only tries the window when `DISPLAY` or `WAYLAND_DISPLAY` is
  set. Otherwise it uses the terminal. With `--gui`, it tries anyway and prints an
  error if it can't open one.
- A build made with `--no-default-features --features tui` has no window.
- If verdict warns that it's using Wayland because `libxkbcommon-x11` isn't
  installed, install it: `sudo apt install libxkbcommon-x11-0 libxcb-xkb1` on
  Debian and Ubuntu. On WSL2 this matters, because resizing a Wayland window can
  crash the WSLg compositor.
- `VERDICT_GUI_BACKEND=x11` or `VERDICT_GUI_BACKEND=wayland` forces a backend.
- If the title bar misbehaves under your window manager,
  `VERDICT_TITLE_BAR=system` uses the system's.

## Chinese, Japanese or Korean text shows as boxes in the window

The window doesn't bundle a font for these scripts, because one would add 15 to
20 MB to verdict. It uses a font you have installed instead, and looks for it in
these places when it opens:

| System | Fonts |
|---|---|
| Linux | Noto Sans CJK (`fonts-noto-cjk` on Debian and Ubuntu), WenQuanYi Micro Hei or Zen Hei, Droid Sans Fallback, under `/usr/share/fonts` |
| macOS | PingFang, Hiragino Sans, Apple SD Gothic Neo for Korean |
| Windows | Microsoft YaHei (`msyh.ttc`), Yu Gothic (`YuGothM.ttc`), Malgun Gothic (`malgun.ttf`) for Korean |

If none of them is there, install one and open verdict again. The terminal
interface draws whatever your terminal's font can draw.

## The terminal interface doesn't open from the hook

Claude Code is using its terminal while the hook runs, so verdict needs somewhere
else to draw. Run Claude Code inside tmux (3.2 or newer for the popup), or set
`terminal` in [`[ui]`](configuration.md#terminal) to a command that opens a
terminal emulator. With neither, verdict opens the window if there's a display.
See [Use the terminal interface from the
hook](claude-code.md#use-the-terminal-interface-from-the-hook).

## The feedback didn't reach the agent

- You approved everything and wrote nothing. Then there's no feedback, and the
  agent finishes its turn.
- You reviewed after the turn was over, and the session may still be open. The
  feedback waits in `.git/verdict/pending/` and goes with the next prompt you send
  in that session.
- The session had ended, and `claude` isn't on your `PATH`. verdict queues the
  feedback instead. Set `VERDICT_CLAUDE` to the command to run.
- The review was feedback only (`--staged`, a range, a commit, a pull request, a
  patch). Those print the feedback and save it in `.git/verdict-feedback.md`.
  Paste it to the agent yourself.

## I closed the review by accident

Run the same review again. Your decisions come back for every file whose content
hasn't changed since. See [Unsubmitted reviews](how-it-works.md#unsubmitted-reviews).

## A file isn't highlighted, or has the wrong language

- `verdict lang FILE` shows which language a file gets.
- `verdict langs` prints warnings at the end for grammars that failed to load and
  for `[languages]` entries that match nothing.
- Map the file to a language yourself in [`[languages]`](configuration.md#languages).
- `verdict themes` warns about a theme that doesn't exist. verdict uses
  `dark-plus` instead.

## `verdict pr` fails

- `could not fetch pull request`: verdict fetches with plain `git fetch`, from
  the remote whose URL names the repository, or from `origin` for a bare number. A
  private repository needs git credentials for that remote.
- `base branch ... not found` or a `merge-base` error: verdict couldn't find the
  base branch, or the pull request shares no history with it. Pass the right base
  with `--base BRANCH`.
- `--post` fails: posting needs the GitHub CLI (`gh`), signed in. verdict saves
  the review in `.git/verdict-review-N.json` and prints the `gh api` command that
  posts it.

## verdict as git's pager shows plain text

git only uses a pager when its output goes to a terminal. Output that isn't a
diff (`git log` without `-p`, `git branch`) goes to `$VERDICT_TEXT_PAGER`, then
`$PAGER`, then `less -R`. A diff larger than 16 MB goes there too.

## Reporting a bug

See [CONTRIBUTING.md](https://github.com/ZamboniL/verdict/blob/main/CONTRIBUTING.md#reporting-a-bug)
for what to include.
