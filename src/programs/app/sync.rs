//! Sync from the app: every project of the vault that syncs through a folder
//! is synced in the background, on a schedule and when asked, and what came
//! of it is kept for a quiet word in the status bar. Nothing here interrupts
//! the writer: a conflict is recorded and counted, never announced.

use std::path::{Path, PathBuf};
use std::time::Duration;

use pinax::history::storage::FolderStorage;
use pinax::history::{History, HistoryError, SyncReport};
use pinax::project::paths::PROJECT_DIRECTORY;

/// How long apart the app syncs, while it is open.
pub const INTERVAL: Duration = Duration::from_secs(60);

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
        } else if let Ok(items) = std::fs::read_dir(&directory) {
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

/// The projects under `vault` that sync through a folder.
#[must_use]
pub fn syncing(vault: &Path) -> Vec<PathBuf> {
    projects(vault)
        .into_iter()
        .filter(|root| pinax::history::sync_folder(root).is_some())
        .collect()
}

/// What syncing a vault's projects came to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// How many projects synced.
    pub synced: usize,
    /// The paths written in the folder, from the vault's root.
    pub written: Vec<PathBuf>,
    /// The conflicts left to settle, as paths from the vault's root.
    pub conflicts: Vec<PathBuf>,
    /// The projects that could not sync, with why.
    pub failures: Vec<(PathBuf, String)>,
}

impl Outcome {
    /// The quiet word the status bar shows for it: none when nothing
    /// synced; the conflicts, when any are left; else that it synced.
    #[must_use]
    pub fn word(&self) -> Option<String> {
        let conflicts = self.conflicts.len();
        let has_synced = self.synced > 0 || !self.failures.is_empty();
        let word = if conflicts > 0 {
            let noun = if conflicts == 1 {
                "conflict"
            } else {
                "conflicts"
            };
            format!("sync: {conflicts} {noun}")
        } else if !self.failures.is_empty() {
            "sync: waiting".to_owned()
        } else {
            "synced".to_owned()
        };

        has_synced.then_some(word)
    }
}

/// Syncs each of `projects` through its folder, one after another; a
/// project that fails is set aside, and the rest still sync.
#[must_use]
pub fn run(vault: &Path, projects: &[PathBuf]) -> Outcome {
    let mut outcome = Outcome::default();
    for root in projects {
        match sync_one(root) {
            Ok((report, left)) => {
                outcome.synced += 1;
                outcome
                    .written
                    .extend(report.written.iter().map(|path| within(vault, root, path)));
                outcome
                    .conflicts
                    .extend(left.iter().map(|path| within(vault, root, path)));
            }
            Err(error) => outcome.failures.push((root.clone(), error.to_string())),
        }
    }

    outcome
}

/// Syncs the project at `root`: what the sync did, and every conflict left
/// to settle, those of earlier syncs included.
fn sync_one(root: &Path) -> Result<(SyncReport, Vec<String>), HistoryError> {
    let mut history = History::open(root)?;
    let folder = history.settings().storage.clone();
    let report = match folder {
        Some(folder) => history.sync(&FolderStorage::new(&folder))?,
        None => SyncReport::default(),
    };
    let left = history
        .conflicts()?
        .into_iter()
        .map(|conflict| conflict.path)
        .collect();

    Ok((report, left))
}

/// `path`, a path from the project at `root`, as a path from the vault.
fn within(vault: &Path, root: &Path, path: &str) -> PathBuf {
    let absolute = root.join(path);

    absolute
        .strip_prefix(vault)
        .map_or_else(|_| absolute.clone(), Path::to_path_buf)
}

