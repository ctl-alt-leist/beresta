//! `pinax sync`: syncing with other devices, once, or as files change, and
//! from login on in the background; and the conflicts a sync left.

use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use notify::{RecursiveMode, Watcher as _};
use pinax::history::identity::project_id;
use pinax::history::merge::{Conflict, ConflictKind};
use pinax::history::vault::{self, AGENT_LABEL, Outcome, Synced};
use pinax::history::{Device, History, HistoryError, SETTINGS_FILE, Settings};
use pinax::project::find_root;
use pinax::project::paths::Membership;

/// How long a burst of changes must fall quiet before it is synced: a
/// script writing ten figures syncs once, not ten times.
const QUIET: Duration = Duration::from_secs(1);

/// How long the background sync waits with nothing changing before it
/// syncs anyway, in case a change went unannounced.
const FALLBACK: Duration = Duration::from_secs(600);

/// Syncs the project holding `path`, or with none every project of the
/// vaults this device syncs, and says what came of it.
///
/// # Errors
///
/// The settings cannot be read, or the output written.
pub fn once(path: Option<&Path>, output: &mut impl Write) -> Result<ExitCode, HistoryError> {
    let settings = Settings::load()?;
    let device = Device::this();
    let synced = match path {
        Some(path) => vec![vault::sync_project(&settings, &device, &find_root(path)?)],
        None => vault::sync_vaults(&settings, &device),
    };
    if synced.is_empty() {
        writeln!(
            output,
            "no vault syncs yet: choose File ▸ Sync ▸ Sync This Vault in the app, or list it in {SETTINGS_FILE}"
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

/// Syncs every project of the vaults this device syncs, then again as soon
/// as anything in them, or in the sync folder, changes and falls quiet,
/// until stopped. A change to the settings starts it over with them.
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
        let config = pinax::config::folder().map(|folder| {
            // Made if missing, so the settings are watched before they exist.
            drop(fs::create_dir_all(&folder));
            fs::canonicalize(&folder).unwrap_or(folder)
        });
        let folder = settings.folder();
        if let Some(folder) = &folder {
            drop(fs::create_dir_all(folder));
        }
        for watched in settings.vaults.iter().chain(&folder) {
            watcher
                .watch(watched, RecursiveMode::Recursive)
                .map_err(|error| watch_error(&error))?;
        }
        if let Some(config) = &config {
            watcher
                .watch(config, RecursiveMode::NonRecursive)
                .map_err(|error| watch_error(&error))?;
        }
        log(
            &format!("watching as {} ({})", device.name, device.id),
            output,
        )?;
        for one in vault::sync_vaults(&settings, &device) {
            report(&one, &settings, true, output)?;
        }
        let mut has_new_settings = false;
        while !has_new_settings {
            let changed = gather(&receiver);
            has_new_settings = changed.iter().any(|path| {
                path.file_name().is_some_and(|name| name == SETTINGS_FILE)
                    && path.parent() == config.as_deref()
            });
            let synced = if changed.is_empty() {
                vault::sync_vaults(&settings, &device)
            } else if has_new_settings {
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

/// Syncs the projects that `changed` touched: in a vault, a project one of
/// whose shared files changed; in the sync folder, the project whose folder
/// it is, or every project, when another device has left one this device has
/// never had.
fn sync_touched(settings: &Settings, device: &Device, changed: &[PathBuf]) -> Vec<Synced> {
    let folder = settings.folder();
    let local: Vec<(Option<String>, PathBuf)> = settings
        .vaults
        .iter()
        .flat_map(|vault| vault::projects(vault))
        .map(|root| (project_id(&root), root))
        .collect();
    let mut roots = BTreeSet::new();
    let mut is_new = false;
    for path in changed {
        let shared_id = folder
            .as_ref()
            .and_then(|folder| path.strip_prefix(folder).ok())
            .and_then(|within| within.components().next())
            .map(|first| first.as_os_str().to_string_lossy().into_owned());
        if let Some(id) = shared_id {
            match local
                .iter()
                .find(|(known, _)| known.as_deref() == Some(id.as_str()))
            {
                Some((_, root)) => {
                    roots.insert(root.clone());
                }
                None => is_new = true,
            }
        } else if let Some(root) = local
            .iter()
            .map(|(_, root)| root)
            .filter(|root| path.starts_with(root))
            .max_by_key(|root| root.components().count())
        {
            let relative = path.strip_prefix(root).unwrap_or(path);
            if Membership::of(relative).is_shared() {
                roots.insert(root.clone());
            }
        }
    }
    let synced = if is_new {
        vault::sync_vaults(settings, device)
    } else {
        roots
            .iter()
            .map(|root| vault::sync_project(settings, device, root))
            .collect()
    };

    synced
}

/// The settings with their folders as the system names them, so the paths
/// a change is reported at are found within them.
fn canonical(settings: &Settings) -> Settings {
    let real = |path: &Path| fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let folder = settings.folder().map(|folder| {
        drop(fs::create_dir_all(&folder));
        real(&folder)
    });

    Settings {
        folder,
        vaults: settings.vaults.iter().map(|vault| real(vault)).collect(),
        ..settings.clone()
    }
}

/// Writes what came of one project's sync: in the background, only what
/// did something, each line timed.
fn report(
    one: &Synced,
    settings: &Settings,
    is_quiet: bool,
    output: &mut impl Write,
) -> Result<(), HistoryError> {
    let name = vault::place_of(settings, &one.root)
        .map(|(_, place)| place)
        .filter(|place| !place.is_empty())
        .unwrap_or_else(|| one.root.display().to_string());
    let (line, left): (Option<String>, &[Conflict]) = match &one.outcome {
        Outcome::Synced(report, left) => {
            let took = if report.received.is_empty() {
                String::new()
            } else {
                format!(", took changes from {}", report.received.join(", "))
            };
            let did = report.sent > 0 || !report.written.is_empty() || !report.conflicts.is_empty();
            let line = format!(
                "{name}: sent {} revisions{took}; wrote {} files",
                report.sent,
                report.written.len()
            );
            ((did || !is_quiet).then_some(line), left)
        }
        Outcome::Busy => ((!is_quiet).then(|| format!("{name}: syncing already")), &[]),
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
            .map_err(|source| HistoryError::io(Path::new("pinax"), source))?;
        let logs = home.join("Library/Logs/pinax");
        fs::create_dir_all(&logs).map_err(|source| HistoryError::io(&logs, source))?;
        let text = agent_plist(&program, &logs.join("sync.log"));
        pinax::history::store::write_atomically(&agent, text.as_bytes())?;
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
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    writeln!(output, "{}  {line}", utc(seconds)).map_err(write_error)?;

    output.flush().map_err(write_error)
}

/// `seconds` since 1970 as a date and time in UTC.
fn utc(seconds: u64) -> String {
    let days = i64::try_from(seconds / 86_400).unwrap_or(0);
    let time = seconds % 86_400;
    // The civil calendar from a count of days, after Howard Hinnant.
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_shifted = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_shifted + 2) / 5 + 1;
    let month = if month_shifted < 10 {
        month_shifted + 3
    } else {
        month_shifted - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);

    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}Z",
        time / 3600,
        time % 3600 / 60,
        time % 60
    )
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
    fn the_log_tells_the_time_in_utc() {
        assert_eq!(utc(0), "1970-01-01 00:00:00Z");
        assert_eq!(utc(951_782_400), "2000-02-29 00:00:00Z");
        assert_eq!(utc(1_797_633_845), "2026-12-18 22:44:05Z");
    }

    #[test]
    fn the_agent_runs_this_command_in_the_background_and_writes_to_its_log() {
        let plist = agent_plist(
            Path::new("/Applications/pinax.app/Contents/MacOS/pinax"),
            Path::new("/a & b/sync.log"),
        );
        assert!(plist.contains("<string>/Applications/pinax.app/Contents/MacOS/pinax</string>\n        <string>sync</string>\n        <string>--watch</string>"));
        assert!(plist.contains("<string>/a &amp; b/sync.log</string>"));
        assert!(plist.contains("<key>KeepAlive</key>\n    <true/>"));
    }
}
