//! KKN checkpoint check-in on the vNext gateway (`api.simaster.ugm.ac.id`).
//!
//! Provenance: prior-art client `Andhiki/sedang-kkn` (`src/utils/attendance.py`,
//! `src/utils/locations.py`), read on 2026-12-24. Status: `unverified`.
//! `live-tested`: only the "no active session" answer, on 2026-12-24.
//!
//! Surfaces:
//! - Active session: `GET /vnext/v1/checkpoint/get_active_session/{username}`
//! - Check in: `POST /vnext/v1/checkpoint/checkin/{username}/{checkpoint}?lat=&long=`
//!
//! The gateway accepts any target `username` with a valid operator bearer token.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use url::Url;

use crate::{Error, auth::oauth::AccessToken, kkn::Coordinates};

const GATEWAY: &str = "https://api.simaster.ugm.ac.id";
/// The code in the 404 for a student who is not checked in.
const NO_SESSION: &str = "ACTIVE_SESSION_NOT_FOUND";
const UNEXPECTED: &str = "unexpected response from the SIMASTER checkpoint service";

/// The checkpoint a student is currently checked in to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ActiveSession {
    pub location: Option<String>,
    /// Check-in time as SIMASTER prints it.
    pub checked_in_at: Option<String>,
}

/// A named KKN checkpoint site with its QR number and coordinates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Site {
    pub checkpoint: u64,
    pub latitude: f64,
    pub longitude: f64,
}

impl Site {
    /// Exact coordinates for this site.
    pub fn coordinates(&self) -> Coordinates {
        Coordinates {
            latitude: self.latitude,
            longitude: self.longitude,
        }
    }
}

/// Multi-location KKN checkpoint configuration mapping students to sites.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocationsConfig {
    pub locations: BTreeMap<String, Site>,
    #[serde(default)]
    pub users: BTreeMap<String, String>,
    #[serde(default)]
    pub default_location: Option<String>,
}

/// One student to check in at a specific checkpoint and location.
#[derive(Debug, Clone, PartialEq)]
pub struct CheckInTarget {
    pub username: String,
    pub site: Option<String>,
    pub checkpoint: u64,
    pub location: Coordinates,
}

/// Outcome for one target in a checkpoint check-in run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckInOutcome {
    DryRun,
    CheckedIn,
    AlreadyCheckedIn,
}

/// Per-target result returned by a checkpoint check-in or dry run.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CheckInEntry {
    pub username: String,
    pub site: Option<String>,
    pub checkpoint: u64,
    pub location: Coordinates,
    pub status: CheckInOutcome,
    pub session: Option<ActiveSession>,
}

impl CheckInEntry {
    pub fn new(
        target: &CheckInTarget,
        status: CheckInOutcome,
        session: Option<ActiveSession>,
    ) -> Self {
        Self {
            username: target.username.clone(),
            site: target.site.clone(),
            checkpoint: target.checkpoint,
            location: target.location,
            status,
            session,
        }
    }
}

/// Results and warnings from a completed check-in batch.
#[derive(Debug, Clone, PartialEq)]
pub struct BatchCheckIn {
    pub results: Vec<CheckInEntry>,
    pub warnings: Vec<String>,
}

/// Partial failure while checking in one or more targets.
#[derive(Debug)]
pub struct BatchCheckInError {
    pub source: Error,
    pub failed: Vec<String>,
    pub checked_in: Vec<String>,
    pub already_checked_in: Vec<String>,
}

impl LocationsConfig {
    /// Parse and validate a JSON locations config without touching the filesystem.
    pub fn parse_json(raw: &str) -> Result<Self, Error> {
        let config: Self = serde_json::from_str(raw)
            .map_err(|err| Error::InvalidInput(format!("invalid saved KKN sites: {err}")))?;
        config.validate()?;
        Ok(config)
    }

