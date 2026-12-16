//! The errors that stop a project from being read.

use std::path::PathBuf;

/// A failure to read a project.
#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    /// No `.pinax/` directory was found above the path.
    #[error("{0} is not inside a pinax project: no .pinax/ directory above it")]
    NotInProject(PathBuf),

    /// A file or directory could not be read.
    #[error("could not read {path}: {source}")]
    Read {
        /// The path that failed.
        path: PathBuf,
        /// Why it failed.
        source: std::io::Error,
    },

    /// A configuration file is not valid TOML, or not of the shape expected.
    #[error("{origin}: {source}")]
    Toml {
        /// The file, as the writer knows it.
        origin: String,
        /// What is wrong with it.
        source: Box<toml::de::Error>,
    },

    /// A profile named by `--as` or by `+document.toml` does not exist.
    #[error("no profile named {name}: {path} does not exist")]
    ProfileNotFound {
        /// The profile's name.
        name: String,
        /// Where it was looked for.
        path: PathBuf,
    },

    /// A profile extends a built-in preset that does not exist.
    #[error("{origin}: no built-in preset named {name}")]
    PresetNotFound {
        /// The profile that names the preset.
        origin: String,
        /// The preset's name, with its prefix.
        name: String,
    },

    /// A profile's `extends` is neither a string nor a list of strings.
    #[error("{0}: extends must be a path, a preset, or a list of them")]
    InvalidExtends(String),

    /// Profiles extend one another in a cycle.
    #[error("profiles extend one another in a cycle: {0}")]
    ExtendsCycle(String),
}
