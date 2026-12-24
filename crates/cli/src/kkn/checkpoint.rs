//! KKN checkpoint check-in on the vNext gateway (`api.simaster.ugm.ac.id`).
//!
//! Provenance: prior-art client `Andhiki/sedang-kkn` (`src/utils/attendance.py`),
//! read on 2026-12-24. Status: `unverified`, `live-tested: no`.
//!
//! Surfaces:
//! - Active session: `GET /vnext/v1/checkpoint/get_active_session/{username}`
//! - Check in: `POST /vnext/v1/checkpoint/checkin/{username}/{checkpoint}?lat=&long=`

use serde::{Deserialize, Serialize};
use url::Url;

use crate::{Error, auth::oauth::AccessToken, kkn::Coordinates};

const GATEWAY: &str = "https://api.simaster.ugm.ac.id";
const UNEXPECTED: &str = "unexpected response from the SIMASTER checkpoint service";

/// The checkpoint the student is currently checked in to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ActiveSession {
    pub location: Option<String>,
    /// Check-in time as SIMASTER prints it.
    pub checked_in_at: Option<String>,
}

/// The checkpoint service, acting for one signed-in student.
pub struct Checkpoint {
    http: ureq::Agent,
    gateway: Url,
    token: AccessToken,
    username: String,
}

impl Checkpoint {
    /// `username` must be the account that `token` was issued to.
    pub fn new(token: AccessToken, username: &str) -> Result<Self, Error> {
        Self::at(GATEWAY, token, username)
    }

    pub(crate) fn at(gateway: &str, token: AccessToken, username: &str) -> Result<Self, Error> {
        Ok(Self {
            http: crate::http_client(),
            gateway: Url::parse(gateway).map_err(|_| Error::Upstream("invalid gateway origin"))?,
            token,
            username: username.to_owned(),
        })
    }

    pub fn active_session(&self) -> Result<Option<ActiveSession>, Error> {
        #[derive(Deserialize)]
        struct Reply {
            check_point_log_id: Option<serde_json::Value>,
            check_point_nama: Option<String>,
            check_point_log_check_in: Option<String>,
        }

        let url = self.endpoint(&["get_active_session", &self.username])?;
        let mut response = self
            .http
            .get(url.as_str())
            .header("Accept", "application/json")
            .header("Authorization", self.authorization())
            .call()
            .map_err(|_| Error::Network)?;
        match response.status().as_u16() {
            200 => {}
            404 => return Ok(None),
            status => return Err(gateway_error(status)),
        }
        let body = response
            .body_mut()
            .read_to_string()
            .map_err(|_| Error::Network)?;
        let reply: Option<Reply> =
            serde_json::from_str(&body).map_err(|_| Error::Upstream(UNEXPECTED))?;
        Ok(reply
            .filter(|reply| reply.check_point_log_id.is_some())
            .map(|reply| ActiveSession {
                location: reply.check_point_nama,
                checked_in_at: reply.check_point_log_check_in,
            }))
    }

    /// Check in at `location`. This changes data in SIMASTER and is never
    /// retried; call [`active_session`](Self::active_session) first to avoid a
    /// second check-in.
    pub fn check_in(&self, checkpoint: u64, location: Coordinates) -> Result<(), Error> {
        let mut url = self.endpoint(&["checkin", &self.username, &checkpoint.to_string()])?;
        url.query_pairs_mut()
            .append_pair("lat", &location.latitude.to_string())
            .append_pair("long", &location.longitude.to_string());
        let mut response = self
            .http
            .post(url.as_str())
            .header("Accept", "application/json")
            .header("Authorization", self.authorization())
            .send_empty()
            .map_err(|_| Error::Network)?;
        let status = response.status().as_u16();
        let redirected_to_not_found = response
            .headers()
            .get("location")
            .and_then(|value| value.to_str().ok())
            .is_some_and(|location| location.to_lowercase().contains("notfound"));
        let body = response
            .body_mut()
            .read_to_string()
            .map_err(|_| Error::Network)?;
        // The gateway answers an unknown username or checkpoint with a portal page.
        if status == 404
            || redirected_to_not_found
            || body.to_lowercase().contains("page not found")
        {
            return Err(Error::NotFound(format!(
                "SIMASTER does not know checkpoint {checkpoint} or username {}",
                self.username
            )));
        }
        match status {
            200 => Ok(()),
            status => Err(gateway_error(status)),
        }
    }

    fn endpoint(&self, segments: &[&str]) -> Result<Url, Error> {
        let mut url = self.gateway.clone();
        url.path_segments_mut()
            .map_err(|()| Error::Upstream("invalid gateway origin"))?
            .extend(["vnext", "v1", "checkpoint"])
            .extend(segments);
        Ok(url)
    }

    fn authorization(&self) -> String {
        format!("Bearer {}", self.token.0)
    }
}

/// A rejected token is a refusal here: it was issued moments ago.
fn gateway_error(status: u16) -> Error {
    match status {
        401 => Error::PermissionDenied,
        status => crate::from_http_status(status, UNEXPECTED),
    }
}
