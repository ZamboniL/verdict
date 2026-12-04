---
title: "Install"
slug: docs/install
---

You can download a prebuilt binary or build verdict from source. Both give you a
single `verdict` executable with the window and the terminal interface built in.

## Install a prebuilt binary

1. Open the [releases page](https://github.com/ZamboniL/verdict/releases) and
   download the archive for your system:

   | System | Archive |
   |---|---|
   | Linux, x86_64 | `verdict-<version>-x86_64-unknown-linux-gnu.tar.gz` |
   | Linux, arm64 | `verdict-<version>-aarch64-unknown-linux-gnu.tar.gz` |
   | macOS, Apple silicon | `verdict-<version>-aarch64-apple-darwin.tar.gz` |
   | macOS, Intel | `verdict-<version>-x86_64-apple-darwin.tar.gz` |
   | Windows, x86_64 | `verdict-<version>-x86_64-pc-windows-msvc.zip` |

   Each archive has a `.sha256` file next to it if you want to check the download.

2. Unpack it. The archive holds a folder with `verdict` in it (`verdict.exe` on
   Windows).

3. Move `verdict` to a folder on your `PATH`.

4. Check that your shell finds it:

   ```sh
   verdict --help
   ```

   The first line of the output is:

   ```text
   verdict: review AI-written changes hunk by hunk, and send the review to the agent
   ```

To update a prebuilt binary later, run `verdict update` (or use **Update Now**
from the update banner or Settings).

## Build from source

You need `git`, Rust 1.95 or newer, and a C compiler. The C compiler builds the
zstd library that the syntax highlighter uses.

1. Clone the repository:

   ```sh
   git clone https://github.com/ZamboniL/verdict
   cd verdict
   ```

2. Build and install it:

   ```sh
   cargo install --path .
   ```

   This puts `verdict` in `~/.cargo/bin`.

3. Run `verdict --help` to check that your shell finds it.

To build without the window, for example on a server, install with
`cargo install --path . --no-default-features --features tui`. That build only has
the terminal interface.

## Platforms

Linux
: verdict opens its window through X11 or Wayland. When both are available, it
  uses Wayland only if `XDG_SESSION_TYPE=wayland`. The X11 path needs
  `libxkbcommon-x11.so.0` and `libxcb-xkb.so.1` (on Debian and Ubuntu,
  `sudo apt install libxkbcommon-x11-0 libxcb-xkb1`). Without them, verdict prints
  a warning and uses Wayland. Set `VERDICT_GUI_BACKEND=x11` or `wayland` to pick
  the backend yourself.

WSL2
: verdict runs as a Linux program and opens its window through WSLg. If neither
  `DISPLAY` nor `WAYLAND_DISPLAY` is set but `/mnt/wslg` exists, verdict sets them
  itself. WSLg offers both X11 and Wayland and sets no session type, so verdict
  uses X11 there. That matters, because resizing a Wayland window can crash the
  WSLg compositor.

macOS
: CI builds verdict and runs its tests on macOS for every change. The window
  keeps the system's buttons at the left of its top bar.

Windows
: verdict runs natively. The window is the default interface, and the terminal
  interface works in the console.

On Linux and Windows the window draws its own title bar: drag the top bar to move
the window, double-click it to maximize, and resize it from the edges. If that
doesn't work with your window manager, set `VERDICT_TITLE_BAR=system` to use the
system's title bar.
