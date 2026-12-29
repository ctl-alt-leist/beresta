//! Syncing in the background from login on, which each system starts in
//! its own way: on a Mac a login agent that launchd runs, on Linux a service
//! of the writer's own that systemd runs, and on Windows a task that Task
//! Scheduler runs at logon.

use std::fs;
use std::path::{Path, PathBuf};

use super::System;
use crate::files::{AGENT_LOG_FILE, AGENT_LOGS_FOLDER, LAUNCH_AGENTS_FOLDER, SYSTEMD_USER_FOLDER};
use crate::history::HistoryError;

/// The label of the background sync among the login agents.
pub const AGENT_LABEL: &str = "org.beresta.sync";

/// The name of the background sync among Windows's scheduled tasks.
pub const TASK_NAME: &str = "Beresta Sync";

/// The app, beside the `beresta` command on Windows, given this argument,
/// runs the command's `sync --watch` with no window: the command is a
/// console program, which would open one, and the app is not.
pub const BACKGROUND_ARGUMENT: &str = "--background-sync";

/// Has this device sync in the background from login on, through a login agent on a Mac, a
/// systemd service on Linux, or a scheduled task on Windows, that runs `program sync --watch`,
/// the `beresta` command; or stops it. Returns what it did, in a line.
///
/// # Errors
///
/// This system has no background sync, or it cannot be written or started.
pub fn set_background(is_on: bool, program: &Path) -> Result<String, HistoryError> {
    let program = if is_on {
        let whole =
            fs::canonicalize(program).map_err(|source| HistoryError::io(program, source))?;
        Some(without_verbatim(&whole))
    } else {
        None
    };

    match (System::THIS, agent_file(), log_file()) {
        (System::Mac, Some(agent), Some(log)) => set_launchd(&agent, program.as_deref(), &log),
        (System::Linux, Some(service), Some(log)) => {
            set_systemd(&service, program.as_deref(), &log)
        }
        (System::Windows, Some(task), Some(log)) => set_task(&task, program.as_deref(), &log),
        _ => Err(HistoryError::NoBackground),
    }
}

/// `path` without the `\\?\` that Windows puts before a whole path made
/// canonical, where it names a drive, so the path reads as a writer writes
/// it; a network path keeps it.
fn without_verbatim(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    let rest = text.strip_prefix(r"\\?\").filter(|rest| {
        let mut characters = rest.chars();
        characters
            .next()
            .is_some_and(|drive| drive.is_ascii_alphabetic())
            && characters.next() == Some(':')
    });

    rest.map_or_else(|| path.to_path_buf(), PathBuf::from)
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

/// Writes and starts Windows's scheduled task, kept at `task`, that runs the
/// app beside `program` to sync with no window, or, given none, stops and
/// removes it.
fn set_task(task: &Path, program: Option<&Path>, log: &Path) -> Result<String, HistoryError> {
    let schtasks = |arguments: &[&str]| {
        std::process::Command::new("schtasks")
            .args(arguments)
            .output()
            .map_err(|source| HistoryError::io(task, source))
    };
    // One already running is stopped first, so it starts again as written.
    drop(schtasks(&["/End", "/TN", TASK_NAME]));
    let message = if let Some(program) = program {
        let app = program.with_file_name("beresta-app.exe");
        if !app.is_file() {
            Err(HistoryError::Starter(format!(
                "the app, which syncs in the background with no window, is not beside {}",
                program.display()
            )))?;
        }
        let user = [std::env::var("USERDOMAIN"), std::env::var("USERNAME")]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join("\\");
        make_parent(log)?;
        make_parent(task)?;
        crate::files::write_atomically(task, &utf16(&task_xml(&app, &user)))?;
        let made = schtasks(&[
            "/Create",
            "/TN",
            TASK_NAME,
            "/XML",
            &task.to_string_lossy(),
            "/F",
        ])?;
        if !made.status.success() {
            Err(starter_failure(&made.stderr))?;
        }
        drop(schtasks(&["/Run", "/TN", TASK_NAME]));
        started_message(log)
    } else {
        drop(schtasks(&["/Delete", "/TN", TASK_NAME, "/F"]));
        remove(task)?;
        "no longer syncing in the background".to_owned()
    };

    Ok(message)
}

/// `text` as Task Scheduler reads a task's file: UTF-16, little end first,
/// after its byte-order mark.
fn utf16(text: &str) -> Vec<u8> {
    [0xFEFF_u16]
        .into_iter()
        .chain(text.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect()
}

/// The scheduled task: the app at `app` syncing with no window, started when
/// `user` logs on, as that user, with no administrator, again each minute
/// if it stops, and at less than normal priority.
fn task_xml(app: &Path, user: &str) -> String {
    let escaped = |text: &str| {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };

    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Beresta's sync of the projects on this device</Description>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>
      <UserId>{user}</UserId>
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>{user}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <RestartOnFailure>
      <Interval>PT1M</Interval>
      <Count>999</Count>
    </RestartOnFailure>
    <Priority>7</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{app}</Command>
      <Arguments>{BACKGROUND_ARGUMENT}</Arguments>
    </Exec>
  </Actions>
</Task>
"#,
        app = escaped(&app.to_string_lossy()),
        user = escaped(user),
    )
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
/// background: the login agent on a Mac, the systemd service on Linux, and on Windows the
/// file its scheduled task was made from.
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
        // The task lives in Task Scheduler; the file it was made from is
        // kept in the state folder, there while the task is.
        System::Windows => super::state_folder().map(|folder| folder.join("sync-task.xml")),
        System::IPad => None,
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

    #[test]
    fn the_task_runs_the_app_with_no_window_at_logon_restarted_if_it_stops() {
        let xml = task_xml(
            Path::new(r"C:\Users\W & Co\AppData\Local\Programs\Beresta\beresta-app.exe"),
            r"DESK\writer",
        );
        assert!(xml.contains(
            r"<Command>C:\Users\W &amp; Co\AppData\Local\Programs\Beresta\beresta-app.exe</Command>"
        ));
        assert!(xml.contains("<Arguments>--background-sync</Arguments>"));
        assert!(xml.contains(
            "<LogonTrigger>\n      <Enabled>true</Enabled>\n      <UserId>DESK\\writer</UserId>"
        ));
        assert!(xml.contains("<RunLevel>LeastPrivilege</RunLevel>"));
        assert!(xml.contains("<RestartOnFailure>"));
        assert_eq!(
            without_verbatim(Path::new(r"\\?\C:\Users\w\beresta.exe")),
            PathBuf::from(r"C:\Users\w\beresta.exe")
        );
        let network = Path::new(r"\\?\UNC\server\share\beresta.exe");
        assert_eq!(without_verbatim(network), network);
        let bytes = utf16("<a>");
        assert_eq!(bytes, [0xFF, 0xFE, b'<', 0, b'a', 0, b'>', 0]);
    }
}
