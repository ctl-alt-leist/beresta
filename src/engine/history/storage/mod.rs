//! Storage: where devices leave their objects and logs for each other. A
//! provider needs to store a file under a key, read one back, and list keys
//! under a prefix; objects never change and each device writes only its own
//! log, so no provider needs locking or conflict handling of its own.

use std::fs;
use std::path::{Path, PathBuf};

use crate::history::HistoryError;
use crate::history::store::write_atomically;

/// A place to sync through.
pub trait Storage {
    /// Stores `bytes` under `key`, replacing what was there.
    ///
    /// # Errors
    ///
    /// The storage cannot be written.
    fn put(&self, key: &str, bytes: &[u8]) -> Result<(), HistoryError>;

    /// The bytes under `key`, or none when nothing has arrived there yet.
    ///
    /// # Errors
    ///
    /// The storage cannot be read.
    fn get(&self, key: &str) -> Result<Option<Vec<u8>>, HistoryError>;

    /// Whether something is stored under `key`.
    ///
    /// # Errors
    ///
    /// The storage cannot be read.
    fn has(&self, key: &str) -> Result<bool, HistoryError>;

    /// The keys directly under `prefix`, a directory such as `logs/`.
    ///
    /// # Errors
    ///
    /// The storage cannot be read.
    fn list(&self, prefix: &str) -> Result<Vec<String>, HistoryError>;
}

/// A directory that a provider mirrors between devices: iCloud Drive,
/// Dropbox, Syncthing, or a disk they share.
pub struct FolderStorage {
    directory: PathBuf,
}

impl FolderStorage {
    /// Storage in `directory`.
    #[must_use]
    pub fn new(directory: &Path) -> Self {
        Self {
            directory: directory.to_path_buf(),
        }
    }
}

impl Storage for FolderStorage {
    fn put(&self, key: &str, bytes: &[u8]) -> Result<(), HistoryError> {
        write_atomically(&self.directory.join(key), bytes)
    }

    fn get(&self, key: &str) -> Result<Option<Vec<u8>>, HistoryError> {
        let path = self.directory.join(key);
        let bytes = if path.is_file() {
            Some(fs::read(&path).map_err(|source| HistoryError::io(&path, source))?)
        } else {
            None
        };

        Ok(bytes)
    }

    fn has(&self, key: &str) -> Result<bool, HistoryError> {
        Ok(self.directory.join(key).is_file())
    }

    fn list(&self, prefix: &str) -> Result<Vec<String>, HistoryError> {
        let path = self.directory.join(prefix);
        // A provider still bringing a file down shows it as a hidden
        // placeholder; it is listed once it has arrived.
        let keys = if path.is_dir() {
            let mut keys: Vec<String> = fs::read_dir(&path)
                .map_err(|source| HistoryError::io(&path, source))?
                .filter_map(Result::ok)
                .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .filter(|name| !name.starts_with('.'))
                .map(|name| format!("{prefix}{name}"))
                .collect();
            keys.sort();
            keys
        } else {
            Vec::new()
        };

        Ok(keys)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_stores_lists_and_reads_back() {
        let directory = tempfile::tempdir().expect("a temporary directory");
        let storage = FolderStorage::new(directory.path());
        storage.put("logs/desk", b"head 1\n").expect("stored");
        storage.put("logs/pad", b"head 2\n").expect("stored");
        fs::write(directory.path().join("logs/.laptop.icloud"), "").expect("written");

        assert_eq!(
            storage.list("logs/").expect("listed"),
            ["logs/desk", "logs/pad"]
        );
        assert_eq!(
            storage.get("logs/desk").expect("read"),
            Some(b"head 1\n".to_vec())
        );
        assert_eq!(storage.get("logs/laptop").expect("read"), None);
        assert!(storage.has("logs/pad").expect("checked"));
    }
}
