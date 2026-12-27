//! The device's sync settings, and the paths they hold written from `~`.

use crate::files::{DEVICE_SYNC_FILE, RECORD_FILE};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::storage::SyncFolder;
use super::{Folder, HistoryError, read_toml, write_toml};

/// A folder among the device's settings, which the writer may set, or
/// leave to its default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    /// The sync folder, where devices meet.
    SyncFolder,
    /// The projects folder, where a project from another device arrives.
    ProjectsFolder,
}

impl Setting {
    /// Every folder setting, in the order they are shown.
    pub const ALL: [Self; 2] = [Self::SyncFolder, Self::ProjectsFolder];

    /// What the writer calls it.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::SyncFolder => "Sync folder",
            Self::ProjectsFolder => "Projects folder",
        }
    }

    /// Where its value comes from when it is left unset, when its default
    /// is not a plain path.
    #[must_use]
    pub fn default_source(self) -> Option<&'static str> {
        match self {
            Self::SyncFolder => Some("the system's cloud drive"),
            Self::ProjectsFolder => None,
        }
    }
}

/// How this device records and syncs, as `sync.toml` in the configuration
/// folder says. Which projects sync is not a setting but beresta's own record,
/// [`projects::Synced`], since a project may be moved anywhere.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The folder every project syncs through, each in a folder named by
    /// its id; unset, the `Beresta` folder of the system's own cloud
    /// drive, iCloud Drive or `OneDrive`, when it is here.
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

    /// The folder projects sync through: the one set, or the system's own
    /// cloud drive's.
    #[must_use]
    pub fn folder(&self) -> Option<PathBuf> {
        self.folder.clone().or_else(crate::platform::cloud_folder)
    }

    /// The folder projects arrive in: the one set, or `~/Beresta`.
    #[must_use]
    pub fn projects_folder(&self) -> Option<PathBuf> {
        self.projects
            .clone()
            .or_else(|| crate::platform::home().map(|home| home.join("Beresta")))
    }

    /// The folder `setting` is set to, if it is set.
    #[must_use]
    pub fn set_to(&self, setting: Setting) -> Option<&Path> {
        match setting {
            Setting::SyncFolder => self.folder.as_deref(),
            Setting::ProjectsFolder => self.projects.as_deref(),
        }
    }

    /// The folder `setting` names in force: the one set, or its default.
    #[must_use]
    pub fn in_force(&self, setting: Setting) -> Option<PathBuf> {
        match setting {
            Setting::SyncFolder => self.folder(),
            Setting::ProjectsFolder => self.projects_folder(),
        }
    }

    /// Sets `setting` to `folder`, written from `~` or whole, or with none
    /// back to its default. Nothing is saved until [`Settings::save`].
    ///
    /// # Errors
    ///
    /// `folder` is not a folder on this device.
    pub fn set(&mut self, setting: Setting, folder: Option<&Path>) -> Result<(), HistoryError> {
        let folder = folder.map(from_home);
        let checked = match folder {
            Some(folder) if !folder.is_dir() => Err(HistoryError::NotAFolder(folder)),
            folder => Ok(folder),
        };

        checked.map(|folder| match setting {
            Setting::SyncFolder => self.folder = folder,
            Setting::ProjectsFolder => self.projects = folder,
        })
    }

    /// Where devices meet, which every project syncs through.
    #[must_use]
    pub fn sync_folder(&self) -> Option<SyncFolder> {
        self.folder().map(|folder| SyncFolder::new(&folder))
    }
}

/// `path` with a leading `~` read as the home folder.
#[must_use]
pub fn from_home(path: &Path) -> PathBuf {
    let home = crate::platform::home();
    match (path.strip_prefix("~"), home) {
        (Ok(rest), Some(home)) => home.join(rest),
        _ => path.to_path_buf(),
    }
}

/// `path` written from `~` when it is within the home folder.
#[must_use]
pub fn to_home(path: &Path) -> PathBuf {
    let home = crate::platform::home();
    match home.as_deref().map(|home| path.strip_prefix(home)) {
        Some(Ok(rest)) => Path::new("~").join(rest),
        _ => path.to_path_buf(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_setting_takes_only_a_folder_and_goes_back_to_its_default() {
        let here = tempfile::tempdir().expect("a folder");
        let mut settings = Settings::default();
        assert_eq!(settings.set_to(Setting::ProjectsFolder), None);
        settings
            .set(Setting::ProjectsFolder, Some(here.path()))
            .expect("a folder");
        assert_eq!(settings.set_to(Setting::ProjectsFolder), Some(here.path()));
        assert_eq!(
            settings.in_force(Setting::ProjectsFolder),
            Some(here.path().to_owned())
        );
        let missing = here.path().join("missing");
        assert!(matches!(
            settings.set(Setting::SyncFolder, Some(&missing)),
            Err(HistoryError::NotAFolder(folder)) if folder == missing
        ));
        assert_eq!(settings.set_to(Setting::SyncFolder), None);
        settings.set(Setting::ProjectsFolder, None).expect("unset");
        assert_eq!(settings.set_to(Setting::ProjectsFolder), None);
    }
}
