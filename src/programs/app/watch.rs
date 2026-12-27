//! Watching the vault: the files changed on disk, gathered into batches so
//! a burst of changes, as a script regenerating figures makes, is taken in
//! once.

use std::path::{Path, PathBuf};
use std::sync::mpsc;

use notify::{RecursiveMode, Watcher as _};

/// A vault being watched; the watching stops when this is dropped.
pub struct Watcher {
    _watcher: notify::RecommendedWatcher,
}

/// Watches every file under `root`, handing each batch of changed paths to
/// `deliver`.
///
/// # Errors
///
/// When the system will not watch the folder.
pub fn watch(
    root: &Path,
    deliver: impl Fn(Vec<PathBuf>) + Send + 'static,
) -> Result<Watcher, notify::Error> {
    let (sender, receiver) = mpsc::channel::<Vec<PathBuf>>();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        if let Some(paths) = changed_paths(event) {
            // The receiver is gone only when the app is closing.
            drop(sender.send(paths));
        }
    })?;
    watcher.watch(root, RecursiveMode::Recursive)?;
    std::thread::spawn(move || {
        while let Ok(first) = receiver.recv() {
            let mut batch = first;
            while let Ok(more) = receiver.recv_timeout(beresta::timing::WATCH_GATHER) {
                batch.extend(more);
            }
            batch.sort();
            batch.dedup();
            deliver(batch);
        }
    });

    Ok(Watcher { _watcher: watcher })
}

/// The paths an event changed; none for a file only opened or read, which
/// Linux reports too, so taking in a changed file would report it again.
fn changed_paths(event: notify::Result<notify::Event>) -> Option<Vec<PathBuf>> {
    event
        .ok()
        .filter(|event| !event.kind.is_access())
        .map(|event| event.paths)
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify::event::{AccessKind, AccessMode, DataChange, EventKind, ModifyKind};
    use std::time::Duration;

    #[test]
    fn a_file_only_read_is_no_change() {
        let event = |kind| Ok(notify::Event::new(kind).add_path(PathBuf::from("1. Fibers.md")));

        assert_eq!(
            changed_paths(event(EventKind::Access(AccessKind::Close(
                AccessMode::Read
            )))),
            None
        );
        assert_eq!(
            changed_paths(event(EventKind::Modify(ModifyKind::Data(
                DataChange::Content
            )))),
            Some(vec![PathBuf::from("1. Fibers.md")])
        );
    }

    #[test]
    fn a_file_written_in_the_vault_is_delivered() {
        let root = tempfile::tempdir().expect("a temporary directory");
        let (sender, receiver) = mpsc::channel();
        let watcher =
            watch(root.path(), move |paths| drop(sender.send(paths))).expect("it watches");
        // The system's watch takes a moment to begin.
        std::thread::sleep(Duration::from_millis(300));
        std::fs::write(root.path().join("New.md"), "new").expect("written");
        let names_new = |paths: &Vec<PathBuf>| {
            paths
                .iter()
                .any(|path| path.file_name().is_some_and(|name| name == "New.md"))
        };
        let found = std::iter::from_fn(|| receiver.recv_timeout(Duration::from_secs(5)).ok())
            .any(|paths| names_new(&paths));
        drop(watcher);
        assert!(found);
    }
}
