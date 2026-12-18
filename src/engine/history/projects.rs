//! The projects this device syncs, wherever they are. pinax keeps its own
//! record of them, `projects.toml` in the state folder, each by its id and
//! the folder it was last seen in. A project may be moved anywhere: opening
//! it in pinax tells the record where it went, and a sync that finds it gone
//! looks for it in the projects folder. A project another device has left
//! in the sync folder, and this one has never had, arrives in the projects
//! folder at the place that device keeps it.

use std::collections::BTreeMap;
use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::history::identity::{project_id, set_project_id};
use crate::history::merge::Conflict;
use crate::history::storage::{FolderStorage, Storage};
use crate::history::store::{Log, Revision, write_atomically};
use crate::history::{Device, History, HistoryError, Settings, SyncReport, from_home, to_home};
use crate::project::paths::PROJECT_DIRECTORY;

/// The file in the state folder that records the projects this device
/// syncs.
pub const PROJECTS_FILE: &str = "projects.toml";

/// The label of the background sync among the login agents.
pub const AGENT_LABEL: &str = "org.pinax.sync";

/// The file a sync holds locked, so the app and the background sync never
/// sync one project at once.
const LOCK_FILE: &str = "history/lock";

/// The projects this device syncs: each project's id, and the folder it
/// was last seen in.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Synced {
    /// The folder of each project, by its id.
    #[serde(default)]
    pub projects: BTreeMap<String, PathBuf>,
}

impl Synced {
    /// The record `settings` names, empty when there is none.
    ///
    /// # Errors
    ///
    /// The record is there and cannot be read.
    pub fn load(settings: &Settings) -> Result<Self, HistoryError> {
        let read: Option<Self> = match &settings.record {
            Some(path) if path.is_file() => {
                let text =
                    fs::read_to_string(path).map_err(|source| HistoryError::io(path, source))?;
                Some(
                    toml::from_str(&text)
                        .map_err(|error| HistoryError::Settings(error.to_string()))?,
                )
            }
            _ => None,
        };
        let synced = read.unwrap_or_default();

        Ok(Self {
            projects: synced
                .projects
                .into_iter()
                .map(|(id, folder)| (id, from_home(&folder)))
                .collect(),
        })
    }

    /// Saves the record where `settings` names it.
    ///
    /// # Errors
    ///
    /// There is no state folder, or it cannot be written.
    pub fn save(&self, settings: &Settings) -> Result<(), HistoryError> {
        let path = settings
            .record
            .as_ref()
            .ok_or_else(|| HistoryError::Settings("no state folder".to_owned()))?;
        let written = Self {
            projects: self
                .projects
                .iter()
                .map(|(id, folder)| (id.clone(), to_home(folder)))
                .collect(),
        };
        let text =
            toml::to_string(&written).map_err(|error| HistoryError::Settings(error.to_string()))?;

        write_atomically(path, text.as_bytes())
    }

    /// The id of the project at `root`, if this device syncs it.
    #[must_use]
    pub fn id_of(&self, root: &Path) -> Option<&str> {
        self.projects
            .iter()
            .find(|(_, folder)| *folder == root)
            .map(|(id, _)| id.as_str())
    }
}

/// Tells the record that the project `id` is now at `root`, if this device
/// syncs it and had it elsewhere: what pinax does whenever it opens a
/// project, so a project moved while pinax was closed is followed.
///
/// # Errors
///
/// The record cannot be read or written.
pub fn follow(settings: &Settings, id: &str, root: &Path) -> Result<(), HistoryError> {
    let mut synced = Synced::load(settings)?;
    let moved = synced.projects.get(id).is_some_and(|folder| folder != root);
    if moved {
        synced.projects.insert(id.to_owned(), root.to_path_buf());
        synced.save(settings)?;
    }

    Ok(())
}

/// Has this device sync every project at or under `path`, as `device`;
/// returns their roots.
///
/// # Errors
///
/// A project's history cannot be opened, or the record written.
pub fn start(
    settings: &Settings,
    device: &Device,
    path: &Path,
) -> Result<Vec<PathBuf>, HistoryError> {
    let mut synced = Synced::load(settings)?;
    let roots = under(path);
    for root in &roots {
        let history = History::open_as(root, device.clone(), settings.clone())?;
        synced
            .projects
            .insert(history.project().to_owned(), history.root().to_path_buf());
    }
    synced.save(settings)?;

    Ok(roots)
}

/// Has this device stop syncing every project at or under `path`; returns
/// their roots. Their histories, and their folders in the sync folder, are
/// left as they are.
///
/// # Errors
///
/// The record cannot be read or written.
pub fn stop(settings: &Settings, path: &Path) -> Result<Vec<PathBuf>, HistoryError> {
    let mut synced = Synced::load(settings)?;
    let roots = under(path);
    synced.projects.retain(|_, folder| !roots.contains(folder));
    synced.save(settings)?;

    Ok(roots)
}

