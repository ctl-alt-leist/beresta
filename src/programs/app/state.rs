//! What the app remembers between launches: the vault it last had open and,
//! for each vault, the note last open in it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The environment variable that moves the state elsewhere, for tests and
/// for running a second copy beside the installed one.
pub const STATE_VARIABLE: &str = "PINAX_STATE_DIR";

/// What is remembered.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Remembered {
    /// The vault last open.
    pub vault: Option<PathBuf>,
    /// The zoom step last chosen.
    #[serde(default)]
    pub zoom_step: Option<usize>,
    /// Whether misspelled words are marked, once chosen.
    #[serde(default)]
    pub spelling: Option<bool>,
    /// The note last open in each vault, keyed by the vault's folder.
    #[serde(default)]
    pub notes: BTreeMap<PathBuf, PathBuf>,
}

impl Remembered {
    /// What is remembered in `folder`, or nothing when it holds nothing
    /// that can be read.
    #[must_use]
    pub fn load(folder: &Path) -> Self {
        std::fs::read_to_string(folder.join("state.toml"))
            .ok()
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Writes what is remembered into `folder`. A failure is not the
    /// writer's concern: the app opens on the welcome screen next time.
    pub fn save(&self, folder: &Path) {
        let written = std::fs::create_dir_all(folder)
            .ok()
            .and_then(|()| toml::to_string(self).ok())
            .map(|text| {
                pinax::history::store::write_atomically(&folder.join("state.toml"), text.as_bytes())
            });
        drop(written);
    }

    /// The note last open in `vault`, if it is still there.
    #[must_use]
    pub fn note_in(&self, vault: &Path) -> Option<PathBuf> {
        self.notes.get(vault).filter(|note| note.is_file()).cloned()
    }
}

/// The file of the writer's own words for spelling, one to a line, in the
/// configuration `folder` or, before they were kept there, the state's.
#[must_use]
pub fn learned_words(folder: &Path) -> PathBuf {
    folder.join("words.txt")
}

/// The variable naming the configuration folder, for a test or a second
/// setup; without it the folder is `$XDG_CONFIG_HOME/pinax`, or
/// `~/.config/pinax`, on every system.
pub const CONFIG_VARIABLE: &str = "PINAX_CONFIG_DIR";

/// The writer's configuration folder, which holds what they choose for
/// every project: their own words for spelling among it.
#[must_use]
pub fn config_folder() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let system = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| home.map(|home| home.join(".config")))
        .map(|config| config.join("pinax"));

    std::env::var_os(CONFIG_VARIABLE)
        .map(PathBuf::from)
        .or(system)
}

/// Where the state is kept: as the environment says, or else the system's
/// place for an app's own files.
#[must_use]
pub fn folder() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let system = if cfg!(target_os = "macos") {
        home.map(|home| home.join("Library/Application Support/pinax"))
    } else {
        std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .or_else(|| home.map(|home| home.join(".local/state")))
            .map(|state| state.join("pinax"))
    };

    std::env::var_os(STATE_VARIABLE)
        .map(PathBuf::from)
        .or(system)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_saved_is_loaded_again() {
        let folder = tempfile::tempdir().expect("a temporary directory");
        let note = folder.path().join("Note.md");
        std::fs::write(&note, "x").expect("the note is written");
        let mut remembered = Remembered {
            vault: Some(folder.path().to_owned()),
            ..Remembered::default()
        };
        remembered
            .notes
            .insert(folder.path().to_owned(), note.clone());
        let state = folder.path().join("state");
        remembered.save(&state);
        let loaded = Remembered::load(&state);
        assert_eq!(loaded, remembered);
        assert_eq!(loaded.note_in(folder.path()), Some(note.clone()));
        std::fs::remove_file(&note).expect("the note is removed");
        assert_eq!(loaded.note_in(folder.path()), None);
    }

    #[test]
    fn nothing_saved_is_nothing_remembered() {
        let folder = tempfile::tempdir().expect("a temporary directory");
        assert_eq!(Remembered::load(folder.path()), Remembered::default());
        std::fs::write(folder.path().join("state.toml"), "not = [toml").expect("written");
        assert_eq!(Remembered::load(folder.path()), Remembered::default());
    }
}
