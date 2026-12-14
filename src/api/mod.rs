//! Read-only academic data adapters for SIMASTER (`schedule`, `grades`, `attendance`).
//!
//! - `web`: SIMASTER web session HTML surface (`simaster.ugm.ac.id`), the default
//!   path when a web session cookie is present (`unverified`).
//! - `vnext`: SIMASTER vNext student microservice gateway (`api.simaster.ugm.ac.id`),
//!   `experimental` and `unverified` (`live-tested: no`), used only for `schedule today`
//!   when no web session is active and an official UGM ID Bearer token is stored.

mod vnext;
mod web;

use chrono::{DateTime, Datelike, FixedOffset, Utc, Weekday};
use serde::{Deserialize, Serialize};

use crate::{
    Error,
    auth::{SessionStore, web::Web},
};

const VNEXT_EXPERIMENTAL_WARNING: &str = "vnext-gateway adapter is experimental and unverified; official-token acceptance is unconfirmed";
const WIB_OFFSET_SECS: i32 = 7 * 3_600;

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
    pub grade: String,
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

pub fn schedule_today(
    web_client: &mut Web,
    store: &SessionStore,
) -> Result<ReadResponse<Vec<ScheduleEntry>>, Error> {
    let day = weekday_in_wib(Utc::now());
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
) -> Result<ReadResponse<Vec<ScheduleEntry>>, Error> {
    read(web_client, store, web::fetch_schedule_week, |_| {
        Err(Error::NotImplemented(
            "schedule week requires a web session; vnext-gateway contract is not established",
        ))
    })
}

pub fn grades_list(
    web_client: &mut Web,
    store: &SessionStore,
) -> Result<ReadResponse<Vec<GradeEntry>>, Error> {
    read(web_client, store, web::fetch_grades, |_| {
        Err(Error::NotImplemented(
            "grades list requires a web session; vnext-gateway contract is not established",
        ))
    })
}

pub fn attendance_summary(
    web_client: &mut Web,
    store: &SessionStore,
) -> Result<ReadResponse<Vec<AttendanceEntry>>, Error> {
    read(web_client, store, web::fetch_attendance, |_| {
        Err(Error::NotImplemented(
            "attendance summary requires a web session; vnext-gateway contract is not established",
        ))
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

fn weekday_in_wib(now: DateTime<Utc>) -> &'static str {
    let wib = FixedOffset::east_opt(WIB_OFFSET_SECS).expect("valid UTC+7 offset");
    match now.with_timezone(&wib).weekday() {
        Weekday::Mon => "Monday",
        Weekday::Tue => "Tuesday",
        Weekday::Wed => "Wednesday",
        Weekday::Thu => "Thursday",
        Weekday::Fri => "Friday",
        Weekday::Sat => "Saturday",
        Weekday::Sun => "Sunday",
    }
}

#[cfg(test)]
mod tests;
