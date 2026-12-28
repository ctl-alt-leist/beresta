//! The app's preferences on this device, `app.toml` in the configuration
//! folder, kept apart from what the app remembers by itself: a writer sets
//! them, from a menu or with an editor.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::workspace::Desk;

/// The view a note opens in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OpeningView {
    /// Its pages, read as they print, where a stray key types nothing.
    #[default]
    Pages,
    /// The editor.
    Editor,
}

impl OpeningView {
    /// The desk it shows.
    #[must_use]
    pub fn desk(self) -> Desk {
        match self {
            Self::Pages => Desk::Pages,
            Self::Editor => Desk::Editor,
        }
    }

    /// The opening view showing `desk`, if a note can open in it.
    #[must_use]
    pub fn of(desk: Desk) -> Option<Self> {
        match desk {
            Desk::Pages => Some(Self::Pages),
            Desk::Editor => Some(Self::Editor),
            Desk::Reader | Desk::Library => None,
        }
    }

    /// What the writer calls it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Pages => "Pages",
            Self::Editor => "Editor",
        }
    }
}

/// The app's preferences.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    /// The view a note opens in, at launch and when chosen.
    pub opening_view: OpeningView,
}

impl Preferences {
    /// Where they are kept on this device.
    #[must_use]
    pub fn file() -> Option<PathBuf> {
        beresta::config::folder().map(|folder| folder.join(beresta::files::APP_FILE))
    }

    /// The preferences in `file`, or the defaults where there is none or it
    /// cannot be read.
    #[must_use]
    pub fn load(file: Option<&Path>) -> Self {
        let read = file
            .and_then(|file| std::fs::read_to_string(file).ok())
            .and_then(|text| toml::from_str(&text).ok());

        read.unwrap_or_default()
    }

    /// Writes them to `file`.
    ///
    /// # Errors
    ///
    /// The file cannot be written.
    pub fn save(&self, file: &Path) -> Result<(), String> {
        let text = toml::to_string(self).map_err(|error| error.to_string())?;
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
        }

        std::fs::write(file, text).map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_are_read_as_written_and_default_to_the_pages() {
        let folder = tempfile::tempdir().expect("a folder");
        let file = folder.path().join("app.toml");
        assert_eq!(
            Preferences::load(Some(&file)).opening_view,
            OpeningView::Pages
        );
        let editing = Preferences {
            opening_view: OpeningView::Editor,
        };
        editing.save(&file).expect("saved");
        assert_eq!(
            std::fs::read_to_string(&file).expect("read"),
            "opening_view = \"editor\"\n"
        );
        assert_eq!(Preferences::load(Some(&file)), editing);
    }
}
