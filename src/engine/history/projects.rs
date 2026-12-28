//! The projects this device syncs, wherever they are. Whether a project
//! syncs is its own choice, `sync = true` in its `.beresta/project.toml`, made
//! by the writer and carried with it to every device. beresta keeps its own
//! record of where those projects are on this device, `projects.toml` in the state folder, each by its id and
//! the folder it was last seen in. A project may be moved anywhere: opening
//! it in beresta tells the record where it went, and a sync that finds it gone
//! looks for it in the projects folder. A project another device has left
//! in the sync folder, and this one has never had, arrives in the projects
//! folder at the place that device keeps it.

use crate::files::{
    HISTORY_DIRECTORY, HISTORY_LOCK_FILE, PROJECT_DIRECTORY, PROJECT_FILE, PROJECT_PATH,
};
use std::collections::BTreeMap;
use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::files::write_atomically;
use crate::history::identity::{
    project_id, project_syncs, says_syncs, set_project_id, set_project_syncs,
};
use crate::history::merge::Conflict;
use crate::history::storage::{Storage, SyncFolder};
use crate::history::store::{Log, Revision, Snapshot};
use crate::history::{
    Device, Folder, History, HistoryError, Settings, SyncReport, from_home, to_home,
};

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
                Some(toml::from_str(&text).map_err(|source| HistoryError::Toml {
                    path: path.clone(),
                    source,
                })?)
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
            .ok_or(HistoryError::NoFolder(Folder::State))?;
        let written = Self {
            projects: self
                .projects
                .iter()
                .map(|(id, folder)| (id.clone(), to_home(folder)))
                .collect(),
        };
        let text = toml::to_string(&written)?;

        write_atomically(path, text.as_bytes()).map_err(HistoryError::from)
    }

    /// Reads the record, lets `work` change it, and saves it if it changed, all while holding
    /// the record's lock, so the app, the background agent, and the command line, each of which
    /// may change it, never write over one another's change. `work` must not change the record
    /// itself by another way, as opening a history does, which would wait on the lock held.
    ///
    /// # Errors
    ///
    /// The lock cannot be taken, the record cannot be read or written, or `work` fails.
    pub fn change<T>(
        settings: &Settings,
        work: impl FnOnce(&mut Self) -> Result<T, HistoryError>,
    ) -> Result<T, HistoryError> {
        let lock = settings
            .record
            .as_ref()
            .map(|record| {
                let path = record.with_file_name(crate::files::RECORD_LOCK_FILE);
                let file = path
                    .parent()
                    .map_or(Ok(()), fs::create_dir_all)
                    .and_then(|()| File::create(&path))
                    .and_then(|file| file.lock().map(|()| file));
                file.map_err(|source| HistoryError::io(&path, source))
            })
            .transpose()?;
        let mut synced = Self::load(settings)?;
        let was = synced.clone();
        let done = work(&mut synced)?;
        if synced != was {
            synced.save(settings)?;
        }
        // The lock is let go when its file closes, after the save.
        drop(lock);

        Ok(done)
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

/// Tells the record that the project `id` is at `root`, if the project
/// syncs and the record had it elsewhere, or not at all: what beresta does
/// whenever it opens a project, so a project moved while beresta was closed,
/// or brought to this device some other way, is followed.
///
/// # Errors
///
/// The record cannot be read or written.
pub fn follow(settings: &Settings, id: &str, root: &Path) -> Result<(), HistoryError> {
    let syncs = project_syncs(root);

    Synced::change(settings, |synced| {
        if syncs {
            synced.projects.insert(id.to_owned(), root.to_path_buf());
        }
        Ok(())
    })
}

/// Has every project at or under `path` sync, on every device that has it,
/// as `device`; returns their roots.
///
/// # Errors
///
/// A project's history cannot be opened, or its file or the record written.
pub fn start(
    settings: &Settings,
    device: &Device,
    path: &Path,
) -> Result<Vec<PathBuf>, HistoryError> {
    let roots = under(path);
    // Each history is opened before the record is held, as opening one may
    // change the record itself.
    let mut started = Vec::new();
    for root in &roots {
        let history = History::open_as(root, device.clone(), settings.clone())?;
        set_project_syncs(root, true)?;
        started.push((history.project().to_owned(), history.root().to_path_buf()));
    }
    Synced::change(settings, |synced| {
        synced.projects.extend(started);
        Ok(())
    })?;

    Ok(roots)
}

/// Has every project at or under `path` stop syncing, as `device`; returns
/// their roots. The choice is synced once more, so every other device stops
/// too; each project's history, and its folder in the sync folder, are left
/// as they are.
///
/// # Errors
///
/// A project's file, or the record, cannot be read or written.
pub fn stop(
    settings: &Settings,
    device: &Device,
    path: &Path,
) -> Result<Vec<PathBuf>, HistoryError> {
    let roots = under(path);
    for root in &roots {
        let was_synced = project_syncs(root);
        set_project_syncs(root, false)?;
        if was_synced {
            // The last word to the others; one that fails is told by the
            // project's own file at whatever sync reaches it next.
            drop(sync_and_follow(settings, device, root));
        }
    }
    Synced::change(settings, |synced| {
        synced.projects.retain(|_, folder| !roots.contains(folder));
        Ok(())
    })?;

    Ok(roots)
}

/// Whether every project at or under `path` syncs, there being at least
/// one.
#[must_use]
pub fn is_synced(path: &Path) -> bool {
    let roots = under(path);

    !roots.is_empty() && roots.iter().all(|root| project_syncs(root))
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
    /// The project does not sync: the writer has not chosen it, or has
    /// stopped it.
    Off,
    /// It is not where it was last seen, nor anywhere in the projects
    /// folder; opening it in beresta tells the record where it went.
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
    /// Where the project was before this sync moved it, following a move
    /// the writer made on another device.
    pub moved_from: Option<PathBuf>,
}

/// The projects under `folder`, the folder itself among them when it is
/// one: each directory holding `.beresta/`, a project within another
/// included, not looking into scratch or hidden directories, nor through a
/// link. The search goes breadth first and looks in at most [`crate::limits::PROJECTS_SEARCHED`] directories.
#[must_use]
pub fn projects(folder: &Path) -> Vec<PathBuf> {
    projects_within(folder, crate::limits::PROJECTS_SEARCHED)
}

/// The projects under `folder`, as [`projects`] finds them, looking in at
/// most `bound` directories.
fn projects_within(folder: &Path, bound: usize) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = std::collections::VecDeque::from([folder.to_path_buf()]);
    let mut searched = 0;
    while searched < bound
        && let Some(directory) = pending.pop_front()
    {
        searched += 1;
        // A project may hold projects of its own, so the search goes on
        // within one.
        if directory.join(PROJECT_DIRECTORY).is_dir() {
            found.push(directory.clone());
        }
        if let Ok(items) = fs::read_dir(&directory) {
            pending.extend(
                items
                    .filter_map(Result::ok)
                    .filter(|item| item.file_type().is_ok_and(|kind| kind.is_dir()))
                    .map(|item| item.path())
                    .filter(|path| is_searched(path)),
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
    Synced::change(settings, |synced| {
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
                }
                found
            };
            located.push((id.clone(), folder.clone(), now));
        }
        // A project stopped, here or on another device, is let go; so is one
        // found nowhere here that another device has since stopped, which
        // would otherwise be waited for forever.
        let stopped: Vec<String> = located
            .iter()
            .filter(|(id, _, now)| match now {
                Some(root) => !project_syncs(root),
                None => is_stopped_in_storage(settings, id),
            })
            .map(|(id, _, _)| id.clone())
            .collect();
        if !stopped.is_empty() {
            synced.projects.retain(|id, _| !stopped.contains(id));
            located.retain(|(id, _, _)| !stopped.contains(id));
        }

        Ok(located)
    })
}

