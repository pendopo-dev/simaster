//! Authenticated identity (`/api/me`) and profile (`/user/me`) queries against UGM ID.
//!
//! Provenance: official UGM ID OpenAPI (`documented by UGM`, `live-tested: no`).

use std::time::Duration;

use reqwest::blocking::Client as HttpClient;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{
    Error,
    auth::{SessionStore, oidc::UGM_ID},
};

const API_ME_PATH: &str = "/api/me";
const USER_ME_PATH: &str = "/user/me";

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

pub fn whoami(store: &SessionStore) -> Result<Identity, Error> {
    let token = store.access_token()?;
    fetch_identity(UGM_ID, &token)
}

pub fn show(store: &SessionStore) -> Result<UserProfile, Error> {
    let token = store.access_token()?;
    fetch_profile(UGM_ID, &token)
}

fn fetch_identity(origin: &str, access_token: &str) -> Result<Identity, Error> {
    let identity: Identity = fetch_json(origin, API_ME_PATH, access_token)?;
    if identity.username.trim().is_empty()
        || identity.email.trim().is_empty()
        || identity.name.trim().is_empty()
        || identity.provider.trim().is_empty()
    {
        return Err(Error::Upstream("incomplete UGM ID /api/me response"));
    }
    Ok(identity)
}

fn fetch_profile(origin: &str, access_token: &str) -> Result<UserProfile, Error> {
    let profile: UserProfile = fetch_json(origin, USER_ME_PATH, access_token)?;
    if profile.username.trim().is_empty()
        || profile.email.trim().is_empty()
        || profile.nama_lengkap.trim().is_empty()
    {
        return Err(Error::Upstream("incomplete UGM ID /user/me response"));
    }
    Ok(profile)
}

fn fetch_json<T: DeserializeOwned>(
    origin: &str,
    path: &str,
    access_token: &str,
) -> Result<T, Error> {
    let http = HttpClient::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|_| Error::Network)?;
    let url = format!("{}{path}", origin.trim_end_matches('/'));
    let response = http
        .get(&url)
        .bearer_auth(access_token)
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .map_err(|_| Error::Network)?;

    match response.status().as_u16() {
        200 => {
            let bytes = response.bytes().map_err(|_| Error::Network)?;
            serde_json::from_slice(&bytes)
                .map_err(|_| Error::Upstream("unexpected JSON payload from UGM ID"))
        }
        status => Err(crate::from_http_status(
            status,
            "unexpected status from UGM ID",
        )),
    }
}

#[cfg(test)]
mod tests;
