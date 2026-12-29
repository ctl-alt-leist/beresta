//! `beresta sync`: syncing with other devices, once, or as files change, and
//! from login on in the background; and the conflicts a sync left.

use beresta::files::{DEVICE_SYNC_FILE, RECORD_FILE};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc;

use beresta::history::merge::{Conflict, ConflictKind};
use beresta::history::projects::{self, Outcome, Sync};
use beresta::history::{Device, History, HistoryError, Settings};
use beresta::ops::sync;
use beresta::project::find_root;
use notify::{RecursiveMode, Watcher as _};

/// Syncs the project holding `path`, or with none every project this
/// device syncs, and says what came of it.
///
/// # Errors
///
/// The settings cannot be read, or the output written.
pub fn once(path: Option<&Path>, output: &mut impl Write) -> Result<ExitCode, HistoryError> {
    let settings = Settings::load()?;
    let device = Device::this();
    let synced = match path {
        Some(path) => vec![projects::sync_project(
            &settings,
            &device,
            &find_root(path)?,
        )],
        None => projects::sync_all(&settings, &device),
    };
    if synced.is_empty() {
        writeln!(
            output,
            "no project syncs yet: run beresta sync --start in one, or choose File ▸ Sync ▸ Sync This Project"
        )
        .map_err(write_error)?;
    }
    for one in &synced {
        report(one, &settings, false, output)?;
    }
    let is_settled = synced
        .iter()
        .all(|one| matches!(&one.outcome, Outcome::Synced(_, left) if left.is_empty()));
    let status = if is_settled {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(2)
    };

    Ok(status)
}

/// Has this device sync every project at or under `path`, or stop.
///
/// # Errors
///
/// The settings or the record cannot be read or written, or the output
/// written.
pub fn start_or_stop(
    path: &Path,
    is_start: bool,
    output: &mut impl Write,
) -> Result<ExitCode, HistoryError> {
    let settings = Settings::load()?;
    let roots = if is_start {
        projects::start(&settings, &Device::this(), path)?
    } else {
        projects::stop(&settings, &Device::this(), path)?
    };
    let verb = if is_start { "syncs" } else { "no longer syncs" };
    for root in &roots {
        writeln!(output, "{} {verb}", root.display()).map_err(write_error)?;
    }
    if roots.is_empty() {
        writeln!(output, "no project is at or under {}", path.display()).map_err(write_error)?;
    }

    Ok(ExitCode::SUCCESS)
}

/// Syncs every project this device syncs, then again as soon as anything in
/// them, in the projects folder, or in the sync folder changes and falls
/// quiet, until stopped. A change to the settings, or to the record of
/// projects, starts it over with them. With `until_input_closes` it also
/// stops when standard input closes, as it does when the process holding it
/// open ends, however it ends.
///
/// # Errors
///
/// The settings cannot be read, the folders cannot be watched, or the
/// output written.
pub fn watch(until_input_closes: bool, output: &mut impl Write) -> Result<ExitCode, HistoryError> {
    if until_input_closes {
        std::thread::spawn(|| {
            // Reading ends only when the input closes, or cannot be read.
            drop(std::io::copy(&mut std::io::stdin(), &mut std::io::sink()));
            std::process::exit(0);
        });
    }
    let device = Device::this();
    loop {
        let settings = sync::canonical(&Settings::load()?);
        let (sender, receiver) = mpsc::channel::<Vec<PathBuf>>();
        let mut watcher =
            notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                if let Some(paths) = changed_paths(event) {
                    // The receiver is gone only when the watching stops.
                    drop(sender.send(paths));
                }
            })
            .map_err(|error| watch_error(&error))?;
        // Each is made if missing, so it is watched before anything is in it.
        let made = |folder: PathBuf| {
            drop(fs::create_dir_all(&folder));
            fs::canonicalize(&folder).unwrap_or(folder)
        };
        let config = beresta::config::folder().map(made);
        let state = settings
            .record
            .as_ref()
            .and_then(|record| record.parent())
            .map(|state| made(state.to_path_buf()));
        let located = projects::locate(&settings)?;
        let outside: Vec<PathBuf> = located
            .iter()
            .filter_map(|(_, _, now)| now.clone())
            .filter(|root| {
                settings
                    .projects
                    .as_ref()
                    .is_none_or(|folder| !root.starts_with(folder))
            })
            .collect();
        let shared = settings
            .sync_folder()
            .map(|shared| shared.watched().to_path_buf());
        for watched in shared.iter().chain(&settings.projects).chain(&outside) {
            watcher
                .watch(watched, RecursiveMode::Recursive)
                .map_err(|error| watch_error(&error))?;
        }
        for watched in config.iter().chain(&state) {
            watcher
                .watch(watched, RecursiveMode::NonRecursive)
                .map_err(|error| watch_error(&error))?;
        }
        log(
            &format!("watching as {} ({})", device.name, device.id),
            output,
        )?;
        for one in projects::sync_all(&settings, &device) {
            report(&one, &settings, true, output)?;
        }
        let mut is_new = false;
        while !is_new {
            let changed = gather(&receiver);
            // New settings, or a project started, stopped, brought in, or
            // found moved, mean other folders to watch.
            is_new = changed.iter().any(|path| {
                let named = |name: &str| path.file_name().is_some_and(|file| file == name);
                (named(DEVICE_SYNC_FILE) && path.parent() == config.as_deref())
                    || (named(RECORD_FILE) && path.parent() == state.as_deref())
            });
            let synced = if changed.is_empty() {
                projects::sync_all(&settings, &device)
            } else if is_new {
                Vec::new()
            } else {
                sync::sync_touched(&settings, &device, &changed)
            };
            for one in &synced {
                report(one, &settings, true, output)?;
            }
        }
    }
}

