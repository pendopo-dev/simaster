//! Keyring-first credential storage with a `0600` file fallback.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use directories::ProjectDirs;
use tempfile::NamedTempFile;

use crate::Error;

const SERVICE: &str = "simaster";

/// Backend that holds a stored session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageKind {
    Keyring,
    File,
}

impl StorageKind {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Keyring => "keyring",
            Self::File => "file",
        }
    }
}

/// Local credential store that prefers the OS keyring and falls back to a
/// user-private (`0600`) file in the platform config directory when the
/// keyring is unavailable.
pub(crate) struct SecretStore {
    keyring: Option<keyring::Entry>,
    file_path: Option<PathBuf>,
}

impl SecretStore {
    pub(crate) fn open(account: &str) -> Result<Self, Error> {
        let keyring = match keyring::Entry::new(SERVICE, account) {
            Ok(entry) => Some(entry),
            Err(err) => {
                tracing::debug!("OS keyring entry unavailable ({err}); using 0600 file fallback");
                None
            }
        };
        let file_path = fallback_path(account);
        if keyring.is_none() && file_path.is_none() {
            return Err(Error::Storage);
        }
        Ok(Self { keyring, file_path })
    }

    #[cfg(test)]
    pub(crate) fn with_keyring_only(entry: keyring::Entry) -> Self {
        Self {
            keyring: Some(entry),
            file_path: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn with_parts(keyring: Option<keyring::Entry>, file_path: Option<PathBuf>) -> Self {
        Self { keyring, file_path }
    }

    pub(crate) fn get(&self) -> Result<Option<(Vec<u8>, StorageKind)>, Error> {
        let mut keyring_failed = false;
        if let Some(entry) = &self.keyring {
            match entry.get_secret() {
                Ok(bytes) => return Ok(Some((bytes, StorageKind::Keyring))),
                Err(keyring::Error::NoEntry) => {}
                Err(err) => {
                    tracing::debug!("OS keyring read failed ({err}); checking 0600 session file");
                    keyring_failed = true;
                }
            }
        }
        match self.read_file()? {
            Some(bytes) => Ok(Some((bytes, StorageKind::File))),
            None if keyring_failed && self.file_path.is_none() => Err(Error::Storage),
            None => Ok(None),
        }
    }

    pub(crate) fn set(&self, secret: &[u8]) -> Result<StorageKind, Error> {
        if let Some(entry) = &self.keyring {
            match entry.set_secret(secret) {
                Ok(()) => {
                    // Clear any stale fallback file so keyring and file do not diverge.
                    let _ = self.delete_file();
                    return Ok(StorageKind::Keyring);
                }
                Err(err) => {
                    tracing::warn!(
                        "OS keyring unavailable ({err}); saving session to a 0600 file instead"
                    );
                }
            }
        }
        self.write_file(secret)?;
        Ok(StorageKind::File)
    }

    pub(crate) fn delete(&self) -> Result<bool, Error> {
        let mut removed = false;
        let mut keyring_failed = false;
        if let Some(entry) = &self.keyring {
            match entry.delete_credential() {
                Ok(()) => removed = true,
                Err(keyring::Error::NoEntry) => {}
                Err(err) => {
                    tracing::debug!("OS keyring delete failed ({err}); checking 0600 session file");
                    keyring_failed = true;
                }
            }
        }
        if self.delete_file()? {
            removed = true;
        } else if keyring_failed && self.file_path.is_none() {
            return Err(Error::Storage);
        }
        Ok(removed)
    }

    fn read_file(&self) -> Result<Option<Vec<u8>>, Error> {
        let Some(path) = &self.file_path else {
            return Ok(None);
        };
        match fs::read(path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(err) => {
                tracing::debug!("failed to read session file ({err})");
                Err(Error::Storage)
            }
        }
    }

    fn write_file(&self, secret: &[u8]) -> Result<(), Error> {
        let path = self.file_path.as_ref().ok_or(Error::Storage)?;
        write_private_file(path, secret).map_err(|err| {
            tracing::debug!("failed to write session file ({err})");
            Error::Storage
        })
    }

    fn delete_file(&self) -> Result<bool, Error> {
        let Some(path) = &self.file_path else {
            return Ok(false);
        };
        match fs::remove_file(path) {
            Ok(()) => Ok(true),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(err) => {
                tracing::debug!("failed to delete session file ({err})");
                Err(Error::Storage)
            }
        }
    }
}

fn fallback_path(account: &str) -> Option<PathBuf> {
    ProjectDirs::from("id", "ugm", "simaster").map(|dirs| {
        dirs.config_dir()
            .join("sessions")
            .join(format!("{account}.json"))
    })
}

fn create_private_dir(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)?;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
    }
    #[cfg(not(unix))]
    {
        fs::create_dir_all(dir)
    }
}

