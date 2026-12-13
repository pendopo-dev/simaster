//! SIMASTER web session HTML read adapter (`simaster.ugm.ac.id`).
//!
//! Provenance: HAR captures 2026-11-11 recorded in issue #52 (`docs/openapi/simaster-web/`).
//! Status: `unverified`, `live-tested: no` for HTML table extraction.
//!
//! Surfaces:
//! - Schedule: `GET /akademik/mhs_krs/view` (`Cookie: simaster-ugm_sess=<cookie>`)
//! - Grades: `GET /akademik/mhs_khs/view` (`Cookie: simaster-ugm_sess=<cookie>`)
//! - Attendance: `GET /akademik/mhs_kehadiran/view` (`Cookie: simaster-ugm_sess=<cookie>`)

use std::time::Duration;

use reqwest::{
    blocking::Client as HttpClient,
    header::{ACCEPT, COOKIE, LOCATION},
    redirect::Policy,
};
use scraper::{Html, Selector};

use crate::{
    api::{AttendanceEntry, GradeEntry, ScheduleEntry},
    auth,
};

pub const PORTAL: &str = "https://simaster.ugm.ac.id";
const SCHEDULE_PATH: &str = "/akademik/mhs_krs/view";
const GRADES_PATH: &str = "/akademik/mhs_khs/view";
const ATTENDANCE_PATH: &str = "/akademik/mhs_kehadiran/view";
const SESSION_COOKIE_NAME: &str = "simaster-ugm_sess";
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(15);

/// Fetch weekly schedule from the SIMASTER web portal.
pub fn fetch_schedule_week(
    origin: &str,
    session_cookie: &str,
) -> Result<Vec<ScheduleEntry>, auth::Error> {
    fetch_schedule_week_with_timeout(origin, session_cookie, DEFAULT_TIMEOUT)
}

/// Fetch weekly schedule with an explicit timeout (used by tests).
pub fn fetch_schedule_week_with_timeout(
    origin: &str,
    session_cookie: &str,
    timeout: Duration,
) -> Result<Vec<ScheduleEntry>, auth::Error> {
    let html = fetch_html(origin, SCHEDULE_PATH, session_cookie, timeout)?;
    parse_schedule_html(&html)
}

/// Fetch schedule entries matching `weekday` (case-insensitive English or Indonesian day name).
pub fn fetch_schedule_today_for_day(
    origin: &str,
    session_cookie: &str,
    weekday: &str,
) -> Result<Vec<ScheduleEntry>, auth::Error> {
    let entries = fetch_schedule_week(origin, session_cookie)?;
    let target = normalize_day(weekday);
    Ok(entries
        .into_iter()
        .filter(|entry| normalize_day(&entry.day) == target)
        .collect())
}

/// Fetch course grades from the SIMASTER web portal.
pub fn fetch_grades(origin: &str, session_cookie: &str) -> Result<Vec<GradeEntry>, auth::Error> {
    fetch_grades_with_timeout(origin, session_cookie, DEFAULT_TIMEOUT)
}

/// Fetch course grades with an explicit timeout (used by tests).
pub fn fetch_grades_with_timeout(
    origin: &str,
    session_cookie: &str,
    timeout: Duration,
) -> Result<Vec<GradeEntry>, auth::Error> {
    let html = fetch_html(origin, GRADES_PATH, session_cookie, timeout)?;
    parse_grades_html(&html)
}

/// Fetch attendance summary from the SIMASTER web portal.
pub fn fetch_attendance(
    origin: &str,
    session_cookie: &str,
) -> Result<Vec<AttendanceEntry>, auth::Error> {
    fetch_attendance_with_timeout(origin, session_cookie, DEFAULT_TIMEOUT)
}

/// Fetch attendance summary with an explicit timeout (used by tests).
pub fn fetch_attendance_with_timeout(
    origin: &str,
    session_cookie: &str,
    timeout: Duration,
) -> Result<Vec<AttendanceEntry>, auth::Error> {
    let html = fetch_html(origin, ATTENDANCE_PATH, session_cookie, timeout)?;
    parse_attendance_html(&html)
}

fn fetch_html(
    origin: &str,
    path: &str,
    session_cookie: &str,
    timeout: Duration,
) -> Result<String, auth::Error> {
    let http = HttpClient::builder()
        .use_native_tls()
        .redirect(Policy::none())
        .timeout(timeout)
        .build()
        .map_err(|_| auth::Error::Network)?;
    let url = format!("{}{path}", origin.trim_end_matches('/'));
    let cookie_header = format!("{SESSION_COOKIE_NAME}={session_cookie}");
    let response = http
        .get(&url)
        .header(COOKIE, cookie_header)
        .header(ACCEPT, "text/html")
        .send()
        .map_err(|_| auth::Error::Network)?;

    match response.status().as_u16() {
        200 => {
            let body = response.text().map_err(|_| auth::Error::Network)?;
            if looks_like_login_page(&body) {
                return Err(auth::Error::Expired);
            }
            Ok(body)
        }
        301..=303 => {
            let location = response
                .headers()
                .get(LOCATION)
                .and_then(|value| value.to_str().ok())
                .unwrap_or_default();
            if location.contains("login") || location.contains("signin") || location.contains("cas")
            {
                Err(auth::Error::Expired)
            } else {
                Err(auth::Error::Upstream(
                    "unexpected redirect from SIMASTER web",
                ))
            }
        }
        401 => Err(auth::Error::Expired),
        403 => Err(auth::Error::PermissionDenied),
        429 => Err(auth::Error::RateLimited),
        _ => Err(auth::Error::Upstream("unexpected status from SIMASTER web")),
    }
}

