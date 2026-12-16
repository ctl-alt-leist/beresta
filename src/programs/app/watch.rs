//! Watching the vault: the files changed on disk, gathered into batches so
//! a burst of changes, as a script regenerating figures makes, is taken in
//! once.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use notify::{RecursiveMode, Watcher as _};

/// How long changes are gathered after the first before they are taken
/// in: a twentieth of a second, as in the earlier editor.
pub const GATHER: Duration = Duration::from_millis(50);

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
        if let Ok(event) = event {
            // The receiver is gone only when the app is closing.
            drop(sender.send(event.paths));
        }
    })?;
    watcher.watch(root, RecursiveMode::Recursive)?;
    std::thread::spawn(move || {
        while let Ok(first) = receiver.recv() {
            let mut batch = first;
            while let Ok(more) = receiver.recv_timeout(GATHER) {
                batch.extend(more);
            }
            batch.sort();
            batch.dedup();
            deliver(batch);
        }
    });

    Ok(Watcher { _watcher: watcher })
}

#[cfg(test)]
mod tests {
    use super::*;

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
