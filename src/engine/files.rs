//! Every file and folder beresta keeps, named in one place, by where it lives, and the one way
//! each is written: whole and at once, so no reader, another editor, a sync, or the command
//! line, ever sees half of one.
//!
//! A name used anywhere else in the code is a name from here. Each is written once and read
//! wherever it is needed, so a file's name, and the knowledge of where it lives, never drifts
//! between the engine, the app, the iPad, and the command line.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// A file that could not be read or written, and why.
#[derive(Debug, thiserror::Error)]
#[error("{path}: {source}")]
pub struct FileError {
    /// The file.
    pub path: PathBuf,
    /// Why.
    pub source: std::io::Error,
}

impl FileError {
    /// The failure `source` of the file at `path`.
    #[must_use]
    pub fn new(path: &Path, source: std::io::Error) -> Self {
        Self {
            path: path.to_path_buf(),
            source,
        }
    }
}

// ============================================================================
// In a project's anchor, `.beresta/`
// ============================================================================

/// The directory that marks a project's root and holds its profiles.
pub const PROJECT_DIRECTORY: &str = ".beresta";

/// The file in `.beresta/` that names the project, the same on every device it syncs to, so it
/// is known however its folder is named or moved.
pub const PROJECT_FILE: &str = "project.toml";

/// The project's id file, as a path from the project's root, the way a revision names it.
pub const PROJECT_PATH: &str = ".beresta/project.toml";

/// The file in `.beresta/` of the project's own sync rules: what is left out of the sync, what
/// is kept, and how large a file may be to sync unasked.
pub const SYNC_RULES_FILE: &str = "sync.toml";

/// The file in `.beresta/` that makes a folder a library, a catalog of works to read and cite,
/// rather than a project, and holds its settings.
pub const LIBRARY_FILE: &str = "library.toml";

/// The directory of profiles, `<name>.toml` each, in folders of their own if the writer likes:
/// in `.beresta/` for the project's, and in the configuration folder for every project's.
pub const PROFILES_DIRECTORY: &str = "profiles";

/// The directory of the lexicon, words taken as spelled rightly, every `.txt` file in it
/// counting: in `.beresta/` for the project's, shared with it and never compiled, and in the
/// configuration folder for every project's.
pub const LEXICON_DIRECTORY: &str = "lexicon";

/// The file of the lexicon a word learned from a right click goes into.
pub const LEARNED_FILE: &str = "learned.txt";

/// The lexicon's file before the lexicon was a folder, read when there is no folder.
pub const OLD_LEXICON_FILE: &str = "lexicon.txt";

/// The directory of fonts, every font file in it found before the fonts further out: in
/// `.beresta/` for the project's, shared with it so that it is set the same way wherever it is
/// opened, and in the configuration folder for every project's on this device.
pub const FONTS_DIRECTORY: &str = "fonts";

/// The directory in `.beresta/` of the project's history, the device's own.
pub const HISTORY_DIRECTORY: &str = "history";

/// The lock in `.beresta/` a sync of the project holds, so two never run at once.
pub const HISTORY_LOCK_FILE: &str = "history/lock";

/// The file in the history of where the project last lived on this device.
pub const HOME_FILE: &str = "home.toml";

/// The file in the history of what has been left in storage.
pub const SENT_FILE: &str = "sent";

/// This device's log as it was last left in storage.
pub const LOGGED_FILE: &str = "logged";

/// The file in the history of the conflicts left to settle.
pub const CONFLICTS_FILE: &str = "conflicts";

/// What an earlier store kept of its device and its settings, read once and removed.
pub const FORMER_FILES: [&str; 2] = ["device.toml", "settings.toml"];

// ============================================================================
// At a project's root, and beside its notes
// ============================================================================

/// The file, at the project root, that says what the document is.
pub const DOCUMENT_FILE: &str = "+document.toml";

/// A document's references, kept with it, when its `+document.toml` names no other file.
pub const REFERENCES_FILE: &str = "+references.toml";

/// The scratch folder beside a note where another editor's version is kept when its change
/// and the app's touched the same lines.
pub const OUTSIDE_FOLDER: &str = "_outside";

// ============================================================================
// At a library's root
// ============================================================================

/// The library's catalog of works.
pub const CATALOG_FILE: &str = "+library.toml";

/// The words a library's catalog may use for areas, kinds, and tags.
pub const VOCABULARY_FILE: &str = "+vocabulary.toml";

/// The library's groups of works.
pub const GROUPS_FILE: &str = "+groups.toml";

// ============================================================================
// In the configuration folder
// ============================================================================

/// The device's sync settings: the folder projects sync through and where they arrive.
pub const DEVICE_SYNC_FILE: &str = "sync.toml";

