//! Read-only academic data adapter for SIMASTER (`schedule`, `grades`,
//! `attendance`, `transcript`, `exams`).
//!
//! Reads the SIMASTER web session HTML surface (`simaster.ugm.ac.id`,
//! `unverified`). Semester-scoped reads take an optional semester label;
//! `None` means the current semester.

pub(crate) mod web;

use jiff::{Timestamp, tz::Offset};
use serde::{Deserialize, Serialize};

use crate::{Error, auth::web::Web};

pub(crate) const WIB: Offset = Offset::constant(7);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleEntry {
    pub course_code: String,
    pub course_name: String,
    pub class: String,
    pub day: String,
    pub time: String,
    pub room: String,
    pub lecturer: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GradeEntry {
    pub semester: String,
    pub course_code: String,
    pub course_name: String,
    pub credits: u8,
    pub grade: Option<String>,
    pub grade_point: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AttendanceEntry {
    pub course_code: String,
    pub course_name: String,
    pub attended: u32,
    pub total: u32,
    pub percentage: f64,
}

/// Per-meeting attendance for one course, with its summary counts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AttendanceDetail {
    #[serde(flatten)]
    pub summary: AttendanceEntry,
    pub class: String,
    pub meetings: Vec<Meeting>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Meeting {
    pub meeting: u32,
    /// ISO 8601 date (`YYYY-MM-DD`).
    pub date: String,
    /// `HH:MM-HH:MM`.
    pub time: String,
    pub room: String,
    pub status: MeetingStatus,
    pub method: Option<CheckInMethod>,
    /// Check-in time (`HH:MM`) when the student scanned in.
    pub check_in: Option<String>,
    pub note: Option<String>,
}

/// The attendance mark SIMASTER shows for one meeting.
///
/// `Present` and `Excused` (`Ijin`) both count toward the course's attended
/// total; `Removed` (`Dihapus Dosen`) and `NotRecorded` do not. `NotRecorded`
/// covers both an absence and a meeting that did not count toward the course
/// total; the page does not distinguish them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeetingStatus {
    Present,
    Excused,
    Removed,
    NotRecorded,
}

/// How a `Present` mark was recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CheckInMethod {
    Qr,
    Lecturer,
    Admin,
}

/// IPS and IPK as printed under the semester grades (KHS) table.
///
/// Each group is `null` while SIMASTER prints it empty (no published grades).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GradeSummary {
    pub semester: String,
    pub semester_grade_points: Option<f64>,
    pub semester_credits: Option<u32>,
    pub ips: Option<f64>,
    pub cumulative_grade_points: Option<f64>,
    pub cumulative_credits: Option<u32>,
    pub ipk: Option<f64>,
}

/// The provisional transcript (`transkrip sementara`) across all semesters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Transcript {
    /// Credits counted in the IPK.
    pub credits: Option<u32>,
    pub grade_points: Option<f64>,
    pub ipk: Option<f64>,
    pub courses: Vec<TranscriptCourse>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranscriptCourse {
    pub course_code: String,
    pub course_name: String,
    pub credits: u8,
    pub grade: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExamEntry {
    pub course_code: String,
    pub course_name: String,
    pub class: String,
    pub kind: ExamKind,
    /// ISO 8601 date (`YYYY-MM-DD`).
    pub date: String,
    /// `HH:MM-HH:MM`.
    pub time: String,
    pub room: String,
    pub seat: Option<String>,
}

/// Midterm (`UTS`) or final (`UAS`) exam.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExamKind {
    #[serde(rename = "UTS")]
    Midterm,
    #[serde(rename = "UAS")]
    Final,
}

pub fn schedule_today(web_client: &mut Web) -> Result<Vec<ScheduleEntry>, Error> {
    let day = weekday_in_wib(Timestamp::now());
    let mut entries = web::fetch_schedule_today_for_day(web_client, day)?;
    entries.sort_by_key(|entry| entry.time.clone());
    Ok(entries)
}

pub fn schedule_week(
    web_client: &mut Web,
    semester: Option<&str>,
) -> Result<Vec<ScheduleEntry>, Error> {
    let mut entries = web::fetch_schedule_week(web_client, semester)?;
    entries.sort_by_key(|entry| {
        let day = WEEK.iter().position(|day| *day == entry.day);
        (day, entry.time.clone())
    });
    Ok(entries)
}

pub fn grades_list(web_client: &mut Web, semester: Option<&str>) -> Result<Vec<GradeEntry>, Error> {
    web::fetch_grades(web_client, semester)
}

pub fn grades_summary(web_client: &mut Web, semester: Option<&str>) -> Result<GradeSummary, Error> {
    web::fetch_grade_summary(web_client, semester)
}

pub fn attendance_summary(
    web_client: &mut Web,
    semester: Option<&str>,
) -> Result<Vec<AttendanceEntry>, Error> {
    web::fetch_attendance(web_client, semester)
}

pub fn attendance_show(
    web_client: &mut Web,
    course_code: &str,
    semester: Option<&str>,
) -> Result<AttendanceDetail, Error> {
    web::fetch_attendance_detail(web_client, course_code, semester)
}

pub fn transcript_show(web_client: &mut Web) -> Result<Transcript, Error> {
    web::fetch_transcript(web_client)
}

pub fn exams_list(web_client: &mut Web, semester: Option<&str>) -> Result<Vec<ExamEntry>, Error> {
    let mut entries = web::fetch_exams(web_client, semester)?;
    entries.sort_by_key(|entry| (entry.date.clone(), entry.time.clone()));
    Ok(entries)
}

/// Day names as [`ScheduleEntry`] spells them.
const WEEK: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

fn weekday_in_wib(now: Timestamp) -> &'static str {
    let day = WIB.to_datetime(now).weekday();
    WEEK[usize::from(day.to_monday_zero_offset().unsigned_abs())]
}

#[cfg(test)]
mod tests;
