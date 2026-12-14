//! SIMASTER vNext student microservice gateway adapter (`api.simaster.ugm.ac.id`).
//!
//! Provenance: secondary evidence from static APK analysis (`docs/SIMASTER-VNEXT-API.md`,
//! `docs/openapi/simaster-vnext/paths/v1--student--micro--services-post.yaml`, issue #40).
//! Status: `unverified`, `live-tested: no`, `experimental`.
//!
//! Only `get_jadwal_anda_now_student` is wired here because it is the sole student read
//! service documented with empty params in the catalog. Staff surfaces and writes are
//! excluded, and no mobile-client auth provider or embedded secret is used.

use std::time::Duration;

use reqwest::{
    blocking::Client as HttpClient,
    header::{ACCEPT, CONTENT_TYPE},
    redirect::Policy,
};
use serde::{Deserialize, Serialize};

use crate::{Error, api::ScheduleEntry};

pub(super) const GATEWAY: &str = "https://api.simaster.ugm.ac.id";
const STUDENT_MICRO_PATH: &str = "/v1/student/micro/services";
const SERVICE_SCHEDULE_TODAY: &str = "get_jadwal_anda_now_student";

#[derive(Serialize)]
struct VnextRequest {
    micro: &'static str,
    service: &'static str,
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

pub(super) fn fetch_schedule_today(
    origin: &str,
    access_token: &str,
) -> Result<Vec<ScheduleEntry>, Error> {
    let http = HttpClient::builder()
        .redirect(Policy::none())
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|_| Error::Network)?;
    let url = format!("{}{STUDENT_MICRO_PATH}", origin.trim_end_matches('/'));
    let payload = serde_json::to_vec(&VnextRequest {
        micro: "student",
        service: SERVICE_SCHEDULE_TODAY,
        query: &[],
        param: &[],
    })
    .map_err(|_| Error::Upstream("failed to encode vNext request"))?;

    let response = http
        .post(&url)
        .bearer_auth(access_token)
        .header("UGMFWSERVICE", "1")
        .header(CONTENT_TYPE, "application/json;charset=UTF-8")
        .header(ACCEPT, "application/json")
        .body(payload)
        .send()
        .map_err(|_| Error::Network)?;

    let rows: Vec<VnextScheduleRow> = match response.status().as_u16() {
        200 => {
            let bytes = response.bytes().map_err(|_| Error::Network)?;
            let envelope: VnextEnvelope<Vec<VnextScheduleRow>> = serde_json::from_slice(&bytes)
                .map_err(|_| Error::Upstream("unexpected JSON payload from SIMASTER vNext"))?;
            if envelope.status != 200 {
                return Err(Error::Upstream(
                    "non-200 envelope status from SIMASTER vNext",
                ));
            }
            envelope.res
        }
        status => {
            return Err(crate::from_http_status(
                status,
                "unexpected status from SIMASTER vNext",
            ));
        }
    };

    rows.into_iter()
        .map(|row| {
            if row.kode_mk.trim().is_empty()
                || row.nama_mk.trim().is_empty()
                || row.hari.trim().is_empty()
                || row.jam.trim().is_empty()
            {
                return Err(Error::Upstream(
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