/// The folder of the writer's own themes.
pub const THEMES_FOLDER: &str = "themes";

/// The folder of the writer's defaults for new projects.
pub const DEFAULTS_FOLDER: &str = "defaults";

// ============================================================================
// In the state folder
// ============================================================================

/// The record of the projects this device syncs and where each was last seen.
pub const RECORD_FILE: &str = "projects.toml";

/// The lock the record is changed under, so its writers never write over one another.
pub const RECORD_LOCK_FILE: &str = "projects.lock";

/// The app's remembered state: the vault, the note, the window, the appearance.
pub const STATE_FILE: &str = "state.toml";

/// This machine's name and id, as the sync tells devices apart.
pub const MACHINE_FILE: &str = "machine.toml";

/// The device's log of what went wrong.
pub const LOG_FILE: &str = "log.txt";

// ============================================================================
// In the home folder, on a Mac
// ============================================================================

/// The folder of login agents, the background sync's among them.
pub const LAUNCH_AGENTS_FOLDER: &str = "Library/LaunchAgents";

/// The folder the background sync writes its log in.
pub const AGENT_LOGS_FOLDER: &str = "Library/Logs/beresta";

/// The background sync's log, in its folder.
pub const AGENT_LOG_FILE: &str = "sync.log";

// ============================================================================
// Writing and reading
// ============================================================================

/// A hidden file beside `path` for writing it whole before it is moved into place, its name
/// unique to this process and this call, so two writers in one process, a note saving while a
/// sync writes, never share one.
#[must_use]
pub fn temporary_beside(path: &Path) -> PathBuf {
    static WRITTEN: AtomicU64 = AtomicU64::new(0);
    let n = WRITTEN.fetch_add(1, Ordering::Relaxed);
    let name = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());

    path.with_file_name(format!(".{name}.beresta-{}-{n}", std::process::id()))
}

/// Writes `bytes` to `path` so that a reader sees the old file or the new, never part of one:
/// into a hidden file beside it, then renamed over it.
///
/// # Errors
///
/// The directory cannot be made, or the file written or renamed.
pub fn write_atomically(path: &Path, bytes: &[u8]) -> Result<(), FileError> {
    let directory = path.parent().unwrap_or(Path::new("."));
    let temporary = temporary_beside(path);
    let written = fs::create_dir_all(directory)
        .and_then(|()| {
            let mut file = fs::File::create(&temporary)?;
            file.write_all(bytes)?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&temporary, path));
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }

    written.map_err(|source| FileError::new(path, source))
}

/// The bytes of `file`, or none when it is not there; a file there that cannot be read is an
/// error, never taken for an empty one.
///
/// # Errors
///
/// The file is there and cannot be read.
pub fn read_if_there(file: &Path) -> Result<Option<Vec<u8>>, FileError> {
    match fs::read(file) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(FileError::new(file, source)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_project_path_is_the_anchor_and_the_file() {
        assert_eq!(
            Path::new(PROJECT_PATH),
            Path::new(PROJECT_DIRECTORY).join(PROJECT_FILE)
        );
        assert_eq!(
            Path::new(HISTORY_LOCK_FILE).parent(),
            Some(Path::new(HISTORY_DIRECTORY))
        );
    }

    #[test]
    fn writes_at_once_to_one_file_each_land_whole() {
        let directory = tempfile::tempdir().expect("a temporary directory");
        let path = directory.path().join("Note.md");
        let writers: Vec<_> = (0..4)
            .map(|writer| {
                let path = path.clone();
                std::thread::spawn(move || {
                    let text = format!("writer {writer}\n").repeat(500);
                    for _ in 0..25 {
                        write_atomically(&path, text.as_bytes()).expect("written whole");
                    }
                })
            })
            .collect();
        for writer in writers {
            writer.join().expect("the writer finishes");
        }
        let text = fs::read_to_string(&path).expect("read");
        assert_eq!(
            text.lines().collect::<std::collections::HashSet<_>>().len(),
            1
        );
        let left: Vec<_> = fs::read_dir(directory.path()).expect("listed").collect();
        assert_eq!(left.len(), 1, "no temporary file is left behind");
    }

    // Unix permissions and links; Windows has its own.
    #[cfg(unix)]
    #[test]
    fn a_file_that_cannot_be_read_is_an_error_not_an_empty_file() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().expect("a temporary directory");
        let file = folder.path().join("Note.md");
        assert!(read_if_there(&file).expect("absence is no error").is_none());
        fs::write(&file, "Words.").expect("written");
        assert_eq!(
            read_if_there(&file).expect("read").as_deref(),
            Some(&b"Words."[..])
        );
        fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).expect("locked");
        assert!(read_if_there(&file).is_err(), "unreadable is not empty");
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).expect("unlocked");
    }
}
