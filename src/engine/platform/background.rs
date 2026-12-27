//! Syncing in the background from login on, which each system starts in
//! its own way: on a Mac a login agent that launchd runs. Elsewhere it waits
//! for its port.

use std::fs;
use std::path::{Path, PathBuf};

use crate::files::{AGENT_LOG_FILE, AGENT_LOGS_FOLDER, LAUNCH_AGENTS_FOLDER};
use crate::history::HistoryError;

/// The label of the background sync among the login agents.
pub const AGENT_LABEL: &str = "org.beresta.sync";

/// Has this device sync in the background from login on, through a login agent that runs
/// `program sync --watch`, the `beresta` command; or stops it. Returns what it did, in a line.
///
/// # Errors
///
/// This is not a Mac, or the agent cannot be written or started.
pub fn set_background(is_on: bool, program: &Path) -> Result<String, HistoryError> {
    let home = super::home()
        .filter(|_| cfg!(target_os = "macos"))
        .ok_or(HistoryError::NotOnMacos)?;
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
    HistoryError::Launchd(String::from_utf8_lossy(said).trim().to_owned())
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
    super::home().map(|home| agent_in(&home))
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
}
