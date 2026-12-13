//! SIMASTER vNext student microservice gateway adapter (`api.simaster.ugm.ac.id`).
//!
//! Provenance: secondary evidence from static APK analysis (`docs/SIMASTER-VNEXT-API.md`
//! and issue #40). Status: `unverified`, `live-tested: no`, `experimental`.
//!
//! Surface: `POST /v1/student/micro/services`
//! Auth: `Authorization: Bearer <official UGM ID access token>` + `UGMFWSERVICE: 1`
//! Request JSON: `{"micro": "student", "service": "<service-label>", "query": [], "param": []}`
//!
//! Only read-only student service labels are allowlisted. Staff surfaces and write
//! operations are intentionally excluded, and no mobile-client auth provider or secret
//! is used.

use std::time::Duration;

use reqwest::{
    blocking::Client as HttpClient,
    header::{ACCEPT, CONTENT_TYPE},
    redirect::Policy,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{
    api::{AttendanceEntry, GradeEntry, ScheduleEntry},
    auth,
};

pub const GATEWAY: &str = "https://api.simaster.ugm.ac.id";
const STUDENT_MICRO_PATH: &str = "/v1/student/micro/services";
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(15);

const SERVICE_SCHEDULE_TODAY: &str = "get_jadwal_anda_now_student";
const SERVICE_SCHEDULE_WEEK: &str = "get_jadwal_anda_studi_student";
const SERVICE_GRADES: &str = "get_student_krs_by_niu_semester";
const SERVICE_ATTENDANCE: &str = "get_studi_kehadiran_rekap";

#[derive(Serialize)]
struct VnextRequest<'a> {
    micro: &'static str,
    service: &'a str,
    query: &'static [&'static str],
    param: &'static [&'static str],
}

#[derive(Deserialize)]
struct VnextEnvelope<T> {
    status: u16,
    res: T,
}

#[derive(Deserialize)]
struct VnextScheduleRow {
    kode_mk: String,
    nama_mk: String,
    kelas: String,
    hari: String,
    jam: String,
    ruang: String,
    dosen: String,
}

#[derive(Deserialize)]
struct VnextGradeRow {
    semester: String,
    kode_mk: String,
    nama_mk: String,
    sks: u8,
    nilai: String,
    bobot: f64,
}

#[derive(Deserialize)]
struct VnextAttendanceRow {
    kode_mk: String,
    nama_mk: String,
    hadir: u32,
    total: u32,
    persentase: f64,
}

/// Fetch today's schedule from the vNext student microservice gateway.
pub fn fetch_schedule_today(
    origin: &str,
    access_token: &str,
) -> Result<Vec<ScheduleEntry>, auth::Error> {
    fetch_schedule_with_timeout(
        origin,
        access_token,
        SERVICE_SCHEDULE_TODAY,
        DEFAULT_TIMEOUT,
    )
}

/// Fetch weekly schedule from the vNext student microservice gateway.
pub fn fetch_schedule_week(
    origin: &str,
    access_token: &str,
) -> Result<Vec<ScheduleEntry>, auth::Error> {
    fetch_schedule_with_timeout(origin, access_token, SERVICE_SCHEDULE_WEEK, DEFAULT_TIMEOUT)
}

/// Fetch schedule with an explicit service label and timeout (used by tests).
pub fn fetch_schedule_with_timeout(
    origin: &str,
    access_token: &str,
    service: &str,
    timeout: Duration,
) -> Result<Vec<ScheduleEntry>, auth::Error> {
    let rows: Vec<VnextScheduleRow> = post_student_service(origin, access_token, service, timeout)?;
    rows.into_iter()
        .map(|row| {
            if row.kode_mk.trim().is_empty()
                || row.nama_mk.trim().is_empty()
                || row.hari.trim().is_empty()
                || row.jam.trim().is_empty()
            {
                return Err(auth::Error::Upstream(
                    "incomplete schedule item from SIMASTER vNext",
                ));
            }
            Ok(ScheduleEntry {
                course_code: row.kode_mk,
                course_name: row.nama_mk,
                class: row.kelas,
                day: row.hari,
                time: row.jam,
                room: row.ruang,
                lecturer: row.dosen,
            })
        })
        .collect()
}

