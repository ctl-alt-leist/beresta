//! History and sync: a revision store on git's model, scanned from the folder,
//! merged three ways, and synced through any storage. See `docs/8. History and Sync.md`.
//!
//! [`History`] is the whole of it as a program uses it: record what the folder
//! holds, name a revision, list and restore, and sync with other devices.

pub mod identity;
pub mod merge;
pub mod projects;
pub mod scan;
pub mod storage;
pub mod store;

use crate::files::{
    CONFLICTS_FILE, DEVICE_SYNC_FILE, FORMER_FILES, HOME_FILE, LOGGED_FILE, PROJECT_DIRECTORY,
    PROJECT_PATH, RECORD_FILE, SENT_FILE, SYNC_RULES_FILE,
};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::files::{read_if_there, write_atomically};
use crate::project::unsynced::{PACKAGE_MANIFESTS, SyncRules};
use crate::project::{ProjectError, find_root};
pub use identity::Device;
use identity::{Id, project_id, project_id_or_new, set_project_id};
use merge::{Conflict, ConflictKind, ancestors, common_ancestor, merge_snapshots, merge_text};
use scan::{Index, scan};
use storage::Storage;
use store::{Log, LogEntry, ObjectName, Revision, Snapshot, Store};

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
    /// Background sync was asked for off macOS, which alone runs it.
    #[error("background sync is for macOS")]
    NotOnMacos,
    /// launchd would not start the background sync, saying this.
    #[error("launchd would not start the background sync: {0}")]
    Launchd(String),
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

    /// The folder the project with id `project` syncs through.
    #[must_use]
    pub fn storage_of(&self, project: &str) -> Option<PathBuf> {
        self.folder().map(|folder| folder.join(project))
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

    /// The revision this device's head points to.
    ///
    /// # Errors
    ///
    /// Its log cannot be read.
    pub fn head(&self) -> Result<Option<ObjectName>, HistoryError> {
        Ok(self.store.log(&self.device.id)?.head())
    }

    /// Records what the folder holds now as a revision, and returns it; none
    /// when nothing changed. A change made soon after the last revision,
    /// before that one was named or sent, joins it instead of following it.
    ///
    /// # Errors
    ///
    /// The folder cannot be scanned or the store written.
    pub fn record(&mut self) -> Result<Option<ObjectName>, HistoryError> {
        self.record_at(now(), true)
    }

    fn record_at(&mut self, time: u64, may_join: bool) -> Result<Option<ObjectName>, HistoryError> {
        let scanned = scan(&self.root, &self.store, &mut self.index)?;
        self.index.save(&self.store)?;
        let snapshot = self.store.put_snapshot(&scanned)?;
        let mut log = self.store.log(&self.device.id)?;
        let head = log.head();
        let last = head.map(|head| self.store.revision(head)).transpose()?;
        // An empty project with no history, its id all it holds, has nothing
        // to record, so a new device takes the others' history rather than
        // merging with nothing.
        let is_unchanged = match &last {
            Some(last) => last.snapshot == snapshot,
            None => scanned.files.keys().all(|path| *path == PROJECT_PATH),
        };
        let recorded = if is_unchanged {
            None
        } else {
            let joins = match (head, &last) {
                (Some(head), Some(last)) if may_join => {
                    last.device == self.device.id
                        && last.parents.len() <= 1
                        && time.saturating_sub(last.time) < 60 * self.settings.session_minutes
                        && !log.names().any(|(named, _)| named == head)
                        && !self.sent()?.contains(&head)
                }
                _ => false,
            };
            let parents = match (joins, head, last) {
                (true, _, Some(last)) => last.parents,
                (_, head, _) => head.into_iter().collect(),
            };
            let revision = self.store.put_revision(&Revision {
                snapshot,
                parents,
                device: self.device.id.clone(),
                time,
            })?;
            if joins {
                log.entries.pop();
            }
            self.move_head(&mut log, revision)?;
            Some(revision)
        };

        Ok(recorded)
    }

    /// Records the folder, then names the revision it now stands at.
    ///
    /// # Errors
    ///
    /// Nothing has been recorded, or the log cannot be written.
    pub fn name(&mut self, label: &str) -> Result<ObjectName, HistoryError> {
        self.record()?;
        let mut log = self.store.log(&self.device.id)?;
        let head = log.head().ok_or(HistoryError::NothingRecorded)?;
        log.entries.push(LogEntry::Name(head, label.to_owned()));
        self.store.set_log(&self.device.id, &log)?;

        Ok(head)
    }

    /// Every revision known here, from every device, latest first.
    ///
    /// # Errors
    ///
    /// The logs or a revision cannot be read.
    pub fn revisions(&self) -> Result<Vec<Listed>, HistoryError> {
        let mut labels: HashMap<ObjectName, Vec<String>> = HashMap::new();
        let mut device_names = HashMap::new();
        let mut known = HashSet::new();
        for device in self.store.devices()? {
            let log = self.store.log(&device)?;
            for (revision, label) in log.names() {
                labels.entry(revision).or_default().push(label.to_owned());
            }
            if let Some(head) = log.head().filter(|head| self.store.has(*head)) {
                known.extend(ancestors(&self.store, head)?);
            }
            device_names.insert(
                device.clone(),
                log.device_name().unwrap_or(&device).to_owned(),
            );
        }
        let mut listed = known
            .into_iter()
            .map(|name| {
                let revision = self.store.revision(name)?;
                let device_name = device_names
                    .get(&revision.device)
                    .cloned()
                    .unwrap_or_else(|| revision.device.clone());
                Ok(Listed {
                    name,
                    labels: labels.remove(&name).unwrap_or_default(),
                    device_name,
                    revision,
                })
            })
            .collect::<Result<Vec<_>, HistoryError>>()?;
        listed.sort_by(|first, second| {
            (second.revision.time, second.name).cmp(&(first.revision.time, first.name))
        });

        Ok(listed)
    }

    /// Every device known to the history, this one first and then the one
    /// that edited last: what each has made, and its last edit.
    ///
    /// # Errors
    ///
    /// The logs, a revision, or a snapshot cannot be read.
    pub fn devices(&self) -> Result<Vec<Activity>, HistoryError> {
        let revisions = self.revisions()?;
        let mut devices: Vec<String> = self.store.devices()?;
        devices.extend(
            revisions
                .iter()
                .map(|listed| listed.revision.device.clone()),
        );
        devices.push(self.device.id.clone());
        devices.sort();
        devices.dedup();
        let mut activities = devices
            .into_iter()
            .map(|device| {
                let made: Vec<&Listed> = revisions
                    .iter()
                    .filter(|listed| listed.revision.device == device)
                    .collect();
                let is_this = device == self.device.id;
                let logged = self.store.log(&device)?.device_name().map(str::to_owned);
                let name = if is_this {
                    self.device.name.clone()
                } else {
                    logged
                        .or_else(|| made.first().map(|listed| listed.device_name.clone()))
                        .unwrap_or_else(|| device.clone())
                };
                // The latest edit by time; of two in one second, the one
                // after the other, which has the more ancestors.
                let edits: Vec<&&Listed> = made
                    .iter()
                    .filter(|listed| listed.revision.parents.len() < 2)
                    .collect();
                let latest = edits.iter().map(|listed| listed.revision.time).max();
                let last = edits
                    .into_iter()
                    .filter(|listed| Some(listed.revision.time) == latest)
                    .map(|listed| {
                        ancestors(&self.store, listed.name).map(|before| (before.len(), *listed))
                    })
                    .collect::<Result<Vec<_>, HistoryError>>()?
                    .into_iter()
                    .max_by_key(|(before, _)| *before)
                    .map(|(_, listed)| {
                        self.changes(listed.name).map(|changes| Edit {
                            time: listed.revision.time,
                            changes,
                        })
                    })
                    .transpose()?;
                Ok(Activity {
                    revisions: made.len(),
                    device,
                    name,
                    is_this,
                    last,
                })
            })
            .collect::<Result<Vec<_>, HistoryError>>()?;
        activities.sort_by_key(|activity| {
            (
                !activity.is_this,
                std::cmp::Reverse(activity.last.as_ref().map(|edit| edit.time)),
            )
        });

        Ok(activities)
    }

    /// The revision a writer means by `text`: a name they gave one, or the
    /// start of its object name.
    ///
    /// # Errors
    ///
    /// No revision, or more than one, answers to it.
    pub fn find(&self, text: &str) -> Result<ObjectName, HistoryError> {
        let revisions = self.revisions()?;
        let labeled: Vec<ObjectName> = revisions
            .iter()
            .filter(|listed| listed.labels.iter().any(|label| label == text))
            .map(|listed| listed.name)
            .collect();
        let found: Vec<ObjectName> = if labeled.is_empty() {
            revisions
                .iter()
                .filter(|listed| !text.is_empty() && listed.name.to_string().starts_with(text))
                .map(|listed| listed.name)
                .collect()
        } else {
            labeled
        };

        match found.as_slice() {
            [only] => Ok(*only),
            _ => Err(HistoryError::NoRevision(text.to_owned())),
        }
    }

    /// What `revision` did, path by path, against its first parent.
    ///
    /// # Errors
    ///
    /// It or its parent cannot be read.
    pub fn changes(&self, revision: ObjectName) -> Result<Vec<(String, Change)>, HistoryError> {
        let revision = self.store.revision(revision)?;
        let after = self.store.snapshot(revision.snapshot)?;
        let before = match revision.parents.first() {
            Some(parent) => self
                .store
                .snapshot(self.store.revision(*parent)?.snapshot)?,
            None => Snapshot::default(),
        };

        Ok(differences(&before, &after)
            .into_iter()
            .map(|(path, old, new)| {
                let change = match (old, new) {
                    (None, _) => Change::Added,
                    (_, None) => Change::Removed,
                    _ => Change::Changed,
                };
                (path, change)
            })
            .collect())
    }

    /// Brings back `paths`, or the whole project when none are given, as
    /// they were at `revision`, recording the folder first so nothing is
    /// lost and the restored state after; returns the paths written.
    ///
    /// # Errors
    ///
    /// The revision cannot be read or the folder written.
    pub fn restore(
        &mut self,
        revision: ObjectName,
        paths: &[String],
    ) -> Result<Vec<String>, HistoryError> {
        self.record()?;
        let current = self.index.snapshot();
        let then = self
            .store
            .snapshot(self.store.revision(revision)?.snapshot)?;
        let target = if paths.is_empty() {
            then
        } else {
            let mut target = current.clone();
            for path in paths {
                match then.files.get(path) {
                    Some(blob) => target.files.insert(path.clone(), *blob),
                    None => target.files.remove(path),
                };
            }
            target
        };
        let written = self.apply(&current, &target, &mut Vec::new())?;
        self.index.save(&self.store)?;
        // A revision of its own, so the state it replaced stays in history.
        self.record_at(now(), false)?;

        Ok(written)
    }

    /// The conflicts merges have left for the writer.
    ///
    /// # Errors
    ///
    /// The record of them cannot be read.
    pub fn conflicts(&self) -> Result<Vec<Conflict>, HistoryError> {
        let path = self.store.directory().join(CONFLICTS_FILE);
        let text = read_text(&path)?;

        text.lines().map(decode_conflict).collect()
    }

    /// Clears the conflict at `path`, once the writer has settled it; true
    /// when there was one.
    ///
    /// # Errors
    ///
    /// The record of conflicts cannot be read or written.
    pub fn resolve(&self, path: &str) -> Result<bool, HistoryError> {
        let conflicts = self.conflicts()?;
        let kept: Vec<Conflict> = conflicts
            .iter()
            .filter(|conflict| conflict.path != path)
            .cloned()
            .collect();
        self.save_conflicts(&kept)?;

        Ok(kept.len() < conflicts.len())
    }

    /// The place another device moved the project to after this one last
    /// moved it, when that is not `place`, where it is here: where the
    /// writer means it to be, for this device to follow.
    ///
    /// # Errors
    ///
    /// The store's logs cannot be read.
    pub fn place_to_follow(&self, place: &str) -> Result<Option<String>, HistoryError> {
        let own = self.store.log(&self.device.id)?;
        let since = own.last_move().map_or(0, |(time, _)| time);
        let mut latest: Option<(u64, String)> = None;
        for device in self.store.devices()? {
            let is_other = device != self.device.id;
            let log = self.store.log(&device)?;
            let moved = log
                .last_move()
                .filter(|(time, _)| is_other && *time > since)
                .filter(|(time, _)| latest.as_ref().is_none_or(|(best, _)| time > best));
            if let Some((time, moved)) = moved {
                latest = Some((time, moved.to_owned()));
            }
        }

        Ok(latest
            .map(|(_, moved)| moved)
            .filter(|moved| moved != place))
    }

    /// Records that the project is at `place` because this device followed
    /// it there, so the place is not taken for a move of its own.
    ///
    /// # Errors
    ///
    /// The log cannot be written.
    pub fn followed_to(&self, place: &str) -> Result<(), HistoryError> {
        let mut log = self.store.log(&self.device.id)?;
        log.entries.push(LogEntry::Place(place.to_owned()));

        self.store.set_log(&self.device.id, &log)
    }

    /// Records the folder, takes in what other devices have left in
    /// `storage`, merging where both changed the project, writes the result
    /// into the folder, and leaves this device's revisions for the others,
    /// with the project's `place` in its vault when it has one, so a device
    /// that has never had the project knows where to put it.
    ///
    /// # Errors
    ///
    /// The folder, the store, or the storage cannot be read or written.
    pub fn sync(
        &mut self,
        storage: &dyn Storage,
        place: Option<&str>,
    ) -> Result<SyncReport, HistoryError> {
        let mut report = SyncReport::default();
        self.record()?;
        let mut sent = self.sent()?;
        // Storage without this device's log has lost what was sent to it,
        // or is new, as for a copy given its own id: all of it goes again.
        // Whether the log is there is asked, not its bytes, since a log the
        // provider has offloaded reads as not yet arrived.
        if !storage.has(&format!("logs/{}", self.device.id))? {
            sent.clear();
        }
        if let Some(place) = place {
            let mut log = self.store.log(&self.device.id)?;
            // A place other than the one last given is a move the writer
            // made here, which the other devices follow; the first is not.
            let entry = match log.place() {
                None => Some(LogEntry::Place(place.to_owned())),
                Some(last) if last != place => Some(LogEntry::Moved(now(), place.to_owned())),
                Some(_) => None,
            };
            if let Some(entry) = entry {
                log.entries.push(entry);
                self.store.set_log(&self.device.id, &log)?;
            }
        }
        let heads = self.receive(storage, &mut sent, &mut report.unfound)?;
        for (device, head) in heads {
            if self.take(head, &mut report.written, &mut report.conflicts)? {
                report.received.push(device);
            }
        }
        report.written.extend(self.fill(storage)?);
        report.awaited = self.index.pending.keys().cloned().collect();
        self.index.save(&self.store)?;
        if !report.conflicts.is_empty() {
            let mut conflicts = self.conflicts()?;
            conflicts.retain(|old| report.conflicts.iter().all(|new| new.path != old.path));
            conflicts.extend(report.conflicts.iter().cloned());
            self.save_conflicts(&conflicts)?;
        }
        report.sent = self.send(storage, &mut sent)?;
        self.save_sent(&sent)?;

        Ok(report)
    }

    /// Copies the other devices' logs from storage, with every object their
    /// revisions need, and returns each device's head that arrived whole.
    fn receive(
        &self,
        storage: &dyn Storage,
        sent: &mut BTreeSet<ObjectName>,
        unfound: &mut Vec<String>,
    ) -> Result<Vec<(String, ObjectName)>, HistoryError> {
        let mut heads = Vec::new();
        for key in storage.list("logs/")? {
            let device = key.trim_start_matches("logs/").to_owned();
            let bytes = if device == self.device.id {
                None
            } else {
                let got = storage.get(&key)?;
                if got.is_none() {
                    unfound.push(key.clone());
                }
                got
            };
            if let Some(bytes) = bytes {
                let log = Log::decode(&bytes)?;
                self.store.set_log(&device, &log)?;
                let named: BTreeSet<ObjectName> = log
                    .entries
                    .iter()
                    .filter_map(|entry| match entry {
                        LogEntry::Head(revision) | LogEntry::Name(revision, _) => Some(*revision),
                        LogEntry::Device(_) | LogEntry::Place(_) | LogEntry::Moved(..) => None,
                    })
                    .collect();
                for revision in named {
                    self.fetch(storage, revision, sent, unfound)?;
                }
                let name = log.device_name().unwrap_or(&device).to_owned();
                if let Some(head) = log.head().filter(|head| self.store.has(*head)) {
                    heads.push((name, head));
                }
            }
        }

        Ok(heads)
    }

    /// Fetches `wanted` and everything it names that the store lacks, each
    /// object stored only after all it awaits, so an object in the store
    /// always has its whole history and writing beside it. Media follows,
    /// fetched as the files awaiting it are filled; objects that have not
    /// reached storage yet are left for a later sync.
    fn fetch(
        &self,
        storage: &dyn Storage,
        wanted: ObjectName,
        sent: &mut BTreeSet<ObjectName>,
        unfound: &mut Vec<String>,
    ) -> Result<(), HistoryError> {
        let mut pending = vec![(wanted, None::<Vec<u8>>)];
        let mut seen = HashSet::new();
        while let Some((name, fetched)) = pending.pop() {
            match fetched {
                _ if self.store.has(name) => {}
                Some(bytes) => {
                    let is_whole = Store::named_by(&bytes)?
                        .awaited
                        .into_iter()
                        .all(|named| self.store.has(named));
                    if is_whole {
                        self.store.put_named(name, &bytes)?;
                        if bytes.starts_with(b"beresta revision") {
                            sent.insert(name);
                        }
                    }
                }
                None if seen.insert(name) => {
                    let got = storage.get(&name.key())?;
                    if got.is_none() && !unfound.contains(&name.key()) {
                        unfound.push(name.key());
                    }
                    if let Some(bytes) = got {
                        let named = Store::named_by(&bytes)?;
                        pending.push((name, Some(bytes)));
                        pending.extend(
                            named
                                .awaited
                                .into_iter()
                                .filter(|named| !self.store.has(*named))
                                .map(|named| (named, None)),
                        );
                    }
                }
                None => {}
            }
        }

        Ok(())
    }

    /// Fetches the blob `blob` when the store lacks it and storage has it;
    /// whether the store has it now.
    fn fetch_blob(&self, storage: &dyn Storage, blob: ObjectName) -> Result<bool, HistoryError> {
        if !self.store.has(blob)
            && let Some(bytes) = storage.get(&blob.key())?
        {
            self.store.put_named(blob, &bytes)?;
        }

        Ok(self.store.has(blob))
    }

    /// Writes each pending file whose media has now arrived, fetching it
    /// from storage first, unless the file was changed here meanwhile;
    /// returns the paths written.
    fn fill(&mut self, storage: &dyn Storage) -> Result<Vec<String>, HistoryError> {
        let mut written = Vec::new();
        for (path, blob) in self.index.pending.clone() {
            let file = self.root.join(&path);
            // The scan that began the sync let go of any path changed here;
            // this is for one changed while the sync ran.
            if self.fetch_blob(storage, blob)? && self.index.is_current(&path, &file)? {
                self.store.copy_out(blob, &file)?;
                self.index.record(&path, &file, blob)?;
                self.index.pending.remove(&path);
                written.push(path);
            }
        }

        Ok(written)
    }

    /// Takes another device's head into this one: nothing when this device
    /// has it already, its state when this device is behind it, a merge
    /// when the two grew apart. True when anything changed.
    fn take(
        &mut self,
        theirs: ObjectName,
        written: &mut Vec<String>,
        conflicts: &mut Vec<Conflict>,
    ) -> Result<bool, HistoryError> {
        let mut log = self.store.log(&self.device.id)?;
        let ours = log.head();
        let current = self.index.snapshot();
        let their_state = self.store.snapshot(self.store.revision(theirs)?.snapshot)?;
        let is_behind = match ours {
            Some(ours) => ancestors(&self.store, theirs)?.contains(&ours),
            None => true,
        };
        let has_it = match ours {
            Some(ours) => ancestors(&self.store, ours)?.contains(&theirs),
            None => false,
        };
        let took = if has_it {
            false
        } else if is_behind {
            written.extend(self.apply(&current, &their_state, conflicts)?);
            self.move_head(&mut log, theirs)?;
            true
        } else if let Some(ours) = ours {
            let base = match common_ancestor(&self.store, ours, theirs)? {
                Some(base) => self.store.snapshot(self.store.revision(base)?.snapshot)?,
                None => Snapshot::default(),
            };
            let our_state = self.store.snapshot(self.store.revision(ours)?.snapshot)?;
            let (merged, found) = merge_snapshots(&self.store, &base, &our_state, &their_state)?;
            conflicts.extend(found);
            written.extend(self.apply(&current, &merged, conflicts)?);
            let snapshot = self.store.put_snapshot(&self.index.snapshot())?;
            let revision = self.store.put_revision(&Revision {
                snapshot,
                parents: vec![ours, theirs],
                device: self.device.id.clone(),
                time: now(),
            })?;
            self.move_head(&mut log, revision)?;
            true
        } else {
            false
        };

        Ok(took)
    }

    /// Writes into the folder what differs between `from`, what the folder
    /// held at the last scan, and `to`, each file whole and at once. A file
    /// changed since that scan is merged with what arrives, never replaced.
    fn apply(
        &mut self,
        from: &Snapshot,
        to: &Snapshot,
        conflicts: &mut Vec<Conflict>,
    ) -> Result<Vec<String>, HistoryError> {
        let mut written = Vec::new();
        let rules = self.rules_of(to)?;
        for (path, old, new) in differences(from, to) {
            let file = self.root.join(&path);
            let is_current = self.index.is_current(&path, &file)?;
            // A path gone there because the rules now leave it out stays here.
            // A folder is a package by a manifest the revision holds, which
            // may be written only after the paths it governs.
            let is_package = |folder: &str| {
                PACKAGE_MANIFESTS.iter().any(|manifest| {
                    let at = if folder.is_empty() {
                        (*manifest).to_owned()
                    } else {
                        format!("{folder}/{manifest}")
                    };
                    to.files.contains_key(&at)
                })
            };
            let is_left_out = new.is_none() && rules.left_out_where(&path, is_package).is_some();
            match (new, is_current) {
                (Some(blob), true) if self.store.has(blob) => {
                    self.store.copy_out(blob, &file)?;
                    self.index.record(&path, &file, blob)?;
                    self.index.pending.remove(&path);
                    written.push(path);
                }
                // Media on its way: what the folder holds stays until it
                // arrives.
                (Some(blob), true) => {
                    self.index.pending.insert(path, blob);
                }
                // Changed here, and the media there has yet to arrive: what
                // is here is kept, as media never merges.
                (Some(blob), false)
                    if !self.store.has(blob) || old.is_some_and(|old| !self.store.has(old)) => {}
                (Some(blob), false) => match read_if_there(&file)? {
                    // Deleted here since the scan and changed there: the change
                    // is kept, as a merge of the two histories keeps it.
                    None => {
                        self.store.copy_out(blob, &file)?;
                        self.index.record(&path, &file, blob)?;
                        conflicts.push(Conflict {
                            path: path.clone(),
                            kind: ConflictKind::DeletedHere,
                            incoming: Some(blob),
                            base: old,
                        });
                        written.push(path);
                    }
                    Some(local) => {
                        let base = old.map(|old| self.store.get(old)).transpose()?;
                        let incoming = self.store.get(blob)?;
                        let texts = (
                            std::str::from_utf8(base.as_deref().unwrap_or_default()).ok(),
                            std::str::from_utf8(&local).ok(),
                            std::str::from_utf8(&incoming).ok(),
                        );
                        if let (Some(base), Some(local), Some(incoming)) = texts {
                            let (text, is_conflicted) = merge_text(base, local, incoming);
                            if is_conflicted {
                                conflicts.push(Conflict {
                                    path: path.clone(),
                                    kind: ConflictKind::Text,
                                    incoming: Some(blob),
                                    base: old,
                                });
                            }
                            write_atomically(&file, text.as_bytes())?;
                            written.push(path);
                        }
                    }
                },
                (None, true) => {
                    if file.exists() && !is_left_out {
                        fs::remove_file(&file).map_err(|source| HistoryError::io(&file, source))?;
                        remove_empty_directories(&self.root, &file);
                        written.push(path.clone());
                    }
                    self.index.entries.remove(&path);
                    self.index.pending.remove(&path);
                }
                // Changed here since the scan and gone there: kept.
                (None, false) => {}
            }
        }

        Ok(written)
    }

    /// The sync rules `snapshot` holds, or the folder's when it holds none
    /// that has arrived.
    fn rules_of(&self, snapshot: &Snapshot) -> Result<SyncRules, HistoryError> {
        let path = format!("{PROJECT_DIRECTORY}/{SYNC_RULES_FILE}");
        let arrived = snapshot
            .files
            .get(&path)
            .filter(|blob| self.store.has(**blob))
            .map(|blob| self.store.get(*blob))
            .transpose()?;
        let rules = match arrived {
            Some(bytes) => SyncRules::parse(&String::from_utf8_lossy(&bytes)),
            None => SyncRules::read(&self.root),
        };

        rules.map_err(HistoryError::from)
    }

    /// Leaves in storage every revision of this device's history that is
    /// not there yet, with what it needs, then this device's log; returns
    /// how many revisions went.
    fn send(
        &self,
        storage: &dyn Storage,
        sent: &mut BTreeSet<ObjectName>,
    ) -> Result<usize, HistoryError> {
        let log = self.store.log(&self.device.id)?;
        let mut order = Vec::new();
        if let Some(head) = log.head() {
            // Parents before children, so storage never holds a revision
            // whose history has not arrived.
            let mut pending = vec![(head, false)];
            let mut seen = HashSet::new();
            while let Some((revision, expanded)) = pending.pop() {
                if expanded {
                    order.push(revision);
                } else if !sent.contains(&revision) && seen.insert(revision) {
                    pending.push((revision, true));
                    for parent in self.store.revision(revision)?.parents {
                        pending.push((parent, false));
                    }
                }
            }
        }
        for revision_name in &order {
            let revision = self.store.revision(*revision_name)?;
            let snapshot = self.store.snapshot(revision.snapshot)?;
            let mut earlier = HashSet::new();
            for parent in &revision.parents {
                let parent = self.store.revision(*parent)?;
                earlier.extend(self.store.snapshot(parent.snapshot)?.files.into_values());
            }
            for blob in snapshot
                .files
                .values()
                .filter(|blob| !earlier.contains(blob))
            {
                // Media this device is still waiting for is in storage
                // already: it came from there.
                if self.store.has(*blob) && !storage.has(&blob.key())? {
                    storage.put(&blob.key(), &self.store.get(*blob)?)?;
                }
            }
            storage.put(
                &revision.snapshot.key(),
                &self.store.get(revision.snapshot)?,
            )?;
            storage.put(&revision_name.key(), &self.store.get(*revision_name)?)?;
            sent.insert(*revision_name);
        }
        // Written only when it changed, so a sync that changed nothing leaves
        // storage untouched, and wakes no one watching it. A log storage has
        // but cannot give back, one the provider took off the device, is
        // told from the copy kept of what was last written: writing it again
        // unread would make it a new file for the provider to send, and the
        // other devices would lose sight of this one until it did.
        let key = format!("logs/{}", self.device.id);
        let encoded = log.encode();
        let logged = self.store.directory().join(LOGGED_FILE);
        let stored = match storage.get(&key)? {
            Some(bytes) => Some(bytes),
            None if storage.has(&key)? => fs::read(&logged).ok(),
            None => None,
        };
        if stored.as_deref() != Some(encoded.as_slice()) {
            storage.put(&key, &encoded)?;
        }
        write_atomically(&logged, &encoded)?;

        Ok(order.len())
    }

    fn move_head(&self, log: &mut Log, revision: ObjectName) -> Result<(), HistoryError> {
        let is_named = log
            .entries
            .iter()
            .any(|entry| matches!(entry, LogEntry::Device(_)));
        if !is_named {
            log.entries
                .insert(0, LogEntry::Device(self.device.name.clone()));
        }
        log.entries.push(LogEntry::Head(revision));

        self.store.set_log(&self.device.id, log)
    }

    fn sent(&self) -> Result<BTreeSet<ObjectName>, HistoryError> {
        let text = read_text(&self.store.directory().join(SENT_FILE))?;

        text.lines().map(str::parse).collect()
    }

    fn save_sent(&self, sent: &BTreeSet<ObjectName>) -> Result<(), HistoryError> {
        let text: String = sent
            .iter()
            .flat_map(|name| [name.to_string(), "\n".to_owned()])
            .collect();

        write_atomically(&self.store.directory().join(SENT_FILE), text.as_bytes())
            .map_err(HistoryError::from)
    }

    fn save_conflicts(&self, conflicts: &[Conflict]) -> Result<(), HistoryError> {
        let text: String = conflicts.iter().map(encode_conflict).collect();

        write_atomically(
            &self.store.directory().join(CONFLICTS_FILE),
            text.as_bytes(),
        )
        .map_err(HistoryError::from)
    }
}

