//! Local `0600` file storage for session credentials.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use directories::ProjectDirs;
use tempfile::NamedTempFile;

use crate::Error;

/// User-private (`0600`) session file under the platform config directory.
pub(crate) struct SecretStore {
    path: PathBuf,
    #[cfg(test)]
    _temp: Option<tempfile::TempDir>,
}

impl SecretStore {
    pub(crate) fn open(account: &str) -> Result<Self, Error> {
        let path = ProjectDirs::from("id", "ugm", "simaster")
            .map(|dirs| {
                dirs.config_dir()
                    .join("sessions")
                    .join(format!("{account}.json"))
            })
            .ok_or(Error::Storage)?;
        Ok(Self {
            path,
            #[cfg(test)]
            _temp: None,
        })
    }

    #[cfg(test)]
    pub(crate) fn temp() -> Self {
        let dir = tempfile::tempdir().expect("tempdir should be created");
        let path = dir.path().join("sessions").join("test.json");
        Self {
            path,
            _temp: Some(dir),
        }
    }

    pub(crate) fn get(&self) -> Result<Option<Vec<u8>>, Error> {
        match fs::read(&self.path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(err) => {
                tracing::debug!("failed to read session file ({err})");
                Err(Error::Storage)
            }
        }
    }

    pub(crate) fn set(&self, secret: &[u8]) -> Result<(), Error> {
        write_private_file(&self.path, secret).map_err(|err| {
            tracing::debug!("failed to write session file ({err})");
            Error::Storage
        })
    }

    pub(crate) fn delete(&self) -> Result<bool, Error> {
        match fs::remove_file(&self.path) {
            Ok(()) => Ok(true),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(err) => {
                tracing::debug!("failed to delete session file ({err})");
                Err(Error::Storage)
            }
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
        assert!(store.path.exists());

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let file_mode = fs::metadata(&store.path).unwrap().permissions().mode() & 0o777;
            let dir_mode = fs::metadata(store.path.parent().unwrap())
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(file_mode, 0o600);
            assert_eq!(dir_mode, 0o700);
        }

        assert_eq!(store.get().unwrap(), Some(b"secret-payload".to_vec()));
        assert!(store.delete().unwrap());
        assert!(!store.path.exists());
        assert!(!store.delete().unwrap());
    }
}
