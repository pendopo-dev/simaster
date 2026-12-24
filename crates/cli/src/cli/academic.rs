use std::fmt::Write;

use clap::{Args, Subcommand};
use serde::Serialize;
use simaster::{
    api::{
        self, AttendanceDetail, AttendanceEntry, CheckInMethod, ExamEntry, ExamKind, GradeEntry,
        GradeSummary, MeetingStatus, ScheduleEntry,
    },
    auth::web::Web,
};

use crate::{cli::READ_EXIT_CODES, error::Error, output};

/// The semester to read instead of the current one.
#[derive(Debug, Args)]
struct SemesterArg {
    /// Semester label as shown in SIMASTER, e.g. "Gasal 2024/2025" [default: current].
    #[arg(long, value_name = "LABEL")]
    semester: Option<String>,
}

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
    /// Show the weekly class schedule.
    #[command(after_help = READ_EXIT_CODES)]
    Week(SemesterArg),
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
    List(SemesterArg),
    /// Show the semester (IPS) and cumulative (IPK) grade point averages.
    #[command(after_help = READ_EXIT_CODES)]
    Summary(SemesterArg),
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
    Summary(SemesterArg),
    /// Show per-meeting attendance for one course.
    #[command(after_help = READ_EXIT_CODES)]
    Show {
        /// Course code, e.g. MII212501.
        course_code: String,
        #[command(flatten)]
        semester: SemesterArg,
    },
}

#[derive(Debug, Args)]
pub struct Transcript {
    #[command(subcommand)]
    command: TranscriptCommand,
}

#[derive(Debug, Subcommand)]
enum TranscriptCommand {
    /// Show the provisional transcript across all semesters.
    #[command(after_help = READ_EXIT_CODES)]
    Show,
}

#[derive(Debug, Args)]
pub struct Exams {
    #[command(subcommand)]
    command: ExamsCommand,
}

#[derive(Debug, Subcommand)]
enum ExamsCommand {
    /// List midterm (UTS) and final (UAS) exams.
    #[command(after_help = READ_EXIT_CODES)]
    List(SemesterArg),
}

pub fn run_schedule(schedule: &Schedule, json: bool) -> Result<(), Error> {
    let mut web = Web::open()?;
    let data = match &schedule.command {
        ScheduleCommand::Today => api::schedule_today(&mut web)?,
        ScheduleCommand::Week(arg) => api::schedule_week(&mut web, arg.semester.as_deref())?,
    };
    print_response(data, json, |entries| format_schedule(entries))
}

pub fn run_grades(grades: &Grades, json: bool) -> Result<(), Error> {
    let mut web = Web::open()?;
    match &grades.command {
        GradesCommand::List(arg) => print_response(
            api::grades_list(&mut web, arg.semester.as_deref())?,
            json,
            |entries| format_grades(entries),
        ),
        GradesCommand::Summary(arg) => print_response(
            api::grades_summary(&mut web, arg.semester.as_deref())?,
            json,
            format_grade_summary,
        ),
    }
}

pub fn run_attendance(attendance: &Attendance, json: bool) -> Result<(), Error> {
    let mut web = Web::open()?;
    match &attendance.command {
        AttendanceCommand::Summary(arg) => print_response(
            api::attendance_summary(&mut web, arg.semester.as_deref())?,
            json,
            |entries| format_attendance(entries),
        ),
        AttendanceCommand::Show {
            course_code,
            semester,
        } => print_response(
            api::attendance_show(&mut web, course_code, semester.semester.as_deref())?,
            json,
            format_attendance_detail,
        ),
    }
}

pub fn run_transcript(transcript: &Transcript, json: bool) -> Result<(), Error> {
    let mut web = Web::open()?;
    let data = match transcript.command {
        TranscriptCommand::Show => api::transcript_show(&mut web)?,
    };
    print_response(data, json, format_transcript)
}

pub fn run_exams(exams: &Exams, json: bool) -> Result<(), Error> {
    let mut web = Web::open()?;
    let data = match &exams.command {
        ExamsCommand::List(arg) => api::exams_list(&mut web, arg.semester.as_deref())?,
    };
    print_response(data, json, |entries| format_exams(entries))
}

fn print_response<T: Serialize>(
    data: T,
    json: bool,
    format: impl Fn(&T) -> String,
) -> Result<(), Error> {
    if json {
        output::print_json(&output::envelope(data, "web", Vec::new()))
    } else {
        output::print_text(format(&data))
    }
}

