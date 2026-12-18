//! Sync from the app: the projects of every vault this device syncs are
//! synced in the background, on a schedule and when asked, and what came of
//! it is kept for a quiet word in the status bar. Nothing here interrupts the
//! writer: a conflict is recorded and counted, never announced.

use std::path::{Path, PathBuf};
use std::time::Duration;

use pinax::history::vault::{self, AGENT_LABEL, Synced};
use pinax::history::{Device, Settings};

/// How long apart the app syncs, while it is open: the background sync,
/// when it runs, syncs as soon as anything changes.
pub const INTERVAL: Duration = Duration::from_secs(60);

/// What syncing the vaults came to, as the open vault sees it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// How many projects synced.
    pub synced: usize,
    /// The paths written in the open vault, from its root.
    pub written: Vec<PathBuf>,
    /// The conflicts left to settle in the open vault, as paths from its
    /// root.
    pub conflicts: Vec<PathBuf>,
    /// The projects that could not sync, with why.
    pub failures: Vec<(PathBuf, String)>,
}

impl Outcome {
    /// What the syncs of `synced` came to, for the vault at `vault`.
    #[must_use]
    pub fn of(vault: &Path, synced: &[Synced]) -> Self {
        let mut outcome = Self::default();
        for Synced { root, outcome: one } in synced {
            match one {
                vault::Outcome::Synced(report, left) => {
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
                vault::Outcome::Busy => {}
                vault::Outcome::Failed(why) => outcome.failures.push((root.clone(), why.clone())),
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

/// Syncs every vault this device syncs, as this device, and says what came
/// of it for the vault at `vault`.
#[must_use]
pub fn run(vault: &Path) -> Outcome {
    let outcome = match Settings::load() {
        Ok(settings) => Outcome::of(vault, &vault::sync_vaults(&settings, &Device::this())),
        Err(error) => Outcome {
            failures: vec![(vault.to_path_buf(), error.to_string())],
            ..Outcome::default()
        },
    };

    outcome
}

/// How a vault and this device sync.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Syncs {
    /// Whether the vault's projects sync.
    pub is_vault_synced: bool,
    /// Whether this device syncs in the background.
    pub is_in_background: bool,
}

impl Syncs {
    /// How the vault at `vault` and this device sync, as the settings and
    /// the login agents say.
    #[must_use]
    pub fn of(vault: &Path) -> Self {
        Self {
            is_vault_synced: Settings::load()
                .is_ok_and(|settings| settings.vaults.iter().any(|kept| kept == vault)),
            is_in_background: agent_file().is_some_and(|file| file.is_file()),
        }
    }
}

/// Has the vault at `vault` sync, or stop syncing.
///
/// # Errors
///
/// The settings cannot be read or saved.
pub fn set_vault_synced(vault: &Path, is_synced: bool) -> Result<(), String> {
    let mut settings = Settings::load().map_err(|error| error.to_string())?;
    settings.vaults.retain(|kept| kept != vault);
    if is_synced {
        settings.vaults.push(vault.to_path_buf());
    }

    settings.save().map_err(|error| error.to_string())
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
    fn what_a_sync_came_to_is_told_for_the_open_vault_quietly() {
        let vault = Path::new("/Notebook");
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
            Synced {
                root: vault.join("Book"),
                outcome: vault::Outcome::Synced(report, left),
            },
            Synced {
                root: PathBuf::from("/Elsewhere/Other"),
                outcome: vault::Outcome::Synced(
                    SyncReport {
                        written: vec!["x.md".to_owned()],
                        ..SyncReport::default()
                    },
                    Vec::new(),
                ),
            },
            Synced {
                root: vault.join("Busy"),
                outcome: vault::Outcome::Busy,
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
            &[Synced {
                root: vault.join("Book"),
                outcome: vault::Outcome::Failed("no".to_owned()),
            }],
        );
        assert_eq!(failed.word().as_deref(), Some("sync: waiting"));
    }
}
