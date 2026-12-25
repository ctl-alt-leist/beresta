//! What a project never syncs, beyond what the path rule keeps out: the
//! files tools make and can make again, data, and what a package's toolchain
//! builds, all named in the table below; and what the writer leaves out, or
//! keeps, in `.beresta/sync.toml`; and a file larger than the limit the
//! writer sets there, held back until they keep it or leave it out.
//!
//! Every built-in rule is in [`BUILT_IN`], and every manifest that makes a
//! folder a package in [`PACKAGE_MANIFESTS`]; nothing elsewhere adds to them.
//! Hidden and `_` paths are not here: they belong to the path rule, which
//! no setting overrides, and which already keeps out `.venv`, `.git`, the
//! caches of tools, `__pycache__`, and the folders of AI assistants
//! (`.claude`, `.codex`, `.cursor`). Their instruction files, `CLAUDE.md`
//! and `AGENTS.md`, are the writer's to read on every device, and sync.

use std::fs;
use std::path::Path;

use serde::Deserialize;

use crate::project::paths::PROJECT_DIRECTORY;

/// The file in `.beresta/` in which the writer leaves out, or keeps, paths
/// and names of the project.
pub const SYNC_FILE: &str = "sync.toml";

/// The size above which a file waits to sync until the writer keeps it or
/// leaves it out, in megabytes, when `sync.toml` sets none: above anything
/// a writer's notes, figures, or papers reach, so that only what was never
/// meant to travel, an archive or a video or a dump of data, waits.
pub const LARGE_MEGABYTES: u64 = 50;

const MEGABYTE: u64 = 1024 * 1024;

/// Why a built-in rule leaves a path out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Made by a tool as it runs, and made again when it runs next.
    Made,
    /// Data: often large, and made by code that is kept.
    Data,
    /// Built by a package's toolchain, as its environment or its output.
    Toolchain,
}

impl Kind {
    /// The word for it, as a listing of what is left out says it.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Made => "made by a tool",
            Self::Data => "data",
            Self::Toolchain => "a package's toolchain",
        }
    }
}

/// One built-in rule: a name, matched anywhere or only within a package,
/// with `*` standing for any run of characters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuiltIn {
    /// The name matched, without regard to case.
    pub name: &'static str,
    /// Why it is left out.
    pub kind: Kind,
    /// Whether it is matched only within a package, where the name means
    /// what the toolchain made; a folder of the same name elsewhere is the
    /// writer's own.
    pub is_within_package: bool,
}

const fn anywhere(name: &'static str, kind: Kind) -> BuiltIn {
    BuiltIn {
        name,
        kind,
        is_within_package: false,
    }
}

const fn within_package(name: &'static str) -> BuiltIn {
    BuiltIn {
        name,
        kind: Kind::Toolchain,
        is_within_package: true,
    }
}

/// Every built-in rule.
pub const BUILT_IN: &[BuiltIn] = &[
    // Made by tools, wherever they appear.
    anywhere("*.pyc", Kind::Made),
    anywhere(".DS_Store", Kind::Made),
    anywhere("Thumbs.db", Kind::Made),
    anywhere("desktop.ini", Kind::Made),
    // Data.
    anywhere("*.npy", Kind::Data),
    anywhere("*.npz", Kind::Data),
    anywhere("*.h5", Kind::Data),
    anywhere("*.hdf5", Kind::Data),
    anywhere("*.pkl", Kind::Data),
    anywhere("*.pickle", Kind::Data),
    anywhere("*.parquet", Kind::Data),
    anywhere("*.fits", Kind::Data),
    anywhere("*.nc", Kind::Data),
    anywhere("*.mat", Kind::Data),
    // Within a package: Python's environment and builds, Rust's, Node's.
    within_package("venv"),
    within_package("build"),
    within_package("dist"),
    within_package("*.egg-info"),
    within_package("target"),
    within_package("node_modules"),
];

/// The files whose presence makes a folder a package: Python's, Rust's,
/// Node's, and Julia's.
pub const PACKAGE_MANIFESTS: &[&str] = &[
    "pyproject.toml",
    "uv.lock",
    "setup.py",
    "Cargo.toml",
    "package.json",
    "Project.toml",
];

/// Whether `folder` is a package: it holds one of the manifests.
#[must_use]
pub fn is_package(folder: &Path) -> bool {
    PACKAGE_MANIFESTS
        .iter()
        .any(|manifest| folder.join(manifest).is_file())
}

/// What is wrong with `.beresta/sync.toml`.
#[derive(Debug, thiserror::Error)]
pub enum RulesError {
    /// It cannot be read.
    #[error("{path}: {source}")]
    Read {
        /// The file.
        path: String,
        /// Why.
        source: std::io::Error,
    },
    /// It is not the TOML it should be.
    #[error("{path}: {message}")]
    Parse {
        /// The file.
        path: String,
        /// What is wrong.
        message: String,
    },
    /// A path holds a `*`: patterns go among the names.
    #[error("{SYNC_FILE}: the path {0:?} has a *; a pattern belongs in names")]
    PatternInPath(String),
    /// A name holds a `/`: a place goes among the paths.
    #[error("{SYNC_FILE}: the name {0:?} has a /; a place belongs in paths")]
    PathInName(String),
}

