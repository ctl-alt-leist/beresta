//! Syncing, as every surface asks for it: the projects a change touched, the background sync
//! from login on, and what came of each project's sync, in words.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use crate::history::merge::Conflict;
use crate::history::projects::{self, Outcome, Sync};
use crate::history::{Device, Settings};
use crate::project::paths::Membership;
use crate::project::unsynced::SyncRules;

/// What came of one project's sync, in words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Told<'a> {
    /// The line, `name: what happened`.
    pub line: String,
    /// Whether the sync did anything or wants the writer, so a quiet listener, the background
    /// sync's log, may leave out one that did nothing.
    pub is_news: bool,
    /// The conflicts left to settle.
    pub left: &'a [Conflict],
}

/// What came of `one`, in words, the project named by its place in the projects folder.
#[must_use]
pub fn tell<'a>(one: &'a Sync, settings: &Settings) -> Told<'a> {
    let name = projects::place_of(settings, &one.root)
        .filter(|place| !place.is_empty())
        .unwrap_or_else(|| one.root.display().to_string());
    let (line, is_news, left): (String, bool, &[Conflict]) = match &one.outcome {
        Outcome::Synced(report, left) => {
            let took = if report.received.is_empty() {
                String::new()
            } else {
                format!(", took changes from {}", report.received.join(", "))
            };
            let moved = one.moved_from.as_ref().map_or_else(String::new, |from| {
                format!(", moved from {} as on another device", from.display())
            });
            let on_the_way = if report.awaited.is_empty() {
                String::new()
            } else {
                format!(", {} on the way", report.awaited.len())
            };
            let waits = if report.unfound.is_empty() {
                String::new()
            } else {
                format!(
                    "; waits for what storage does not yet have: {}",
                    report.unfound.join(", ")
                )
            };
            let is_news = report.sent > 0
                || !report.written.is_empty()
                || !report.conflicts.is_empty()
                || !report.unfound.is_empty()
                || one.moved_from.is_some();
            let line = format!(
                "{name}: sent {} revisions{took}; wrote {} files{on_the_way}{moved}{waits}",
                report.sent,
                report.written.len()
            );
            (line, is_news, left.as_slice())
        }
        Outcome::Busy => (format!("{name}: syncing already"), false, &[]),
        Outcome::Off => (
            format!("{name}: does not sync; beresta sync --start in it to begin"),
            true,
            &[],
        ),
        Outcome::Missing => (
            format!(
                "{name}: not at {} nor in the projects folder; open it in beresta to say where it went",
                one.root.display()
            ),
            true,
            &[],
        ),
        Outcome::Failed(why) => (format!("{name}: cannot sync: {why}"), true, &[]),
    };

    Told {
        line,
        is_news,
        left,
    }
}

/// Syncs the projects that `changed` touched: a synced project one of whose
/// shared files changed, or whose folder in the sync folder another device
/// wrote to; or every project, when another device has left one this device
/// has never had, or a synced project is not where it was, since a change
/// elsewhere in the projects folder may be it, moved.
#[must_use]
pub fn sync_touched(settings: &Settings, device: &Device, changed: &[PathBuf]) -> Vec<Sync> {
    let located = projects::locate(settings).unwrap_or_default();
    let is_lost = located.iter().any(|(_, _, now)| now.is_none());
    let mut roots = BTreeSet::new();
    let mut is_new = false;
    for path in changed {
        let shared_id = settings
            .sync_folder()
            .and_then(|shared| shared.project_of(path));
        let synced_root = located
            .iter()
            .filter_map(|(_, _, now)| now.as_ref())
            .filter(|root| path.starts_with(root))
            .max_by_key(|root| root.components().count());
        if let Some(id) = shared_id {
            match located
                .iter()
                .find(|(known, _, now)| *known == id && now.is_some())
            {
                Some((_, root, _)) => {
                    roots.insert(root.clone());
                }
                None => is_new = true,
            }
        } else if let Some(root) = synced_root {
            let relative = path.strip_prefix(root).unwrap_or(path);
            // A change the sync leaves out, a script's `__pycache__`, wakes
            // no sync.
            let is_synced = Membership::of(relative).is_shared()
                && SyncRules::read(root).is_ok_and(|rules| {
                    rules
                        .left_out_at(root, &relative.to_string_lossy())
                        .is_none()
                });
            if is_synced {
                roots.insert(root.clone());
            }
        } else {
            is_new = is_new || is_lost;
        }
    }
    let synced = if is_new {
        projects::sync_all(settings, device)
    } else {
        roots
            .iter()
            .map(|root| projects::sync_project(settings, device, root))
            .collect()
    };

    synced
}

/// The settings with their folders as the system names them, so the paths
/// a change is reported at are found within them.
#[must_use]
pub fn canonical(settings: &Settings) -> Settings {
    let real = |folder: PathBuf| {
        drop(fs::create_dir_all(&folder));
        fs::canonicalize(&folder).unwrap_or(folder)
    };

    Settings {
        folder: settings.folder().map(real),
        projects: settings.projects_folder().map(real),
        ..settings.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sync_that_waits_on_storage_is_told_as_news_and_says_for_what() {
        let report = crate::history::SyncReport {
            unfound: vec!["Fibers.md".to_owned()],
            ..crate::history::SyncReport::default()
        };
        let one = Sync {
            root: PathBuf::from("/nowhere/Book"),
            outcome: Outcome::Synced(report, Vec::new()),
            moved_from: None,
        };
        let told = tell(&one, &Settings::default());
        assert!(told.is_news, "a wait is told even to a quiet listener");
        assert!(
            told.line
                .ends_with("waits for what storage does not yet have: Fibers.md"),
            "{}",
            told.line
        );
    }

    #[test]
    fn a_sync_that_did_nothing_is_no_news() {
        let one = Sync {
            root: PathBuf::from("/nowhere/Book"),
            outcome: Outcome::Synced(crate::history::SyncReport::default(), Vec::new()),
            moved_from: None,
        };
        let told = tell(&one, &Settings::default());
        assert!(!told.is_news);
        assert!(
            told.line.ends_with("Book: sent 0 revisions; wrote 0 files"),
            "{}",
            told.line
        );
    }
}
