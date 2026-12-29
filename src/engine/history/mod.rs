//! History and sync: a revision store on git's model, scanned from the folder,
//! merged three ways, and synced through any storage. See `docs/2. Developer Guide/8. History and Sync.md`.
//!
//! [`History`] is the whole of it as a program uses it: record what the folder
//! holds, name a revision, list and restore, and sync with other devices.

pub mod identity;
pub mod merge;
pub mod projects;
pub mod scan;
pub mod storage;
pub mod store;

mod conflicts;
mod exchange;
mod places;
mod reading;
mod record;
mod settings;

pub use settings::{Setting, Settings, from_home, to_home};

use crate::files::{FORMER_FILES, HOME_FILE};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::files::write_atomically;
use crate::project::{ProjectError, find_root};
pub use identity::Device;
use identity::{Id, project_id, project_id_or_new, set_project_id};
use merge::Conflict;
use scan::Index;
use store::{ObjectName, Revision, Snapshot, Store};

/// A folder the history needs, which a device may lack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Folder {
    /// The configuration folder, which holds the device's sync settings.
    Configuration,
    /// The state folder, which holds the record of projects.
    State,
    /// The storage a project syncs through.
    Storage,
}

impl std::fmt::Display for Folder {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = match self {
            Self::Configuration => "configuration folder",
            Self::State => "state folder",
            Self::Storage => "folder to sync through",
        };

        formatter.write_str(name)
    }
}

/// What can go wrong keeping or syncing the history.
#[derive(Debug, thiserror::Error)]
pub enum HistoryError {
    /// A file of the project, the store, or the storage could not be used.
    #[error("{path}: {source}")]
    Io {
        /// The file.
        path: PathBuf,
        /// What went wrong.
        source: std::io::Error,
    },
    /// Something in the store is not what it should be.
    #[error("the history is damaged: {0}")]
    Corrupt(String),
    /// The project could not be found.
    #[error(transparent)]
    Project(#[from] ProjectError),
    /// A TOML file the history keeps could not be read.
    #[error("{path} cannot be read: {source}")]
    Toml {
        /// The file.
        path: PathBuf,
        /// What is wrong in it.
        source: toml::de::Error,
    },
    /// A value could not be written as TOML.
    #[error("cannot be written as TOML: {0}")]
    Encode(#[from] toml::ser::Error),
    /// A project's sync rules are not as they must be.
    #[error(transparent)]
    Rules(#[from] crate::project::unsynced::RulesError),
    /// A folder the work needs is not there on this device.
    #[error("there is no {0}")]
    NoFolder(Folder),
    /// A setting was given a folder that is not one.
    #[error("{0} is not a folder")]
    NotAFolder(PathBuf),
    /// Background sync was asked for on a system it is not built for.
    #[error(
        "background sync is not built for this system yet; `beresta sync --watch` syncs while it runs"
    )]
    NoBackground,
    /// The system's starter, launchd or systemd, would not start the
    /// background sync, saying this.
    #[error("the system would not start the background sync: {0}")]
    Starter(String),
    /// The folders could not be watched, the watcher saying this.
    #[error("the folders cannot be watched: {0}")]
    Watch(String),
    /// A revision was asked for by a name that matches none, or several.
    #[error("no single revision is named {0}")]
    NoRevision(String),
    /// There is nothing recorded yet to name.
    #[error("nothing has been recorded yet")]
    NothingRecorded,
}

impl HistoryError {
    /// An I/O error at `path`.
    #[must_use]
    pub fn io(path: &Path, source: std::io::Error) -> Self {
        Self::from(crate::files::FileError::new(path, source))
    }
}

impl From<crate::files::FileError> for HistoryError {
    fn from(error: crate::files::FileError) -> Self {
        let crate::files::FileError { path, source } = error;

        Self::Io { path, source }
    }
}

/// A revision as listed: its name, what it records, and what it was called.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    /// Its object name.
    pub name: ObjectName,
    /// The revision.
    pub revision: Revision,
    /// The names the writer gave it.
    pub labels: Vec<String>,
    /// The name of the device that made it.
    pub device_name: String,
}

