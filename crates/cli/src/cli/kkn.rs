use std::{
    env,
    fmt::Write,
    fs,
    io::{self, IsTerminal},
};

use clap::{Args, Subcommand, ValueEnum, builder::NonEmptyStringValueParser};
use jiff::civil::{Date, DateTime};
use serde::Serialize;
use simaster::{
    auth::{oauth, password::SavedPassword, web::Web},
    kkn::{
        self, Activity, ActivityInput, ActivityRef, ActivityTarget, Change, Coordinates, Draft,
        EntryInput, EntryRef, EntryTarget, Hours, HoursSummary, Logbook, Member, ProgramRef,
        Selection,
        checkpoint::{
            ActiveSession, CheckInEntry, CheckInOutcome, CheckInTarget, Checkpoint,
            LocationsConfig, validate_username,
        },
    },
    profile,
};

use crate::{
    cli::{
        READ_EXIT_CODES,
        auth::{prompt, read_password_stdin, saved_password_error},
        report,
        write::WriteArgs,
    },
    error::Error,
    output,
};

const WRITE_EXIT_CODES: &str = "Exit codes: 1 local IO, configuration, invalid input, cancelled, or not found, 3 authentication required or expired, 4 network or rate limit, 5 upstream response, 6 permission denied or change rejected, 7 --allow-write is missing.";
const CLIENT_DOCS: &str = "https://pendopo-dev.github.io/simaster/docs/kkn/check-in#ugm-id-client";
const OAUTH_HELP: &str = "Needs your own UGM ID client in SIMASTER_CLIENT_ID, SIMASTER_CLIENT_SECRET, and SIMASTER_REDIRECT_URI. Signs in with your saved password, or asks for it, and approves the client's access for you.";

#[derive(Debug, Args)]
pub struct Kkn {
    #[command(subcommand)]
    command: KknCommand,
}

