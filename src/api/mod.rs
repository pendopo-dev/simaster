//! Read-only academic data adapters for SIMASTER (`schedule`, `grades`, `attendance`).
//!
//! Two adapters are supported:
//! - [`web`]: SIMASTER web session HTML surface (`simaster.ugm.ac.id`), the default
//!   documented path when a web session cookie is present.
//! - [`vnext`]: SIMASTER vNext student microservice gateway (`api.simaster.ugm.ac.id`),
//!   `experimental` and `unverified` (`live-tested: no`), used only with an official
//!   UGM ID Bearer token when no web session is active. Never uses a mobile-client
//!   auth provider or embedded secret.

pub mod vnext;
pub mod web;

use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::auth::{self, SessionStore, web::Web};

const VNEXT_EXPERIMENTAL_WARNING: &str = "vnext-gateway adapter is experimental and unverified; official-token acceptance is unconfirmed";

/// Upstream surface that satisfied a read operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataSource {
    Web,
    VnextGateway,
}

impl DataSource {
    /// Contract string for `meta.source`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Web => "web",
            Self::VnextGateway => "vnext-gateway",
        }
    }
}

/// Result returned by a read command, including source metadata and warnings.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadResponse<T> {
    pub data: T,
    pub source: DataSource,
    pub warnings: Vec<String>,
}

/// One class session entry returned by `schedule today` or `schedule week`.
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

/// One course grade entry returned by `grades list`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GradeEntry {
    pub semester: String,
    pub course_code: String,
    pub course_name: String,
    pub credits: u8,
    pub grade: String,
    pub grade_point: f64,
}

/// One course attendance summary entry returned by `attendance summary`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AttendanceEntry {
    pub course_code: String,
    pub course_name: String,
    pub attended: u32,
    pub total: u32,
    pub percentage: f64,
}

/// Fetch today's schedule using the active web session or, failing that, an official UGM ID token.
pub fn schedule_today(
    web_client: &Web,
    store: &SessionStore,
) -> Result<ReadResponse<Vec<ScheduleEntry>>, auth::Error> {
    if let Some(cookie) = web_client.session_cookie()? {
        let day = current_weekday_utc();
        let data = web::fetch_schedule_today_for_day(web::PORTAL, &cookie, day)?;
        return Ok(ReadResponse {
            data,
            source: DataSource::Web,
            warnings: Vec::new(),
        });
    }
    let token = store.access_token()?;
    let data = vnext::fetch_schedule_today(vnext::GATEWAY, &token)?;
    Ok(ReadResponse {
        data,
        source: DataSource::VnextGateway,
        warnings: vec![VNEXT_EXPERIMENTAL_WARNING.to_owned()],
    })
}

/// Fetch the weekly schedule using the active web session or an official UGM ID token.
pub fn schedule_week(
    web_client: &Web,
    store: &SessionStore,
) -> Result<ReadResponse<Vec<ScheduleEntry>>, auth::Error> {
    if let Some(cookie) = web_client.session_cookie()? {
        let data = web::fetch_schedule_week(web::PORTAL, &cookie)?;
        return Ok(ReadResponse {
            data,
            source: DataSource::Web,
            warnings: Vec::new(),
        });
    }
    let token = store.access_token()?;
    let data = vnext::fetch_schedule_week(vnext::GATEWAY, &token)?;
    Ok(ReadResponse {
        data,
        source: DataSource::VnextGateway,
        warnings: vec![VNEXT_EXPERIMENTAL_WARNING.to_owned()],
    })
}

/// Fetch course grades using the active web session or an official UGM ID token.
pub fn grades_list(
    web_client: &Web,
    store: &SessionStore,
) -> Result<ReadResponse<Vec<GradeEntry>>, auth::Error> {
    if let Some(cookie) = web_client.session_cookie()? {
        let data = web::fetch_grades(web::PORTAL, &cookie)?;
        return Ok(ReadResponse {
            data,
            source: DataSource::Web,
            warnings: Vec::new(),
        });
    }
    let token = store.access_token()?;
    let data = vnext::fetch_grades(vnext::GATEWAY, &token)?;
    Ok(ReadResponse {
        data,
        source: DataSource::VnextGateway,
        warnings: vec![VNEXT_EXPERIMENTAL_WARNING.to_owned()],
    })
}

/// Fetch attendance summary using the active web session or an official UGM ID token.
pub fn attendance_summary(
    web_client: &Web,
    store: &SessionStore,
) -> Result<ReadResponse<Vec<AttendanceEntry>>, auth::Error> {
    if let Some(cookie) = web_client.session_cookie()? {
        let data = web::fetch_attendance(web::PORTAL, &cookie)?;
        return Ok(ReadResponse {
            data,
            source: DataSource::Web,
            warnings: Vec::new(),
        });
    }
    let token = store.access_token()?;
    let data = vnext::fetch_attendance(vnext::GATEWAY, &token)?;
    Ok(ReadResponse {
        data,
        source: DataSource::VnextGateway,
        warnings: vec![VNEXT_EXPERIMENTAL_WARNING.to_owned()],
    })
}

fn current_weekday_utc() -> &'static str {
    // 1970-01-01 was a Thursday (index 4 when 0 = Sunday).
    let days = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        / 86_400;
    match (days + 4) % 7 {
        0 => "Sunday",
        1 => "Monday",
        2 => "Tuesday",
        3 => "Wednesday",
        4 => "Thursday",
        5 => "Friday",
        _ => "Saturday",
    }
}

#[cfg(test)]
mod tests;
