//! Who the history belongs to: a project, named once and the same on every
//! device it syncs to, however its folder is named or moved; and a device,
//! named by the machine it is, so a copied folder or a migrated disk never
//! makes two machines one.

use crate::files::{PROJECT_DIRECTORY, PROJECT_FILE};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::files::write_atomically;
use crate::history::HistoryError;

/// The variable naming this device, for a test or a second setup on one
/// machine: its id is made from the name, and it is shown by it.
pub const DEVICE_VARIABLE: &str = "BERESTA_DEVICE";

/// The letters of an id: digits and lowercase letters, without the `i`,
/// `l`, `o`, and `u` that read as other characters.
const ALPHABET: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";

/// An id, eight letters in two groups, `7k2m-9xqd`: short enough to read
/// aloud, and with forty bits, enough that a writer's projects and devices
/// never share one.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Id(String);

impl Id {
    /// The id made from `seed`, the same each time.
    #[must_use]
    pub fn of(seed: &[u8]) -> Self {
        let hash = blake3::hash(seed);
        let bits = hash
            .as_bytes()
            .iter()
            .take(5)
            .fold(0_u64, |bits, byte| (bits << 8) | u64::from(*byte));
        let letters: String = (0..8)
            .rev()
            .map(|place| {
                char::from(ALPHABET[usize::try_from((bits >> (5 * place)) & 31).unwrap_or(0)])
            })
            .collect();

        Self(format!("{}-{}", &letters[..4], &letters[4..]))
    }

    /// A new id, unlike any made before.
    #[must_use]
    pub fn fresh() -> Self {
        static MADE: AtomicU64 = AtomicU64::new(0);
        let seed = format!(
            "{:?} {} {} {:p}",
            SystemTime::now(),
            std::process::id(),
            MADE.fetch_add(1, Ordering::Relaxed),
            &MADE,
        );

        Self::of(seed.as_bytes())
    }

    /// The id as written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Id {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

// ============================================================================
// Devices
// ============================================================================

/// A device, as the history knows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    /// Its id, which names its log.
    pub id: String,
    /// The name it is shown by.
    pub name: String,
}

impl Device {
    /// This device: named by `BERESTA_DEVICE` when it is set, and otherwise by
    /// the machine, its id made from the machine's own identifier, which a
    /// copied folder or a disk moved to a new machine does not carry.
    #[must_use]
    pub fn this() -> Self {
        static THIS: OnceLock<Device> = OnceLock::new();
        let device = match std::env::var(DEVICE_VARIABLE) {
            Ok(name) if !name.is_empty() => Self {
                id: Id::of(format!("beresta device {name}").as_bytes()).to_string(),
                name,
            },
            _ => THIS
                .get_or_init(|| Self {
                    id: Id::of(format!("beresta device {}", machine()).as_bytes()).to_string(),
                    name: machine_name(),
                })
                .clone(),
        };

        device
    }
}

/// The machine's own identifier: the Mac's hardware UUID, Linux's machine
/// id, or failing those an id made once and kept in the state folder.
fn machine() -> String {
    let found = if cfg!(target_os = "macos") {
        command("ioreg", &["-rd1", "-c", "IOPlatformExpertDevice"]).and_then(|listing| {
            listing
                .lines()
                .find(|line| line.contains("IOPlatformUUID"))
                .and_then(|line| line.rsplit('"').nth(1))
                .map(str::to_owned)
        })
    } else {
        fs::read_to_string("/etc/machine-id")
            .ok()
            .map(|id| id.trim().to_owned())
    };

    found
        .filter(|id| !id.is_empty())
        .unwrap_or_else(kept_machine_id)
}

/// An identifier made once for a machine that offers none, kept in the
/// state folder, which is the machine's own.
fn kept_machine_id() -> String {
    #[derive(Serialize, Deserialize)]
    struct Kept {
        machine: String,
    }
    let path = crate::config::state_folder().map(|folder| folder.join(crate::files::MACHINE_FILE));
    let kept = path
        .as_ref()
        .and_then(|path| fs::read_to_string(path).ok())
        .and_then(|text| toml::from_str::<Kept>(&text).ok());

    kept.map_or_else(
        || {
            let machine = Id::fresh().to_string();
            if let (Some(path), Ok(text)) = (
                &path,
                toml::to_string(&Kept {
                    machine: machine.clone(),
                }),
            ) {
                // Unkept, the id is made again next time: a new device, not a
                // wrong one.
                let _ = write_atomically(path, text.as_bytes());
            }
            machine
        },
        |kept| kept.machine,
    )
}

/// The name the machine is shown by: the Mac's computer name, or else its
/// host name.
fn machine_name() -> String {
    // An iPad runs no commands, and iPadOS tells an app only that it is an
    // iPad.
    let computer = if cfg!(target_os = "macos") {
        command("scutil", &["--get", "ComputerName"])
    } else if cfg!(target_os = "ios") {
        Some("iPad".to_owned())
    } else {
        None
    };

    computer
        .or_else(|| command("hostname", &["-s"]))
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty() && !name.contains('\n'))
        .unwrap_or_else(|| "this device".to_owned())
}

/// What a command prints, when it runs and succeeds.
fn command(program: &str, arguments: &[&str]) -> Option<String> {
    std::process::Command::new(program)
        .args(arguments)
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok())
}

// ============================================================================
// Projects
// ============================================================================

/// What `.beresta/project.toml` holds: the project's id, and whether it syncs,
/// which it does only when the writer has said so.
#[derive(Default, Serialize, Deserialize)]
struct ProjectFile {
    id: String,
    #[serde(default)]
    sync: bool,
}