/// Whether the project `id` has stopped syncing, as the latest revision any
/// device left of it in the sync folder says: its `.beresta/project.toml`
/// there reads `sync = false`. Of two heads made in one second the stop is
/// taken, since letting a missing project go only takes it off this
/// device's record. A project storage says nothing of is not stopped.
fn is_stopped_in_storage(settings: &Settings, id: &str) -> bool {
    let says = settings.sync_folder().and_then(|shared| {
        let storage = shared.storage_of(id);
        let get = |key: &str| storage.get(key).ok().flatten();
        let says_of = |revision: &Revision| {
            let snapshot = Snapshot::decode(&get(&revision.snapshot.key())?).ok()?;
            let bytes = get(&snapshot.files.get(PROJECT_PATH)?.key())?;

            says_syncs(std::str::from_utf8(&bytes).ok()?)
        };
        let heads = storage.list("logs/").ok()?.into_iter().filter_map(|key| {
            let log = Log::decode(&get(&key)?).ok()?;
            let revision = Revision::decode(&get(&log.head()?.key())?).ok()?;
            let syncs = says_of(&revision)?;

            Some((revision.time, !syncs))
        });

        heads.max().map(|(_, is_stopped)| is_stopped)
    });

    says == Some(true)
}

/// What one pass over every project came to: the projects brought in, and each project's sync.
#[derive(Debug)]
pub struct Pass {
    /// The roots of the projects brought in from other devices, or why none could be; a
    /// failure leaves them for the next pass, like any other.
    pub joined: Result<Vec<PathBuf>, HistoryError>,
    /// What came of each project's sync.
    pub synced: Vec<Sync>,
}

