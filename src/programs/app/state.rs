//! What the app remembers between launches: the vault it last had open,
//! for each vault the note last open in it, and the projects last worked in.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The environment variable that moves the state elsewhere, for tests and
/// for running a second copy beside the installed one.
pub const STATE_VARIABLE: &str = beresta::config::STATE_VARIABLE;

/// What is remembered.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Remembered {
    /// The vault last open.
    pub vault: Option<PathBuf>,
    /// The zoom step last chosen.
    #[serde(default)]
    pub zoom_step: Option<usize>,
    /// Whether misspelled words are marked, once chosen.
    #[serde(default)]
    pub spelling: Option<bool>,
    /// The theme in force, by name, once chosen.
    #[serde(default)]
    pub theme: Option<String>,
    /// Where along the appearance slider the window rests, from 0, dark,
    /// to 1, light, once chosen.
    #[serde(default)]
    pub appearance: Option<f64>,
    /// The note last open in each vault, keyed by the vault's folder.
    #[serde(default)]
    pub notes: BTreeMap<PathBuf, PathBuf>,
    /// The projects last worked in, the latest first, at most
    /// [`RECENT`] of them.
    #[serde(default)]
    pub recent: Vec<Recent>,
}

/// How many projects are remembered as recent.
pub const RECENT: usize = 5;

/// A project worked in lately: where it is, the vault it was open in, and
/// the note last open in it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recent {
    /// The project's folder, or the vault's when the note was in none.
    pub project: PathBuf,
    /// The vault it was open in.
    pub vault: PathBuf,
    /// The note last open in it.
    pub note: PathBuf,
}

impl Recent {
    /// The name it goes by: its folder's.
    #[must_use]
    pub fn name(&self) -> String {
        self.project.file_name().map_or_else(
            || self.project.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        )
    }

    /// The vault to open it in, and the note to open there: the vault it
    /// was open in when that still holds it, or else the project itself;
    /// the note when it is still there. None when the project is gone.
    #[must_use]
    pub fn reopened(&self) -> Option<(PathBuf, Option<PathBuf>)> {
        let vault = if self.vault.is_dir() && self.project.starts_with(&self.vault) {
            self.vault.clone()
        } else {
            self.project.clone()
        };
        let note = Some(self.note.clone()).filter(|note| note.is_file());

        self.project.is_dir().then_some((vault, note))
    }
}

impl Remembered {
    /// What is remembered in `folder`, or nothing when it holds nothing
    /// that can be read; a recent project no longer there is forgotten.
    #[must_use]
    pub fn load(folder: &Path) -> Self {
        let mut remembered: Self = std::fs::read_to_string(folder.join(beresta::files::STATE_FILE))
            .ok()
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default();
        remembered.recent.retain(|recent| recent.project.is_dir());

        remembered
    }

    /// Writes what is remembered into `folder`. A failure is not the
    /// writer's concern: the app opens on the welcome screen next time.
    pub fn save(&self, folder: &Path) {
        let written = std::fs::create_dir_all(folder)
            .ok()
            .and_then(|()| toml::to_string(self).ok())
            .map(|text| {
                beresta::files::write_atomically(
                    &folder.join(beresta::files::STATE_FILE),
                    text.as_bytes(),
                )
            });
        drop(written);
    }

    /// Puts the project of `note`, open in `vault`, first among the recent
    /// ones, with `note` its last; nothing changes when it is first already
    /// with that note, so it costs nothing to say again.
    pub fn worked_in(&mut self, vault: &Path, note: &Path) {
        let is_first = self
            .recent
            .first()
            .is_some_and(|recent| recent.note == note && recent.vault == vault);
        if !is_first {
            let project = beresta::project::find_root(note)
                .ok()
                .filter(|root| root.starts_with(vault) || vault.starts_with(root))
                .unwrap_or_else(|| vault.to_owned());
            self.recent.retain(|recent| recent.project != project);
            self.recent.insert(
                0,
                Recent {
                    project,
                    vault: vault.to_owned(),
                    note: note.to_owned(),
                },
            );
            self.recent.truncate(RECENT);
        }
    }

    /// The note last open in `vault`, if it is still there.
    #[must_use]
    pub fn note_in(&self, vault: &Path) -> Option<PathBuf> {
        self.notes.get(vault).filter(|note| note.is_file()).cloned()
    }
}

/// Where the words the writer learned were kept before the lexicon held
/// them: `words.txt` in the state's or the configuration's `folder`.
#[must_use]
pub fn old_words(folder: &Path) -> PathBuf {
    folder.join("words.txt")
}

/// Where the writer's lexicon was kept before it was a folder:
/// `lexicon.txt` in the configuration `folder`.
#[must_use]
pub fn old_lexicon(folder: &Path) -> PathBuf {
    folder.join("lexicon.txt")
}

/// Where the state is kept: the engine's state folder.
#[must_use]
pub fn folder() -> Option<PathBuf> {
    beresta::config::state_folder()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_projects_worked_in_are_kept_latest_first_and_reopen_where_they_were() {
        let vault = tempfile::tempdir().expect("a folder");
        let note_in = |project: &str| {
            let folder = vault.path().join(project);
            std::fs::create_dir_all(folder.join(".beresta")).expect("made");
            let note = folder.join("1. One.md");
            std::fs::write(&note, "x").expect("written");
            note
        };
        let mut remembered = Remembered::default();
        let names = ["A", "B", "C", "D", "E", "F"];
        for name in names {
            remembered.worked_in(vault.path(), &note_in(name));
        }
        let shown: Vec<String> = remembered.recent.iter().map(Recent::name).collect();
        assert_eq!(shown, ["F", "E", "D", "C", "B"]);
        remembered.worked_in(vault.path(), &note_in("D"));
        let shown: Vec<String> = remembered.recent.iter().map(Recent::name).collect();
        assert_eq!(shown, ["D", "F", "E", "C", "B"]);
        assert_eq!(
            remembered.recent[0].reopened(),
            Some((vault.path().to_owned(), Some(note_in("D"))))
        );

        let loose = vault.path().join("Loose.md");
        std::fs::write(&loose, "x").expect("written");
        remembered.worked_in(vault.path(), &loose);
        assert_eq!(remembered.recent[0].project, vault.path());
        std::fs::remove_dir_all(vault.path().join("D")).expect("removed");
        assert_eq!(remembered.recent[1].reopened(), None);
    }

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