/// The project's file, none when there is none; a file there that cannot be read or is not
/// such a file is an error, so nothing takes a damaged file for a missing one and gives the
/// project a new id, which would part it from its own history.
fn read_project_file(root: &Path) -> Result<Option<ProjectFile>, HistoryError> {
    let path = project_file(root);
    let text = match fs::read_to_string(&path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(HistoryError::io(&path, source)),
    }?;

    text.map(|text| {
        toml::from_str::<ProjectFile>(&text)
            .map_err(|error| HistoryError::Corrupt(format!("{}: {error}", path.display())))
    })
    .transpose()
}

fn write_project_file(root: &Path, file: &ProjectFile) -> Result<(), HistoryError> {
    let text = toml::to_string(file).map_err(|error| HistoryError::Settings(error.to_string()))?;

    write_atomically(&project_file(root), text.as_bytes()).map_err(HistoryError::from)
}

fn project_file(root: &Path) -> PathBuf {
    root.join(PROJECT_DIRECTORY).join(PROJECT_FILE)
}

/// The id of the project at `root`, if it has been given one.
#[must_use]
pub fn project_id(root: &Path) -> Option<String> {
    read_project_file(root).ok().flatten().map(|file| file.id)
}

/// Whether the project at `root` syncs, as its `.beresta/project.toml` says;
/// a project syncs only once the writer has chosen it.
#[must_use]
pub fn project_syncs(root: &Path) -> bool {
    read_project_file(root)
        .ok()
        .flatten()
        .is_some_and(|file| file.sync)
}

/// Whether `text`, the bytes of a `.beresta/project.toml`, says the project
/// syncs; none when it is not such a file.
#[must_use]
pub fn says_syncs(text: &str) -> Option<bool> {
    toml::from_str::<ProjectFile>(text)
        .ok()
        .map(|file| file.sync)
}

/// Has the project at `root` sync, or not, keeping its id.
///
/// # Errors
///
/// The project's file cannot be read or written.
pub fn set_project_syncs(root: &Path, is_synced: bool) -> Result<(), HistoryError> {
    let file = ProjectFile {
        sync: is_synced,
        ..read_project_file(root)?.unwrap_or_default()
    };

    write_project_file(root, &file)
}

/// The id of the project at `root`, given it now if it has none.
///
/// # Errors
///
/// The project's file cannot be read, is damaged, or cannot be written.
pub fn project_id_or_new(root: &Path) -> Result<String, HistoryError> {
    match read_project_file(root)? {
        Some(file) => Ok(file.id),
        None => set_project_id(root, &Id::fresh().to_string(), false),
    }
}

/// Gives the project at `root` the id `id`, and returns it; whether it
/// syncs is `is_synced`.
///
/// # Errors
///
/// The project's file cannot be written.
pub fn set_project_id(root: &Path, id: &str, is_synced: bool) -> Result<String, HistoryError> {
    let file = ProjectFile {
        id: id.to_owned(),
        sync: is_synced,
    };
    write_project_file(root, &file)?;

    Ok(file.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_is_eight_plain_letters_in_two_groups_the_same_for_the_same_seed() {
        let id = Id::of(b"a seed");
        assert_eq!(id, Id::of(b"a seed"));
        assert_ne!(id, Id::of(b"another seed"));
        let text = id.to_string();
        assert_eq!(text.len(), 9);
        assert_eq!(&text[4..5], "-");
        assert!(
            text.chars()
                .filter(|letter| *letter != '-')
                .all(|letter| { ALPHABET.contains(&u8::try_from(letter).unwrap_or(0)) })
        );
        // All forty bits count: ids made from many seeds are all different.
        let made: std::collections::HashSet<Id> =
            (0..2000).map(|n: u32| Id::of(&n.to_le_bytes())).collect();
        assert_eq!(made.len(), 2000);
        assert_ne!(Id::fresh(), Id::fresh());
    }

    #[test]
    fn a_damaged_project_file_keeps_its_project_from_a_new_id() {
        let root = tempfile::tempdir().expect("a temporary directory");
        set_project_id(root.path(), "book-0000", true).expect("named");
        fs::write(project_file(root.path()), "id = \"book-0000\n sync = ").expect("damaged");
        assert!(
            project_id_or_new(root.path()).is_err(),
            "no new id over a damaged file"
        );
        assert!(
            set_project_syncs(root.path(), false).is_err(),
            "nor a blank one"
        );
        let text = fs::read_to_string(project_file(root.path())).expect("read");
        assert!(
            text.contains("book-0000"),
            "the file is left for the writer to mend"
        );
        assert_eq!(project_id(root.path()), None);
    }

    #[test]
    fn a_project_is_given_an_id_once() {
        let root = tempfile::tempdir().expect("a folder");
        fs::create_dir_all(root.path().join(".beresta")).expect("a project");
        assert_eq!(project_id(root.path()), None);
        let id = project_id_or_new(root.path()).expect("given");
        assert_eq!(project_id_or_new(root.path()).expect("kept"), id);
        assert_eq!(project_id(root.path()), Some(id.clone()));

        assert!(
            !project_syncs(root.path()),
            "a project syncs only when chosen"
        );
        set_project_syncs(root.path(), true).expect("set");
        assert!(project_syncs(root.path()));
        assert_eq!(project_id(root.path()), Some(id.clone()));
        set_project_syncs(root.path(), false).expect("set");
        assert!(!project_syncs(root.path()));
        assert_eq!(project_id(root.path()), Some(id));
    }
}
