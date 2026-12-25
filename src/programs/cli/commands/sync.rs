//! `beresta sync`: syncing with other devices, once, or as files change, and
//! from login on in the background; and the conflicts a sync left.

use beresta::files::{DEVICE_SYNC_FILE, RECORD_FILE};
use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc;
use std::time::Duration;

use beresta::history::merge::{Conflict, ConflictKind};
use beresta::history::projects::{self, AGENT_LABEL, Outcome, Sync};
use beresta::history::{Device, History, HistoryError, Settings};
use beresta::project::find_root;
use beresta::project::paths::Membership;
use beresta::project::unsynced::SyncRules;
use notify::{RecursiveMode, Watcher as _};

/// How long a burst of changes must fall quiet before it is synced: a
/// script writing ten figures syncs once, not ten times.
const QUIET: Duration = Duration::from_secs(1);

/// How long the background sync waits with nothing changing before it
/// syncs anyway, in case a change went unannounced.
const FALLBACK: Duration = Duration::from_secs(600);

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
/// projects, starts it over with them.
///
/// # Errors
///
/// The settings cannot be read, the folders cannot be watched, or the
/// output written.
pub fn watch(output: &mut impl Write) -> Result<ExitCode, HistoryError> {
    let device = Device::this();
    loop {
        let settings = canonical(&Settings::load()?);
        let (sender, receiver) = mpsc::channel::<Vec<PathBuf>>();
        let mut watcher =
            notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                if let Ok(event) = event {
                    // The receiver is gone only when the watching stops.
                    drop(sender.send(event.paths));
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
        for watched in settings
            .folder
            .iter()
            .chain(&settings.projects)
            .chain(&outside)
        {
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
                sync_touched(&settings, &device, &changed)
            };
            for one in &synced {
                report(one, &settings, true, output)?;
            }
        }
    }
}

/// The paths changed from the first change on until the changes fall quiet;
/// none when nothing changes for the fallback's time.
fn gather(receiver: &mpsc::Receiver<Vec<PathBuf>>) -> Vec<PathBuf> {
    let mut changed = receiver.recv_timeout(FALLBACK).unwrap_or_default();
    while let Ok(more) = receiver.recv_timeout(QUIET) {
        changed.extend(more);
    }

    changed
}

