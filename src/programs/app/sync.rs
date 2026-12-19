//! Sync from the app: every project this device syncs is synced in the
//! background, on a schedule and when asked, and what came of
//! it is kept for a quiet word in the status bar. Nothing here interrupts the
//! writer: a conflict is recorded and counted, never announced.

use std::path::{Path, PathBuf};
use std::time::Duration;

use pinax::history::projects::{self, AGENT_LABEL, Sync};
use pinax::history::{Device, Settings};

/// How long apart the app syncs, while it is open: the background sync,
/// when it runs, syncs as soon as anything changes.
pub const INTERVAL: Duration = Duration::from_secs(60);

/// What syncing came to, as the open vault sees it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// How many projects synced.
    pub synced: usize,
    /// The paths written in the open vault, from its root.
    pub written: Vec<PathBuf>,
    /// The conflicts left to settle in the open vault, as paths from its
    /// root.
    pub conflicts: Vec<PathBuf>,
    /// The projects that could not sync, or were not found, with why.
    pub failures: Vec<(PathBuf, String)>,
}

impl Outcome {
    /// What the syncs of `synced` came to, for the vault at `vault`.
    #[must_use]
    pub fn of(vault: &Path, synced: &[Sync]) -> Self {
        let mut outcome = Self::default();
        for Sync { root, outcome: one } in synced {
            match one {
                projects::Outcome::Synced(report, left) => {
                    outcome.synced += 1;
                    let within = |path: &str| {
                        root.join(path)
                            .strip_prefix(vault)
                            .ok()
                            .map(Path::to_path_buf)
                    };
                    outcome
                        .written
                        .extend(report.written.iter().filter_map(|path| within(path)));
                    outcome
                        .conflicts
                        .extend(left.iter().filter_map(|conflict| within(&conflict.path)));
                }
                projects::Outcome::Busy | projects::Outcome::Off => {}
                projects::Outcome::Missing => outcome
                    .failures
                    .push((root.clone(), "moved; open it to say where".to_owned())),
                projects::Outcome::Failed(why) => {
                    outcome.failures.push((root.clone(), why.clone()));
                }
            }
        }

        outcome
    }

    /// The quiet word the status bar shows for it: none when nothing
    /// synced; the conflicts, when any are left; else that it synced.
    #[must_use]
    pub fn word(&self) -> Option<String> {
        let conflicts = self.conflicts.len();
        let has_synced = self.synced > 0 || !self.failures.is_empty();
        let word = if conflicts > 0 {
            let noun = if conflicts == 1 {
                "conflict"
            } else {
                "conflicts"
            };
            format!("sync: {conflicts} {noun}")
        } else if !self.failures.is_empty() {
            "sync: waiting".to_owned()
        } else {
            "synced".to_owned()
        };

        has_synced.then_some(word)
    }
}

/// Syncs every project this device syncs, as this device, and says what
/// came of it for the vault at `vault`.
#[must_use]
pub fn run(vault: &Path) -> Outcome {
    let outcome = match Settings::load() {
        Ok(settings) => Outcome::of(vault, &projects::sync_all(&settings, &Device::this())),
        Err(error) => Outcome {
            failures: vec![(vault.to_path_buf(), error.to_string())],
            ..Outcome::default()
        },
    };

    outcome
}

/// When the open vault syncs: the three choices of File ▸ Sync.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// Its projects do not sync.
    Off,
    /// They sync while the app is open.
    WhileOpen,
    /// They sync as soon as anything changes, the app open or not; the
    /// background sync is this device's, so every synced project shares it.
    InBackground,
}

/// How a vault and this device sync.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Syncs {
    /// Whether every project in the vault syncs.
    pub is_vault_synced: bool,
    /// Whether this device syncs in the background.
    pub is_in_background: bool,
}

impl Syncs {
    /// How the vault at `vault` and this device sync, as the vault's
    /// projects and the login agents say.
    #[must_use]
    pub fn of(vault: &Path) -> Self {
        Self {
            is_vault_synced: projects::is_synced(vault),
            is_in_background: agent_file().is_some_and(|file| file.is_file()),
        }
    }

    /// Which of the three choices this is.
    #[must_use]
    pub fn when(self) -> When {
        match (self.is_vault_synced, self.is_in_background) {
            (false, _) => When::Off,
            (true, false) => When::WhileOpen,
            (true, true) => When::InBackground,
        }
    }
}