/// One device's part in a project's history, as this device knows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Activity {
    /// The device's id.
    pub device: String,
    /// Its name, as its log gives it.
    pub name: String,
    /// Whether it is the device reading the history.
    pub is_this: bool,
    /// How many revisions it made, merges among them.
    pub revisions: usize,
    /// Its last edit: the latest revision it made that is not a merge.
    pub last: Option<Edit>,
}

/// An edit: when it was recorded, and what it did, path by path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    /// When, in seconds since 1970, UTC.
    pub time: u64,
    /// The paths it touched, and how.
    pub changes: Vec<(String, Change)>,
}

/// What one revision did to one path, against its first parent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// The path is new.
    Added,
    /// The path's contents changed.
    Changed,
    /// The path is gone.
    Removed,
}

/// What a sync did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncReport {
    /// The revisions sent to storage.
    pub sent: usize,
    /// The devices whose changes were taken in.
    pub received: Vec<String>,
    /// The paths written in the folder.
    pub written: Vec<String>,
    /// The conflicts the merges found.
    pub conflicts: Vec<Conflict>,
    /// The paths whose media has yet to arrive, written once it does.
    pub awaited: Vec<String>,
    /// What of other devices' logs and revisions this sync looked for in
    /// storage and did not find, by key: what keeps their changes from
    /// arriving.
    pub unfound: Vec<String>,
}

/// Which device keeps a store, and in which folder: a store found kept by
/// another device, or in another folder, was carried there.
#[derive(Serialize, Deserialize)]
struct Home {
    device: String,
    folder: PathBuf,
}

/// A project's history on this device.
pub struct History {
    root: PathBuf,
    store: Store,
    device: Device,
    project: String,
    index: Index,
    settings: Settings,
}

impl History {
    /// The history of the project holding `start`, begun if it has none.
    ///
    /// # Errors
    ///
    /// No project holds `start`, or the store cannot be opened.
    pub fn open(start: &Path) -> Result<Self, HistoryError> {
        Self::open_as(start, Device::this(), Settings::load()?)
    }

    /// The history of the project holding `start`, kept by `device` with
    /// `settings`.
    ///
    /// # Errors
    ///
    /// No project holds `start`, or the store cannot be opened.
    pub fn open_as(start: &Path, device: Device, settings: Settings) -> Result<Self, HistoryError> {
        let root = find_root(start)?;
        let store = Store::open(&root)?;
        let index = Index::load(&store)?;
        let mut history = Self {
            root,
            store,
            device,
            project: String::new(),
            index,
            settings,
        };
        history.settle_home()?;

        Ok(history)
    }

    /// Settles the project's id and this device's place in the store, for a
    /// store carried here from elsewhere. A copy of a project, whose folder
    /// still holds the original, becomes a project of its own with a new
    /// id; a store kept by another device, on a disk moved to this machine,
    /// is carried on from where that device left it.
    fn settle_home(&mut self) -> Result<(), HistoryError> {
        let directory = self.store.directory().to_path_buf();
        let home: Option<Home> = read_toml(&directory.join(HOME_FILE))?;
        let former: Option<Device> = read_toml(&directory.join(FORMER_FILES[0])).ok().flatten();
        let keeper = home
            .as_ref()
            .map(|home| home.device.clone())
            .or(former.map(|device| device.id));
        let here = fs::canonicalize(&self.root).unwrap_or_else(|_| self.root.clone());
        let mut project = project_id_or_new(&self.root)?;
        let is_copy = home.is_some_and(|home| {
            home.folder != here && project_id(&home.folder).as_deref() == Some(project.as_str())
        });
        if is_copy {
            // A copy is a project of its own, and syncs only once chosen.
            project = set_project_id(&self.root, &Id::fresh().to_string(), false)?;
        }
        if let Some(keeper) = keeper.filter(|keeper| *keeper != self.device.id) {
            let mut log = self.store.log(&self.device.id)?;
            let kept = self.store.log(&keeper)?.head();
            if let (None, Some(head)) = (log.head(), kept) {
                self.move_head(&mut log, head)?;
            }
        }
        // A project moved while beresta was closed is followed from here. The
        // record of synced projects is not this history's to keep, so one
        // that cannot be written is told at the next sync instead.
        let _ = projects::follow(&self.settings, &project, &here);
        write_toml(
            &directory.join(HOME_FILE),
            &Home {
                device: self.device.id.clone(),
                folder: here,
            },
        )?;
        for former in FORMER_FILES {
            // Read above where it mattered; one left behind is harmless.
            let _ = fs::remove_file(directory.join(former));
        }
        self.project = project;

        Ok(())
    }

