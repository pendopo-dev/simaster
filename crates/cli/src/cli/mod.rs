use clap::{Parser, Subcommand};

use crate::error::Error;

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

#[derive(Debug, Parser)]
#[command(
    name = "simaster",
    version,
    about = "Unofficial terminal-first CLI for SIMASTER UGM",
    propagate_version = true
)]
pub struct Cli {
    /// Emit machine-readable JSON.
    #[arg(long, global = true)]
    pub json: bool,

    /// Enable debug logging to stderr.
    #[arg(long, global = true)]
    pub verbose: bool,

    #[command(subcommand)]
    pub command: Command,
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
    match cli.command {
        Command::Auth(auth) => auth::run(auth, cli.json),
        Command::Whoami => profile::run_whoami(cli.json),
        Command::Profile(profile) => profile::run(&profile, cli.json),
        Command::Schedule(schedule) => academic::run_schedule(&schedule, cli.json),
        Command::Grades(grades) => academic::run_grades(&grades, cli.json),
        Command::Attendance(attendance) => academic::run_attendance(&attendance, cli.json),
        Command::Transcript(transcript) => academic::run_transcript(&transcript, cli.json),
        Command::Exams(exams) => academic::run_exams(&exams, cli.json),
        Command::Edom(edom) => edom::run(edom, cli.json),
        Command::Kkn(kkn) => kkn::run(kkn, cli.json),
        Command::Doctor(_) => doctor::run(cli.json),
        Command::Completions(completions) => completions::run(&completions),
    }
}