    fn validate(&self) -> Result<(), Error> {
        for (name, site) in &self.locations {
            if name.trim().is_empty() {
                return Err(Error::InvalidInput(
                    "location names cannot be empty".to_owned(),
                ));
            }
            if !(-90.0..=90.0).contains(&site.latitude) {
                return Err(Error::InvalidInput(format!(
                    "location {name:?} has invalid latitude {}",
                    site.latitude
                )));
            }
            if !(-180.0..=180.0).contains(&site.longitude) {
                return Err(Error::InvalidInput(format!(
                    "location {name:?} has invalid longitude {}",
                    site.longitude
                )));
            }
        }
        if let Some(default_name) = &self.default_location
            && !self.locations.contains_key(default_name)
        {
            return Err(Error::InvalidInput(format!(
                "default_location {default_name:?} is not defined in locations"
            )));
        }
        for (username, site_name) in &self.users {
            validate_username(username)?;
            // `resolve` ignores case, so two spellings would be one person with two sites.
            if self
                .users
                .keys()
                .any(|other| other != username && other.eq_ignore_ascii_case(username))
            {
                return Err(Error::InvalidInput(format!(
                    "user {username} is listed more than once"
                )));
            }
            if !self.locations.contains_key(site_name) {
                return Err(Error::InvalidInput(format!(
                    "location {site_name:?} for user {username} is not defined in locations"
                )));
            }
        }
        Ok(())
    }

    /// All configured usernames in deterministic order.
    pub fn usernames(&self) -> Result<Vec<String>, Error> {
        if self.users.is_empty() {
            return Err(Error::InvalidInput(
                "the saved KKN sites list no users".to_owned(),
            ));
        }
        Ok(self.users.keys().cloned().collect())
    }

    /// Find each username's site, falling back to `default_location`.
    pub fn resolve(&self, usernames: &[String]) -> Result<Vec<CheckInTarget>, Error> {
        usernames
            .iter()
            .map(|username| {
                let (name, site) = self
                    .users
                    .iter()
                    .find(|(user, _)| user.eq_ignore_ascii_case(username))
                    .map(|(_, name)| name)
                    .or(self.default_location.as_ref())
                    .and_then(|name| self.locations.get_key_value(name))
                    .ok_or_else(|| {
                        Error::InvalidInput(format!("{username} has no saved KKN site; add them to `users` in kkn.json, or set `default_location`"))
                    })?;
                Ok(CheckInTarget {
                    username: username.clone(),
                    site: Some(name.clone()),
                    checkpoint: site.checkpoint,
                    location: site.coordinates(),
                })
            })
            .collect()
    }
}

/// Validate a UGM username before putting it in a checkpoint request path.
pub fn validate_username(username: &str) -> Result<&str, Error> {
    if username.is_empty()
        || username.chars().any(char::is_whitespace)
        || username.contains(['/', '?', '#'])
    {
        return Err(Error::InvalidInput(format!(
            "invalid username {username:?}"
        )));
    }
    Ok(username)
}

/// The checkpoint service, authenticated with one operator's OAuth token.
pub struct Checkpoint {
    http: ureq::Agent,
    gateway: Url,
    token: AccessToken,
}

impl Checkpoint {
    /// Create a client backed by the operator's `token`.
    pub fn new(token: AccessToken) -> Result<Self, Error> {
        Self::at(GATEWAY, token)
    }

    pub(crate) fn at(gateway: &str, token: AccessToken) -> Result<Self, Error> {
        Ok(Self {
            http: crate::http_client(),
            gateway: Url::parse(gateway).map_err(|_| Error::Upstream("invalid gateway origin"))?,
            token,
        })
    }

    /// The checkpoint `username` is checked in to, if any.
    pub fn active_session(&self, username: &str) -> Result<Option<ActiveSession>, Error> {
        #[derive(Deserialize)]
        struct Reply {
            check_point_log_id: Option<serde_json::Value>,
            check_point_nama: Option<String>,
            check_point_log_check_in: Option<String>,
        }

        let username = validate_username(username)?;
        let url = self.endpoint(&["get_active_session", username])?;
        let mut response = self
            .http
            .get(url.as_str())
            .header("Accept", "application/json")
            .header("Authorization", self.authorization())
            .call()
            .map_err(|_| Error::Network)?;
        let status = response.status().as_u16();
        let body = response
            .body_mut()
            .read_to_string()
            .map_err(|_| Error::Network)?;
        // Any other 404 means the service itself moved, which says nothing about the student.
        if status == 404 && body.contains(NO_SESSION) {
            return Ok(None);
        }
        if status != 200 {
            return Err(gateway_error(status));
        }
        let reply: Option<Reply> =
            serde_json::from_str(&body).map_err(|_| Error::Upstream(UNEXPECTED))?;
        Ok(reply
            .filter(|reply| reply.check_point_log_id.is_some())
            .map(|reply| ActiveSession {
                location: reply.check_point_nama,
                checked_in_at: reply.check_point_log_check_in,
            }))
    }