#[derive(Debug, Subcommand)]
enum KknCommand {
    /// Show your programs, entries, and activities.
    #[command(after_help = READ_EXIT_CODES)]
    Logbook,
    /// Show recorded hours for your own and assisted programs.
    #[command(after_help = READ_EXIT_CODES)]
    Hours,
    /// List the groupmates you can add to an entry.
    #[command(after_help = READ_EXIT_CODES)]
    Members {
        /// Program ref for a new entry (1), or entry ref for an existing one (1.2).
        target: EntryTarget,
    },
    /// Print a report of your activities.
    #[command(after_help = READ_EXIT_CODES)]
    Report {
        /// Report format.
        #[arg(long, value_enum)]
        format: ReportFormat,
    },
    /// Add or edit logbook entries.
    Entry {
        #[command(subcommand)]
        command: EntryCommand,
    },
    /// Add or edit the activities of an entry.
    Activity {
        #[command(subcommand)]
        command: ActivityCommand,
    },
    /// Record your attendance for logbook activities.
    #[command(after_help = WRITE_EXIT_CODES)]
    Attend {
        #[command(flatten)]
        selection: SelectionArgs,
        #[command(flatten)]
        location: OwnLocationArgs,
        #[command(flatten)]
        write: WriteArgs,
    },
    /// Show the checkpoint status for yourself or other students.
    #[command(after_help = READ_EXIT_CODES, after_long_help = format!("{OAUTH_HELP}\n\n{READ_EXIT_CODES}"))]
    Status {
        #[command(flatten)]
        targets: TargetArgs,
        #[command(flatten)]
        login: LoginArgs,
    },
    /// Check in yourself or other students to a KKN checkpoint.
    #[command(after_help = WRITE_EXIT_CODES, after_long_help = format!("{OAUTH_HELP}\n\n{WRITE_EXIT_CODES}"))]
    CheckIn {
        #[command(flatten)]
        targets: TargetArgs,
        #[command(flatten)]
        site: SiteArgs,
        #[command(flatten)]
        login: LoginArgs,
        #[command(flatten)]
        write: WriteArgs,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum ReportFormat {
    /// A page with every activity, ready to print.
    Html,
    /// A calendar of the activities you attended.
    Ics,
}

#[derive(Debug, Subcommand)]
enum EntryCommand {
    /// Add an entry to a program.
    #[command(after_help = WRITE_EXIT_CODES)]
    Add {
        /// Program ref, like 1.
        program: ProgramRef,
        #[arg(long, value_parser = NonEmptyStringValueParser::new())]
        title: String,
        /// Date, like 2026-07-02.
        #[arg(long, value_parser = calendar_date)]
        date: Date,
        #[command(flatten)]
        location: LocationArgs,
        /// NIM of a groupmate to list. Repeat for more.
        #[arg(long = "member", value_name = "NIM")]
        members: Vec<String>,
        #[command(flatten)]
        write: WriteArgs,
    },
    /// Edit an entry. Fields you leave out keep their value.
    #[command(after_help = WRITE_EXIT_CODES)]
    Edit {
        /// Entry ref, like 1.2.
        entry: EntryRef,
        #[command(flatten)]
        fields: EntryFields,
        #[command(flatten)]
        write: WriteArgs,
    },
}

#[derive(Debug, Args)]
#[group(required = true, multiple = true)]
struct EntryFields {
    #[arg(long, value_parser = NonEmptyStringValueParser::new())]
    title: Option<String>,
    /// Date, like 2026-07-02.
    #[arg(long, value_parser = calendar_date)]
    date: Option<Date>,
    /// Latitude in decimal degrees.
    #[arg(long, allow_negative_numbers = true, value_parser = latitude, requires = "longitude")]
    latitude: Option<f64>,
    /// Longitude in decimal degrees.
    #[arg(long, allow_negative_numbers = true, value_parser = longitude, requires = "latitude")]
    longitude: Option<f64>,
    /// NIM of a groupmate to list, replacing the current list. Repeat for more.
    #[arg(long = "member", value_name = "NIM")]
    members: Option<Vec<String>>,
}

#[derive(Debug, Subcommand)]
enum ActivityCommand {
    /// Add an activity to an entry.
    #[command(after_help = WRITE_EXIT_CODES)]
    Add {
        /// Entry ref, like 1.2.
        entry: EntryRef,
        #[arg(long, value_parser = NonEmptyStringValueParser::new())]
        title: String,
        /// Start in WIB, like 2026-07-02T09:00.
        #[arg(long, value_name = "DATETIME", value_parser = wib_minute)]
        starts_at: DateTime,
        /// Duration in minutes.
        #[arg(long, value_name = "MINUTES", value_parser = clap::value_parser!(u32).range(1..))]
        duration: u32,
        /// Who the activity is for.
        #[arg(long, default_value = "-")]
        audience: String,
        /// Number of participants.
        #[arg(long, value_name = "NUMBER", default_value_t = 0)]
        participants: u32,
        /// Funding from UGM, in rupiah.
        #[arg(long, value_name = "RUPIAH", default_value_t = 0)]
        budget: u64,
        #[arg(long, value_parser = NonEmptyStringValueParser::new())]
        description: String,
        #[arg(long, value_parser = NonEmptyStringValueParser::new())]
        result: String,
        #[command(flatten)]
        write: WriteArgs,
    },
    /// Edit an activity. Fields you leave out keep their value.
    #[command(after_help = WRITE_EXIT_CODES)]
    Edit {
        /// Activity ref in one of your own programs, like 1.2.3.
        #[arg(value_parser = own_activity)]
        activity: ActivityTarget,
        #[command(flatten)]
        fields: ActivityFields,
        #[command(flatten)]
        write: WriteArgs,
    },
}

#[derive(Debug, Args)]
#[group(required = true, multiple = true)]
struct ActivityFields {
    #[arg(long, value_parser = NonEmptyStringValueParser::new())]
    title: Option<String>,
    /// Start in WIB, like 2026-07-02T09:00.
    #[arg(long, value_name = "DATETIME", value_parser = wib_minute)]
    starts_at: Option<DateTime>,
    /// Duration in minutes.
    #[arg(long, value_name = "MINUTES", value_parser = clap::value_parser!(u32).range(1..))]
    duration: Option<u32>,
    /// Who the activity is for.
    #[arg(long)]
    audience: Option<String>,
    /// Number of participants.
    #[arg(long, value_name = "NUMBER")]
    participants: Option<u32>,
    /// Funding in rupiah. Keeps the funding source, or uses UGM if there is none.
    #[arg(long, value_name = "RUPIAH")]
    budget: Option<u64>,
    #[arg(long, value_parser = NonEmptyStringValueParser::new())]
    description: Option<String>,
    #[arg(long, value_parser = NonEmptyStringValueParser::new())]
    result: Option<String>,
}

#[derive(Debug, Args)]
#[group(required = true, multiple = false)]
struct SelectionArgs {
    /// Activity refs, like 1.2.3 or a1.2.
    #[arg(value_name = "ACTIVITY")]
    activities: Vec<ActivityRef>,
    /// Every unattended activity that has started.
    #[arg(long)]
    due: bool,
    /// Every unattended activity that has started today.
    #[arg(long)]
    today: bool,
}

#[derive(Debug, Args)]
struct LocationArgs {
    /// Your latitude in decimal degrees. Sent exactly as given.
    #[arg(long, allow_negative_numbers = true, value_parser = latitude)]
    latitude: f64,
    /// Your longitude in decimal degrees. Sent exactly as given.
    #[arg(long, allow_negative_numbers = true, value_parser = longitude)]
    longitude: f64,
}

/// Where the student is; saved coordinates are used when both are left out.
#[derive(Debug, Args)]
struct OwnLocationArgs {
    /// Your latitude in decimal degrees. Omit both to use your saved site.
    #[arg(long, allow_negative_numbers = true, value_parser = latitude, requires = "longitude")]
    latitude: Option<f64>,
    /// Your longitude in decimal degrees.
    #[arg(long, allow_negative_numbers = true, value_parser = longitude, requires = "latitude")]
    longitude: Option<f64>,
}

/// Whose checkpoint session to act on; nobody named means the signed-in student.
#[derive(Debug, Args)]
struct TargetArgs {
    /// UGM usernames. Omit them to use your own account.
    #[arg(value_name = "USER")]
    users: Vec<String>,
    /// Everyone listed in your saved sites (kkn.json).
    #[arg(long, conflicts_with = "users")]
    all: bool,
}

/// A checkpoint for this run; saved sites are used when it is left out.
#[derive(Debug, Args)]
struct SiteArgs {
    /// The number in the checkpoint's QR code. Omit it to use saved sites.
    #[arg(
        long,
        value_name = "NUMBER",
        requires = "latitude",
        requires = "longitude",
        conflicts_with = "all"
    )]
    checkpoint: Option<u64>,
    /// Latitude in decimal degrees. Sent exactly as given.
    #[arg(long, allow_negative_numbers = true, value_parser = latitude, requires = "checkpoint", conflicts_with = "all")]
    latitude: Option<f64>,
    /// Longitude in decimal degrees. Sent exactly as given.
    #[arg(long, allow_negative_numbers = true, value_parser = longitude, requires = "checkpoint", conflicts_with = "all")]
    longitude: Option<f64>,
}

