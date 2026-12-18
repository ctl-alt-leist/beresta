//! Syncing a device's vaults. Every project in them syncs through the
//! device's sync folder, each in a folder named by its id; a project another
//! device has left there, and this one has never had, is brought into the
//! first vault, at the place that device keeps it.

use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};

use crate::history::identity::{project_id, set_project_id};
use crate::history::merge::Conflict;
use crate::history::storage::{FolderStorage, Storage};
use crate::history::store::{Log, Revision};
use crate::history::{Device, History, HistoryError, Settings, SyncReport};
use crate::project::paths::PROJECT_DIRECTORY;

/// The label of the background sync among the login agents.
pub const AGENT_LABEL: &str = "org.pinax.sync";

/// The file a sync holds locked, so the app and the background sync never
/// sync one project at once.
const LOCK_FILE: &str = "history/lock";

/// What came of syncing one project.
#[derive(Debug)]
pub enum Outcome {
    /// It synced: what the sync did, and every conflict left to settle,
    /// those of earlier syncs included.
    Synced(SyncReport, Vec<Conflict>),
    /// Another sync of it was under way, so it was left to that one.
    Busy,
    /// It could not sync, and why; it is tried again at the next sync.
    Failed(String),
}

/// One project's sync.
#[derive(Debug)]
pub struct Synced {
    /// The project's root.
    pub root: PathBuf,
    /// What came of it.
    pub outcome: Outcome,
}

/// The projects under `vault`, the vault itself among them when it is one:
/// each directory holding `.pinax/`, not looking inside a project for
/// another, nor into scratch or hidden directories.
#[must_use]
pub fn projects(vault: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![vault.to_path_buf()];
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

/// The vault among `settings`' that holds `root`, and the project's place in
/// it, from the vault's folder.
#[must_use]
pub fn place_of(settings: &Settings, root: &Path) -> Option<(PathBuf, String)> {
    settings.vaults.iter().find_map(|vault| {
        root.strip_prefix(vault).ok().map(|place| {
            let place = place
                .components()
                .map(|part| part.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            (vault.clone(), place)
        })
    })
}

/// Syncs every project of the vaults, as `device`: first bringing in the
/// projects other devices have left that this one has never had, then each
/// project in turn, one that fails set aside while the rest sync.
#[must_use]
pub fn sync_vaults(settings: &Settings, device: &Device) -> Vec<Synced> {
    // A failure to bring one in leaves it for the next sync, like any other.
    let _ = join(settings, device);
    let roots: Vec<PathBuf> = settings
        .vaults
        .iter()
        .flat_map(|vault| projects(vault))
        .collect();

    roots
        .iter()
        .map(|root| sync_project(settings, device, root))
        .collect()
}

/// Syncs the project at `root`, as `device`, through its folder within the
/// sync folder, unless another sync of it is under way.
#[must_use]
pub fn sync_project(settings: &Settings, device: &Device, root: &Path) -> Synced {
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

    Synced {
        root: root.to_path_buf(),
        outcome,
    }
}

fn synced(
    settings: &Settings,
    device: &Device,
    root: &Path,
) -> Result<(SyncReport, Vec<Conflict>), HistoryError> {
    let mut history = History::open_as(root, device.clone())?;
    let storage = settings
        .storage_of(history.project())
        .ok_or_else(|| HistoryError::Settings("there is no folder to sync through".to_owned()))?;
    let place = place_of(settings, history.root()).map(|(_, place)| place);
    let report = history.sync(&FolderStorage::new(&storage), place.as_deref())?;
    let left = history.conflicts()?;

    Ok((report, left))
}

/// Brings into the first vault each project in the sync folder that this
/// device has never had, at the place the device that synced it last keeps
/// it, and returns their roots. A project this device has had and let go,
/// whose log is in its folder, is not brought back; a project already at
/// that place without an id, as one copied there before syncing began, is
/// taken as that project.
///
/// # Errors
///
/// The sync folder cannot be read.
pub fn join(settings: &Settings, device: &Device) -> Result<Vec<PathBuf>, HistoryError> {
    let known: Vec<String> = settings
        .vaults
        .iter()
        .flat_map(|vault| projects(vault))
        .filter_map(|root| project_id(&root))
        .collect();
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
    for (storage_folder, vault) in shared
        .iter()
        .filter(|path| path.is_dir() && is_searched(path))
        .filter_map(|path| settings.vaults.first().map(|vault| (path, vault)))
    {
        let id = storage_folder
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let storage = FolderStorage::new(storage_folder);
        let logs = storage.list("logs/")?;
        let had = logs.contains(&format!("logs/{}", device.id));
        let place = if known.contains(&id) || had {
            None
        } else {
            latest_place(&storage, &logs)
        };
        if let Some(root) = place.and_then(|place| within(vault, &place)) {
            let is_free = !root.exists()
                || (root.join(PROJECT_DIRECTORY).is_dir() && project_id(&root).is_none());
            if is_free {
                fs::create_dir_all(root.join(PROJECT_DIRECTORY))
                    .map_err(|source| HistoryError::io(&root, source))?;
                set_project_id(&root, &id)?;
                joined.push(root);
            }
        }
    }

    Ok(joined)
}

/// The folder at `place` in `vault`, when the place is a plain path down
/// into it: what another device wrote never reaches outside the vault, nor
/// into scratch or hidden folders, `..` being hidden by its dot, and an
/// empty name being no name.
fn within(vault: &Path, place: &str) -> Option<PathBuf> {
    let parts: Vec<&str> = place.split('/').collect();
    let is_plain = parts.iter().all(|part| is_searched(Path::new(part)));

    is_plain.then(|| {
        parts
            .iter()
            .fold(vault.to_path_buf(), |path, part| path.join(part))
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