/// The paths an event changed; none for a file only opened or read, since
/// on Linux each sync's reads of the sync folder would otherwise wake the
/// other device's watcher, and neither would fall quiet.
fn changed_paths(event: notify::Result<notify::Event>) -> Option<Vec<PathBuf>> {
    event
        .ok()
        .filter(|event| !event.kind.is_access())
        .map(|event| event.paths)
}

/// The paths changed from the first change on until the changes fall quiet;
/// none when nothing changes for the fallback's time.
fn gather(receiver: &mpsc::Receiver<Vec<PathBuf>>) -> Vec<PathBuf> {
    let mut changed = receiver
        .recv_timeout(beresta::timing::AGENT_FALLBACK)
        .unwrap_or_default();
    while let Ok(more) = receiver.recv_timeout(beresta::timing::AGENT_QUIET) {
        changed.extend(more);
    }

    changed
}

/// Writes what came of one project's sync: in the background, only what
/// did something, each line timed.
fn report(
    one: &Sync,
    settings: &Settings,
    is_quiet: bool,
    output: &mut impl Write,
) -> Result<(), HistoryError> {
    let told = sync::tell(one, settings);
    if told.is_news || !is_quiet {
        if is_quiet {
            log(&told.line, output)?;
        } else {
            writeln!(output, "{}", told.line).map_err(write_error)?;
        }
        conflicts(told.left, output)?;
    }

    Ok(())
}

/// Has this device sync in the background from login on, through what the
/// system starts at login (a login agent, a systemd service, or a scheduled
/// task) running this command's `sync --watch`; or stops it.
///
/// # Errors
///
/// The command cannot be found, this system has no background sync, or what
/// starts it cannot be written or started.
pub fn background(is_on: bool, output: &mut impl Write) -> Result<ExitCode, HistoryError> {
    let program =
        std::env::current_exe().map_err(|source| HistoryError::io(Path::new("beresta"), source))?;
    let message = beresta::platform::background::set_background(is_on, &program)?;
    writeln!(output, "{message}").map_err(write_error)?;

    Ok(ExitCode::SUCCESS)
}

/// Lists what the project holding `path` leaves out of its sync, each with
/// the rule that does, a folder once for all it holds.
///
/// # Errors
///
/// The project, its folders, or its sync rules cannot be read, or the output
/// written.
pub fn unsynced(path: &Path, output: &mut impl Write) -> Result<ExitCode, HistoryError> {
    let root = find_root(path)?;
    let left = beresta::history::scan::unsynced(&root)?;
    if left.is_empty() {
        writeln!(output, "nothing is left out").map_err(|error| HistoryError::io(&root, error))?;
    }
    for (path, rule) in &left {
        writeln!(output, "{path}  ({rule})").map_err(|error| HistoryError::io(&root, error))?;
    }

    Ok(ExitCode::SUCCESS)
}

/// Lists the conflicts left to settle in the project holding `path`.
///
/// # Errors
///
/// The history cannot be read, or the output written.
pub fn status(path: &Path, output: &mut impl Write) -> Result<ExitCode, HistoryError> {
    let history = History::open(path)?;
    let left = history.conflicts()?;
    conflicts(&left, output)?;
    let status = if left.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(2)
    };

    Ok(status)
}

/// Marks the conflict at `file` as settled.
///
/// # Errors
///
/// The history cannot be read or written, or the output written.
pub fn resolve(file: &Path, output: &mut impl Write) -> Result<ExitCode, HistoryError> {
    let history = History::open(file)?;
    let path = super::history::project_path(history.root(), file);
    let message = if history.resolve(&path)? {
        format!("settled {path}")
    } else {
        format!("no conflict at {path}")
    };
    writeln!(output, "{message}").map_err(write_error)?;

    Ok(ExitCode::SUCCESS)
}

fn conflicts(conflicts: &[Conflict], output: &mut impl Write) -> Result<(), HistoryError> {
    for conflict in conflicts {
        let what = match conflict.kind {
            ConflictKind::Text => "both devices changed the same passage; this device's is kept",
            ConflictKind::Binary => "both devices changed it; this device's is kept",
            ConflictKind::DeletedHere => "deleted here and changed there; kept",
            ConflictKind::DeletedThere => "deleted there and changed here; kept",
        };
        writeln!(output, "conflict  {}  {what}", conflict.path).map_err(write_error)?;
    }

    Ok(())
}

/// Writes `line` with the time, in UTC, as the background sync's log has it.
fn log(line: &str, output: &mut impl Write) -> Result<(), HistoryError> {
    writeln!(output, "{}  {line}", beresta::log::utc(beresta::log::now())).map_err(write_error)?;

    output.flush().map_err(write_error)
}

fn write_error(error: std::io::Error) -> HistoryError {
    HistoryError::io(Path::new("the output"), error)
}

fn watch_error(error: &notify::Error) -> HistoryError {
    HistoryError::Watch(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify::event::{AccessKind, AccessMode, DataChange, EventKind, ModifyKind};

    #[test]
    fn a_file_only_read_wakes_no_sync() {
        let event = |kind| Ok(notify::Event::new(kind).add_path(PathBuf::from("logs/desk")));

        assert_eq!(
            changed_paths(event(EventKind::Access(AccessKind::Open(AccessMode::Any)))),
            None
        );
        assert_eq!(
            changed_paths(event(EventKind::Modify(ModifyKind::Data(DataChange::Any)))),
            Some(vec![PathBuf::from("logs/desk")])
        );
    }
}
