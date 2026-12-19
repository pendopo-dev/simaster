//! Local `0600` file and in-memory storage for session credentials.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};

use tempfile::NamedTempFile;

use crate::Error;

/// Session credential store backed either by a user-private (`0600`) file or
/// an in-memory buffer for programmatic callers.
pub(crate) struct SecretStore(Backend);

enum Backend {
    File {
        path: PathBuf,
        #[cfg(test)]
        _temp: Option<tempfile::TempDir>,
    },
    Memory(Mutex<Option<Vec<u8>>>),
}

impl SecretStore {
    pub(crate) fn open(account: &str) -> Result<Self, Error> {
        let path = crate::config_dir()
            .map(|dir| dir.join("sessions").join(format!("{account}.json")))
            .ok_or(Error::Storage)?;
        Ok(Self(Backend::File {
            path,
            #[cfg(test)]
            _temp: None,
        }))
    }

    pub(crate) fn memory(initial: Vec<u8>) -> Self {
        Self(Backend::Memory(Mutex::new(Some(initial))))
    }

    #[cfg(test)]
    pub(crate) fn temp() -> Self {
        let dir = tempfile::tempdir().expect("tempdir should be created");
        let path = dir.path().join("sessions").join("test.json");
        Self(Backend::File {
            path,
            _temp: Some(dir),
        })
    }

    pub(crate) fn get(&self) -> Result<Option<Vec<u8>>, Error> {
        match &self.0 {
            Backend::File { path, .. } => match fs::read(path) {
                Ok(bytes) => Ok(Some(bytes)),
                Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
                Err(err) => {
                    tracing::debug!("failed to read session file ({err})");
                    Err(Error::Storage)
                }
            },
            Backend::Memory(slot) => Ok(slot.lock().map_err(|_| Error::Storage)?.clone()),
        }
    }

    pub(crate) fn set(&self, secret: &[u8]) -> Result<(), Error> {
        match &self.0 {
            Backend::File { path, .. } => write_private_file(path, secret).map_err(|err| {
                tracing::debug!("failed to write session file ({err})");
                Error::Storage
            }),
            Backend::Memory(slot) => {
                *slot.lock().map_err(|_| Error::Storage)? = Some(secret.to_vec());
                Ok(())
            }
        }
    }

    pub(crate) fn delete(&self) -> Result<bool, Error> {
        match &self.0 {
            Backend::File { path, .. } => match fs::remove_file(path) {
                Ok(()) => Ok(true),
                Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(false),
                Err(err) => {
                    tracing::debug!("failed to delete session file ({err})");
                    Err(Error::Storage)
                }
            },
            Backend::Memory(slot) => Ok(slot.lock().map_err(|_| Error::Storage)?.take().is_some()),
        }
    }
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

    #[test]
    fn stores_reads_and_deletes_0600_session_file() {
        let store = SecretStore::temp();

        assert_eq!(store.get().unwrap(), None);
        store.set(b"secret-payload").unwrap();
        assert_eq!(
            store.get().unwrap().as_deref(),
            Some(&b"secret-payload"[..])
        );

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let Backend::File { path, .. } = &store.0 else {
                unreachable!();
            };
            let mode = fs::metadata(path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
            let dir_mode = fs::metadata(path.parent().unwrap())
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(dir_mode, 0o700);
        }

        assert!(store.delete().unwrap());
        assert_eq!(store.get().unwrap(), None);
        assert!(!store.delete().unwrap());
    }

    #[test]
    fn memory_store_reads_updates_and_deletes_without_disk_io() {
        let store = SecretStore::memory(b"initial".to_vec());
        assert_eq!(store.get().unwrap().as_deref(), Some(&b"initial"[..]));
        store.set(b"updated").unwrap();
        assert_eq!(store.get().unwrap().as_deref(), Some(&b"updated"[..]));
        assert!(store.delete().unwrap());
        assert_eq!(store.get().unwrap(), None);
        assert!(!store.delete().unwrap());
    }
}
