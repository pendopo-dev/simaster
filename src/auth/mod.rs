//! Browser authorization and local sessions.

pub(crate) mod oidc;
pub mod store;
pub mod web;

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use oauth2::{CsrfToken, PkceCodeVerifier};
use serde::{Deserialize, Serialize};
use url::Url;

use crate::Error;

pub const CALLBACK: &str = "http://127.0.0.1:53682/callback";

/// A one-use login attempt. Keep this in memory until the callback arrives.
pub struct PendingLogin {
    url: Url,
    state: CsrfToken,
    nonce: CsrfToken,
    verifier: PkceCodeVerifier,
    client: oidc::OidcClient,
    http: oauth2::reqwest::blocking::Client,
    jwks_url: Url,
}

impl PendingLogin {
    pub fn authorization_url(&self) -> &Url {
        &self.url
    }

    /// Validate the callback and persist the session only after verifying the ID token.
    pub fn complete(
        self,
        request_target: &str,
        store: &SessionStore,
    ) -> Result<SessionStatus, Error> {
        let code = self.callback_code(request_target)?;
        let session = oidc::exchange(self, code)?;
        let storage = store.save(&session)?;
        Ok(session.status(storage))
    }

    fn callback_code(&self, target: &str) -> Result<String, Error> {
        let query = target
            .strip_prefix("/callback?")
            .ok_or(Error::Failed("invalid callback path"))?;
        let params = url::form_urlencoded::parse(query.as_bytes());
        let one = |key: &str| {
            let mut values = params.filter(|(name, _)| name == key);
            let (_, value) = values.next()?;
            values.next().is_none().then(|| value.into_owned())
        };
        if one("state").map(CsrfToken::new).as_ref() != Some(&self.state) {
            return Err(Error::Failed("callback state did not match"));
        }
        if params.clone().any(|(key, _)| key == "error") {
            return Err(Error::Failed("authorization was denied"));
        }
        one("code")
            .filter(|code| !code.is_empty())
            .ok_or(Error::Failed(
                "callback did not contain one authorization code",
            ))
    }
}

pub fn begin_login(client_id: &str) -> Result<PendingLogin, Error> {
    oidc::begin_login(client_id, oidc::UGM_ID)
}

/// Local credentials for the current OS user.
pub struct SessionStore(pub(crate) store::SecretStore);

impl SessionStore {
    pub fn open() -> Result<Self, Error> {
        store::SecretStore::open("ugm-id").map(Self)
    }

    pub fn status(&self) -> Result<Option<SessionStatus>, Error> {
        match self.0.get()? {
            Some((bytes, storage)) => serde_json::from_slice::<Session>(&bytes)
                .map(|session| Some(session.status(storage)))
                .map_err(|_| Error::Storage),
            None => Ok(None),
        }
    }

    /// Remove the local session. Returns whether an entry was present.
    pub fn logout(&self) -> Result<bool, Error> {
        self.0.delete()
    }

    /// Read a non-expired access token for authenticated UGM ID API requests.
    pub fn access_token(&self) -> Result<String, Error> {
        let Some((bytes, _)) = self.0.get()? else {
            return Err(Error::Required);
        };
        let session: Session = serde_json::from_slice(&bytes).map_err(|_| Error::Storage)?;
        if session.expires_at_unix <= unix_time().as_secs() {
            return Err(Error::Expired);
        }
        Ok(session.access_token)
    }

    fn save(&self, session: &Session) -> Result<store::StorageKind, Error> {
        let bytes = serde_json::to_vec(session).map_err(|_| Error::Storage)?;
        self.0.set(&bytes)
    }
}

#[derive(Serialize, Deserialize)]
struct Session {
    access_token: String,
    subject: String,
    username: Option<String>,
    scopes: Vec<String>,
    expires_at_unix: u64,
}

#[derive(Debug, Serialize)]
pub struct SessionStatus {
    pub subject: String,
    pub username: Option<String>,
    pub scopes: Vec<String>,
    pub expires_at_unix: u64,
    pub expired: bool,
    #[serde(skip)]
    pub storage: store::StorageKind,
}

impl Session {
    fn status(&self, storage: store::StorageKind) -> SessionStatus {
        SessionStatus {
            subject: self.subject.clone(),
            username: self.username.clone(),
            scopes: self.scopes.clone(),
            expires_at_unix: self.expires_at_unix,
            expired: self.expires_at_unix <= unix_time().as_secs(),
            storage,
        }
    }
}

fn unix_time() -> Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests;