/// What one of the lists of `sync.toml` holds.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lists {
    /// Exact places, from the project root; a folder means all it holds.
    #[serde(default)]
    pub paths: Vec<String>,
    /// Names matched anywhere, with `*` standing for any run of characters.
    #[serde(default)]
    pub names: Vec<String>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct SyncFile {
    #[serde(default)]
    leave: Lists,
    #[serde(default)]
    keep: Lists,
    #[serde(default)]
    large: Large,
}

/// The `[large]` table of `sync.toml`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Large {
    /// The size above which a file waits, in megabytes.
    #[serde(default = "large_megabytes")]
    megabytes: u64,
}

impl Default for Large {
    fn default() -> Self {
        Self {
            megabytes: LARGE_MEGABYTES,
        }
    }
}

const fn large_megabytes() -> u64 {
    LARGE_MEGABYTES
}

/// The rule that leaves a path out, as a listing names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rule {
    /// A built-in rule.
    BuiltIn(BuiltIn),
    /// A path of `leave.paths`.
    LeftPath(String),
    /// A name of `leave.names`.
    LeftName(String),
    /// The path rule: a `_` path.
    Scratch,
    /// The path rule: a hidden path.
    Hidden,
    /// A folder that is a project of its own, which keeps its own history.
    OwnProject,
    /// A file larger than the limit, which waits until the writer keeps it
    /// or leaves it out: its size, and the limit, in bytes.
    Large {
        /// The file's size.
        size: u64,
        /// The size above which a file waits.
        limit: u64,
    },
}

impl std::fmt::Display for Rule {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BuiltIn(rule) => {
                write!(formatter, "built in: {}, {}", rule.kind.word(), rule.name)
            }
            Self::LeftPath(path) => write!(formatter, "leave.paths: {path}"),
            Self::LeftName(name) => write!(formatter, "leave.names: {name}"),
            Self::Scratch => write!(formatter, "the path rule: scratch"),
            Self::Hidden => write!(formatter, "the path rule: hidden"),
            Self::OwnProject => write!(formatter, "a project of its own"),
            Self::Large { size, limit } => write!(
                formatter,
                "large: {}, over the {} a file may be to sync unasked",
                megabytes(*size),
                megabytes(*limit)
            ),
        }
    }
}

/// A size in bytes as the writer reads it, in megabytes.
#[must_use]
pub fn megabytes(bytes: u64) -> String {
    // Sizes a writer meets are far inside f64's whole numbers.
    #[allow(clippy::cast_precision_loss)]
    let amount = bytes as f64 / MEGABYTE as f64;

    if amount < 10.0 {
        format!("{amount:.1} MB")
    } else {
        format!("{amount:.0} MB")
    }
}

/// What a project leaves out of its sync, and keeps despite that.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncRules {
    /// What the writer leaves out.
    pub leave: Lists,
    /// What the writer keeps, whatever leaves it out.
    pub keep: Lists,
    /// The size above which a file waits, in bytes.
    pub large: u64,
}

impl Default for SyncRules {
    fn default() -> Self {
        Self {
            leave: Lists::default(),
            keep: Lists::default(),
            large: LARGE_MEGABYTES * MEGABYTE,
        }
    }
}

impl SyncRules {
    /// The rules of the project at `root`: its `sync.toml`, or the built-in
    /// rules alone when it has none.
    ///
    /// # Errors
    ///
    /// The file cannot be read, or says something it should not.
    pub fn read(root: &Path) -> Result<Self, RulesError> {
        let path = root.join(PROJECT_DIRECTORY).join(SYNC_FILE);
        let rules = match fs::read_to_string(&path) {
            Ok(text) => Self::parse(&text),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(source) => Err(RulesError::Read {
                path: path.display().to_string(),
                source,
            }),
        };

        rules
    }

    /// The rules `text`, a `sync.toml`, says.
    ///
    /// # Errors
    ///
    /// It is not TOML of the shape expected, a path holds a `*`, or a name a
    /// `/`.
    pub fn parse(text: &str) -> Result<Self, RulesError> {
        let file: SyncFile = toml::from_str(text).map_err(|error| RulesError::Parse {
            path: SYNC_FILE.to_owned(),
            message: error.message().to_owned(),
        })?;
        let paths = file.leave.paths.iter().chain(&file.keep.paths);
        let names = file.leave.names.iter().chain(&file.keep.names);
        let pattern_in_path = paths.into_iter().find(|path| path.contains('*'));
        let path_in_name = names.into_iter().find(|name| name.contains('/'));
        let rules = match (pattern_in_path, path_in_name) {
            (Some(path), _) => Err(RulesError::PatternInPath(path.clone())),
            (None, Some(name)) => Err(RulesError::PathInName(name.clone())),
            (None, None) => Ok(Self {
                leave: tidied(file.leave),
                keep: tidied(file.keep),
                large: file.large.megabytes.saturating_mul(MEGABYTE),
            }),
        };

        rules
    }

