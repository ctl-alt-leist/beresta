//! The errors that stop a project from being read.

use std::path::PathBuf;

/// A failure to read a project.
#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    /// No `.beresta/` directory was found above the path.
    #[error("{0} is not inside a beresta project: no .beresta/ directory above it")]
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

    /// A project cannot be called this: the name is empty, is a path, or is
    /// hidden, scratch, or auxiliary.
    #[error("“{0}” cannot name a project")]
    Unnamable(String),

    /// A file of the name a project was to have is there already.
    #[error("“{0}” is there already")]
    Taken(String),

    /// A configuration file being changed is not valid TOML.
    #[error("{origin}: {source}")]
    Unchangeable {
        /// The file, as the writer knows it.
        origin: String,
        /// What is wrong with it.
        source: Box<crate::toml_edits::TomlError>,
    },

    /// A file could not be read or written.
    #[error(transparent)]
    File(#[from] crate::files::FileError),

    /// A profile named by `--as`, by `+document.toml`, or by a profile's
    /// `extends` is in none of the places profiles are found.
    #[error("no profile named {name}: looked in {looked_in}")]
    ProfileNotFound {
        /// The profile's name.
        name: String,
        /// Where it was looked for, nearest first.
        looked_in: String,
    },

    /// A profile is named by a path rather than a name.
    #[error(
        "{origin}: {name} is not a profile's name; name one without .toml, as article, user:journals/prl, or external:jhep"
    )]
    InvalidProfileName {
        /// Who named it.
        origin: String,
        /// What was written.
        name: String,
    },

    /// A profile's `extends` is neither a string nor a list of strings.
    #[error("{0}: extends must be a profile's name or a list of them")]
    InvalidExtends(String),

    /// Profiles extend one another in a cycle.
    #[error("profiles extend one another in a cycle: {0}")]
    ExtendsCycle(String),
}
