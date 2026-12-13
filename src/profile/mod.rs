//! Authenticated identity (`/api/me`) and profile (`/user/me`) queries against UGM ID.

use std::time::Duration;

use reqwest::blocking::Client as HttpClient;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::auth::{self, SessionStore};

const UGM_ID: &str = "https://oauth.simaster.ugm.ac.id";
const API_ME_PATH: &str = "/api/me";
const USER_ME_PATH: &str = "/user/me";

/// Basic authenticated identity returned by UGM ID `GET /api/me`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    pub username: String,
    pub email: String,
    pub name: String,
    pub given_name: Option<String>,
    pub family_name: Option<String>,
    pub picture: Option<String>,
    pub provider: String,
}

/// Full SIMASTER profile returned by UGM ID `GET /user/me`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserProfile {
    pub user_id: i64,
    pub username: String,
    pub email: String,
    pub nama_lengkap: String,
    pub user_tipe_id: i64,
    pub user_tipe: String,
    pub user_identitas_id: i64,
    pub user_identitas: String,
    pub user_identitas_nomor: String,
    pub is_blacklist: bool,
    pub total_attributes: i64,
    pub attributes: Vec<ProfileAttribute>,
}

/// One role/identity attribute entry returned by UGM ID `GET /user/me`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileAttribute {
    pub id: i64,
    pub user_tipe_id: i64,
    pub user_tipe: String,
    pub user_identitas_id: i64,
    pub user_identitas: String,
    pub user_identitas_nomor: String,
    pub is_default: i64,
}

/// Fetch basic identity from UGM ID `/api/me` using the stored session token.
pub fn whoami(store: &SessionStore) -> Result<Identity, auth::Error> {
    let token = store.access_token()?;
    fetch_identity(UGM_ID, &token)
}

/// Fetch full profile from UGM ID `/user/me` using the stored session token.
pub fn show(store: &SessionStore) -> Result<UserProfile, auth::Error> {
    let token = store.access_token()?;
    fetch_profile(UGM_ID, &token)
}

/// Fetch basic identity from a given UGM ID origin (used by tests and custom origins).
pub fn fetch_identity(origin: &str, access_token: &str) -> Result<Identity, auth::Error> {
    let identity: Identity = fetch_json(origin, API_ME_PATH, access_token)?;
    if identity.username.trim().is_empty()
        || identity.email.trim().is_empty()
        || identity.name.trim().is_empty()
        || identity.provider.trim().is_empty()
    {
        return Err(auth::Error::Upstream("incomplete UGM ID /api/me response"));
    }
    Ok(identity)
}

/// Fetch full profile from a given UGM ID origin (used by tests and custom origins).
pub fn fetch_profile(origin: &str, access_token: &str) -> Result<UserProfile, auth::Error> {
    let profile: UserProfile = fetch_json(origin, USER_ME_PATH, access_token)?;
    if profile.username.trim().is_empty()
        || profile.email.trim().is_empty()
        || profile.nama_lengkap.trim().is_empty()
    {
        return Err(auth::Error::Upstream("incomplete UGM ID /user/me response"));
    }
    Ok(profile)
}

fn fetch_json<T: DeserializeOwned>(
    origin: &str,
    path: &str,
    access_token: &str,
) -> Result<T, auth::Error> {
    let http = HttpClient::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|_| auth::Error::Network)?;
    let url = format!("{}{path}", origin.trim_end_matches('/'));
    let response = http
        .get(&url)
        .bearer_auth(access_token)
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .map_err(|_| auth::Error::Network)?;

    match response.status().as_u16() {
        200 => {
            let bytes = response.bytes().map_err(|_| auth::Error::Network)?;
            serde_json::from_slice(&bytes)
                .map_err(|_| auth::Error::Upstream("unexpected JSON payload from UGM ID"))
        }
        401 => Err(auth::Error::Expired),
        403 => Err(auth::Error::PermissionDenied),
        429 => Err(auth::Error::RateLimited),
        _ => Err(auth::Error::Upstream("unexpected status from UGM ID")),
    }
}

#[cfg(test)]
mod tests;
