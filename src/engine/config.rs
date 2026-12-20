//! The writer's configuration folder: what they choose for every project,
//! beside what each project chooses for itself. Its profiles are offered to
//! every project, a project's own of the same name coming first, its
//! lexicon counts in every note, and its fonts are found after a project's
//! own. The folder is this device's: it does not sync, so what a project
//! needs wherever it is opened belongs in the project's `.beresta/`.

use std::path::PathBuf;

use crate::project::paths::{FONTS_DIRECTORY, LEXICON_DIRECTORY, PROFILES_DIRECTORY};

/// The variable naming the configuration folder, for a test or a second
/// setup.
pub const CONFIG_VARIABLE: &str = "BERESTA_CONFIG_DIR";

/// The variable naming the state folder, for a test or a second setup.
pub const STATE_VARIABLE: &str = "BERESTA_STATE_DIR";

/// The state folder, beresta's own record of this device, which the writer
/// does not edit: as `BERESTA_STATE_DIR` says, or else the system's place for
/// an app's own files, `~/Library/Application Support/beresta` on a Mac and
/// an iPad, `$XDG_STATE_HOME/beresta` or `~/.local/state/beresta` on Linux.
#[must_use]
pub fn state_folder() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    // iPadOS's home is the app's own folder, laid out as a Mac home is.
    let system = if cfg!(any(target_os = "macos", target_os = "ios")) {
        home.map(|home| home.join("Library/Application Support/beresta"))
    } else {
        std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .or_else(|| home.map(|home| home.join(".local/state")))
            .map(|state| state.join("beresta"))
    };

    std::env::var_os(STATE_VARIABLE)
        .map(PathBuf::from)
        .or(system)
}

/// The configuration folder: as `BERESTA_CONFIG_DIR` says; or else
/// `$XDG_CONFIG_HOME/beresta`; or else `~/.config/beresta`. On iPadOS, whose
/// home is the app's own folder, it is `.config` in the app's `Documents`,
/// which the Files app shows as On My iPad › Beresta: hidden, as on the Mac,
/// so that the folder shows the writer's projects and nothing of Beresta's.
#[must_use]
pub fn folder() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let system = if cfg!(target_os = "ios") {
        home.map(|home| home.join("Documents").join(".config"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| home.map(|home| home.join(".config")))
            .map(|config| config.join("beresta"))
    };

    std::env::var_os(CONFIG_VARIABLE)
        .map(PathBuf::from)
        .or(system)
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