fn looks_like_login_page(html: &str) -> bool {
    let lower = html.to_ascii_lowercase();
    lower.contains("captchasound_verification")
        || lower.contains("/cas/login")
        || lower.contains("signin_simaster")
}

/// Parse schedule rows from a SIMASTER KRS HTML table.
pub fn parse_schedule_html(html: &str) -> Result<Vec<ScheduleEntry>, auth::Error> {
    let rows = extract_table_rows(html, 7)?;
    let mut entries = Vec::with_capacity(rows.len());
    for cells in rows {
        if cells.iter().any(|c| c.is_empty()) {
            return Err(auth::Error::Upstream(
                "incomplete schedule row in SIMASTER web HTML",
            ));
        }
        entries.push(ScheduleEntry {
            course_code: cells[0].clone(),
            course_name: cells[1].clone(),
            class: cells[2].clone(),
            day: cells[3].clone(),
            time: cells[4].clone(),
            room: cells[5].clone(),
            lecturer: cells[6].clone(),
        });
    }
    Ok(entries)
}

/// Parse grade rows from a SIMASTER KHS HTML table.
pub fn parse_grades_html(html: &str) -> Result<Vec<GradeEntry>, auth::Error> {
    let rows = extract_table_rows(html, 6)?;
    let mut entries = Vec::with_capacity(rows.len());
    for cells in rows {
        if cells.iter().any(|c| c.is_empty()) {
            return Err(auth::Error::Upstream(
                "incomplete grade row in SIMASTER web HTML",
            ));
        }
        let credits: u8 = cells[3]
            .parse()
            .map_err(|_| auth::Error::Upstream("invalid credits in SIMASTER web HTML"))?;
        let grade_point: f64 = cells[5]
            .parse()
            .map_err(|_| auth::Error::Upstream("invalid grade point in SIMASTER web HTML"))?;
        entries.push(GradeEntry {
            semester: cells[0].clone(),
            course_code: cells[1].clone(),
            course_name: cells[2].clone(),
            credits,
            grade: cells[4].clone(),
            grade_point,
        });
    }
    Ok(entries)
}

/// Parse attendance summary rows from a SIMASTER attendance HTML table.
pub fn parse_attendance_html(html: &str) -> Result<Vec<AttendanceEntry>, auth::Error> {
    let rows = extract_table_rows(html, 5)?;
    let mut entries = Vec::with_capacity(rows.len());
    for cells in rows {
        if cells.iter().any(|c| c.is_empty()) {
            return Err(auth::Error::Upstream(
                "incomplete attendance row in SIMASTER web HTML",
            ));
        }
        let attended: u32 = cells[2]
            .parse()
            .map_err(|_| auth::Error::Upstream("invalid attended count in SIMASTER web HTML"))?;
        let total: u32 = cells[3]
            .parse()
            .map_err(|_| auth::Error::Upstream("invalid total count in SIMASTER web HTML"))?;
        let percentage: f64 = cells[4]
            .trim_end_matches('%')
            .trim()
            .parse()
            .map_err(|_| auth::Error::Upstream("invalid percentage in SIMASTER web HTML"))?;
        entries.push(AttendanceEntry {
            course_code: cells[0].clone(),
            course_name: cells[1].clone(),
            attended,
            total,
            percentage,
        });
    }
    Ok(entries)
}

fn extract_table_rows(html: &str, expected_cols: usize) -> Result<Vec<Vec<String>>, auth::Error> {
    let document = Html::parse_document(html);
    let table_sel = Selector::parse("table").expect("valid selector");
    let th_sel = Selector::parse("thead tr th").expect("valid selector");
    let tr_sel = Selector::parse("tbody tr").expect("valid selector");
    let td_sel = Selector::parse("td").expect("valid selector");

    let table = document
        .select(&table_sel)
        .next()
        .ok_or(auth::Error::Upstream(
            "expected data table missing from SIMASTER web HTML",
        ))?;

    let header_count = table.select(&th_sel).count();
    if header_count < expected_cols {
        return Err(auth::Error::Upstream(
            "unexpected table header shape in SIMASTER web HTML",
        ));
    }

    let mut rows = Vec::new();
    for tr in table.select(&tr_sel) {
        let cells: Vec<String> = tr
            .select(&td_sel)
            .map(|td| td.text().collect::<Vec<_>>().join(" ").trim().to_owned())
            .collect();
        if cells.len() != expected_cols {
            return Err(auth::Error::Upstream(
                "unexpected row column count in SIMASTER web HTML",
            ));
        }
        rows.push(cells);
    }
    Ok(rows)
}

fn normalize_day(day: &str) -> &'static str {
    match day.trim().to_ascii_lowercase().as_str() {
        "monday" | "senin" => "monday",
        "tuesday" | "selasa" => "tuesday",
        "wednesday" | "rabu" => "wednesday",
        "thursday" | "kamis" => "thursday",
        "friday" | "jumat" | "jum'at" => "friday",
        "saturday" | "sabtu" => "saturday",
        "sunday" | "minggu" => "sunday",
        _ => "",
    }
}
