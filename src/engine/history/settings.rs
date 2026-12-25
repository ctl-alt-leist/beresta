//! The device's sync settings, and the paths they hold written from `~`.

use crate::files::{DEVICE_SYNC_FILE, RECORD_FILE};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::storage::SyncFolder;
use super::{Folder, HistoryError, read_toml, write_toml};

/// How this device records and syncs, as `sync.toml` in the configuration
/// folder says. Which projects sync is not a setting but beresta's own record,
/// [`projects::Synced`], since a project may be moved anywhere.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The folder every project syncs through, each in a folder named by
    /// its id; unset, iCloud Drive's `Beresta` folder, when iCloud Drive is
    /// here.
    pub folder: Option<PathBuf>,
    /// The folder a project arrives in from another device, at its place
    /// there; unset, `~/Beresta`.
    pub projects: Option<PathBuf>,
    /// How many minutes without a change close a revision; until then
    /// further changes join it.
    pub session_minutes: u64,
    /// The record of the projects this device syncs, `projects.toml` in the
    /// state folder: not a setting, but where beresta keeps its own record.
    #[serde(skip)]
    pub record: Option<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            folder: None,
            projects: None,
            session_minutes: crate::timing::SESSION_MINUTES,
            record: None,
        }
    }
}

impl Settings {
    /// The settings in the configuration folder, or the defaults when it
    /// has none; a path written from `~` is read from the home folder.
    ///
    /// # Errors
    ///
    /// The file is there and cannot be read.
    pub fn load() -> Result<Self, HistoryError> {
        let path = crate::config::folder().map(|folder| folder.join(DEVICE_SYNC_FILE));
        let read: Option<Self> = path.map(|path| read_toml(&path)).transpose()?.flatten();
        let settings = read.unwrap_or_default();

        Ok(Self {
            folder: settings.folder.map(|folder| from_home(&folder)),
            projects: settings.projects.map(|projects| from_home(&projects)),
            record: crate::config::state_folder().map(|folder| folder.join(RECORD_FILE)),
            ..settings
        })
    }

    /// Saves the settings to the configuration folder, a path within the
    /// home folder written from `~`.
    ///
    /// # Errors
    ///
    /// There is no configuration folder, or it cannot be written.
    pub fn save(&self) -> Result<(), HistoryError> {
        let path = crate::config::folder()
            .map(|folder| folder.join(DEVICE_SYNC_FILE))
            .ok_or(HistoryError::NoFolder(Folder::Configuration))?;
        let written = Self {
            folder: self.folder.as_deref().map(to_home),
            projects: self.projects.as_deref().map(to_home),
            ..self.clone()
        };

        write_toml(&path, &written)
    }

    /// The folder projects sync through: the one set, or iCloud Drive's.
    #[must_use]
    pub fn folder(&self) -> Option<PathBuf> {
        self.folder.clone().or_else(icloud_folder)
    }

    /// The folder projects arrive in: the one set, or `~/Beresta`.
    #[must_use]
    pub fn projects_folder(&self) -> Option<PathBuf> {
        self.projects
            .clone()
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Beresta")))
    }

    /// Where devices meet, which every project syncs through.
    #[must_use]
    pub fn sync_folder(&self) -> Option<SyncFolder> {
        self.folder().map(|folder| SyncFolder::new(&folder))
    }
}

/// The `Beresta` folder of iCloud Drive, when this device has iCloud Drive,
/// capitalized as iCloud Drive's own folders are.
#[must_use]
pub fn icloud_folder() -> Option<PathBuf> {
    let drive = std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|home| home.join("Library/Mobile Documents/com~apple~CloudDocs"));

    drive
        .filter(|drive| cfg!(target_os = "macos") && drive.is_dir())
        .map(|drive| drive.join("Beresta"))
}

/// `path` with a leading `~` read as the home folder.
#[must_use]
pub fn from_home(path: &Path) -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    match (path.strip_prefix("~"), home) {
        (Ok(rest), Some(home)) => home.join(rest),
        _ => path.to_path_buf(),
    }
}

/// `path` written from `~` when it is within the home folder.
#[must_use]
pub fn to_home(path: &Path) -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    match home.as_deref().map(|home| path.strip_prefix(home)) {
        Some(Ok(rest)) => Path::new("~").join(rest),
        _ => path.to_path_buf(),
    }
}