    /// Check in `username` at `location`. This changes data in SIMASTER and is
    /// never retried; call [`active_session`](Self::active_session) first to
    /// avoid a second check-in.
    pub fn check_in(
        &self,
        username: &str,
        checkpoint: u64,
        location: Coordinates,
    ) -> Result<(), Error> {
        let username = validate_username(username)?;
        let mut url = self.endpoint(&["checkin", username, &checkpoint.to_string()])?;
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
        if is_not_found(&mut response)? {
            return Err(Error::NotFound(format!(
                "SIMASTER does not know checkpoint {checkpoint} or username {username}"
            )));
        }
        match status {
            200 => Ok(()),
            status => Err(gateway_error(status)),
        }
    }

    /// Check in every target in order, skipping accounts that already have an
    /// active session and continuing past per-target `NotFound` errors.
    pub fn check_in_all(
        &self,
        targets: &[CheckInTarget],
    ) -> Result<BatchCheckIn, BatchCheckInError> {
        let mut results = Vec::with_capacity(targets.len());
        let mut warnings = Vec::new();
        let mut checked_in = Vec::new();
        let mut already_checked_in = Vec::new();
        let mut failed = Vec::new();

        for target in targets {
            let existing = match self.active_session(&target.username) {
                Ok(session) => session,
                Err(source) => {
                    failed.push(format!("{} (not sent)", target.username));
                    return Err(BatchCheckInError {
                        source,
                        failed,
                        checked_in,
                        already_checked_in,
                    });
                }
            };
            if let Some(session) = existing {
                already_checked_in.push(target.username.clone());
                results.push(CheckInEntry::new(
                    target,
                    CheckInOutcome::AlreadyCheckedIn,
                    Some(session),
                ));
                continue;
            }
            match self.check_in(&target.username, target.checkpoint, target.location) {
                Ok(()) => {
                    // The check-in is already recorded, so a failed read back is not a failed command.
                    let session = self.active_session(&target.username).unwrap_or_default();
                    if session.is_some() {
                        checked_in.push(target.username.clone());
                    } else {
                        checked_in.push(format!("{} (no active session yet)", target.username));
                        warnings.push(format!(
                            "SIMASTER accepted the check-in for {} but shows no active session yet",
                            target.username
                        ));
                    }
                    results.push(CheckInEntry::new(
                        target,
                        CheckInOutcome::CheckedIn,
                        session,
                    ));
                }
                // One unknown username or checkpoint must not hold back the rest of the group.
                Err(Error::NotFound(reason)) => {
                    failed.push(reason);
                }
                Err(source) => {
                    // Without a clear answer, SIMASTER may still have recorded it.
                    failed.push(match source {
                        Error::Network | Error::Upstream(_) => {
                            format!("{} (may have been recorded)", target.username)
                        }
                        _ => target.username.clone(),
                    });
                    return Err(BatchCheckInError {
                        source,
                        failed,
                        checked_in,
                        already_checked_in,
                    });
                }
            }
        }

        if !failed.is_empty() {
            return Err(BatchCheckInError {
                source: Error::NotFound(failed.join("; ")),
                failed: Vec::new(),
                checked_in,
                already_checked_in,
            });
        }

        Ok(BatchCheckIn { results, warnings })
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

/// Whether the gateway refused a check-in as "not found".
///
/// It answers an unknown username or checkpoint with a portal page.
fn is_not_found(response: &mut ureq::http::Response<ureq::Body>) -> Result<bool, Error> {
    let redirected = response
        .headers()
        .get("location")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|location| location.to_lowercase().contains("notfound"));
    let missing = response.status().as_u16() == 404 || redirected;
    let body = response
        .body_mut()
        .read_to_string()
        .map_err(|_| Error::Network)?;
    Ok(missing || body.to_lowercase().contains("page not found"))
}

/// A rejected token is a refusal here: it was issued moments ago.
fn gateway_error(status: u16) -> Error {
    match status {
        401 => Error::PermissionDenied,
        status => crate::from_http_status(status, UNEXPECTED),
    }
}
