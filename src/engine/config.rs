//! The writer's configuration folder: what they choose for every project,
//! beside what each project chooses for itself. Its profiles are offered to
//! every project, a project's own of the same name coming first, its
//! lexicon counts in every note, and its fonts are found after a project's
//! own. The folder is this device's: it does not sync, so what a project
//! needs wherever it is opened belongs in the project's `.beresta/`.

use crate::files::{FONTS_DIRECTORY, LEXICON_DIRECTORY, PROFILES_DIRECTORY};
use std::path::PathBuf;

/// The variable naming the configuration folder, for a test or a second
/// setup.
pub const CONFIG_VARIABLE: &str = "BERESTA_CONFIG_DIR";

/// The variable naming the state folder, for a test or a second setup.
pub const STATE_VARIABLE: &str = "BERESTA_STATE_DIR";

/// The state folder, beresta's own record of this device, which the writer
/// does not edit: as `BERESTA_STATE_DIR` says, or else the system's place for
/// an app's own files, as [`crate::platform::System::state_in`] gives it.
#[must_use]
pub fn state_folder() -> Option<PathBuf> {
    std::env::var_os(STATE_VARIABLE)
        .map(PathBuf::from)
        .or_else(crate::platform::state_folder)
}

/// The configuration folder: as `BERESTA_CONFIG_DIR` says, or else the
/// system's place for it, as [`crate::platform::System::configuration_in`]
/// gives it.
#[must_use]
pub fn folder() -> Option<PathBuf> {
    std::env::var_os(CONFIG_VARIABLE)
        .map(PathBuf::from)
        .or_else(crate::platform::configuration_folder)
}

/// The folder of the profiles offered to every project.
#[must_use]
pub fn profiles() -> Option<PathBuf> {
    folder().map(|folder| folder.join(PROFILES_DIRECTORY))
}

/// The folder of the writer's lexicon, for every project.
#[must_use]
pub fn lexicon() -> Option<PathBuf> {
    folder().map(|folder| folder.join(LEXICON_DIRECTORY))
}

/// The folder of the fonts every project on this device may use.
#[must_use]
pub fn fonts() -> Option<PathBuf> {
    folder().map(|folder| folder.join(FONTS_DIRECTORY))
}