/// Syncs every project this device syncs, as `device`: first bringing in
/// the projects other devices have left that this one has never had, then
/// each project in turn, one that fails set aside while the rest sync.
#[must_use]
pub fn sync_all(settings: &Settings, device: &Device) -> Vec<Sync> {
    pass(settings, device).synced
}

/// Syncs every project, as [`sync_all`] does, and says which projects were brought in.
#[must_use]
pub fn pass(settings: &Settings, device: &Device) -> Pass {
    let joined = join(settings, device);
    // A project made by hand in the projects folder, never told whether to
    // sync, syncs: after joining, so one standing at the place of a project
    // from another device is taken as that one rather than started anew.
    drop(start_unstarted(settings, device));
    let synced = match locate(settings) {
        Ok(located) => located
            .into_iter()
            .map(|(_, last, now)| match now {
                Some(root) => sync_project(settings, device, &root),
                None => Sync {
                    root: last,
                    outcome: Outcome::Missing,
                    moved_from: None,
                },
            })
            .collect(),
        Err(error) => vec![Sync {
            root: PathBuf::new(),
            outcome: Outcome::Failed(error.to_string()),
            moved_from: None,
        }],
    };

    Pass { joined, synced }
}

/// Syncs the project at `root`, as `device`, through its folder within the
/// sync folder, if it syncs and no other sync of it is under way, and moves
/// it where the writer last moved it on another device, when that place is
/// free.
#[must_use]
pub fn sync_project(settings: &Settings, device: &Device, root: &Path) -> Sync {
    let mut moved_from = None;
    let mut now = root.to_path_buf();
    let outcome = if project_syncs(root) {
        match sync_and_follow(settings, device, root) {
            Ok(Some((report, left, moved))) => {
                if let Some(moved) = moved {
                    moved_from = Some(root.to_path_buf());
                    now = moved;
                }
                Outcome::Synced(report, left)
            }
            Ok(None) => Outcome::Busy,
            Err(error) => Outcome::Failed(error.to_string()),
        }
    } else {
        Outcome::Off
    };
    if moved_from.is_some()
        && let Some(id) = project_id(&now)
    {
        drop(follow(settings, &id, &now));
    }

    Sync {
        root: now,
        outcome,
        moved_from,
    }
}

/// Syncs the project at `root` under its lock, then follows a move the
/// writer made on another device: what the sync did, the conflicts left,
/// and where the project went; none when another sync holds the lock.
fn sync_and_follow(
    settings: &Settings,
    device: &Device,
    root: &Path,
) -> Result<Option<Followed>, HistoryError> {
    // The project is moved once its lock is let go: Windows refuses to
    // rename a folder while a file within it is open.
    let done = locked(root, || synced(settings, device, root))?;

    done.map(|(report, left, follow)| {
        let moved = follow
            .map(|follow| follow_move(settings, device, root, &follow))
            .transpose()?;

        Ok((report, left, moved))
    })
    .transpose()
}

/// Does `work` while holding the project's sync lock; none when another
/// sync holds it.
fn locked<T>(
    root: &Path,
    work: impl FnOnce() -> Result<T, HistoryError>,
) -> Result<Option<T>, HistoryError> {
    let lock_path = root.join(PROJECT_DIRECTORY).join(HISTORY_LOCK_FILE);
    let file = fs::create_dir_all(root.join(PROJECT_DIRECTORY).join(HISTORY_DIRECTORY))
        .and_then(|()| File::create(&lock_path))
        .map_err(|error| HistoryError::io(&lock_path, error))?;
    let is_held = match file.try_lock() {
        Ok(()) => Ok(true),
        Err(TryLockError::WouldBlock) => Ok(false),
        Err(TryLockError::Error(error)) => Err(HistoryError::io(&lock_path, error)),
    }?;

    // The lock is let go when the file closes, after the work.
    is_held.then(work).transpose()
}

