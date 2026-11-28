# Install

## Prebuilt binaries

Binaries for Linux (x86_64, arm64), macOS (Intel, Apple silicon) and Windows
(x86_64) are on the [releases page](https://github.com/ZamboniL/verdict/releases).
Unpack the archive and put `verdict` (`verdict.exe` on Windows) somewhere on your
`PATH`.

## From source

verdict needs `git`, a Rust toolchain (1.85 or newer, edition 2024) and a C
compiler. The C compiler builds Oniguruma, the regex engine VS Code grammars are
written for.

```sh
git clone https://github.com/ZamboniL/verdict
cd verdict
cargo install --path .
```

This installs `verdict` into `~/.cargo/bin`.

To leave the native window out, for example on a server:

```sh
cargo install --path . --no-default-features --features tui
```

## Platforms

- **Linux** is tested, including **WSL2**, where verdict runs as a Linux GUI app
  through WSLg and reads your repo at native speed. The window uses X11 or
  Wayland; when both are available it uses Wayland only if
  `XDG_SESSION_TYPE=wayland`. X11 needs `libxkbcommon-x11-0`
  (`sudo apt install libxkbcommon-x11-0`). `VERDICT_GUI_BACKEND=wayland` or `x11`
  overrides the choice.
- **macOS** is expected to work but isn't tested yet.
- **Windows** runs natively. The window is the default interface, the terminal UI
  works in the console, and config lives in `%APPDATA%\verdict`.

The window draws its own title bar, the same on every system: drag the top bar to
move it, double-click it to maximize, resize from the edges.
`VERDICT_TITLE_BAR=system` uses the system's title bar instead.

## Next

- [Quick start](quick-start.md): your first review.
- [Claude Code integration](claude-code.md): `verdict setup`.
