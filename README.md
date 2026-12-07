# verdict

verdict is a code review tool for changes an AI agent wrote. It shows the agent's
diff one hunk at a time, and you approve, reject, comment on or ask about each one.
verdict keeps its own record of what you've reviewed, so changes the agent stages
or commits stay in the review until you decide on them. A review never changes your
files or git: everything you wrote becomes one message for the agent, which makes
the changes, and the next review shows whether it did.

With Claude Code, verdict opens on its own when the agent finishes a turn, shows
only the files that session changed, and sends your review back as the agent's
next instruction. It runs as a native window or in your terminal.

![verdict reviewing a change: one file approved, a debug println rejected with a reason](docs/screenshot.png)

## Install

Download the archive for your system from the
[releases page](https://github.com/ZamboniL/verdict/releases), unpack it, and put
`verdict` on your `PATH`. To build it from source instead, see
[Install](https://verdict-two-peach.vercel.app/docs/install/#build-from-source).
Run `verdict update` later to check for and install new releases. When a new
version changes the agent setup, verdict offers to update it the next time
you open a review.

Then set it up:

```sh
verdict setup
```

It asks a few questions about how you like to review (the interface, layout,
theme, checks and a few more), saves the answers in your config, and connects
verdict to your coding agent: Claude Code, Codex or Antigravity.

Or run `verdict` in any git repository with uncommitted changes to review them by
hand.

## Documentation

The [documentation](https://verdict-two-peach.vercel.app/docs/) has everything
else:

- [Install](https://verdict-two-peach.vercel.app/docs/install/), including
  platform notes for Linux, WSL2, macOS and Windows
- [Your first review](https://verdict-two-peach.vercel.app/docs/quick-start/)
- [Set up Claude Code](https://verdict-two-peach.vercel.app/docs/claude-code/)
- [Reviewing a change](https://verdict-two-peach.vercel.app/docs/reviewing/)
  and the [keys](https://verdict-two-peach.vercel.app/docs/keys/)
- [Configuration](https://verdict-two-peach.vercel.app/docs/configuration/)
  and [plugins](https://verdict-two-peach.vercel.app/docs/plugins/)
- [Command line](https://verdict-two-peach.vercel.app/docs/cli/)
- [Troubleshooting](https://verdict-two-peach.vercel.app/docs/troubleshooting/)

The docs' source is in [`site/src/content/docs`](site/src/content/docs), part of the Astro site in [`site/`](site).

## Contributing

Issues and pull requests are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) explains
how to report a bug, how the code is laid out, and what a pull request needs.

## License

verdict is free software under the GNU General Public License, version 3 or (at
your option) any later version. See [LICENSE](LICENSE).

Copyright (C) 2026 the verdict contributors.