#[derive(Debug, Args)]
struct LoginArgs {
    /// Operator UGM username for OAuth sign-in. Omit it to use the signed-in account.
    #[arg(long)]
    username: Option<String>,
    /// Read the UGM password from stdin instead of prompting.
    #[arg(long)]
    password_stdin: bool,
}

/// What a write sent, or would send in a dry run.
#[derive(Serialize)]
struct WriteReport<'a> {
    operation: &'static str,
    target: String,
    dry_run: bool,
    changes: &'a [Change],
}

#[derive(Serialize)]
struct AttendReport {
    dry_run: bool,
    location: Coordinates,
    recorded: Vec<AttendedActivity>,
    already_attended: Vec<AttendedActivity>,
}

/// What `kkn attend` would send.
#[derive(Serialize)]
struct AttendDryRun {
    dry_run: bool,
    location: Coordinates,
    requested: Vec<AttendedActivity>,
    already_attended: Vec<AttendedActivity>,
}

/// An activity without its status, which was read before attendance was sent.
#[derive(Serialize)]
struct AttendedActivity {
    r#ref: ActivityRef,
    title: String,
}

#[derive(Serialize)]
struct CheckpointStatus {
    username: String,
    /// `checked_in` or `not_checked_in`.
    status: &'static str,
    session: Option<ActiveSession>,
}

#[derive(Serialize)]
struct CheckInReport {
    dry_run: bool,
    results: Vec<CheckInEntry>,
}