/// Has the vault at `vault` sync `when` says; returns how many projects it
/// holds. While Open stops the background sync, In Background starts it, and
/// Off stops it once no project on this device syncs.
///
/// # Errors
///
/// The settings, the record of synced projects, or the background sync
/// cannot be read or changed.
pub fn set_when(vault: &Path, when: When, syncs: Syncs) -> Result<usize, String> {
    let count = set_vault_synced(vault, when != When::Off)?;
    let is_idle = Settings::load()
        .and_then(|settings| projects::Synced::load(&settings))
        .is_ok_and(|synced| synced.projects.is_empty());
    let is_in_background = match when {
        When::Off => syncs.is_in_background && !is_idle,
        When::WhileOpen => false,
        When::InBackground => count > 0,
    };
    if is_in_background != syncs.is_in_background {
        set_in_background(is_in_background)?;
    }

    Ok(count)
}

/// Has every project in the vault at `vault` sync, or stop syncing;
/// returns how many.
///
/// # Errors
///
/// The settings or the record of synced projects cannot be read or saved.
pub fn set_vault_synced(vault: &Path, is_synced: bool) -> Result<usize, String> {
    let settings = Settings::load().map_err(|error| error.to_string())?;
    let roots = if is_synced {
        projects::start(&settings, &Device::this(), vault)
    } else {
        projects::stop(&settings, &Device::this(), vault)
    };

    roots
        .map(|roots| roots.len())
        .map_err(|error| error.to_string())
}

/// Has this device sync in the background, or stop, through the `pinax`
/// command beside the app, which keeps the login agent.
///
/// # Errors
///
/// The command is not beside the app, or fails, saying why.
pub fn set_in_background(is_on: bool) -> Result<(), String> {
    let command = std::env::current_exe()
        .map_err(|error| error.to_string())?
        .with_file_name("pinax");
    let output = std::process::Command::new(&command)
        .args(["sync", "--background", if is_on { "on" } else { "off" }])
        .output()
        .map_err(|error| format!("{}: {error}", command.display()))?;

    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

/// The login agent's file, which is there while this device syncs in the
/// background.
#[must_use]
pub fn agent_file() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from).map(|home| {
        home.join("Library/LaunchAgents")
            .join(format!("{AGENT_LABEL}.plist"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use pinax::history::{
        SyncReport,
        merge::{Conflict, ConflictKind},
    };

    #[test]
    fn the_three_choices_are_read_from_the_vault_and_the_device() {
        let syncs = |is_vault_synced, is_in_background| Syncs {
            is_vault_synced,
            is_in_background,
        };
        assert_eq!(syncs(false, false).when(), When::Off);
        assert_eq!(syncs(false, true).when(), When::Off);
        assert_eq!(syncs(true, false).when(), When::WhileOpen);
        assert_eq!(syncs(true, true).when(), When::InBackground);
    }

    #[test]
    fn what_a_sync_came_to_is_told_for_the_open_vault_quietly() {
        let vault = Path::new("/Writing");
        let report = SyncReport {
            written: vec!["1. One.md".to_owned()],
            ..SyncReport::default()
        };
        let left = vec![Conflict {
            path: "2. Two.md".to_owned(),
            kind: ConflictKind::Text,
            incoming: None,
            base: None,
        }];
        let synced = [
            Sync {
                root: vault.join("Book"),
                outcome: projects::Outcome::Synced(report, left),
            },
            Sync {
                root: PathBuf::from("/Elsewhere/Other"),
                outcome: projects::Outcome::Synced(
                    SyncReport {
                        written: vec!["x.md".to_owned()],
                        ..SyncReport::default()
                    },
                    Vec::new(),
                ),
            },
            Sync {
                root: vault.join("Busy"),
                outcome: projects::Outcome::Busy,
            },
        ];
        let outcome = Outcome::of(vault, &synced);
        assert_eq!(outcome.synced, 2);
        assert_eq!(outcome.written, [PathBuf::from("Book/1. One.md")]);
        assert_eq!(outcome.conflicts, [PathBuf::from("Book/2. Two.md")]);
        assert_eq!(outcome.word().as_deref(), Some("sync: 1 conflict"));

        let quiet = Outcome::of(vault, &synced[1..]);
        assert_eq!(quiet.word().as_deref(), Some("synced"));
        assert_eq!(Outcome::default().word(), None);
        let failed = Outcome::of(
            vault,
            &[Sync {
                root: vault.join("Book"),
                outcome: projects::Outcome::Failed("no".to_owned()),
            }],
        );
        assert_eq!(failed.word().as_deref(), Some("sync: waiting"));
    }
}
