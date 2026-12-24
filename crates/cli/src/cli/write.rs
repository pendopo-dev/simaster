//! The gate in front of every command that changes data in SIMASTER.

use std::io::{self, IsTerminal};

use clap::Args;

use crate::{cli::auth::prompt, error::Error};

#[derive(Debug, Args)]
pub(super) struct WriteArgs {
    /// Allow this command to change data in SIMASTER.
    #[arg(long)]
    allow_write: bool,
    /// Print what would be sent, without sending it.
    #[arg(long)]
    pub(super) dry_run: bool,
    /// Skip the confirmation.
    #[arg(long)]
    yes: bool,
}

impl WriteArgs {
    /// Refuse a write that was not allowed or that nobody could confirm.
    ///
    /// Run this before contacting SIMASTER. A dry run always passes, because it never sends the change.
    pub(super) fn check(&self, json: bool) -> Result<(), Error> {
        if self.dry_run {
            return Ok(());
        }
        if !self.allow_write {
            return Err(Error::WriteNotAllowed);
        }
        if !self.yes && (json || !io::stdin().is_terminal()) {
            return Err(Error::Config(
                "this command asks for confirmation; pass --yes to run it without a terminal or with --json"
                    .to_owned(),
            ));
        }
        Ok(())
    }

    /// Show what is about to be sent and ask before sending it.
    pub(super) fn confirm(&self, summary: &str) -> Result<(), Error> {
        if self.yes {
            return Ok(());
        }
        eprint!("{summary}");
        match prompt("Send this to SIMASTER? [y/N] ")?
            .to_lowercase()
            .as_str()
        {
            "y" | "yes" => Ok(()),
            _ => Err(Error::Cancelled),
        }
    }
}
