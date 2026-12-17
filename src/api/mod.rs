//! Read-only academic data adapters for SIMASTER (`schedule`, `grades`,
//! `attendance`, `transcript`, `exams`).
//!
//! - `web`: SIMASTER web session HTML surface (`simaster.ugm.ac.id`), the default
//!   path when a web session cookie is present (`unverified`). Semester-scoped
//!   reads take an optional semester label; `None` means the current semester.
//! - `vnext`: SIMASTER vNext student microservice gateway (`api.simaster.ugm.ac.id`),
//!   `experimental` and `unverified` (`live-tested: no`), used only for `schedule today`
//!   when no web session is active and an official UGM ID Bearer token is stored.

mod vnext;
mod web;

use jiff::{Timestamp, civil::Weekday, tz::Offset};
use serde::{Deserialize, Serialize};

use crate::{
    Error,
    auth::{SessionStore, web::Web},
};

const VNEXT_EXPERIMENTAL_WARNING: &str = "vnext-gateway adapter is experimental and unverified; official-token acceptance is unconfirmed";
const WIB: Offset = Offset::constant(7);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataSource {
    Web,
    VnextGateway,
}

impl DataSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Web => "web",
            Self::VnextGateway => "vnext-gateway",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReadResponse<T> {
    pub data: T,
    pub source: DataSource,
    pub warnings: Vec<String>,
}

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

pub fn schedule_today(
    web_client: &mut Web,
    store: &SessionStore,
) -> Result<ReadResponse<Vec<ScheduleEntry>>, Error> {
    let day = weekday_in_wib(Timestamp::now());
    read(
        web_client,
        store,
        |client| web::fetch_schedule_today_for_day(client, day),
        |token| vnext::fetch_schedule_today(vnext::GATEWAY, token),
    )
}

pub fn schedule_week(
    web_client: &mut Web,
    store: &SessionStore,
    semester: Option<&str>,
) -> Result<ReadResponse<Vec<ScheduleEntry>>, Error> {
    web_only(
        web_client,
        store,
        |client| web::fetch_schedule_week(client, semester),
        "schedule week requires a web session; vnext-gateway contract is not established",
    )
}

pub fn grades_list(
    web_client: &mut Web,
    store: &SessionStore,
    semester: Option<&str>,
) -> Result<ReadResponse<Vec<GradeEntry>>, Error> {
    web_only(
        web_client,
        store,
        |client| web::fetch_grades(client, semester),
        "grades list requires a web session; vnext-gateway contract is not established",
    )
}

pub fn grades_summary(
    web_client: &mut Web,
    store: &SessionStore,
    semester: Option<&str>,
) -> Result<ReadResponse<GradeSummary>, Error> {
    web_only(
        web_client,
        store,
        |client| web::fetch_grade_summary(client, semester),
        "grades summary requires a web session; vnext-gateway contract is not established",
    )
}

pub fn attendance_summary(
    web_client: &mut Web,
    store: &SessionStore,
    semester: Option<&str>,
) -> Result<ReadResponse<Vec<AttendanceEntry>>, Error> {
    web_only(
        web_client,
        store,
        |client| web::fetch_attendance(client, semester),
        "attendance summary requires a web session; vnext-gateway contract is not established",
    )
}

pub fn attendance_show(
    web_client: &mut Web,
    store: &SessionStore,
    course_code: &str,
    semester: Option<&str>,
) -> Result<ReadResponse<AttendanceDetail>, Error> {
    web_only(
        web_client,
        store,
        |client| web::fetch_attendance_detail(client, course_code, semester),
        "attendance show requires a web session; vnext-gateway contract is not established",
    )
}

pub fn transcript_show(
    web_client: &mut Web,
    store: &SessionStore,
) -> Result<ReadResponse<Transcript>, Error> {
    web_only(
        web_client,
        store,
        web::fetch_transcript,
        "transcript show requires a web session; vnext-gateway contract is not established",
    )
}

pub fn exams_list(
    web_client: &mut Web,
    store: &SessionStore,
    semester: Option<&str>,
) -> Result<ReadResponse<Vec<ExamEntry>>, Error> {
    web_only(
        web_client,
        store,
        |client| web::fetch_exams(client, semester),
        "exams list requires a web session; vnext-gateway contract is not established",
    )
}

/// Read from the web session; with only an official token, fail as not implemented.
fn web_only<T>(
    web_client: &mut Web,
    store: &SessionStore,
    from_web: impl FnOnce(&mut Web) -> Result<T, Error>,
    vnext_missing: &'static str,
) -> Result<ReadResponse<T>, Error> {
    read(web_client, store, from_web, |_| {
        Err(Error::NotImplemented(vnext_missing))
    })
}

fn read<T>(
    web_client: &mut Web,
    store: &SessionStore,
    from_web: impl FnOnce(&mut Web) -> Result<T, Error>,
    from_vnext: impl FnOnce(&str) -> Result<T, Error>,
) -> Result<ReadResponse<T>, Error> {
    if web_client.has_session()? {
        return Ok(ReadResponse {
            data: from_web(web_client)?,
            source: DataSource::Web,
            warnings: Vec::new(),
        });
    }
    let token = store.access_token()?;
    Ok(ReadResponse {
        data: from_vnext(&token)?,
        source: DataSource::VnextGateway,
        warnings: vec![VNEXT_EXPERIMENTAL_WARNING.to_owned()],
    })
}

fn weekday_in_wib(now: Timestamp) -> &'static str {
    match WIB.to_datetime(now).weekday() {
        Weekday::Monday => "Monday",
        Weekday::Tuesday => "Tuesday",
        Weekday::Wednesday => "Wednesday",
        Weekday::Thursday => "Thursday",
        Weekday::Friday => "Friday",
        Weekday::Saturday => "Saturday",
        Weekday::Sunday => "Sunday",
    }
}

#[cfg(test)]
mod tests;