/// The paths whose blobs differ between two snapshots, with each side's.
type Difference = (String, Option<ObjectName>, Option<ObjectName>);

fn differences(before: &Snapshot, after: &Snapshot) -> Vec<Difference> {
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

/// Removes the directories above `file` that its removal left empty, up to
/// the project root.
fn remove_empty_directories(root: &Path, file: &Path) {
    let mut directory = file.parent();
    while let Some(path) = directory.filter(|path| *path != root && path.starts_with(root)) {
        directory = fs::remove_dir(path).ok().and_then(|()| path.parent());
    }
}

fn encode_conflict(conflict: &Conflict) -> String {
    let kind = match conflict.kind {
        ConflictKind::Text => "text",
        ConflictKind::Binary => "binary",
        ConflictKind::DeletedHere => "deleted-here",
        ConflictKind::DeletedThere => "deleted-there",
    };
    let named = |name: Option<ObjectName>| name.map_or("-".to_owned(), |name| name.to_string());

    format!(
        "{kind} {} {} {}\n",
        named(conflict.incoming),
        named(conflict.base),
        conflict.path
    )
}

fn decode_conflict(line: &str) -> Result<Conflict, HistoryError> {
    let corrupt = || HistoryError::Corrupt(format!("a conflict: {line}"));
    let mut fields = line.splitn(4, ' ');
    let mut next = || fields.next().ok_or_else(corrupt);
    let kind = match next()? {
        "text" => Some(ConflictKind::Text),
        "binary" => Some(ConflictKind::Binary),
        "deleted-here" => Some(ConflictKind::DeletedHere),
        "deleted-there" => Some(ConflictKind::DeletedThere),
        _ => None,
    }
    .ok_or_else(corrupt)?;
    let named = |field: &str| (field != "-").then(|| field.parse()).transpose();
    let incoming = named(next()?)?;
    let base = named(next()?)?;

    Ok(Conflict {
        path: next()?.to_owned(),
        kind,
        incoming,
        base,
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
        let home = PathBuf::from(std::env::var_os("HOME").expect("a home"));
        let drive = home.join("Library/Mobile Documents/com~apple~CloudDocs/Beresta");
        assert_eq!(
            to_home(&drive),
            Path::new("~/Library/Mobile Documents/com~apple~CloudDocs/Beresta")
        );
        // iCloud Drive's own folders are capitalized, and so is beresta's.
        if let Some(folder) = icloud_folder() {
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
    fn a_conflict_of_a_kind_not_known_is_refused_not_misread() {
        assert!(decode_conflict("vanished - - Note.md").is_err());
        let conflict = decode_conflict("deleted-there - - Note.md").expect("it reads");
        assert_eq!(conflict.kind, ConflictKind::DeletedThere);
        assert_eq!(
            decode_conflict(encode_conflict(&conflict).trim_end())
                .expect("again")
                .path,
            "Note.md"
        );
    }

    #[test]
    fn a_project_syncs_through_a_folder_named_by_its_id() {
        let settings = Settings {
            folder: Some(PathBuf::from("/Shared")),
            ..Settings::default()
        };
        assert_eq!(
            settings.storage_of("7k2m-9xqd"),
            Some(PathBuf::from("/Shared/7k2m-9xqd"))
        );
    }
}