/// Syncs the projects that `changed` touched: a synced project one of whose
/// shared files changed, or whose folder in the sync folder another device
/// wrote to; or every project, when another device has left one this device
/// has never had, or a synced project is not where it was, since a change
/// elsewhere in the projects folder may be it, moved.
fn sync_touched(settings: &Settings, device: &Device, changed: &[PathBuf]) -> Vec<Sync> {
    let located = projects::locate(settings).unwrap_or_default();
    let is_lost = located.iter().any(|(_, _, now)| now.is_none());
    let mut roots = BTreeSet::new();
    let mut is_new = false;
    for path in changed {
        let shared_id = settings
            .folder
            .as_ref()
            .and_then(|folder| path.strip_prefix(folder).ok())
            .and_then(|within| within.components().next())
            .map(|first| first.as_os_str().to_string_lossy().into_owned());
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
fn canonical(settings: &Settings) -> Settings {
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

/// Writes what came of one project's sync: in the background, only what
/// did something, each line timed.
fn report(
    one: &Sync,
    settings: &Settings,
    is_quiet: bool,
    output: &mut impl Write,
) -> Result<(), HistoryError> {
    let name = projects::place_of(settings, &one.root)
        .filter(|place| !place.is_empty())
        .unwrap_or_else(|| one.root.display().to_string());
    let (line, left): (Option<String>, &[Conflict]) = match &one.outcome {
        Outcome::Synced(report, left) => {
            let took = if report.received.is_empty() {
                String::new()
            } else {
                format!(", took changes from {}", report.received.join(", "))
            };
            let did = report.sent > 0
                || !report.written.is_empty()
                || !report.conflicts.is_empty()
                || one.moved_from.is_some();
            let moved = one.moved_from.as_ref().map_or_else(String::new, |from| {
                format!(", moved from {} as on another device", from.display())
            });
            let on_the_way = if report.awaited.is_empty() {
                String::new()
            } else {
                format!(", {} on the way", report.awaited.len())
            };
            let line = format!(
                "{name}: sent {} revisions{took}; wrote {} files{on_the_way}{moved}",
                report.sent,
                report.written.len()
            );
            ((did || !is_quiet).then_some(line), left)
        }
        Outcome::Busy => ((!is_quiet).then(|| format!("{name}: syncing already")), &[]),
        Outcome::Off => (
            Some(format!(
                "{name}: does not sync; beresta sync --start in it to begin"
            )),
            &[],
        ),
        Outcome::Missing => (
            Some(format!(
                "{name}: not at {} nor in the projects folder; open it in beresta to say where it went",
                one.root.display()
            )),
            &[],
        ),
        Outcome::Failed(why) => (Some(format!("{name}: cannot sync: {why}")), &[]),
    };
    if let Some(line) = line {
        if is_quiet {
            log(&line, output)?;
        } else {
            writeln!(output, "{line}").map_err(write_error)?;
        }
        conflicts(left, output)?;
    }

    Ok(())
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

/// Has this device sync in the background from login on, through a login
/// agent that runs this command's `sync --watch`; or stops it.
///
/// # Errors
///
/// This is not a Mac, or the agent cannot be written or started.
pub fn background(is_on: bool, output: &mut impl Write) -> Result<ExitCode, HistoryError> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|_| cfg!(target_os = "macos"))
        .ok_or_else(|| HistoryError::Settings("background sync is for macOS".to_owned()))?;
    let agent = home
        .join("Library/LaunchAgents")
        .join(format!("{AGENT_LABEL}.plist"));
    let user = launchctl_domain();
    // One already running is stopped first, so it starts again as written.
    drop(
        std::process::Command::new("launchctl")
            .args(["bootout", &format!("{user}/{AGENT_LABEL}")])
            .output(),
    );
    let message = if is_on {
        let program = std::env::current_exe()
            .and_then(fs::canonicalize)
            .map_err(|source| HistoryError::io(Path::new("beresta"), source))?;
        let logs = home.join("Library/Logs/beresta");
        fs::create_dir_all(&logs).map_err(|source| HistoryError::io(&logs, source))?;
        let text = agent_plist(&program, &logs.join("sync.log"));
        beresta::files::write_atomically(&agent, text.as_bytes())?;
        let started = std::process::Command::new("launchctl")
            .args(["bootstrap", &user, &agent.to_string_lossy()])
            .output()
            .map_err(|source| HistoryError::io(&agent, source))?;
        if !started.status.success() {
            Err(launchd_failure(&started.stderr))?;
        }
        format!(
            "syncing in the background, from login on; it writes to {}",
            logs.join("sync.log").display()
        )
    } else {
        if agent.exists() {
            fs::remove_file(&agent).map_err(|source| HistoryError::io(&agent, source))?;
        }
        "no longer syncing in the background".to_owned()
    };
    writeln!(output, "{message}").map_err(write_error)?;

    Ok(ExitCode::SUCCESS)
}

/// The failure launchd reported, as an error.
fn launchd_failure(said: &[u8]) -> HistoryError {
    HistoryError::Settings(format!(
        "launchd would not start the background sync: {}",
        String::from_utf8_lossy(said).trim()
    ))
}

/// The writer's launchd domain, `gui/<user id>`.
fn launchctl_domain() -> String {
    let user = std::process::Command::new("id")
        .arg("-u")
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map_or_else(String::new, |id| id.trim().to_owned());

    format!("gui/{user}")
}

/// The login agent: `program sync --watch`, started at login and again if
/// it stops, at background priority, writing to `log`.
fn agent_plist(program: &Path, log: &Path) -> String {
    let escaped = |path: &Path| {
        path.to_string_lossy()
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };

    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{AGENT_LABEL}</string>
    <key>ProgramArguments</key>
    <array>
        <string>{program}</string>
        <string>sync</string>
        <string>--watch</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>KeepAlive</key>
    <true/>
    <key>ThrottleInterval</key>
    <integer>30</integer>
    <key>ProcessType</key>
    <string>Background</string>
    <key>LowPriorityIO</key>
    <true/>
    <key>StandardOutPath</key>
    <string>{log}</string>
    <key>StandardErrorPath</key>
    <string>{log}</string>
</dict>
</plist>
"#,
        program = escaped(program),
        log = escaped(log),
    )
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
    HistoryError::Settings(format!("the folders cannot be watched: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_agent_runs_this_command_in_the_background_and_writes_to_its_log() {
        let plist = agent_plist(
            Path::new("/Applications/Beresta.app/Contents/MacOS/beresta"),
            Path::new("/a & b/sync.log"),
        );
        assert!(plist.contains("<string>/Applications/Beresta.app/Contents/MacOS/beresta</string>\n        <string>sync</string>\n        <string>--watch</string>"));
        assert!(plist.contains("<string>/a &amp; b/sync.log</string>"));
        assert!(plist.contains("<key>KeepAlive</key>\n    <true/>"));
    }
}