/// Whether this device syncs every project at or under `path`, there being
/// at least one.
#[must_use]
pub fn is_synced(settings: &Settings, path: &Path) -> bool {
    let synced = Synced::load(settings).unwrap_or_default();
    let roots = under(path);

    !roots.is_empty() && roots.iter().all(|root| synced.id_of(root).is_some())
}

/// The projects at or under `path`: the one holding it, when it is inside a
/// project, or else every project below it.
fn under(path: &Path) -> Vec<PathBuf> {
    let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());

    crate::project::find_root(&path).map_or_else(|_| projects(&path), |root| vec![root])
}

/// What came of syncing one project.
#[derive(Debug)]
pub enum Outcome {
    /// It synced: what the sync did, and every conflict left to settle,
    /// those of earlier syncs included.
    Synced(SyncReport, Vec<Conflict>),
    /// Another sync of it was under way, so it was left to that one.
    Busy,
    /// It is not where it was last seen, nor anywhere in the projects
    /// folder; opening it in pinax tells the record where it went.
    Missing,
    /// It could not sync, and why; it is tried again at the next sync.
    Failed(String),
}

/// One project's sync.
#[derive(Debug)]
pub struct Sync {
    /// The project's root, or where it was last seen when it is missing.
    pub root: PathBuf,
    /// What came of it.
    pub outcome: Outcome,
}

/// The projects under `folder`, the folder itself among them when it is
/// one: each directory holding `.pinax/`, not looking inside a project for
/// another, nor into scratch or hidden directories.
#[must_use]
pub fn projects(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![folder.to_path_buf()];
    while let Some(directory) = pending.pop() {
        if directory.join(PROJECT_DIRECTORY).is_dir() {
            found.push(directory);
        } else if let Ok(items) = fs::read_dir(&directory) {
            pending.extend(
                items
                    .filter_map(Result::ok)
                    .map(|item| item.path())
                    .filter(|path| path.is_dir() && is_searched(path)),
            );
        }
    }
    found.sort();

    found
}

/// Whether a directory is looked in for projects: not scratch, not hidden.
fn is_searched(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| !name.starts_with('_') && !name.starts_with('.'))
}

/// The project's place, for another device to put it at: its path within
/// the projects folder, or its folder's name when it is elsewhere.
#[must_use]
pub fn place_of(settings: &Settings, root: &Path) -> Option<String> {
    let within = settings
        .projects_folder()
        .map(|folder| fs::canonicalize(&folder).unwrap_or(folder))
        .and_then(|folder| root.strip_prefix(folder).ok().map(Path::to_path_buf))
        .filter(|place| place.components().next().is_some());
    let place = within.or_else(|| root.file_name().map(PathBuf::from));

    place.map(|place| {
        place
            .components()
            .map(|part| part.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/")
    })
}

/// Where each synced project is now: where it was last seen, or, when it
/// is gone from there, wherever in the projects folder it is found, the
/// record told; none for one found nowhere.
///
/// # Errors
///
/// The record cannot be read or written.
pub fn locate(
    settings: &Settings,
) -> Result<Vec<(String, PathBuf, Option<PathBuf>)>, HistoryError> {
    let mut synced = Synced::load(settings)?;
    let is_there = |id: &str, folder: &Path| project_id(folder).as_deref() == Some(id);
    let lost = synced
        .projects
        .iter()
        .any(|(id, folder)| !is_there(id, folder));
    let elsewhere: Vec<(String, PathBuf)> = if lost {
        settings
            .projects_folder()
            .map_or_else(Vec::new, |folder| projects(&folder))
            .into_iter()
            .filter_map(|root| project_id(&root).map(|id| (id, root)))
            .collect()
    } else {
        Vec::new()
    };
    let mut located = Vec::new();
    let mut is_changed = false;
    for (id, folder) in &mut synced.projects {
        let now = if is_there(id, folder) {
            Some(folder.clone())
        } else {
            let found = elsewhere
                .iter()
                .find(|(other, _)| other == id)
                .map(|(_, root)| root.clone());
            if let Some(found) = &found {
                folder.clone_from(found);
                is_changed = true;
            }
            found
        };
        located.push((id.clone(), folder.clone(), now));
    }
    if is_changed {
        synced.save(settings)?;
    }

    Ok(located)
}

/// Syncs every project this device syncs, as `device`: first bringing in
/// the projects other devices have left that this one has never had, then
/// each project in turn, one that fails set aside while the rest sync.
#[must_use]
pub fn sync_all(settings: &Settings, device: &Device) -> Vec<Sync> {
    // A failure to bring one in leaves it for the next sync, like any other.
    drop(join(settings, device));
    let synced = match locate(settings) {
        Ok(located) => located
            .into_iter()
            .map(|(_, last, now)| match now {
                Some(root) => sync_project(settings, device, &root),
                None => Sync {
                    root: last,
                    outcome: Outcome::Missing,
                },
            })
            .collect(),
        Err(error) => vec![Sync {
            root: PathBuf::new(),
            outcome: Outcome::Failed(error.to_string()),
        }],
    };

    synced
}

/// Syncs the project at `root`, as `device`, through its folder within the
/// sync folder, unless another sync of it is under way.
#[must_use]
pub fn sync_project(settings: &Settings, device: &Device, root: &Path) -> Sync {
    let lock_path = root.join(PROJECT_DIRECTORY).join(LOCK_FILE);
    let locked = fs::create_dir_all(root.join(PROJECT_DIRECTORY).join("history"))
        .and_then(|()| File::create(&lock_path))
        .map_err(|error| HistoryError::io(&lock_path, error))
        .and_then(|file| match file.try_lock() {
            Ok(()) => Ok(Some(file)),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(error)) => Err(HistoryError::io(&lock_path, error)),
        });
    let outcome = match locked {
        // The lock is let go when the file closes, at the end of the sync.
        Ok(Some(_held)) => match synced(settings, device, root) {
            Ok((report, left)) => Outcome::Synced(report, left),
            Err(error) => Outcome::Failed(error.to_string()),
        },
        Ok(None) => Outcome::Busy,
        Err(error) => Outcome::Failed(error.to_string()),
    };

    Sync {
        root: root.to_path_buf(),
        outcome,
    }
}