/// Fetch grades from the vNext student microservice gateway.
pub fn fetch_grades(origin: &str, access_token: &str) -> Result<Vec<GradeEntry>, auth::Error> {
    fetch_grades_with_timeout(origin, access_token, DEFAULT_TIMEOUT)
}

/// Fetch grades with an explicit timeout (used by tests).
pub fn fetch_grades_with_timeout(
    origin: &str,
    access_token: &str,
    timeout: Duration,
) -> Result<Vec<GradeEntry>, auth::Error> {
    let rows: Vec<VnextGradeRow> =
        post_student_service(origin, access_token, SERVICE_GRADES, timeout)?;
    rows.into_iter()
        .map(|row| {
            if row.semester.trim().is_empty()
                || row.kode_mk.trim().is_empty()
                || row.nama_mk.trim().is_empty()
                || row.nilai.trim().is_empty()
            {
                return Err(auth::Error::Upstream(
                    "incomplete grade item from SIMASTER vNext",
                ));
            }
            Ok(GradeEntry {
                semester: row.semester,
                course_code: row.kode_mk,
                course_name: row.nama_mk,
                credits: row.sks,
                grade: row.nilai,
                grade_point: row.bobot,
            })
        })
        .collect()
}

/// Fetch attendance recap from the vNext student microservice gateway.
pub fn fetch_attendance(
    origin: &str,
    access_token: &str,
) -> Result<Vec<AttendanceEntry>, auth::Error> {
    fetch_attendance_with_timeout(origin, access_token, DEFAULT_TIMEOUT)
}

/// Fetch attendance recap with an explicit timeout (used by tests).
pub fn fetch_attendance_with_timeout(
    origin: &str,
    access_token: &str,
    timeout: Duration,
) -> Result<Vec<AttendanceEntry>, auth::Error> {
    let rows: Vec<VnextAttendanceRow> =
        post_student_service(origin, access_token, SERVICE_ATTENDANCE, timeout)?;
    rows.into_iter()
        .map(|row| {
            if row.kode_mk.trim().is_empty() || row.nama_mk.trim().is_empty() {
                return Err(auth::Error::Upstream(
                    "incomplete attendance item from SIMASTER vNext",
                ));
            }
            Ok(AttendanceEntry {
                course_code: row.kode_mk,
                course_name: row.nama_mk,
                attended: row.hadir,
                total: row.total,
                percentage: row.persentase,
            })
        })
        .collect()
}

fn post_student_service<T: DeserializeOwned>(
    origin: &str,
    access_token: &str,
    service: &str,
    timeout: Duration,
) -> Result<T, auth::Error> {
    let http = HttpClient::builder()
        .redirect(Policy::none())
        .timeout(timeout)
        .build()
        .map_err(|_| auth::Error::Network)?;
    let url = format!("{}{STUDENT_MICRO_PATH}", origin.trim_end_matches('/'));
    let payload = serde_json::to_vec(&VnextRequest {
        micro: "student",
        service,
        query: &[],
        param: &[],
    })
    .map_err(|_| auth::Error::Upstream("failed to encode vNext request"))?;

    let response = http
        .post(&url)
        .bearer_auth(access_token)
        .header("UGMFWSERVICE", "1")
        .header(CONTENT_TYPE, "application/json;charset=UTF-8")
        .header(ACCEPT, "application/json")
        .body(payload)
        .send()
        .map_err(|_| auth::Error::Network)?;

    match response.status().as_u16() {
        200 => {
            let bytes = response.bytes().map_err(|_| auth::Error::Network)?;
            let envelope: VnextEnvelope<T> = serde_json::from_slice(&bytes).map_err(|_| {
                auth::Error::Upstream("unexpected JSON payload from SIMASTER vNext")
            })?;
            if envelope.status != 200 {
                return Err(auth::Error::Upstream(
                    "non-200 envelope status from SIMASTER vNext",
                ));
            }
            Ok(envelope.res)
        }
        401 => Err(auth::Error::Expired),
        403 => Err(auth::Error::PermissionDenied),
        429 => Err(auth::Error::RateLimited),
        _ => Err(auth::Error::Upstream(
            "unexpected status from SIMASTER vNext",
        )),
    }
}
