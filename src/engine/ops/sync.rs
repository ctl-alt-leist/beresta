//! Syncing, as every surface asks for it: the projects a change touched, the background sync
//! from login on, and what came of each project's sync, in words.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::files::{AGENT_LOG_FILE, AGENT_LOGS_FOLDER, LAUNCH_AGENTS_FOLDER};
use crate::history::merge::Conflict;
use crate::history::projects::{self, Outcome, Sync};
use crate::history::{Device, HistoryError, Settings};
use crate::project::paths::Membership;
use crate::project::unsynced::SyncRules;

/// The label of the background sync among the login agents.
pub const AGENT_LABEL: &str = "org.beresta.sync";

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

/// Has this device sync in the background from login on, through a login agent that runs
/// `program sync --watch`, the `beresta` command; or stops it. Returns what it did, in a line.
///
/// # Errors
///
/// This is not a Mac, or the agent cannot be written or started.
pub fn set_background(is_on: bool, program: &Path) -> Result<String, HistoryError> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|_| cfg!(target_os = "macos"))
        .ok_or_else(|| HistoryError::Settings("background sync is for macOS".to_owned()))?;
    let agent = agent_in(&home);
    let user = launchctl_domain();
    // One already running is stopped first, so it starts again as written.
    drop(
        std::process::Command::new("launchctl")
            .args(["bootout", &format!("{user}/{AGENT_LABEL}")])
            .output(),
    );
    let message = if is_on {
        let program =
            fs::canonicalize(program).map_err(|source| HistoryError::io(program, source))?;
        let logs = home.join(AGENT_LOGS_FOLDER);
        fs::create_dir_all(&logs).map_err(|source| HistoryError::io(&logs, source))?;
        let text = agent_plist(&program, &logs.join(AGENT_LOG_FILE));
        crate::files::write_atomically(&agent, text.as_bytes())?;
        let started = std::process::Command::new("launchctl")
            .args(["bootstrap", &user, &agent.to_string_lossy()])
            .output()
            .map_err(|source| HistoryError::io(&agent, source))?;
        if !started.status.success() {
            Err(launchd_failure(&started.stderr))?;
        }
        format!(
            "syncing in the background, from login on; it writes to {}",
            logs.join(AGENT_LOG_FILE).display()
        )
    } else {
        if agent.exists() {
            fs::remove_file(&agent).map_err(|source| HistoryError::io(&agent, source))?;
        }
        "no longer syncing in the background".to_owned()
    };

    Ok(message)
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

/// The login agent's file, which is there while this device syncs in the background.
#[must_use]
pub fn agent_file() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|home| agent_in(&home))
}

/// Whether this device syncs in the background.
#[must_use]
pub fn is_in_background() -> bool {
    agent_file().is_some_and(|file| file.is_file())
}

/// The login agent's file in the home folder `home`.
fn agent_in(home: &Path) -> PathBuf {
    home.join(LAUNCH_AGENTS_FOLDER)
        .join(format!("{AGENT_LABEL}.plist"))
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