fn synced(
    settings: &Settings,
    device: &Device,
    root: &Path,
) -> Result<(SyncReport, Vec<Conflict>), HistoryError> {
    let mut history = History::open_as(root, device.clone(), settings.clone())?;
    let storage = settings
        .storage_of(history.project())
        .ok_or_else(|| HistoryError::Settings("there is no folder to sync through".to_owned()))?;
    let place = place_of(settings, history.root());
    let report = history.sync(&FolderStorage::new(&storage), place.as_deref())?;
    let left = history.conflicts()?;

    Ok((report, left))
}

/// Brings into the projects folder each project in the sync folder that
/// this device has never had, at the place the device that synced it last
/// keeps it, records it as synced, and returns their roots. A project this
/// device has had and let go, whose log is in its folder, is not brought
/// back; a project already at that place without an id, as one copied there
/// before syncing began, is taken as that project.
///
/// # Errors
///
/// The sync folder cannot be read, or the record written.
pub fn join(settings: &Settings, device: &Device) -> Result<Vec<PathBuf>, HistoryError> {
    let mut synced = Synced::load(settings)?;
    let shared: Vec<PathBuf> = settings
        .folder()
        .and_then(|folder| fs::read_dir(folder).ok())
        .map_or_else(Vec::new, |items| {
            items
                .filter_map(Result::ok)
                .map(|item| item.path())
                .collect()
        });
    let mut joined = Vec::new();
    for (storage_folder, home) in shared
        .iter()
        .filter(|path| path.is_dir() && is_searched(path))
        .filter_map(|path| settings.projects_folder().map(|home| (path, home)))
    {
        let id = storage_folder
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let storage = FolderStorage::new(storage_folder);
        let logs = storage.list("logs/")?;
        let had = logs.contains(&format!("logs/{}", device.id));
        let place = if synced.projects.contains_key(&id) || had {
            None
        } else {
            latest_place(&storage, &logs)
        };
        if let Some(root) = place.and_then(|place| within(&home, &place)) {
            let is_free = !root.exists()
                || (root.join(PROJECT_DIRECTORY).is_dir() && project_id(&root).is_none());
            if is_free {
                fs::create_dir_all(root.join(PROJECT_DIRECTORY))
                    .map_err(|source| HistoryError::io(&root, source))?;
                set_project_id(&root, &id)?;
                synced.projects.insert(id, root.clone());
                joined.push(root);
            }
        }
    }
    if !joined.is_empty() {
        synced.save(settings)?;
    }

    Ok(joined)
}

/// The folder at `place` in `home`, when the place is a plain path down
/// into it: what another device wrote never reaches outside, nor into
/// scratch or hidden folders, `..` being hidden by its dot, and an empty
/// name being no name.
fn within(home: &Path, place: &str) -> Option<PathBuf> {
    let parts: Vec<&str> = place.split('/').collect();
    let is_plain = parts.iter().all(|part| is_searched(Path::new(part)));

    is_plain.then(|| {
        parts
            .iter()
            .fold(home.to_path_buf(), |path, part| path.join(part))
    })
}

/// The place the device that synced last keeps the project at: of the logs
/// in `storage` that give a place, the one whose head is latest.
fn latest_place(storage: &dyn Storage, logs: &[String]) -> Option<String> {
    let placed = logs.iter().filter_map(|key| {
        let log = Log::decode(&storage.get(key).ok()??).ok()?;
        let time = log
            .head()
            .and_then(|head| storage.get(&head.key()).ok().flatten())
            .and_then(|bytes| Revision::decode(&bytes).ok())
            .map_or(0, |revision| revision.time);
        log.place().map(|place| (time, place.to_owned()))
    });

    placed.max().map(|(_, place)| place)
}