    /// The rule that leaves `path` out, a path from the project root with
    /// `/` between names, or none when it syncs. The names of `path` from
    /// `package_from` on lie within a package; none when it is in none.
    #[must_use]
    pub fn left_out(&self, path: &str, package_from: Option<usize>) -> Option<Rule> {
        let names: Vec<&str> = path.split('/').collect();
        let is_kept = self.is_kept(path);
        let left_path = || {
            self.leave
                .paths
                .iter()
                .find(|left| is_within(path, left))
                .map(|left| Rule::LeftPath(left.clone()))
        };
        let left_name = || {
            names.iter().find_map(|name| {
                self.leave
                    .names
                    .iter()
                    .find(|left| matches(left, name))
                    .map(|left| Rule::LeftName(left.clone()))
            })
        };
        let built_in = || {
            names.iter().enumerate().find_map(|(position, name)| {
                let is_in_package = package_from.is_some_and(|from| position >= from);
                BUILT_IN
                    .iter()
                    .find(|rule| {
                        (!rule.is_within_package || is_in_package) && matches(rule.name, name)
                    })
                    .map(|rule| Rule::BuiltIn(*rule))
            })
        };

        if is_kept {
            None
        } else {
            left_path().or_else(left_name).or_else(built_in)
        }
    }

    /// Whether the writer keeps `path`, by a path of `keep.paths` it lies
    /// within or a name of `keep.names` one of its names matches.
    #[must_use]
    pub fn is_kept(&self, path: &str) -> bool {
        self.keep.paths.iter().any(|kept| is_within(path, kept))
            || path
                .split('/')
                .any(|name| self.keep.names.iter().any(|kept| matches(kept, name)))
    }

    /// The rule that holds back the file at `path`, `size` bytes long, that
    /// no other rule leaves out: larger than the limit, and not kept.
    #[must_use]
    pub fn held(&self, path: &str, size: u64) -> Option<Rule> {
        (size > self.large && !self.is_kept(path)).then_some(Rule::Large {
            size,
            limit: self.large,
        })
    }

    /// Whether a path kept lies inside `folder`, which is left out: the
    /// folder is opened so that it is found. A kept name does not reach into
    /// a folder left out; only a path says where to look.
    #[must_use]
    pub fn reaches_into(&self, folder: &str) -> bool {
        self.keep
            .paths
            .iter()
            .any(|kept| kept.starts_with(&format!("{folder}/")))
    }

    /// The rule that leaves `relative` out of the project at `root`, finding
    /// on disk which of its folders are packages.
    #[must_use]
    pub fn left_out_at(&self, root: &Path, relative: &str) -> Option<Rule> {
        self.left_out_where(relative, |folder| is_package(&root.join(folder)))
    }

    /// The rule that leaves `relative` out, where `is_package` says which of
    /// its folders, by their paths from the root, are packages.
    #[must_use]
    pub fn left_out_where(
        &self,
        relative: &str,
        is_package: impl Fn(&str) -> bool,
    ) -> Option<Rule> {
        let names: Vec<&str> = relative.split('/').collect();
        let package_from = (0..names.len()).find(|count| is_package(&names[..*count].join("/")));

        self.left_out(relative, package_from)
    }
}

/// The lists with their paths' trailing `/` and leading `./` dropped, so
/// that `+code/data/` and `+code/data` are one place.
fn tidied(lists: Lists) -> Lists {
    let paths = lists
        .paths
        .into_iter()
        .map(|path| {
            let path = path.strip_prefix("./").unwrap_or(&path);
            path.trim_end_matches('/').to_owned()
        })
        .collect();

    Lists {
        paths,
        names: lists.names,
    }
}

/// Whether `path` is `place` or lies inside it.
fn is_within(path: &str, place: &str) -> bool {
    path == place || path.starts_with(&format!("{place}/"))
}

/// Whether `name` matches `pattern`, where `*` stands for any run of
/// characters, without regard to case.
fn matches(pattern: &str, name: &str) -> bool {
    let pattern = pattern.to_lowercase();
    let name = name.to_lowercase();
    let pieces: Vec<&str> = pattern.split('*').collect();
    let (first, rest) = pieces.split_first().unwrap_or((&"", &[]));
    let matched = match rest.split_last() {
        None => name == *first,
        // Each piece is found after the one before, and the last at the end.
        Some((last, middle)) => {
            let mut position = first.len();
            name.starts_with(first)
                && middle.iter().all(|piece| {
                    let found = name[position..].find(piece);
                    if let Some(at) = found {
                        position += at + piece.len();
                    }
                    found.is_some()
                })
                && name.len() >= position + last.len()
                && name.ends_with(last)
        }
    };

    matched
}

#[cfg(test)]
mod tests;