/// What a sync did, the conflicts left, and where it moved the project.
type Followed = (SyncReport, Vec<Conflict>, Option<PathBuf>);

/// What a sync did, the conflicts left, and the move it found to follow.
type Done = (SyncReport, Vec<Conflict>, Option<Follow>);

/// A move the writer made on another device, for this device to follow:
/// where the project goes, the projects folder it stays within, and its
/// place before, said again should the move fail.
struct Follow {
    target: PathBuf,
    home: PathBuf,
    place: String,
}

fn synced(settings: &Settings, device: &Device, root: &Path) -> Result<Done, HistoryError> {
    let mut history = History::open_as(root, device.clone(), settings.clone())?;
    let storage = settings
        .sync_folder()
        .map(|shared| shared.storage_of(history.project()))
        .ok_or(HistoryError::NoFolder(Folder::Storage))?;
    let place = place_of(settings, history.root());
    let report = history.sync(&storage, place.as_deref())?;
    let left = history.conflicts()?;
    // Only a project in the projects folder follows, and only to a place in
    // it that is free.
    let within_home = settings
        .projects_folder()
        .filter(|home| root.starts_with(home));
    let target = match (&place, within_home) {
        (Some(place), Some(home)) => history
            .place_to_follow(place)?
            .and_then(|moved| within(&home, &moved).map(|target| (moved, target, home))),
        _ => None,
    };
    let follow = match (target, place) {
        (Some((moved, target, home)), Some(place)) if is_free(&target) => {
            history.followed_to(&moved)?;
            Some(Follow {
                target,
                home,
                place,
            })
        }
        _ => None,
    };

    Ok((report, left, follow))
}

/// Moves the project at `root` as `follow` says, and gives where it went.
/// A move that fails leaves the project where it was, and says its place
/// there again, under the lock, so it is not taken for a move.
fn follow_move(
    settings: &Settings,
    device: &Device,
    root: &Path,
    follow: &Follow,
) -> Result<PathBuf, HistoryError> {
    let moved = move_project(root, &follow.target, &follow.home);
    if moved.is_err() {
        locked(root, || {
            History::open_as(root, device.clone(), settings.clone())?.followed_to(&follow.place)
        })?;
    }

    moved.map(|()| follow.target.clone())
}

/// Moves the project at `root` to `target`, a free place in `home`, and
/// takes away the folders it leaves empty on the way up to `home`.
fn move_project(root: &Path, target: &Path, home: &Path) -> Result<(), HistoryError> {
    if target.exists() {
        clear_empty(target)?;
    }
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|source| HistoryError::io(parent, source))?;
    }
    fs::rename(root, target).map_err(|source| HistoryError::io(root, source))?;
    for folder in root
        .ancestors()
        .skip(1)
        .take_while(|folder| *folder != home && folder.starts_with(home))
    {
        if holds_nothing(folder) {
            clear_empty(folder)?;
        }
    }

    Ok(())
}

/// Whether `folder` holds nothing but hidden files, such as `.DS_Store`.
fn holds_nothing(folder: &Path) -> bool {
    fs::read_dir(folder).is_ok_and(|items| {
        items.filter_map(Result::ok).all(|item| {
            item.file_name().to_string_lossy().starts_with('.')
                && item.file_type().is_ok_and(|kind| kind.is_file())
        })
    })
}

/// Takes away `folder`, which holds nothing but hidden files.
fn clear_empty(folder: &Path) -> Result<(), HistoryError> {
    if holds_nothing(folder) {
        for item in fs::read_dir(folder).map_err(|source| HistoryError::io(folder, source))? {
            let path = item
                .map_err(|source| HistoryError::io(folder, source))?
                .path();
            fs::remove_file(&path).map_err(|source| HistoryError::io(&path, source))?;
        }
        fs::remove_dir(folder).map_err(|source| HistoryError::io(folder, source))?;
    }

    Ok(())
}