pub fn run(kkn: Kkn, json: bool) -> Result<(), Error> {
    match kkn.command {
        KknCommand::Logbook => {
            let logbook = kkn::logbook(&mut Web::open()?)?;
            print(&logbook, "web", json, format_logbook)
        }
        KknCommand::Hours => {
            let hours = kkn::logbook(&mut Web::open()?)?.hours();
            print(&hours, "web", json, format_hours)
        }
        KknCommand::Members { target } => {
            let members = kkn::members(&mut Web::open()?, target)?;
            print(&members, "web", json, |members| format_members(members))
        }
        KknCommand::Report { format } => {
            let mut web = Web::open()?;
            let logbook = kkn::logbook(&mut web)?;
            let (name, content) = match format {
                ReportFormat::Html => {
                    let student = profile::whoami(&mut web)?.name;
                    ("html", report::html(&logbook, &student, kkn::now()))
                }
                ReportFormat::Ics => ("ics", report::ics(&logbook, kkn::now())),
            };
            if json {
                output::print_json(&output::envelope(
                    serde_json::json!({"format": name, "content": content}),
                    "web",
                    Vec::new(),
                ))
            } else {
                output::print_text(content)
            }
        }
        KknCommand::Entry { command } => run_entry(command, json),
        KknCommand::Activity { command } => run_activity(command, json),
        KknCommand::Attend {
            selection,
            location,
            write,
        } => run_attend(selection, &location, &write, json),
        KknCommand::Status { targets, login } => run_status(&targets, &login, json),
        KknCommand::CheckIn {
            targets,
            site,
            login,
            write,
        } => run_check_in(&targets, &site, &login, &write, json),
    }
}

fn run_entry(command: EntryCommand, json: bool) -> Result<(), Error> {
    let (operation, target, input, write) = match command {
        EntryCommand::Add {
            program,
            title,
            date,
            location,
            members,
            write,
        } => (
            "add_entry",
            EntryTarget::New(program),
            EntryInput {
                title: Some(title),
                date: Some(date),
                location: Some(location.into()),
                members: (!members.is_empty()).then_some(members),
            },
            write,
        ),
        EntryCommand::Edit {
            entry,
            fields,
            write,
        } => (
            "edit_entry",
            EntryTarget::Existing(entry),
            EntryInput {
                title: fields.title,
                date: fields.date,
                location: fields
                    .latitude
                    .zip(fields.longitude)
                    .map(|(latitude, longitude)| Coordinates {
                        latitude,
                        longitude,
                    }),
                members: fields.members,
            },
            write,
        ),
    };
    run_draft(
        operation,
        &target.to_string(),
        &input.changes(),
        &write,
        json,
        |web| kkn::draft_entry(web, target, &input),
    )
}

fn run_activity(command: ActivityCommand, json: bool) -> Result<(), Error> {
    let (operation, target, input, write) = match command {
        ActivityCommand::Add {
            entry,
            title,
            starts_at,
            duration,
            audience,
            participants,
            budget,
            description,
            result,
            write,
        } => (
            "add_activity",
            ActivityTarget::New(entry),
            ActivityInput {
                title: Some(title),
                starts_at: Some(starts_at),
                duration_minutes: Some(duration),
                audience: Some(audience),
                participants: Some(participants),
                budget: Some(budget),
                description: Some(description),
                result: Some(result),
            },
            write,
        ),
        ActivityCommand::Edit {
            activity,
            fields,
            write,
        } => (
            "edit_activity",
            activity,
            ActivityInput {
                title: fields.title,
                starts_at: fields.starts_at,
                duration_minutes: fields.duration,
                audience: fields.audience,
                participants: fields.participants,
                budget: fields.budget,
                description: fields.description,
                result: fields.result,
            },
            write,
        ),
    };
    run_draft(
        operation,
        &target.to_string(),
        &input.changes(),
        &write,
        json,
        |web| kkn::draft_activity(web, target, &input),
    )
}

/// Dry-run, or fill in the form, confirm it, and send it.
fn run_draft(
    operation: &'static str,
    target: &str,
    requested: &[Change],
    write: &WriteArgs,
    json: bool,
    draft: impl FnOnce(&mut Web) -> Result<Draft, simaster::Error>,
) -> Result<(), Error> {
    write.check(json)?;
    let report = |dry_run, changes| WriteReport {
        operation,
        target: target.to_owned(),
        dry_run,
        changes,
    };
    if write.dry_run {
        return print_local(&report(true, requested), json, Vec::new(), format_write);
    }
    let mut web = Web::open()?;
    let draft = draft(&mut web)?;
    let report = report(false, draft.changes());
    write.confirm(&format_changes(&report))?;
    kkn::submit(&mut web, &draft)?;
    print(&report, "web", json, format_write)
}

