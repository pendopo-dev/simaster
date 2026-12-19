use clap::{Args, CommandFactory};
use clap_complete::Shell;

use crate::{error::Error, output};

/// Generate shell completions.
#[derive(Debug, Args)]
pub struct Completions {
    /// Shell to generate completions for.
    #[arg(value_enum)]
    shell: Shell,
}

/// Write completions for the requested shell to stdout.
pub fn run(completions: &Completions) -> Result<(), Error> {
    let mut command = crate::cli::Cli::command();
    // clap_complete panics when its writer fails, so render to memory and write it ourselves.
    let mut script = Vec::new();
    clap_complete::generate(completions.shell, &mut command, "simaster", &mut script);
    output::print_text(script)
}