    /// The project's root.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// This device.
    #[must_use]
    pub fn device(&self) -> &Device {
        &self.device
    }

    /// The project's id, the same on every device it syncs to.
    #[must_use]
    pub fn project(&self) -> &str {
        &self.project
    }

    /// The store.
    #[must_use]
    pub fn store(&self) -> &Store {
        &self.store
    }

    /// The settings.
    #[must_use]
    pub fn settings(&self) -> &Settings {
        &self.settings
    }
}

/// The paths whose blobs differ between two snapshots, with each side's.
pub(super) type Difference = (String, Option<ObjectName>, Option<ObjectName>);

pub(super) fn differences(before: &Snapshot, after: &Snapshot) -> Vec<Difference> {
    let paths: BTreeSet<&String> = before.files.keys().chain(after.files.keys()).collect();

    paths
        .into_iter()
        .filter_map(|path| {
            let old = before.files.get(path).copied();
            let new = after.files.get(path).copied();
            (old != new).then(|| (path.clone(), old, new))
        })
        .collect()
}

/// The time now in milliseconds, for a move, which another device follows
/// only when it is later than its own last move: in seconds, two moves made
/// within one second would read as made at once.
fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

fn read_text(path: &Path) -> Result<String, HistoryError> {
    let text = if path.exists() {
        fs::read_to_string(path).map_err(|source| HistoryError::io(path, source))?
    } else {
        String::new()
    };

    Ok(text)
}

fn read_toml<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<Option<T>, HistoryError> {
    let read = if path.exists() {
        let text = read_text(path)?;
        Some(toml::from_str(&text).map_err(|source| HistoryError::Toml {
            path: path.to_path_buf(),
            source,
        })?)
    } else {
        None
    };

    Ok(read)
}

fn write_toml<T: Serialize>(path: &Path, value: &T) -> Result<(), HistoryError> {
    let text = toml::to_string(value)?;

    write_atomically(path, text.as_bytes()).map_err(HistoryError::from)
}

/// A snapshot's files, read back as text, for tests and for showing.
///
/// # Errors
///
/// A blob cannot be read.
pub fn texts(store: &Store, snapshot: &Snapshot) -> Result<BTreeMap<String, String>, HistoryError> {
    snapshot
        .files
        .iter()
        .map(|(path, blob)| {
            let bytes = store.get(*blob)?;
            Ok((path.clone(), String::from_utf8_lossy(&bytes).into_owned()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_in_the_settings_is_written_from_home_and_read_back_whole() {
        let home = crate::platform::home().expect("a home");
        let drive = home.join("Library/Mobile Documents/com~apple~CloudDocs/Beresta");
        assert_eq!(
            to_home(&drive),
            Path::new("~/Library/Mobile Documents/com~apple~CloudDocs/Beresta")
        );
        // The drives' own folders are capitalized, and so is beresta's.
        if let Some(folder) = crate::platform::cloud_folder() {
            assert_eq!(folder.file_name(), Some(std::ffi::OsStr::new("Beresta")));
        }
        assert_eq!(from_home(&to_home(&drive)), drive);
        assert_eq!(
            to_home(Path::new("/Volumes/Shared")),
            Path::new("/Volumes/Shared")
        );
        assert_eq!(
            from_home(Path::new("/Volumes/Shared")),
            Path::new("/Volumes/Shared")
        );
    }

    #[test]
    fn a_project_syncs_through_a_folder_named_by_its_id() {
        let settings = Settings {
            folder: Some(PathBuf::from("/Shared")),
            ..Settings::default()
        };
        let shared = settings.sync_folder().expect("a sync folder");
        assert_eq!(shared.watched(), Path::new("/Shared"));
        let changed = Path::new("/Shared/7k2m-9xqd/logs/a1b2-c3d4");
        assert_eq!(shared.project_of(changed).as_deref(), Some("7k2m-9xqd"));
        assert_eq!(shared.project_of(Path::new("/Elsewhere/7k2m-9xqd")), None);
    }
}
