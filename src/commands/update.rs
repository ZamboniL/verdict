// SPDX-License-Identifier: GPL-3.0-or-later
//! `verdict update`: check GitHub Releases for a newer version and install it.

use crate::update::{self, CURRENT_VERSION, CheckOutcome};
use clap::Args;
use std::process::ExitCode;

#[derive(Args, Debug)]
pub struct UpdateArgs {
    /// Only check whether a newer release is available without installing it
    #[arg(long)]
    pub check: bool,
}

pub fn run(args: UpdateArgs) -> ExitCode {
    update::cleanup_old_exe();
    eprintln!("Checking for updates (current: v{CURRENT_VERSION})...");
    let outcome = match update::check_latest() {
        Ok(o) => o,
        Err(e) => {
            eprintln!("verdict update: {e}");
            return ExitCode::FAILURE;
        }
    };

    let info = match outcome {
        CheckOutcome::UpToDate => {
            println!("verdict v{CURRENT_VERSION} is already up to date.");
            return ExitCode::SUCCESS;
        }
        CheckOutcome::UpdateAvailable(info) => info,
    };

    if args.check {
        println!(
            "Update available: v{CURRENT_VERSION} -> v{} ({})",
            info.version, info.release_url
        );
        println!("Run `verdict update` to install it.");
        return ExitCode::SUCCESS;
    }

    eprintln!(
        "Updating verdict: v{CURRENT_VERSION} -> v{}...",
        info.version
    );
    match update::install_release(&info, |step| eprintln!("  {step}")) {
        Ok(path) => {
            println!("Updated verdict to v{} ({}).", info.version, path.display());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("verdict update: {e}");
            eprintln!("Release page: {}", info.release_url);
            ExitCode::FAILURE
        }
    }
}
