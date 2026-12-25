//! Storage: where devices leave their objects and logs for each other. A
//! provider needs to store a file under a key, read one back, and list keys
//! under a prefix; objects never change and each device writes only its own
//! log, so no provider needs locking or conflict handling of its own.

use std::fs;
use std::path::{Path, PathBuf};

use crate::files::write_atomically;
use crate::history::HistoryError;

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

/// Where devices meet: the sync folder, holding the storage of every
/// project syncing through it, a folder each named by the project's id.
/// Every reach into it goes through here, to find the projects it holds, a
/// project's storage, or the project a change in it is news of, so another
/// kind of place to meet, a bucket, takes the place of this alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncFolder {
    folder: PathBuf,
}

impl SyncFolder {
    /// The sync folder at `folder`.
    #[must_use]
    pub fn new(folder: &Path) -> Self {
        Self {
            folder: folder.to_path_buf(),
        }
    }

    /// The folder to watch: a change in it is news that a project's storage
    /// has something new.
    #[must_use]
    pub fn watched(&self) -> &Path {
        &self.folder
    }

    /// The ids of the projects with storage here; a hidden or `_` name, and
    /// anything not a folder, is no project's.
    #[must_use]
    pub fn projects(&self) -> Vec<String> {
        let items = fs::read_dir(&self.folder).into_iter().flatten().flatten();
        let mut ids: Vec<String> = items
            .filter(|item| item.path().is_dir())
            .filter_map(|item| item.file_name().into_string().ok())
            .filter(|name| !name.starts_with('_') && !name.starts_with('.'))
            .collect();
        ids.sort();

        ids
    }

    /// The storage of the project `id`.
    #[must_use]
    pub fn storage_of(&self, id: &str) -> FolderStorage {
        FolderStorage::new(&self.folder.join(id))
    }

    /// The project whose storage holds `path`, a path changed in the sync
    /// folder; none for a path outside it.
    #[must_use]
    pub fn project_of(&self, path: &Path) -> Option<String> {
        path.strip_prefix(&self.folder)
            .ok()
            .and_then(|within| within.components().next())
            .map(|first| first.as_os_str().to_string_lossy().into_owned())
    }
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
        write_atomically(&self.directory.join(key), bytes).map_err(HistoryError::from)
    }

    fn get(&self, key: &str) -> Result<Option<Vec<u8>>, HistoryError> {
        let path = self.directory.join(key);
        let bytes = if path.is_file() {
            arrived(fs::read(&path), &path)?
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

/// The error Apple's systems give a process reading a file that iCloud
/// Drive keeps only in the cloud, when the process may not bring it down
/// itself, as the background sync may not: `EDEADLK`.
const OFFLOADED: i32 = 11;

/// The bytes a read of `path` gave, or none when the file is offloaded to
/// the cloud: then the provider is asked to bring it down, which changes
/// the folder and so wakes the next sync, which reads it.
fn arrived(read: std::io::Result<Vec<u8>>, path: &Path) -> Result<Option<Vec<u8>>, HistoryError> {
    match read {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if cfg!(target_vendor = "apple") && error.raw_os_error() == Some(OFFLOADED) => {
            bring_down(path);
            Ok(None)
        }
        Err(source) => Err(HistoryError::io(path, source)),
    }
}

/// Asks iCloud Drive to download `path`; on a device without `brctl`, such
/// as an iPad, whose app may bring files down itself, nothing is asked.
fn bring_down(path: &Path) {
    // Whether it starts or not, the file is read again at the next sync.
    let _ = std::process::Command::new("/usr/bin/brctl")
        .arg("download")
        .arg(path)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sync_folder_holds_a_project_in_each_folder_named_plainly() {
        let folder = tempfile::tempdir().expect("a folder");
        for made in ["7k2m-9xqd", "a1b2-c3d4", "_old", ".hidden"] {
            fs::create_dir(folder.path().join(made)).expect("made");
        }
        fs::write(folder.path().join("notes.txt"), "").expect("written");
        let shared = SyncFolder::new(folder.path());
        assert_eq!(shared.projects(), ["7k2m-9xqd", "a1b2-c3d4"]);
        shared
            .storage_of("7k2m-9xqd")
            .put("logs/a", b"log")
            .expect("put");
        assert!(folder.path().join("7k2m-9xqd/logs/a").is_file());
        let changed = folder.path().join("a1b2-c3d4/objects/ab/cdef");
        assert_eq!(shared.project_of(&changed).as_deref(), Some("a1b2-c3d4"));
    }

    #[test]
    fn an_offloaded_file_has_not_arrived_and_any_other_failure_is_one() {
        let path = Path::new("/nowhere/logs/device");
        let offloaded = std::io::Error::from_raw_os_error(OFFLOADED);
        let expected = if cfg!(target_vendor = "apple") {
            Some(None)
        } else {
            None
        };
        assert_eq!(arrived(Err(offloaded), path).ok(), expected);
        let denied = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        assert!(arrived(Err(denied), path).is_err());
        assert_eq!(arrived(Ok(vec![1]), path).ok(), Some(Some(vec![1])));
    }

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