/// Whether a project may be put at `root`: nothing is there, or a folder
/// that holds no project but one with no id, as a folder made or copied by
/// hand before syncing began; never one holding a project of its own, nor
/// one inside another project, which is part of that one.
fn is_free(root: &Path) -> bool {
    let is_open = root.is_dir()
        && project_id(root).is_none()
        && projects(root).iter().all(|project| project == root);
    let is_inside = root
        .ancestors()
        .skip(1)
        .any(|folder| folder.join(PROJECT_DIRECTORY).is_dir());

    (!root.exists() || is_open) && !is_inside
}

/// Starts each project in the projects folder never told whether to sync,
/// one with no `.beresta/project.toml`: what a project made by hand is.
fn start_unstarted(settings: &Settings, device: &Device) -> Result<Vec<PathBuf>, HistoryError> {
    let unstarted: Vec<PathBuf> = settings
        .projects_folder()
        .map_or_else(Vec::new, |home| projects(&home))
        .into_iter()
        .filter(|root| !root.join(PROJECT_DIRECTORY).join(PROJECT_FILE).exists())
        .collect();
    let mut started = Vec::new();
    for root in unstarted {
        started.extend(start(settings, device, &root)?);
    }

    Ok(started)
}

/// Brings into the projects folder each project in the sync folder that
/// this device has never had, at the place the device that synced it last
/// keeps it, records it as synced, and returns their roots. A project this
/// device has had and let go, whose log is in its folder, is not brought
/// back; a folder already at that place holding no project with an id, as
/// one made or copied there before syncing began, is taken as that project.
///
/// # Errors
///
/// The sync folder cannot be read, or the record written.
pub fn join(settings: &Settings, device: &Device) -> Result<Vec<PathBuf>, HistoryError> {
    Synced::change(settings, |synced| {
        let shared = settings.sync_folder();
        let ids = shared.as_ref().map_or_else(Vec::new, SyncFolder::projects);
        let mut joined = Vec::new();
        for (id, home, shared) in ids.into_iter().filter_map(|id| {
            let home = settings.projects_folder()?;
            Some((id, home, shared.as_ref()?))
        }) {
            let storage = shared.storage_of(&id);
            let logs = storage.list("logs/")?;
            let had = logs.contains(&format!("logs/{}", device.id));
            let place = if synced.projects.contains_key(&id) || had {
                None
            } else {
                latest_place(&storage, &logs)
            };
            if let Some(root) = place.and_then(|place| within(&home, &place))
                && is_free(&root)
            {
                fs::create_dir_all(root.join(PROJECT_DIRECTORY))
                    .map_err(|source| HistoryError::io(&root, source))?;
                set_project_id(&root, &id, true)?;
                synced.projects.insert(id, root.clone());
                joined.push(root);
            }
        }

        Ok(joined)
    })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_damaged_record_is_named_with_what_is_wrong_in_it_and_a_missing_folder_by_which() {
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join(crate::files::RECORD_FILE);
        fs::write(&path, "projects = [").expect("written");
        let settings = Settings {
            record: Some(path.clone()),
            ..Settings::default()
        };
        let damaged = Synced::load(&settings).expect_err("it cannot be read");
        assert!(
            matches!(&damaged, HistoryError::Toml { path: named, .. } if *named == path),
            "{damaged:?}"
        );
        let nowhere = Settings {
            record: None,
            ..Settings::default()
        };
        let missing = Synced::default()
            .save(&nowhere)
            .expect_err("nowhere to write");
        assert!(matches!(missing, HistoryError::NoFolder(Folder::State)));
        assert_eq!(missing.to_string(), "there is no state folder");
    }

    // Unix permissions and links; Windows has its own.
    #[cfg(unix)]
    #[test]
    fn the_search_for_projects_goes_breadth_first_within_its_bound_and_not_through_links() {
        let folder = tempfile::tempdir().expect("a folder");
        let root = folder.path();
        for project in ["Near", "a/b/c/Far", "_scratch/Hidden"] {
            fs::create_dir_all(root.join(project).join(PROJECT_DIRECTORY)).expect("made");
        }
        std::os::unix::fs::symlink(root, root.join("a/Loop")).expect("linked");
        std::os::unix::fs::symlink(root.join("Near"), root.join("Linked")).expect("linked");

        let all = projects(root);
        assert_eq!(all, [root.join("Near"), root.join("a/b/c/Far")]);
        // The folder, then its three, then a's two: Near is found among the
        // first, and Far, four deep, is past the bound.
        assert_eq!(projects_within(root, 5), [root.join("Near")]);
    }
}
