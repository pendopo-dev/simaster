mod cli;
mod error;
mod output;

use std::process::ExitCode;

use clap::Parser;
use serde::Serialize;
use tracing_subscriber::{EnvFilter, filter::filter_fn, prelude::*};

use crate::cli::Cli;

#[derive(Serialize)]
struct ErrorEnvelope<'a> {
    schema_version: u8,
    error: ErrorBody<'a>,
}

#[derive(Serialize)]
struct ErrorBody<'a> {
    code: &'a str,
    message: String,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let format = cli.format();
    init_tracing(cli.verbose);
    match cli::run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        // The reader stopped early; the output it read is complete, so exit quietly.
        Err(error) if error.is_broken_pipe() => ExitCode::SUCCESS,
        Err(error) => {
            if format.is_machine() {
                let envelope = ErrorEnvelope {
                    schema_version: 1,
                    error: ErrorBody {
                        code: error.code(),
                        message: error.message(),
                    },
                };
                let rendered = match format {
                    output::Format::Jsonl => serde_json::to_string(&envelope),
                    output::Format::Json | output::Format::Text => {
                        serde_json::to_string_pretty(&envelope)
                    }
                };
                match rendered {
                    Ok(rendered) => eprintln!("{rendered}"),
                    Err(_) => eprintln!("error: {}: {}", error.code(), error.message()),
                }
            } else {
                eprintln!("error: {}: {}", error.code(), error.message());
            }
            error.exit_code()
        }
    }
}

fn init_tracing(verbose: bool) {
    let default_filter = if verbose { "debug" } else { "warn" };
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(default_filter));

    let console = tracing_subscriber::fmt::layer()
        .with_writer(std::io::stderr)
        .with_target(false)
        .with_filter(filter_fn(|metadata| {
            metadata.target().split("::").next() == Some("simaster")
        }));
    tracing_subscriber::registry()
        .with(filter)
        .with(console)
        .init();
}