fn format_schedule(entries: &[ScheduleEntry]) -> String {
    if entries.is_empty() {
        return "No scheduled classes.\n".to_owned();
    }
    output::table(
        ["DAY", "TIME", "CODE", "CLASS", "ROOM", "COURSE"],
        entries.iter().map(|entry| {
            [
                entry.day.clone(),
                entry.time.clone(),
                entry.course_code.clone(),
                entry.class.clone(),
                entry.room.clone(),
                format!("{} ({})", entry.course_name, entry.lecturer),
            ]
        }),
    )
}

fn format_grades(entries: &[GradeEntry]) -> String {
    if entries.is_empty() {
        return "No grades recorded.\n".to_owned();
    }
    output::table(
        ["SEMESTER", "CODE", "SKS", "GRADE", "POINT", "COURSE"],
        entries.iter().map(|entry| {
            [
                entry.semester.clone(),
                entry.course_code.clone(),
                entry.credits.to_string(),
                or_dash(entry.grade.as_deref()),
                entry
                    .grade_point
                    .map_or_else(|| "-".to_owned(), |value| format!("{value:.2}")),
                entry.course_name.clone(),
            ]
        }),
    )
}

fn or_dash(value: Option<&str>) -> String {
    value.unwrap_or("-").to_owned()
}

fn format_attendance(entries: &[AttendanceEntry]) -> String {
    if entries.is_empty() {
        return "No attendance records.\n".to_owned();
    }
    output::table(
        ["CODE", "ATTENDED", "PERCENT", "COURSE"],
        entries.iter().map(|entry| {
            [
                entry.course_code.clone(),
                format!("{:>2}/{}", entry.attended, entry.total),
                format!("{:>6}", format!("{:.1}%", entry.percentage)),
                entry.course_name.clone(),
            ]
        }),
    )
}

fn format_grade_summary(summary: &GradeSummary) -> String {
    let score = |value: Option<f64>, points: Option<f64>, credits: Option<u32>| match (
        value, points, credits,
    ) {
        (Some(value), Some(points), Some(credits)) => {
            format!("{value:.2} ({points:.2}/{credits} SKS)")
        }
        _ => "-".to_owned(),
    };
    format!(
        "SEMESTER  {}\nIPS       {}\nIPK       {}\n",
        summary.semester,
        score(
            summary.ips,
            summary.semester_grade_points,
            summary.semester_credits
        ),
        score(
            summary.ipk,
            summary.cumulative_grade_points,
            summary.cumulative_credits
        ),
    )
}

fn format_attendance_detail(detail: &AttendanceDetail) -> String {
    let summary = &detail.summary;
    let mut out = format!(
        "{} {} (class {}): {}/{} meetings, {:.1}%\n",
        summary.course_code,
        summary.course_name,
        detail.class,
        summary.attended,
        summary.total,
        summary.percentage
    );
    out.push_str(&output::table(
        ["NO", "DATE", "TIME", "ROOM", "STATUS", "CHECK-IN", "NOTE"],
        detail.meetings.iter().map(|meeting| {
            let status = match (meeting.status, meeting.method) {
                (MeetingStatus::Present, Some(CheckInMethod::Qr)) => "present (QR)",
                (MeetingStatus::Present, Some(CheckInMethod::Lecturer)) => "present (lec)",
                (MeetingStatus::Present, Some(CheckInMethod::Admin)) => "present (adm)",
                (MeetingStatus::Present, None) => "present",
                (MeetingStatus::Excused, _) => "excused",
                (MeetingStatus::Removed, _) => "removed",
                (MeetingStatus::NotRecorded, _) => "not recorded",
            };
            [
                meeting.meeting.to_string(),
                meeting.date.clone(),
                meeting.time.clone(),
                meeting.room.clone(),
                status.to_owned(),
                or_dash(meeting.check_in.as_deref()),
                meeting.note.clone().unwrap_or_default(),
            ]
        }),
    ));
    out
}

fn format_transcript(transcript: &api::Transcript) -> String {
    let mut out = output::table(
        ["CODE", "SKS", "GRADE", "COURSE"],
        transcript.courses.iter().map(|course| {
            [
                course.course_code.clone(),
                course.credits.to_string(),
                or_dash(course.grade.as_deref()),
                course.course_name.clone(),
            ]
        }),
    );
    match (transcript.ipk, transcript.grade_points, transcript.credits) {
        (Some(ipk), Some(points), Some(credits)) => {
            let _ = writeln!(out, "IPK {ipk:.2} ({points:.2}/{credits} SKS)");
        }
        _ => out.push_str("IPK -\n"),
    }
    out
}

