// SPDX-License-Identifier: GPL-3.0-or-later
//! What each way of running verdict does: a review by hand, the Claude Code hook,
//! and the subcommands that report on the setup.

/// `verdict agent`: what an agent pack reads from a hook's input and replies.
pub mod agent;
/// `verdict doctor`: check hooks, config, packs, plugins, and external tools.
pub mod doctor;
/// `verdict hook`: the Claude Code hook entry point.
pub mod hook;
/// `verdict langs`, `themes`, `lang`, `plugins` and `init`.
pub mod info;
/// A review started by hand: `verdict`, `--staged`, a range, and the other sources.
pub mod manual;
/// `verdict note` and `verdict notes`.
pub mod notes;
/// `verdict pack`: what the language packs make of a change, command or output.
pub mod pack;
/// `verdict session [ID | --list]`: list or review captured Claude Code sessions.
pub mod session;
/// `verdict setup` and `verdict skill`.
pub mod setup;
/// Where a review's diff comes from besides git: commits, patches, pull requests,
/// jj, the pager and difftool.
pub mod sources;
/// `verdict update`: check for and install new releases.
pub mod update;
/// The questions `verdict setup` asks in a terminal.
pub mod wizard;