fn write_private_file(target: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = target
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "session path has no parent"))?;
    create_private_dir(parent)?;
    let mut temp = NamedTempFile::new_in(parent)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        temp.as_file()
            .set_permissions(fs::Permissions::from_mode(0o600))?;
    }
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    temp.persist(target).map_err(|err| err.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mock_entry() -> keyring::Entry {
        keyring::Entry::new_with_credential(Box::<keyring::mock::MockCredential>::default())
    }

    #[derive(Debug)]
    struct FailingCredential;

    fn no_access() -> keyring::Error {
        keyring::Error::NoStorageAccess(Box::new(io::Error::other("secret service unavailable")))
    }

    impl keyring::credential::CredentialApi for FailingCredential {
        fn set_secret(&self, _password: &[u8]) -> keyring::Result<()> {
            Err(no_access())
        }

        fn get_secret(&self) -> keyring::Result<Vec<u8>> {
            Err(no_access())
        }

        fn delete_credential(&self) -> keyring::Result<()> {
            Err(no_access())
        }

        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }

    fn failing_entry() -> keyring::Entry {
        keyring::Entry::new_with_credential(Box::new(FailingCredential))
    }

    #[test]
    fn keyring_first_prefers_keyring_and_clears_stale_fallback_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sessions").join("web.json");
        let store = SecretStore::with_parts(Some(mock_entry()), Some(file.clone()));

        write_private_file(&file, b"stale").unwrap();
        assert!(file.exists());

        assert_eq!(store.set(b"fresh").unwrap(), StorageKind::Keyring);
        assert!(!file.exists(), "saving to keyring should remove stale file");
        assert_eq!(
            store.get().unwrap(),
            Some((b"fresh".to_vec(), StorageKind::Keyring))
        );
        assert!(store.delete().unwrap());
        assert!(!store.delete().unwrap());
        assert_eq!(store.get().unwrap(), None);
    }

    #[test]
    fn falls_back_to_0600_file_when_keyring_fails() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sessions").join("web.json");
        let store = SecretStore::with_parts(Some(failing_entry()), Some(file.clone()));

        assert_eq!(store.get().unwrap(), None);
        assert_eq!(store.set(b"secret-payload").unwrap(), StorageKind::File);
        assert!(file.exists());

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let file_mode = fs::metadata(&file).unwrap().permissions().mode() & 0o777;
            let dir_mode = fs::metadata(file.parent().unwrap())
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(file_mode, 0o600);
            assert_eq!(dir_mode, 0o700);
        }

        assert_eq!(
            store.get().unwrap(),
            Some((b"secret-payload".to_vec(), StorageKind::File))
        );
        assert!(store.delete().unwrap());
        assert!(!file.exists());
        assert!(!store.delete().unwrap());
    }

    #[test]
    fn reads_and_deletes_fallback_file_even_when_keyring_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sessions").join("ugm-id.json");
        let fallback_only = SecretStore::with_parts(None, Some(file.clone()));
        assert_eq!(fallback_only.set(b"from-file").unwrap(), StorageKind::File);

        let with_empty_keyring = SecretStore::with_parts(Some(mock_entry()), Some(file));
        assert_eq!(
            with_empty_keyring.get().unwrap(),
            Some((b"from-file".to_vec(), StorageKind::File))
        );
        assert!(with_empty_keyring.delete().unwrap());
        assert_eq!(with_empty_keyring.get().unwrap(), None);
    }

    #[test]
    fn fails_when_both_keyring_and_file_are_unavailable() {
        let store = SecretStore::with_parts(Some(failing_entry()), None);
        assert!(matches!(store.get(), Err(Error::Storage)));
        assert!(matches!(store.set(b"x"), Err(Error::Storage)));
        assert!(matches!(store.delete(), Err(Error::Storage)));
    }
}