/// Has the project holding `note` sync through `folder` from now on.
///
/// # Errors
///
/// When the note is in no project, or the history cannot be written.
pub fn sync_through(note: &Path, folder: &Path) -> Result<PathBuf, String> {
    let mut history = History::open(note).map_err(|error| error.to_string())?;
    let mut settings = history.settings().clone();
    settings.storage = Some(folder.to_path_buf());
    history
        .set_settings(settings)
        .map_err(|error| error.to_string())?;

    Ok(history.root().to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A project at `root`, with this device named `name`.
    fn project(root: &Path, name: &str) {
        let history = root.join(".pinax/history");
        std::fs::create_dir_all(&history).expect("made");
        std::fs::write(
            history.join("device.toml"),
            format!("id = \"{name}-id\"\nname = \"{name}\"\n"),
        )
        .expect("named");
    }

    #[test]
    fn the_projects_of_a_vault_are_found_and_only_those_that_sync_are_synced() {
        let place = tempfile::tempdir().expect("a folder");
        let vault = place.path().join("Vault");
        for path in ["Book/Part", "Topics/Waves", "_old/Draft", ".hidden/Thing"] {
            std::fs::create_dir_all(vault.join(path)).expect("made");
        }
        for path in [
            "Book/.pinax",
            "Book/Part/.pinax",
            "Topics/Waves/.pinax",
            "_old/Draft/.pinax",
            ".hidden/Thing/.pinax",
        ] {
            std::fs::create_dir_all(vault.join(path)).expect("made");
        }
        assert_eq!(
            projects(&vault),
            [vault.join("Book"), vault.join("Topics/Waves")]
        );
        assert_eq!(syncing(&vault), Vec::<PathBuf>::new());
        assert!(!vault.join("Book/.pinax/history").exists(), "nothing begun");

        let shared = place.path().join("Shared");
        let note = vault.join("Topics/Waves/1. Waves.md");
        std::fs::write(&note, "# Waves\n\nA wave.\n").expect("written");
        assert_eq!(sync_through(&note, &shared), Ok(vault.join("Topics/Waves")));
        assert_eq!(syncing(&vault), [vault.join("Topics/Waves")]);
    }

    #[test]
    fn two_devices_sync_through_a_folder_and_a_conflict_is_counted_quietly() {
        let place = tempfile::tempdir().expect("a folder");
        let shared = place.path().join("Shared");
        let desk = place.path().join("Desk");
        let pad = place.path().join("Pad");
        project(&desk.join("Book"), "desk");
        project(&pad.join("Book"), "pad");
        let note = "1. One.md";
        std::fs::write(desk.join("Book").join(note), "# One\n\nFirst.\n").expect("written");
        sync_through(&desk.join("Book").join(note), &shared).expect("set");
        sync_through(&pad.join("Book/.pinax"), &shared).expect("set");

        let sent = run(&desk, &syncing(&desk));
        assert_eq!((sent.synced, sent.word().as_deref()), (1, Some("synced")));
        let taken = run(&pad, &syncing(&pad));
        assert_eq!(taken.written, [PathBuf::from("Book/1. One.md")]);
        assert_eq!(
            std::fs::read_to_string(pad.join("Book").join(note))
                .ok()
                .as_deref(),
            Some("# One\n\nFirst.\n")
        );

        std::fs::write(desk.join("Book").join(note), "# One\n\nFrom the desk.\n").expect("written");
        std::fs::write(pad.join("Book").join(note), "# One\n\nFrom the pad.\n").expect("written");
        drop(run(&desk, &syncing(&desk)));
        let met = run(&pad, &syncing(&pad));
        assert_eq!(met.conflicts, [PathBuf::from("Book/1. One.md")]);
        assert_eq!(met.word().as_deref(), Some("sync: 1 conflict"));
        assert_eq!(
            std::fs::read_to_string(pad.join("Book").join(note))
                .ok()
                .as_deref(),
            Some("# One\n\nFrom the pad.\n"),
            "this device's text is kept"
        );
        let again = run(&pad, &syncing(&pad));
        assert_eq!(again.conflicts.len(), 1, "it stays until settled");
    }

    #[test]
    fn a_project_that_cannot_sync_waits_and_says_so_quietly() {
        let nothing = Outcome::default();
        assert_eq!(nothing.word(), None);
        let place = tempfile::tempdir().expect("a folder");
        let missing = run(place.path(), &[place.path().join("Gone")]);
        assert_eq!(missing.failures.len(), 1);
        assert_eq!(missing.word().as_deref(), Some("sync: waiting"));
    }
}
