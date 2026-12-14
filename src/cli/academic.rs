use std::fmt::Write;

use clap::{Args, Subcommand};
use serde::Serialize;
use simaster_cli::{
    api::{self, AttendanceEntry, GradeEntry, ReadResponse, ScheduleEntry},
    auth::{SessionStore, web::Web},
};

use crate::{cli::READ_EXIT_CODES, error::Error, output};

#[derive(Debug, Args)]
pub struct Schedule {
    #[command(subcommand)]
    command: ScheduleCommand,
}

#[derive(Debug, Subcommand)]
enum ScheduleCommand {
    /// Show today's class schedule.
    #[command(after_help = READ_EXIT_CODES)]
    Today,
    /// Show this week's class schedule.
    #[command(after_help = READ_EXIT_CODES)]
    Week,
}

#[derive(Debug, Args)]
pub struct Grades {
    #[command(subcommand)]
    command: GradesCommand,
}

#[derive(Debug, Subcommand)]
enum GradesCommand {
    /// List recorded course grades.
    #[command(after_help = READ_EXIT_CODES)]
    List,
}

#[derive(Debug, Args)]
pub struct Attendance {
    #[command(subcommand)]
    command: AttendanceCommand,
}

#[derive(Debug, Subcommand)]
enum AttendanceCommand {
    /// Show per-course attendance summary.
    #[command(after_help = READ_EXIT_CODES)]
    Summary,
}

pub fn run_schedule(schedule: &Schedule, json: bool) -> Result<(), Error> {
    let mut web = Web::open()?;
    let store = SessionStore::open()?;
    let response = match schedule.command {
        ScheduleCommand::Today => api::schedule_today(&mut web, &store)?,
        ScheduleCommand::Week => api::schedule_week(&mut web, &store)?,
    };
    print_response(response, json, format_schedule)
}

pub fn run_grades(grades: &Grades, json: bool) -> Result<(), Error> {
    let mut web = Web::open()?;
    let store = SessionStore::open()?;
    let response = match grades.command {
        GradesCommand::List => api::grades_list(&mut web, &store)?,
    };
    print_response(response, json, format_grades)
}

pub fn run_attendance(attendance: &Attendance, json: bool) -> Result<(), Error> {
    let mut web = Web::open()?;
    let store = SessionStore::open()?;
    let response = match attendance.command {
        AttendanceCommand::Summary => api::attendance_summary(&mut web, &store)?,
    };
    print_response(response, json, format_attendance)
}

fn print_response<T: Serialize>(
    response: ReadResponse<Vec<T>>,
    json: bool,
    format: fn(&[T]) -> String,
) -> Result<(), Error> {
    if json {
        output::print_json(&output::envelope(
            response.data,
            response.source.as_str(),
            response.warnings,
        ))
    } else {
        print!("{}", format(&response.data));
        Ok(())
    }
}

fn format_schedule(entries: &[ScheduleEntry]) -> String {
    if entries.is_empty() {
        return "No scheduled classes.\n".to_owned();
    }
    let mut out = String::from("DAY        TIME         CODE    CLASS  ROOM    COURSE\n");
    for entry in entries {
        let _ = writeln!(
            out,
            "{:<10} {:<12} {:<7} {:<6} {:<7} {} ({})",
            entry.day,
            entry.time,
            entry.course_code,
            entry.class,
            entry.room,
            entry.course_name,
            entry.lecturer
        );
    }
    out
}

fn format_grades(entries: &[GradeEntry]) -> String {
    if entries.is_empty() {
        return "No grades recorded.\n".to_owned();
    }
    let mut out = String::from("SEMESTER                 CODE       SKS  GRADE  POINT  COURSE\n");
    for entry in entries {
        let point = entry
            .grade_point
            .map_or_else(|| "-".to_owned(), |value| format!("{value:.2}"));
        let grade = entry.grade.as_deref().unwrap_or("-");
        let _ = writeln!(
            out,
            "{:<24} {:<10} {:<4} {:<6} {:<6} {}",
            entry.semester, entry.course_code, entry.credits, grade, point, entry.course_name
        );
    }
    out
}

fn format_attendance(entries: &[AttendanceEntry]) -> String {
    if entries.is_empty() {
        return "No attendance records.\n".to_owned();
    }
    let mut out = String::from("CODE    ATTENDED  PERCENT  COURSE\n");
    for entry in entries {
        let _ = writeln!(
            out,
            "{:<7} {:>2}/{:<6} {:>5.1}%   {}",
            entry.course_code, entry.attended, entry.total, entry.percentage, entry.course_name
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedule_human_and_json_match_contract() {
        let entries = vec![ScheduleEntry {
            course_code: "CS101".to_owned(),
            course_name: "Algorithms and Data Structures".to_owned(),
            class: "A".to_owned(),
            day: "Monday".to_owned(),
            time: "08:00-09:40".to_owned(),
            room: "S1-201".to_owned(),
            lecturer: "Dr. Mock Lecturer One".to_owned(),
        }];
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
        let entries = vec![
            GradeEntry {
                semester: "Semester Gasal 2024/2025".to_owned(),
                course_code: "MII212501".to_owned(),
                course_name: "Basis Data".to_owned(),
                credits: 3,
                grade: Some("A".to_owned()),
                grade_point: Some(4.0),
            },
            GradeEntry {
                semester: "Semester Gasal 2024/2025".to_owned(),
                course_code: "PACS262702".to_owned(),
                course_name: "Tugas Akhir".to_owned(),
                credits: 6,
                grade: None,
                grade_point: None,
            },
        ];
        let human = format_grades(&entries);
        assert!(human.contains("MII212501"));
        assert!(human.contains("4.00"));
        assert!(human.contains("PACS262702"));

        let envelope = serde_json::to_value(output::envelope(entries, "web", Vec::new())).unwrap();
        assert_eq!(envelope["schema_version"], 1);
        assert_eq!(envelope["data"][0]["grade"], "A");
        assert!(envelope["data"][1]["grade"].is_null());
        assert!(envelope["data"][1]["grade_point"].is_null());
    }

    #[test]
    fn attendance_human_and_json_match_contract() {
        let entries = vec![AttendanceEntry {
            course_code: "CS101".to_owned(),
            course_name: "Algorithms and Data Structures".to_owned(),
            attended: 12,
            total: 14,
            percentage: 85.7,
        }];
        let human = format_attendance(&entries);
        assert!(human.contains("12/14"));
        assert!(human.contains("85.7%"));

        let envelope = serde_json::to_value(output::envelope(entries, "web", Vec::new())).unwrap();
        assert_eq!(envelope["schema_version"], 1);
        assert_eq!(envelope["data"][0]["percentage"], 85.7);
    }
}
