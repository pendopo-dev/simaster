use clap::{Args, Subcommand};
use simaster_cli::{
    api::{self, AttendanceEntry, GradeEntry, ScheduleEntry},
    auth::{SessionStore, web::Web},
};

use crate::{error::Error, output};

/// Class schedule commands.
#[derive(Debug, Args)]
pub struct Schedule {
    #[command(subcommand)]
    command: ScheduleCommand,
}

#[derive(Debug, Subcommand)]
enum ScheduleCommand {
    /// Show today's class schedule.
    #[command(after_help = "Example: simaster schedule today --json\n\
        Related: simaster schedule week, simaster auth login\n\
        Exit codes: 1 local IO, 3 authentication required or expired, 4 network or rate limit, 5 upstream response, 6 permission denied.")]
    Today,
    /// Show this week's class schedule.
    #[command(after_help = "Example: simaster schedule week --json\n\
        Related: simaster schedule today, simaster auth login\n\
        Exit codes: 1 local IO, 3 authentication required or expired, 4 network or rate limit, 5 upstream response, 6 permission denied.")]
    Week,
}

/// Course grade commands.
#[derive(Debug, Args)]
pub struct Grades {
    #[command(subcommand)]
    command: GradesCommand,
}

#[derive(Debug, Subcommand)]
enum GradesCommand {
    /// List recorded course grades.
    #[command(after_help = "Example: simaster grades list --json\n\
        Related: simaster attendance summary, simaster auth login\n\
        Exit codes: 1 local IO, 3 authentication required or expired, 4 network or rate limit, 5 upstream response, 6 permission denied.")]
    List,
}

/// Attendance commands.
#[derive(Debug, Args)]
pub struct Attendance {
    #[command(subcommand)]
    command: AttendanceCommand,
}

#[derive(Debug, Subcommand)]
enum AttendanceCommand {
    /// Show per-course attendance summary.
    #[command(after_help = "Example: simaster attendance summary --json\n\
        Related: simaster schedule week, simaster auth login\n\
        Exit codes: 1 local IO, 3 authentication required or expired, 4 network or rate limit, 5 upstream response, 6 permission denied.")]
    Summary,
}

/// Run a `schedule` subcommand.
pub fn run_schedule(schedule: Schedule, json: bool) -> Result<(), Error> {
    let web = Web::open()?;
    let store = SessionStore::open()?;
    let response = match schedule.command {
        ScheduleCommand::Today => api::schedule_today(&web, &store)?,
        ScheduleCommand::Week => api::schedule_week(&web, &store)?,
    };
    if json {
        output::print_json(&output::envelope(
            response.data,
            response.source.as_str(),
            response.warnings,
        ))
    } else {
        print!("{}", format_schedule(&response.data));
        Ok(())
    }
}

/// Run a `grades` subcommand.
pub fn run_grades(grades: Grades, json: bool) -> Result<(), Error> {
    let web = Web::open()?;
    let store = SessionStore::open()?;
    let response = match grades.command {
        GradesCommand::List => api::grades_list(&web, &store)?,
    };
    if json {
        output::print_json(&output::envelope(
            response.data,
            response.source.as_str(),
            response.warnings,
        ))
    } else {
        print!("{}", format_grades(&response.data));
        Ok(())
    }
}

/// Run an `attendance` subcommand.
pub fn run_attendance(attendance: Attendance, json: bool) -> Result<(), Error> {
    let web = Web::open()?;
    let store = SessionStore::open()?;
    let response = match attendance.command {
        AttendanceCommand::Summary => api::attendance_summary(&web, &store)?,
    };
    if json {
        output::print_json(&output::envelope(
            response.data,
            response.source.as_str(),
            response.warnings,
        ))
    } else {
        print!("{}", format_attendance(&response.data));
        Ok(())
    }
}

fn format_schedule(entries: &[ScheduleEntry]) -> String {
    if entries.is_empty() {
        return "No scheduled classes.\n".to_owned();
    }
    let mut out = String::from("DAY        TIME         CODE    CLASS  ROOM    COURSE\n");
    for entry in entries {
        out.push_str(&format!(
            "{:<10} {:<12} {:<7} {:<6} {:<7} {} ({})\n",
            entry.day,
            entry.time,
            entry.course_code,
            entry.class,
            entry.room,
            entry.course_name,
            entry.lecturer
        ));
    }
    out
}

fn format_grades(entries: &[GradeEntry]) -> String {
    if entries.is_empty() {
        return "No grades recorded.\n".to_owned();
    }
    let mut out = String::from("SEMESTER          CODE    SKS  GRADE  POINT  COURSE\n");
    for entry in entries {
        out.push_str(&format!(
            "{:<17} {:<7} {:<4} {:<6} {:<6.2} {}\n",
            entry.semester,
            entry.course_code,
            entry.credits,
            entry.grade,
            entry.grade_point,
            entry.course_name
        ));
    }
    out
}

fn format_attendance(entries: &[AttendanceEntry]) -> String {
    if entries.is_empty() {
        return "No attendance records.\n".to_owned();
    }
    let mut out = String::from("CODE    ATTENDED  PERCENT  COURSE\n");
    for entry in entries {
        out.push_str(&format!(
            "{:<7} {:>2}/{:<6} {:>5.1}%   {}\n",
            entry.course_code, entry.attended, entry.total, entry.percentage, entry.course_name
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use simaster_cli::api::web;

    #[test]
    fn schedule_human_and_json_match_contract() {
        let html = include_str!("../../tests/fixtures/mock-web-schedule.html");
        let entries = web::parse_schedule_html(html).unwrap();
        let human = format_schedule(&entries);
        assert!(human.contains("CS101"));
        assert!(human.contains("Algorithms and Data Structures"));
        assert!(human.contains("Monday"));

        let envelope = serde_json::to_value(output::envelope(entries, "web", Vec::new())).unwrap();
        assert_eq!(envelope["schema_version"], 1);
        assert_eq!(envelope["meta"]["source"], "web");
        assert_eq!(envelope["data"][0]["course_code"], "CS101");
        assert!(
            envelope["meta"]["fetched_at"]
                .as_str()
                .unwrap()
                .ends_with('Z')
        );
    }

    #[test]
    fn grades_human_and_json_match_contract() {
        let html = include_str!("../../tests/fixtures/mock-web-grades.html");
        let entries = web::parse_grades_html(html).unwrap();
        let human = format_grades(&entries);
        assert!(human.contains("CS101"));
        assert!(human.contains("4.00"));

        let envelope = serde_json::to_value(output::envelope(entries, "web", Vec::new())).unwrap();
        assert_eq!(envelope["schema_version"], 1);
        assert_eq!(envelope["data"][0]["grade"], "A");
    }

    #[test]
    fn attendance_human_and_json_match_contract() {
        let html = include_str!("../../tests/fixtures/mock-web-attendance.html");
        let entries = web::parse_attendance_html(html).unwrap();
        let human = format_attendance(&entries);
        assert!(human.contains("12/14"));
        assert!(human.contains("85.7%"));

        let envelope = serde_json::to_value(output::envelope(entries, "web", Vec::new())).unwrap();
        assert_eq!(envelope["schema_version"], 1);
        assert_eq!(envelope["data"][1]["percentage"], 100.0);
    }
}