fn run_attend(
    selection: SelectionArgs,
    location: &OwnLocationArgs,
    write: &WriteArgs,
    json: bool,
) -> Result<(), Error> {
    write.check(json)?;
    let location = location.resolve()?;
    let selection = if selection.due {
        Selection::Due
    } else if selection.today {
        Selection::Today
    } else {
        Selection::Refs(selection.activities)
    };
    let mut web = Web::open()?;
    let logbook = kkn::logbook(&mut web)?;
    let selected = kkn::select(&logbook, &selection, kkn::now())?;
    let unscheduled = refs(&selected.unscheduled);
    let mut warnings = Vec::new();
    if !unscheduled.is_empty() {
        warnings.push(format!(
            "skipped activities without a readable start time: {}",
            unscheduled.join(", ")
        ));
    }
    if write.dry_run {
        let mut summary = format!("Dry run: would record attendance at {location}:\n");
        format_activities(&mut summary, &selected.unattended);
        if selected.unattended.is_empty() {
            summary = "Dry run: no activities need attendance.\n".to_owned();
        }
        let report = AttendDryRun {
            dry_run: true,
            location,
            requested: attended(selected.unattended),
            already_attended: attended(selected.already_attended),
        };
        return print_with_warnings(&report, "web", json, warnings, |_| summary);
    }
    if !selected.unattended.is_empty() {
        let mut summary = format!("Record attendance at {location}:\n");
        format_activities(&mut summary, &selected.unattended);
        write.confirm(&summary)?;
    }
    let mut recorded = Vec::new();
    let mut rejected = Vec::new();
    for activity in selected.unattended {
        match kkn::attend(&mut web, &activity, location) {
            Ok(()) => recorded.push(activity),
            // One refused activity must not hold back the others.
            Err(simaster::Error::Rejected(reason)) => {
                rejected.push(format!("{} ({reason})", activity.r#ref));
            }
            Err(source) => {
                return Err(Error::Attendance {
                    source,
                    rejected,
                    recorded: refs(&recorded),
                    unscheduled,
                });
            }
        }
    }
    if !rejected.is_empty() {
        return Err(Error::Attendance {
            source: simaster::Error::Rejected(rejected.join(", ")),
            rejected: Vec::new(),
            recorded: refs(&recorded),
            unscheduled,
        });
    }
    let report = AttendReport {
        dry_run: false,
        location,
        recorded: attended(recorded),
        already_attended: attended(selected.already_attended),
    };
    print_with_warnings(&report, "web", json, warnings, format_attend)
}

fn refs(activities: &[Activity]) -> Vec<String> {
    activities
        .iter()
        .map(|activity| activity.r#ref.to_string())
        .collect()
}

fn attended(activities: Vec<Activity>) -> Vec<AttendedActivity> {
    activities
        .into_iter()
        .map(|activity| AttendedActivity {
            r#ref: activity.r#ref,
            title: activity.title,
        })
        .collect()
}

fn run_status(targets: &TargetArgs, login: &LoginArgs, json: bool) -> Result<(), Error> {
    let named = targets.named()?;
    let client = oauth_client()?;
    let operator = login.username()?;
    let service = sign_in(&client, &operator, login.password_stdin)?;
    let statuses = named
        .unwrap_or_else(|| vec![operator])
        .into_iter()
        .map(|username| {
            let session = service.active_session(&username)?;
            Ok(CheckpointStatus {
                username,
                status: if session.is_some() {
                    "checked_in"
                } else {
                    "not_checked_in"
                },
                session,
            })
        })
        .collect::<Result<Vec<_>, simaster::Error>>()?;
    print(&statuses, "vnext", json, |statuses| {
        format_statuses(statuses)
    })
}

fn run_check_in(
    targets: &TargetArgs,
    site: &SiteArgs,
    login: &LoginArgs,
    write: &WriteArgs,
    json: bool,
) -> Result<(), Error> {
    write.check(json)?;
    let named = targets.named()?;
    let operator = login.username()?;
    let targets = site.targets(named.unwrap_or_else(|| vec![operator.clone()]))?;
    if write.dry_run {
        let report = CheckInReport {
            dry_run: true,
            results: targets
                .iter()
                .map(|target| CheckInEntry::new(target, CheckInOutcome::DryRun, None))
                .collect(),
        };
        // The dry run needs no client, but the real check-in would stop here.
        let warnings = oauth_client()
            .err()
            .map(|err| err.message())
            .into_iter()
            .collect();
        return print_local(&report, json, warnings, |_| {
            format!("Dry run. {}", format_targets(&operator, &targets))
        });
    }

    let client = oauth_client()?;
    write.confirm(&format_targets(&operator, &targets))?;
    let service = sign_in(&client, &operator, login.password_stdin)?;
    let batch = service
        .check_in_all(&targets)
        .map_err(|err| Error::CheckIn {
            source: err.source,
            failed: err.failed,
            checked_in: err.checked_in,
            already_checked_in: err.already_checked_in,
        })?;
    let report = CheckInReport {
        dry_run: false,
        results: batch.results,
    };
    print_with_warnings(&report, "vnext", json, batch.warnings, format_check_in)
}

/// Read the student's saved KKN sites.
fn saved_sites() -> Result<LocationsConfig, Error> {
    let path = simaster::config_dir()
        .ok_or(simaster::Error::Storage)?
        .join("kkn.json");
    match fs::read_to_string(&path) {
        Ok(raw) => LocationsConfig::parse_json(&raw)
            .map_err(|err| Error::Config(format!("{}: {err}", path.display()))),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Err(Error::Config(format!(
            "no saved KKN sites; create {}",
            path.display()
        ))),
        Err(err) => Err(err.into()),
    }
}

impl OwnLocationArgs {
    fn resolve(&self) -> Result<Coordinates, Error> {
        if let (Some(latitude), Some(longitude)) = (self.latitude, self.longitude) {
            return Ok(Coordinates {
                latitude,
                longitude,
            });
        }
        let username = Web::open()?.status()?.ok_or(simaster::Error::Required)?;
        let site = saved_sites()?.resolve(&[username])?.remove(0);
        Ok(site.location)
    }
}

impl TargetArgs {
    /// The usernames asked for, or `None` for the signed-in student.
    fn named(&self) -> Result<Option<Vec<String>>, Error> {
        if self.all {
            return Ok(Some(saved_sites()?.usernames()?));
        }
        let mut named = Vec::with_capacity(self.users.len());
        for user in &self.users {
            validate_username(user)?;
            if !named
                .iter()
                .any(|other: &String| other.eq_ignore_ascii_case(user))
            {
                named.push(user.clone());
            }
        }
        Ok((!named.is_empty()).then_some(named))
    }
}

impl SiteArgs {
    /// Send everyone to the given checkpoint, or each to their saved site.
    fn targets(&self, usernames: Vec<String>) -> Result<Vec<CheckInTarget>, Error> {
        let (Some(checkpoint), Some(latitude), Some(longitude)) =
            (self.checkpoint, self.latitude, self.longitude)
        else {
            return Ok(saved_sites()?.resolve(&usernames)?);
        };
        Ok(usernames
            .into_iter()
            .map(|username| CheckInTarget {
                username,
                site: None,
                checkpoint,
                location: Coordinates {
                    latitude,
                    longitude,
                },
            })
            .collect())
    }
}

impl LoginArgs {
    /// The named account, the signed-in or saved one, or one typed at the prompt.
    fn username(&self) -> Result<String, Error> {
        let username = if let Some(username) = &self.username {
            username.clone()
        } else if let Some(username) = Web::open()?.status()? {
            username
        } else if let Some(saved) = SavedPassword::load()? {
            saved.username
        } else if self.password_stdin || !io::stdin().is_terminal() {
            return Err(Error::Config(
                "--username is required when no account is signed in".to_owned(),
            ));
        } else {
            prompt("UGM username: ")?
        };
        validate_username(&username)?;
        Ok(username)
    }
}

/// Read the user's own OAuth client. Secrets stay out of argv and out of errors.
fn oauth_client() -> Result<oauth::Client, Error> {
    let read = |name: &str| {
        env::var(name)
            .ok()
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
            .ok_or_else(|| Error::Config(format!("{name} is not set; see {CLIENT_DOCS}")))
    };
    Ok(oauth::Client {
        id: read("SIMASTER_CLIENT_ID")?,
        secret: read("SIMASTER_CLIENT_SECRET")?,
        redirect_uri: read("SIMASTER_REDIRECT_URI")?,
    })
}

fn sign_in(
    client: &oauth::Client,
    username: &str,
    password_stdin: bool,
) -> Result<Checkpoint, Error> {
    let password = if password_stdin {
        read_password_stdin()?
    } else if let Some(saved) = SavedPassword::load()?.filter(|saved| saved.username == username) {
        let token =
            oauth::sign_in(client, username, &saved.password).map_err(saved_password_error)?;
        return Ok(Checkpoint::new(token)?);
    } else if io::stdin().is_terminal() {
        rpassword::prompt_password("UGM password: ")?
    } else {
        return Err(Error::Config(
            "a terminal is needed for the password (or save it with `simaster auth login --save-password`, or pass --password-stdin)".to_owned(),
        ));
    };
    let token = oauth::sign_in(client, username, &password)?;
    Ok(Checkpoint::new(token)?)
}

impl From<LocationArgs> for Coordinates {
    fn from(args: LocationArgs) -> Self {
        Self {
            latitude: args.latitude,
            longitude: args.longitude,
        }
    }
}

fn latitude(raw: &str) -> Result<f64, String> {
    degrees(raw, 90.0)
}

fn longitude(raw: &str) -> Result<f64, String> {
    degrees(raw, 180.0)
}

fn degrees(raw: &str, limit: f64) -> Result<f64, String> {
    raw.parse()
        .ok()
        .filter(|value: &f64| value.abs() <= limit)
        .ok_or_else(|| format!("expected decimal degrees between -{limit} and {limit}"))
}

fn calendar_date(raw: &str) -> Result<Date, String> {
    Date::strptime("%Y-%m-%d", raw).map_err(|_| "expected a date like 2026-07-02".to_owned())
}

/// Only a plain WIB minute, so a missing time or another offset is never misread.
fn wib_minute(raw: &str) -> Result<DateTime, String> {
    DateTime::strptime("%Y-%m-%dT%H:%M", raw)
        .map_err(|_| "expected a date and time like 2026-07-02T09:00".to_owned())
}

fn own_activity(raw: &str) -> Result<ActivityTarget, String> {
    match raw.parse() {
        Ok(ActivityRef::Own { entry, activity }) => {
            Ok(ActivityTarget::Existing { entry, activity })
        }
        _ => Err("expected an activity ref in your own program, like 1.2.3".to_owned()),
    }
}

fn print<T: Serialize>(
    data: &T,
    source: &'static str,
    json: bool,
    format: impl FnOnce(&T) -> String,
) -> Result<(), Error> {
    print_with_warnings(data, source, json, Vec::new(), format)
}

fn print_with_warnings<T: Serialize>(
    data: &T,
    source: &'static str,
    json: bool,
    warnings: Vec<String>,
    format: impl FnOnce(&T) -> String,
) -> Result<(), Error> {
    if json {
        return output::print_json(&output::envelope(data, source, warnings));
    }
    for warning in warnings {
        eprintln!("warning: {warning}");
    }
    output::print_text(format(data))
}

fn print_local<T: Serialize>(
    data: &T,
    json: bool,
    warnings: Vec<String>,
    format: impl FnOnce(&T) -> String,
) -> Result<(), Error> {
    if json {
        let mut envelope = output::local_envelope(data, "local");
        envelope.meta.warnings = warnings;
        return output::print_json(&envelope);
    }
    for warning in warnings {
        eprintln!("warning: {warning}");
    }
    output::print_text(format(data))
}

fn format_logbook(logbook: &Logbook) -> String {
    if logbook.programs.is_empty() && logbook.assisted.is_empty() {
        return "No KKN programs.\n".to_owned();
    }
    let mut out = String::new();
    for program in &logbook.programs {
        let _ = writeln!(out, "{}  {}", program.r#ref, program.title);
        for entry in &program.entries {
            let date = entry.date.as_deref().unwrap_or("-");
            let _ = writeln!(out, "  {}  {date}  {}", entry.r#ref, entry.title);
            format_activities(&mut out, &entry.activities);
        }
    }
    if !logbook.assisted.is_empty() {
        out.push_str("Assisted\n");
    }
    for entry in &logbook.assisted {
        let date = entry.date.as_deref().unwrap_or("-");
        let _ = writeln!(
            out,
            "  {}  {date}  {} ({})",
            entry.r#ref, entry.title, entry.coordinator
        );
        format_activities(&mut out, &entry.activities);
    }
    out
}

fn format_activities(out: &mut String, activities: &[Activity]) {
    for activity in activities {
        let _ = writeln!(
            out,
            "    {:<7} {:<10} {:<11} {:>7}  {:<15}  {}",
            activity.r#ref.to_string(),
            activity.date.as_deref().unwrap_or("-"),
            activity.time.as_deref().unwrap_or("-"),
            activity
                .duration_minutes
                .map_or_else(|| "-".to_owned(), format_minutes),
            // The table drops the time SIMASTER adds, as in `Sudah Presensi (02/07/2026 08:00)`.
            activity.status.split(" (").next().unwrap_or_default(),
            activity.title
        );
    }
}

fn format_hours(hours: &HoursSummary) -> String {
    let mut out = String::from("PROGRAMS  ATTENDED  DPL APPROVED  UNATTENDED\n");
    let mut row = |name: &str, hours: &Hours| {
        let _ = writeln!(
            out,
            "{name:<9} {:>8}  {:>12}  {:>10}",
            format_minutes(hours.attended_minutes),
            format_minutes(hours.approved_minutes),
            format_minutes(hours.unattended_minutes)
        );
    };
    row("Own", &hours.own);
    row("Assisted", &hours.assisted);
    out
}

fn format_minutes(minutes: u32) -> String {
    format!("{}h{:02}m", minutes / 60, minutes % 60)
}

fn format_members(members: &[Member]) -> String {
    if members.is_empty() {
        return "No groupmates to choose from.\n".to_owned();
    }
    let mut out = String::from("SELECTED  NIM                 NAME\n");
    for member in members {
        let _ = writeln!(
            out,
            "{:<9} {:<19} {} ({})",
            if member.selected { "yes" } else { "-" },
            member.nim,
            member.name,
            member.group
        );
    }
    out
}

fn format_changes(report: &WriteReport<'_>) -> String {
    let action = match report.operation {
        "add_entry" => "add an entry to program",
        "edit_entry" => "edit entry",
        "add_activity" => "add an activity to entry",
        _ => "edit activity",
    };
    let mut out = format!("{action} {}\n", report.target);
    for change in report.changes {
        let _ = match &change.previous {
            Some(previous) if *previous != change.value => {
                writeln!(out, "  {}: {previous} -> {}", change.field, change.value)
            }
            _ => writeln!(out, "  {}: {}", change.field, change.value),
        };
    }
    out
}

fn format_write(report: &WriteReport<'_>) -> String {
    format!(
        "{}{}",
        if report.dry_run {
            "Dry run: would "
        } else {
            "Saved: "
        },
        format_changes(report)
    )
}

fn format_attend(report: &AttendReport) -> String {
    let mut out = String::new();
    for (label, activities) in [
        ("Recorded", &report.recorded),
        ("Already recorded", &report.already_attended),
    ] {
        for activity in activities {
            let _ = writeln!(out, "{label}: {} {}", activity.r#ref, activity.title);
        }
    }
    if out.is_empty() {
        out.push_str("No activities need attendance.\n");
    }
    out
}

fn format_statuses(statuses: &[CheckpointStatus]) -> String {
    let user_width = statuses
        .iter()
        .map(|item| item.username.len())
        .max()
        .unwrap_or(0)
        .max("USERNAME".len());
    let checkpoint_width = statuses
        .iter()
        .filter_map(|item| item.session.as_ref()?.location.as_deref())
        .map(str::len)
        .max()
        .unwrap_or(1)
        .max("CHECKPOINT".len());
    let mut out = format!(
        "{:<user_width$}  {:<14}  {:<checkpoint_width$}  CHECKED IN\n",
        "USERNAME", "STATUS", "CHECKPOINT"
    );
    for item in statuses {
        let state = item.status.replace('_', " ");
        let location = item
            .session
            .as_ref()
            .and_then(|session| session.location.as_deref())
            .unwrap_or("-");
        let checked_in_at = item
            .session
            .as_ref()
            .and_then(|session| session.checked_in_at.as_deref())
            .unwrap_or("-");
        let _ = writeln!(
            out,
            "{:<user_width$}  {:<14}  {:<checkpoint_width$}  {checked_in_at}",
            item.username, state, location
        );
    }
    out
}

fn format_targets(operator: &str, targets: &[CheckInTarget]) -> String {
    let width = targets
        .iter()
        .map(|target| target.username.len())
        .max()
        .unwrap_or(0);
    let mut out = format!("Check in, signed in as {operator}:\n");
    for target in targets {
        let site = target
            .site
            .as_deref()
            .map(|name| format!("  {name}"))
            .unwrap_or_default();
        let _ = writeln!(
            out,
            "  {:<width$}{site}  checkpoint {} at {}",
            target.username, target.checkpoint, target.location
        );
    }
    out
}

fn format_check_in(report: &CheckInReport) -> String {
    let mut out = String::new();
    for entry in &report.results {
        let label = match entry.status {
            CheckInOutcome::CheckedIn => "Checked in",
            CheckInOutcome::AlreadyCheckedIn => "Already checked in",
            CheckInOutcome::DryRun => "Dry run",
        };
        let detail = match &entry.session {
            Some(session) => format!(
                " ({} at {})",
                session.location.as_deref().unwrap_or("-"),
                session.checked_in_at.as_deref().unwrap_or("-")
            ),
            None => format!(" (checkpoint {})", entry.checkpoint),
        };
        let _ = writeln!(out, "{label}: {}{detail}", entry.username);
    }
    out
}
