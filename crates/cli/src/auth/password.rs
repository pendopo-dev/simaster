//! The UGM password a user chose to keep, in a `0600` file next to the session.

use serde::{Deserialize, Serialize};

use crate::{Error, auth::store::SecretStore};

/// A password saved for one account. It has no `Debug`, so it can't end up in logs.
#[derive(Serialize, Deserialize)]
pub struct SavedPassword {
    pub username: String,
    pub password: String,
}

impl SavedPassword {
    pub fn load() -> Result<Option<Self>, Error> {
        match store()?.get()? {
            Some(bytes) => serde_json::from_slice(&bytes)
                .map(Some)
                .map_err(|_| Error::Storage),
            None => Ok(None),
        }
    }

    /// Replace whatever password was saved before.
    pub fn save(&self) -> Result<(), Error> {
        let bytes = serde_json::to_vec(self).map_err(|_| Error::Storage)?;
        store()?.set(&bytes)
    }

    /// Returns whether a password was saved.
    pub fn delete() -> Result<bool, Error> {
        store()?.delete()
    }
}

fn store() -> Result<SecretStore, Error> {
    SecretStore::open("password")
}
