use clap::{Parser, Subcommand};

use crate::{error::Error, output::Format};

pub mod academic;
pub mod auth;
pub mod completions;
pub mod doctor;
pub mod edom;
pub mod kkn;
pub mod profile;
mod report;
mod write;

const WRITE_EXIT_CODES: &str = "Exit codes: 1 local IO, configuration, invalid input, cancelled, or not found, 3 authentication required or expired, 4 network or rate limit, 5 upstream response, 6 permission denied or change rejected, 7 --allow-write is missing.";
pub const READ_EXIT_CODES: &str = "Exit codes: 1 local IO, not found, or not implemented, 3 authentication required or expired, 4 network or rate limit, 5 upstream response, 6 permission denied.";

/// Global runtime options shared by subcommands.
#[derive(Debug, Clone, Copy)]
pub struct Context {
    pub format: Format,
    pub no_input: bool,
}

#[derive(Debug, Parser)]
#[command(
    name = "simaster",
    version,
    about = "Unofficial terminal-first CLI for SIMASTER UGM",
    propagate_version = true
)]
pub struct Cli {
    /// Emit machine-readable JSON (shorthand for --format json).
    #[arg(long, global = true, conflicts_with = "format")]
    pub json: bool,

    /// Output format: text, json, or jsonl.
    #[arg(long, global = true, value_enum)]
    pub format: Option<Format>,

    /// Fail with a typed error instead of prompting for interactive input.
    #[arg(long, global = true)]
    pub no_input: bool,

    /// Enable debug logging to stderr.
    #[arg(long, global = true)]
    pub verbose: bool,

    #[command(subcommand)]
    pub command: Command,
}

impl Cli {
    pub fn format(&self) -> Format {
        if self.json {
            Format::Json
        } else {
            self.format.unwrap_or(Format::Text)
        }
    }
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Authenticate with SIMASTER.
    Auth(auth::Auth),
    /// Show the authenticated user's basic identity.
    #[command(after_help = READ_EXIT_CODES)]
    Whoami,
    /// Inspect your SIMASTER profile.
    Profile(profile::Profile),
    /// View your class schedule.
    Schedule(academic::Schedule),
    /// View your course grades and grade point averages.
    Grades(academic::Grades),
    /// View your course attendance.
    Attendance(academic::Attendance),
    /// View your provisional transcript.
    Transcript(academic::Transcript),
    /// View your exam schedule.
    Exams(academic::Exams),
    /// Fill in your lecturer evaluations (EDOM).
    Edom(edom::Edom),
    /// Manage your KKN logbook and attendance.
    Kkn(kkn::Kkn),
    /// Run offline diagnostics.
    Doctor(doctor::Doctor),
    /// Generate shell completions.
    Completions(completions::Completions),
}

pub fn run(cli: Cli) -> Result<(), Error> {
    let ctx = Context {
        format: cli.format(),
        no_input: cli.no_input,
    };
    match cli.command {
        Command::Auth(auth) => auth::run(auth, ctx),
        Command::Whoami => profile::run_whoami(ctx.format),
        Command::Profile(profile) => profile::run(&profile, ctx.format),
        Command::Schedule(schedule) => academic::run_schedule(&schedule, ctx.format),
        Command::Grades(grades) => academic::run_grades(&grades, ctx.format),
        Command::Attendance(attendance) => academic::run_attendance(&attendance, ctx.format),
        Command::Transcript(transcript) => academic::run_transcript(&transcript, ctx.format),
        Command::Exams(exams) => academic::run_exams(&exams, ctx.format),
        Command::Edom(edom) => edom::run(edom, ctx),
        Command::Kkn(kkn) => kkn::run(kkn, ctx),
        Command::Doctor(_) => doctor::run(ctx.format),
        Command::Completions(completions) => completions::run(&completions),
    }
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::Cli;

    #[test]
    fn cli_command_tree_has_no_arg_collisions() {
        Cli::command().debug_assert();
    }
}
