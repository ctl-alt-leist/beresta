//! Syncing in the background from login on, which each system starts in
//! its own way: on a Mac a login agent that launchd runs, on Linux a service
//! of the writer's own that systemd runs. Windows waits for its port.

use std::fs;
use std::path::{Path, PathBuf};

use super::System;
use crate::files::{AGENT_LOG_FILE, AGENT_LOGS_FOLDER, LAUNCH_AGENTS_FOLDER, SYSTEMD_USER_FOLDER};
use crate::history::HistoryError;

/// The label of the background sync among the login agents.
pub const AGENT_LABEL: &str = "org.beresta.sync";

/// Has this device sync in the background from login on, through a login agent on a Mac or a
/// systemd service on Linux that runs `program sync --watch`, the `beresta` command; or stops
/// it. Returns what it did, in a line.
///
/// # Errors
///
/// This system has no background sync, or it cannot be written or started.
pub fn set_background(is_on: bool, program: &Path) -> Result<String, HistoryError> {
    let program = if is_on {
        Some(fs::canonicalize(program).map_err(|source| HistoryError::io(program, source))?)
    } else {
        None
    };

    match (System::THIS, agent_file(), log_file()) {
        (System::Mac, Some(agent), Some(log)) => set_launchd(&agent, program.as_deref(), &log),
        (System::Linux, Some(service), Some(log)) => {
            set_systemd(&service, program.as_deref(), &log)
        }
        _ => Err(HistoryError::NoBackground),
    }
}

/// Writes and starts the Mac's login agent at `agent` running `program`, or,
/// given none, stops and removes it.
fn set_launchd(agent: &Path, program: Option<&Path>, log: &Path) -> Result<String, HistoryError> {
    let user = launchctl_domain();
    // One already running is stopped first, so it starts again as written.
    drop(
        std::process::Command::new("launchctl")
            .args(["bootout", &format!("{user}/{AGENT_LABEL}")])
            .output(),
    );
    let message = if let Some(program) = program {
        make_parent(log)?;
        crate::files::write_atomically(agent, agent_plist(program, log).as_bytes())?;
        let started = std::process::Command::new("launchctl")
            .args(["bootstrap", &user, &agent.to_string_lossy()])
            .output()
            .map_err(|source| HistoryError::io(agent, source))?;
        if !started.status.success() {
            Err(starter_failure(&started.stderr))?;
        }
        started_message(log)
    } else {
        remove(agent)?;
        "no longer syncing in the background".to_owned()
    };

    Ok(message)
}

/// Writes and starts the Linux service at `service` running `program`, or,
/// given none, stops and removes it.
fn set_systemd(service: &Path, program: Option<&Path>, log: &Path) -> Result<String, HistoryError> {
    let name = format!("{AGENT_LABEL}.service");
    let systemctl = |arguments: &[&str]| {
        std::process::Command::new("systemctl")
            .arg("--user")
            .args(arguments)
            .output()
            .map_err(|source| HistoryError::io(service, source))
    };
    let message = if let Some(program) = program {
        make_parent(log)?;
        make_parent(service)?;
        crate::files::write_atomically(service, systemd_unit(program, log).as_bytes())?;
        systemctl(&["daemon-reload"])?;
        // Restarted, so one already running runs as now written.
        let started = systemctl(&["enable", &name]).and_then(|enabled| {
            if enabled.status.success() {
                systemctl(&["restart", &name])
            } else {
                Ok(enabled)
            }
        })?;
        if !started.status.success() {
            Err(starter_failure(&started.stderr))?;
        }
        started_message(log)
    } else {
        drop(systemctl(&["disable", "--now", &name]));
        remove(service)?;
        drop(systemctl(&["daemon-reload"]));
        "no longer syncing in the background".to_owned()
    };

    Ok(message)
}

/// What is said when the background sync starts, writing to `log`.
fn started_message(log: &Path) -> String {
    format!(
        "syncing in the background, from login on; it writes to {}",
        log.display()
    )
}

/// Makes the folder `path` goes in.
fn make_parent(path: &Path) -> Result<(), HistoryError> {
    let parent = path.parent().unwrap_or(path);

    fs::create_dir_all(parent).map_err(|source| HistoryError::io(parent, source))
}

/// Removes the file at `path`, if it is there.
fn remove(path: &Path) -> Result<(), HistoryError> {
    let removed = if path.exists() {
        fs::remove_file(path).map_err(|source| HistoryError::io(path, source))
    } else {
        Ok(())
    };

    removed
}

/// The failure launchd or systemd reported, as an error.
fn starter_failure(said: &[u8]) -> HistoryError {
    HistoryError::Starter(String::from_utf8_lossy(said).trim().to_owned())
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

/// The systemd service: `program sync --watch`, started with the writer's
/// session and again if it stops, at low priority, appending to `log`.
fn systemd_unit(program: &Path, log: &Path) -> String {
    // systemd reads % as the start of a specifier, and a quoted word takes
    // backslashes and quotes escaped.
    let quoted = |path: &Path| {
        let text = path
            .to_string_lossy()
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('%', "%%");
        format!("\"{text}\"")
    };
    let log = log.to_string_lossy().replace('%', "%%");

    format!(
        "[Unit]
Description=Beresta's sync of the projects on this device

[Service]
ExecStart={program} sync --watch
Restart=always
RestartSec=30
Nice=10
IOSchedulingClass=idle
StandardOutput=append:{log}
StandardError=append:{log}

[Install]
WantedBy=default.target
",
        program = quoted(program),
    )
}

/// The file that starts the background sync, there while this device syncs in the
/// background: the login agent on a Mac, the systemd service on Linux.
#[must_use]
pub fn agent_file() -> Option<PathBuf> {
    match System::THIS {
        System::Mac => super::home().map(|home| {
            home.join(LAUNCH_AGENTS_FOLDER)
                .join(format!("{AGENT_LABEL}.plist"))
        }),
        System::Linux => {
            systemd_folder().map(|folder| folder.join(format!("{AGENT_LABEL}.service")))
        }
        System::IPad | System::Windows => None,
    }
}

/// The folder of the writer's own systemd services.
fn systemd_folder() -> Option<PathBuf> {
    let configuration = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|folder| folder.is_absolute())
        .or_else(|| super::home().map(|home| home.join(".config")));

    configuration.map(|folder| folder.join(SYSTEMD_USER_FOLDER))
}

/// The background sync's log: in the Mac's logs folder, or in the state
/// folder elsewhere.
#[must_use]
pub fn log_file() -> Option<PathBuf> {
    let folder = match System::THIS {
        System::Mac => super::home().map(|home| home.join(AGENT_LOGS_FOLDER)),
        _ => super::state_folder(),
    };

    folder.map(|folder| folder.join(AGENT_LOG_FILE))
}

/// Whether this device syncs in the background.
#[must_use]
pub fn is_in_background() -> bool {
    agent_file().is_some_and(|file| file.is_file())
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
    fn the_service_runs_this_command_restarted_if_it_stops_and_appends_to_its_log() {
        let unit = systemd_unit(
            Path::new("/opt/My \"Apps\"/beresta"),
            Path::new("/home/w/.local/state/beresta/100%/sync.log"),
        );
        assert!(unit.contains("ExecStart=\"/opt/My \\\"Apps\\\"/beresta\" sync --watch\n"));
        assert!(unit.contains("Restart=always\n"));
        assert!(
            unit.contains("StandardOutput=append:/home/w/.local/state/beresta/100%%/sync.log\n")
        );
        assert!(unit.contains("WantedBy=default.target\n"));
    }
}