fn format_exams(entries: &[ExamEntry]) -> String {
    if entries.is_empty() {
        return "No scheduled exams.\n".to_owned();
    }
    output::table(
        ["KIND", "DATE", "TIME", "ROOM", "SEAT", "CODE", "COURSE"],
        entries.iter().map(|entry| {
            let kind = match entry.kind {
                ExamKind::Midterm => "UTS",
                ExamKind::Final => "UAS",
            };
            [
                kind.to_owned(),
                entry.date.clone(),
                entry.time.clone(),
                entry.room.clone(),
                or_dash(entry.seat.as_deref()),
                entry.course_code.clone(),
                entry.course_name.clone(),
            ]
        }),
    )
}

#[cfg(test)]
mod tests {
    use simaster::api::{Meeting, TranscriptCourse};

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

    #[test]
    fn grade_summary_human_and_json_match_contract() {
        let summary = GradeSummary {
            semester: "Semester Gasal 2026/2027".to_owned(),
            semester_grade_points: None,
            semester_credits: None,
            ips: None,
            cumulative_grade_points: Some(300.0),
            cumulative_credits: Some(80),
            ipk: Some(3.75),
        };
        let human = format_grade_summary(&summary);
        assert!(human.contains("IPS       -"));
        assert!(human.contains("3.75 (300.00/80 SKS)"));

        let envelope = serde_json::to_value(output::envelope(summary, "web", Vec::new())).unwrap();
        assert!(envelope["data"]["ips"].is_null());
        assert_eq!(envelope["data"]["cumulative_credits"], 80);
        assert_eq!(envelope["data"]["ipk"], 3.75);
    }

    #[test]
    fn attendance_detail_human_and_json_match_contract() {
        let detail = AttendanceDetail {
            summary: AttendanceEntry {
                course_code: "CS101".to_owned(),
                course_name: "Algorithms and Data Structures".to_owned(),
                attended: 1,
                total: 2,
                percentage: 50.0,
            },
            class: "A".to_owned(),
            meetings: vec![
                Meeting {
                    meeting: 1,
                    date: "2024-08-15".to_owned(),
                    time: "14:30-17:00".to_owned(),
                    room: "S1-201".to_owned(),
                    status: MeetingStatus::Present,
                    method: Some(CheckInMethod::Qr),
                    check_in: Some("14:32".to_owned()),
                    note: None,
                },
                Meeting {
                    meeting: 2,
                    date: "2024-08-22".to_owned(),
                    time: "14:30-17:00".to_owned(),
                    room: "S1-201".to_owned(),
                    status: MeetingStatus::NotRecorded,
                    method: None,
                    check_in: None,
                    note: None,
                },
            ],
        };
        let human = format_attendance_detail(&detail);
        assert!(human.contains("1/2 meetings, 50.0%"));
        assert!(human.contains("present (QR)"));
        assert!(human.contains("not recorded"));

        let envelope = serde_json::to_value(output::envelope(detail, "web", Vec::new())).unwrap();
        let data = &envelope["data"];
        assert_eq!(data["course_code"], "CS101");
        assert_eq!(data["attended"], 1);
        assert_eq!(data["class"], "A");
        assert_eq!(data["meetings"][0]["status"], "present");
        assert_eq!(data["meetings"][0]["method"], "qr");
        assert_eq!(data["meetings"][1]["status"], "not_recorded");
        assert!(data["meetings"][1]["method"].is_null());
    }

    #[test]
    fn transcript_and_exams_human_and_json_match_contract() {
        let transcript = api::Transcript {
            credits: Some(80),
            grade_points: Some(300.0),
            ipk: Some(3.75),
            courses: vec![TranscriptCourse {
                course_code: "MII211002".to_owned(),
                course_name: "Logika Informatika".to_owned(),
                credits: 2,
                grade: Some("A/B".to_owned()),
            }],
        };
        let human = format_transcript(&transcript);
        assert!(human.contains("A/B"));
        assert!(human.contains("IPK 3.75 (300.00/80 SKS)"));
        let envelope =
            serde_json::to_value(output::envelope(transcript, "web", Vec::new())).unwrap();
        assert_eq!(envelope["data"]["courses"][0]["grade"], "A/B");
        assert_eq!(envelope["data"]["credits"], 80);

        let exams = vec![ExamEntry {
            course_code: "CS101".to_owned(),
            course_name: "Algorithms and Data Structures".to_owned(),
            class: "A".to_owned(),
            kind: ExamKind::Final,
            date: "2024-12-04".to_owned(),
            time: "07:30-09:30".to_owned(),
            room: "S1-105".to_owned(),
            seat: None,
        }];
        let human = format_exams(&exams);
        assert!(human.contains("UAS"));
        assert!(human.contains("2024-12-04"));
        let envelope = serde_json::to_value(output::envelope(exams, "web", Vec::new())).unwrap();
        assert_eq!(envelope["data"][0]["kind"], "UAS");
        assert!(envelope["data"][0]["seat"].is_null());
    }
}
