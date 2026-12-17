//! Profiles: how a document is set. A profile, `<name>.toml`, is the
//! project's in `.pinax/profiles/` or the writer's, for every project, in
//! the configuration folder's `profiles/`, the project's coming first. It
//! may extend other profiles and the built-in presets, and is laid over the
//! default profile, so every key has a value and every value has one source.

use std::fmt;
use std::path::{Path, PathBuf};

use toml::{Table, Value};

use crate::defaults::{self, PRESET_PREFIX, PROFILE_TABLE};
use crate::issues::Issue;
use crate::project::error::ProjectError;
use crate::project::paths::{Membership, PROFILES_DIRECTORY, PROJECT_DIRECTORY, normalize};

/// The profile used when neither `--as` nor `+document.toml` names one.
pub const DEFAULT_PROFILE: &str = "book";

/// The table whose keys the editor alone reads, and which may overlay any
/// table for the dark theme under `[editor.dark]`.
const EDITOR_TABLE: &str = "editor";
const DARK_TABLE: &str = "dark";

/// A resolved profile: its name, where it came from, and its settings.
#[derive(Clone, Debug)]
pub struct Profile {
    /// The profile's name, as `--as` and `+document.toml` name it.
    pub name: String,
    /// Its file, or none when the project has no file for the default
    /// profile and the defaults are used alone.
    pub file: Option<PathBuf>,
    /// Every source laid together, the defaults first and the profile last.
    pub sources: Vec<ProfileSource>,
    /// The settings, with every key the default profile defines.
    pub settings: Table,
}

/// A source of settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProfileSource {
    /// The default profile built into pinax.
    Defaults,
    /// A built-in preset, `pinax:<name>`.
    Preset(String),
    /// A profile file.
    File(PathBuf),
}

impl fmt::Display for ProfileSource {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Defaults => write!(formatter, "the defaults"),
            Self::Preset(name) => write!(formatter, "{PRESET_PREFIX}{name}"),
            Self::File(path) => write!(formatter, "{}", path.display()),
        }
    }
}

impl Profile {
    /// Resolves the profile called `name` in the project at `root`. A named
    /// profile must exist; with no name, the default profile is used when the
    /// project has it, and otherwise the defaults alone. Keys a source sets
    /// that pinax does not read, or sets to a value of the wrong kind, are
    /// added to `issues`.
    ///
    /// # Errors
    ///
    /// When a named profile is missing, a file cannot be read or parsed, a
    /// preset does not exist, or profiles extend one another in a cycle.
    pub fn resolve(
        root: &Path,
        name: Option<&str>,
        issues: &mut Vec<Issue>,
    ) -> Result<Self, ProjectError> {
        Self::resolve_among(root, crate::config::profiles().as_deref(), name, issues)
    }

    /// Resolves the profile called `name` as [`Profile::resolve`] does,
    /// with the writer's profiles, for every project, in `global`.
    ///
    /// # Errors
    ///
    /// As [`Profile::resolve`].
    pub fn resolve_among(
        root: &Path,
        global: Option<&Path>,
        name: Option<&str>,
        issues: &mut Vec<Issue>,
    ) -> Result<Self, ProjectError> {
        let profile_name = name.unwrap_or(DEFAULT_PROFILE);
        let file_name = format!("{profile_name}.toml");
        let own = profiles_folder(root).join(&file_name);
        let found = std::iter::once(own.clone())
            .chain(global.map(|global| global.join(&file_name)))
            .find(|path| path.is_file());
        let mut sources = vec![ProfileSource::Defaults];
        let mut settings = PROFILE_TABLE.clone();
        let file = match (found, name) {
            (Some(path), _) => {
                let mut loader = Loader {
                    chain: Vec::new(),
                    sources: &mut sources,
                    issues,
                };
                merge(
                    &mut settings,
                    loader.load(ProfileSource::File(path.clone()))?,
                );

                Ok(Some(path))
            }
            (None, Some(_)) => Err(ProjectError::ProfileNotFound {
                name: profile_name.to_owned(),
                path: own,
            }),
            (None, None) => Ok(None),
        }?;

        Ok(Self {
            name: profile_name.to_owned(),
            file,
            sources,
            settings,
        })
    }

    /// The defaults alone, as a note in no project is set.
    #[must_use]
    pub fn defaults() -> Self {
        Self {
            name: DEFAULT_PROFILE.to_owned(),
            file: None,
            sources: vec![ProfileSource::Defaults],
            settings: PROFILE_TABLE.clone(),
        }
    }

    /// The setting at a dotted key path, such as `bibliography.references_file`.
    #[must_use]
    pub fn setting(&self, key_path: &str) -> Option<&Value> {
        let mut parts = key_path.split('.');
        let first = parts.next().and_then(|key| self.settings.get(key));

        parts.fold(first, |value, key| value.and_then(|value| value.get(key)))
    }
}

/// The folder of the project's own profiles, `.pinax/profiles/`.
#[must_use]
pub fn profiles_folder(root: &Path) -> PathBuf {
    root.join(PROJECT_DIRECTORY).join(PROFILES_DIRECTORY)
}

/// The names of the profiles the project at `root` can be set through, in
/// order: its own and the writer's, for every project, each name once.
#[must_use]
pub fn available(root: &Path) -> Vec<String> {
    available_among(root, crate::config::profiles().as_deref())
}

/// The names of the profiles as [`available`] gives them, with the
/// writer's profiles in `global`.
#[must_use]
pub fn available_among(root: &Path, global: Option<&Path>) -> Vec<String> {
    let folders = std::iter::once(profiles_folder(root)).chain(global.map(Path::to_path_buf));
    let mut names: Vec<String> = folders
        .filter_map(|folder| std::fs::read_dir(folder).ok())
        .flatten()
        .filter_map(Result::ok)
        .map(|item| item.path())
        .filter(|path| {
            let name = path.file_name().unwrap_or_default();
            let relative = Path::new(PROJECT_DIRECTORY)
                .join(PROFILES_DIRECTORY)
                .join(name);
            path.is_file() && Membership::of(&relative) == Membership::Profile
        })
        .filter_map(|path| {
            path.file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
        })
        .collect();
    names.sort();
    names.dedup();

    names
}

/// Loads profiles through their `extends`, remembering the chain being
/// followed so that a cycle is reported rather than followed forever.
struct Loader<'a> {
    chain: Vec<ProfileSource>,
    sources: &'a mut Vec<ProfileSource>,
    issues: &'a mut Vec<Issue>,
}

impl Loader<'_> {
    /// The settings `source` makes: its parents', in order, with its own
    /// laid over them.
    fn load(&mut self, source: ProfileSource) -> Result<Table, ProjectError> {
        let settings = if self.chain.contains(&source) {
            let cycle: Vec<String> = self
                .chain
                .iter()
                .chain(std::iter::once(&source))
                .map(ToString::to_string)
                .collect();

            Err(ProjectError::ExtendsCycle(cycle.join(" → ")))
        } else {
            self.load_unvisited(source)
        };

        settings
    }

    fn load_unvisited(&mut self, source: ProfileSource) -> Result<Table, ProjectError> {
        let origin = source.to_string();
        let mut table = read_source(&source)?;
        let parents = take_extends(&mut table, &origin)?;
        lint(&table, &PROFILE_TABLE, "", &origin, self.issues);

        self.chain.push(source.clone());
        let mut settings = Table::new();
        for parent in parents {
            let parent_source = parent_source(&parent, &source, &origin)?;
            merge(&mut settings, self.load(parent_source)?);
        }
        self.chain.pop();

        self.sources.push(source);
        merge(&mut settings, table);

        Ok(settings)
    }
}

fn read_source(source: &ProfileSource) -> Result<Table, ProjectError> {
    let origin = source.to_string();
    let text = match source {
        ProfileSource::Defaults => defaults::PROFILE.to_owned(),
        ProfileSource::Preset(name) => {
            defaults::preset(name).map(str::to_owned).ok_or_else(|| {
                ProjectError::PresetNotFound {
                    origin: origin.clone(),
                    name: format!("{PRESET_PREFIX}{name}"),
                }
            })?
        }
        ProfileSource::File(path) => {
            std::fs::read_to_string(path).map_err(|error| ProjectError::Read {
                path: path.clone(),
                source: error,
            })?
        }
    };
    let table = text.parse::<Table>().map_err(|error| ProjectError::Toml {
        origin,
        source: Box::new(error),
    })?;

    Ok(table)
}

/// Removes `extends` from a profile and returns what it names.
fn take_extends(table: &mut Table, origin: &str) -> Result<Vec<String>, ProjectError> {
    let parents = match table.remove("extends") {
        None => Ok(Vec::new()),
        Some(Value::String(parent)) => Ok(vec![parent]),
        Some(Value::Array(parents)) => parents
            .into_iter()
            .map(|parent| match parent {
                Value::String(parent) => Ok(parent),
                _ => Err(ProjectError::InvalidExtends(origin.to_owned())),
            })
            .collect(),
        Some(_) => Err(ProjectError::InvalidExtends(origin.to_owned())),
    };

    parents
}

/// The source a profile's `extends` entry names: a preset, or a file
/// relative to the profile that names it.
fn parent_source(
    parent: &str,
    child: &ProfileSource,
    origin: &str,
) -> Result<ProfileSource, ProjectError> {
    let source = match (parent.strip_prefix(PRESET_PREFIX), child) {
        (Some(preset), _) => Ok(ProfileSource::Preset(preset.to_owned())),
        (None, ProfileSource::File(path)) => {
            let directory = path.parent().unwrap_or(Path::new(""));
            Ok(ProfileSource::File(normalize(&directory.join(parent))))
        }
        (None, _) => Err(ProjectError::InvalidExtends(origin.to_owned())),
    };

    source
}

/// Lays `overlay` over `base`, table by table: a value in the overlay
/// replaces the base's, and two tables merge.
pub fn merge(base: &mut Table, overlay: Table) {
    for (key, value) in overlay {
        match (base.get_mut(&key), value) {
            (Some(Value::Table(base_table)), Value::Table(overlay_table)) => {
                merge(base_table, overlay_table);
            }
            (_, value) => {
                base.insert(key, value);
            }
        }
    }
}

/// Reports the keys of `table` that the defaults do not define, and the
/// values whose kind differs from the default's. `[editor.dark]` may overlay
/// any table, so it is checked against the whole of the defaults.
fn lint(table: &Table, defaults: &Table, path: &str, origin: &str, issues: &mut Vec<Issue>) {
    for (key, value) in table {
        let key_path = if path.is_empty() {
            key.clone()
        } else {
            format!("{path}.{key}")
        };
        let is_dark_theme = path == EDITOR_TABLE && key == DARK_TABLE;

        match (defaults.get(key), value) {
            (_, Value::Table(value_table)) if is_dark_theme => {
                lint(value_table, &PROFILE_TABLE, &key_path, origin, issues);
            }
            (None, _) => issues.push(Issue::new(
                origin,
                format!("{key_path} is not read by pinax"),
            )),
            (Some(Value::Table(default_table)), Value::Table(value_table)) => {
                lint(value_table, default_table, &key_path, origin, issues);
            }
            (Some(default), value) if !same_kind(default, value) => issues.push(Issue::new(
                origin,
                format!(
                    "{key_path} should be {}, not {}",
                    kind_name(default),
                    kind_name(value)
                ),
            )),
            _ => {}
        }
    }
}

fn same_kind(default: &Value, value: &Value) -> bool {
    let is_number = |value: &Value| matches!(value, Value::Integer(_) | Value::Float(_));

    (is_number(default) && is_number(value))
        || std::mem::discriminant(default) == std::mem::discriminant(value)
}

fn kind_name(value: &Value) -> &'static str {
    let name = match value {
        Value::String(_) => "a string",
        Value::Integer(_) | Value::Float(_) => "a number",
        Value::Boolean(_) => "true or false",
        Value::Datetime(_) => "a date",
        Value::Array(_) => "a list",
        Value::Table(_) => "a table",
    };

    name
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(profiles: &[(&str, &str)]) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        let directory = profiles_folder(root.path());
        std::fs::create_dir_all(&directory).unwrap();
        for (name, text) in profiles {
            std::fs::write(directory.join(format!("{name}.toml")), text).unwrap();
        }

        root
    }

    #[test]
    fn the_defaults_are_what_a_project_without_a_profile_resolves_to() {
        let root = project(&[]);
        let resolved = Profile::resolve(root.path(), None, &mut Vec::new()).unwrap();
        let defaults = Profile::defaults();
        assert_eq!(defaults.name, resolved.name);
        assert_eq!(defaults.file, None);
        assert_eq!(defaults.settings, resolved.settings);
        assert_eq!(defaults.sources.len(), resolved.sources.len());
    }

    fn resolve(root: &Path, name: Option<&str>) -> (Result<Profile, ProjectError>, Vec<Issue>) {
        let mut issues = Vec::new();
        let profile = Profile::resolve(root, name, &mut issues);

        (profile, issues)
    }

    #[test]
    fn a_profile_overrides_the_defaults_and_keeps_the_rest() {
        let root = project(&[("book", "[typography]\nbase_size = \"12pt\"\n")]);
        let (profile, issues) = resolve(root.path(), None);
        let profile = profile.unwrap();

        assert_eq!(
            profile
                .setting("typography.base_size")
                .and_then(Value::as_str),
            Some("12pt")
        );
        assert_eq!(
            profile
                .setting("typography.line_height")
                .and_then(Value::as_float),
            Some(1.55)
        );
        assert_eq!(issues, []);
    }

    #[test]
    fn extends_lays_the_parent_beneath_and_the_child_wins() {
        let root = project(&[
            (
                "book",
                "[typography]\nbase_size = \"12pt\"\nline_height = 1.4\n",
            ),
            (
                "article",
                "extends = \"book.toml\"\n[typography]\nbase_size = \"10pt\"\n",
            ),
        ]);
        let (profile, _) = resolve(root.path(), Some("article"));
        let profile = profile.unwrap();

        assert_eq!(
            profile
                .setting("typography.base_size")
                .and_then(Value::as_str),
            Some("10pt")
        );
        assert_eq!(
            profile
                .setting("typography.line_height")
                .and_then(Value::as_float),
            Some(1.4)
        );
        assert_eq!(profile.sources.len(), 3);
        assert_eq!(profile.sources[0], ProfileSource::Defaults);
    }

    #[test]
    fn the_writers_profiles_serve_every_project_and_a_projects_own_comes_first() {
        let root = project(&[("book", "[typography]\nbase_size = \"12pt\"\n")]);
        let global = tempfile::tempdir().unwrap();
        std::fs::write(
            global.path().join("book.toml"),
            "[typography]\nbase_size = \"9pt\"\n",
        )
        .unwrap();
        std::fs::write(
            global.path().join("prl.toml"),
            "extends = \"pinax:physical-review\"\n[typography]\nbase_size = \"10pt\"\n",
        )
        .unwrap();
        std::fs::write(global.path().join("notes.txt"), "").unwrap();
        let size = |name: Option<&str>| {
            let profile =
                Profile::resolve_among(root.path(), Some(global.path()), name, &mut Vec::new())
                    .unwrap();
            profile
                .setting("typography.base_size")
                .and_then(Value::as_str)
                .map(str::to_owned)
        };
        assert_eq!(
            size(None).as_deref(),
            Some("12pt"),
            "the project's own first"
        );
        assert_eq!(size(Some("prl")).as_deref(), Some("10pt"));
        assert_eq!(
            available_among(root.path(), Some(global.path())),
            ["book", "prl"]
        );
        assert_eq!(available_among(root.path(), None), ["book"]);

        let bare = project(&[]);
        let profile =
            Profile::resolve_among(bare.path(), Some(global.path()), None, &mut Vec::new())
                .unwrap();
        assert_eq!(profile.file, Some(global.path().join("book.toml")));
        assert!(matches!(
            Profile::resolve_among(bare.path(), None, Some("prl"), &mut Vec::new()),
            Err(ProjectError::ProfileNotFound { .. })
        ));
    }

    #[test]
    fn a_profile_may_extend_a_preset() {
        let root = project(&[("journal", "extends = [\"pinax:physical-review\"]\n")]);
        let (profile, _) = resolve(root.path(), Some("journal"));
        let profile = profile.unwrap();

        assert!(
            profile
                .sources
                .contains(&ProfileSource::Preset("physical-review".to_owned()))
        );
        assert_eq!(
            profile
                .setting("equations.numbered")
                .and_then(Value::as_bool),
            Some(true)
        );
    }

    #[test]
    fn an_unknown_preset_is_an_error() {
        let root = project(&[("journal", "extends = \"pinax:nature\"\n")]);
        let (profile, _) = resolve(root.path(), Some("journal"));

        assert!(matches!(profile, Err(ProjectError::PresetNotFound { .. })));
    }

    #[test]
    fn a_cycle_of_extends_is_an_error() {
        let root = project(&[
            ("a", "extends = \"b.toml\"\n"),
            ("b", "extends = \"a.toml\"\n"),
        ]);
        let (profile, _) = resolve(root.path(), Some("a"));

        assert!(matches!(profile, Err(ProjectError::ExtendsCycle(_))));
    }

    #[test]
    fn a_named_profile_must_exist_but_the_default_may_be_absent() {
        let root = project(&[]);

        assert!(matches!(
            resolve(root.path(), Some("article")).0,
            Err(ProjectError::ProfileNotFound { .. })
        ));
        let profile = resolve(root.path(), None).0.unwrap();
        assert!(profile.file.is_none());
        assert_eq!(profile.sources, [ProfileSource::Defaults]);
    }

    #[test]
    fn keys_pinax_does_not_read_and_values_of_the_wrong_kind_are_reported() {
        let root = project(&[(
            "book",
            "[typography]\nbase_size = 11\nline_height = 2\n[output.pdf]\nengine = \"weasyprint\"\n",
        )]);
        let (_, issues) = resolve(root.path(), None);
        let messages: Vec<&str> = issues.iter().map(|issue| issue.message.as_str()).collect();

        assert_eq!(
            messages,
            [
                "output is not read by pinax",
                "typography.base_size should be a string, not a number"
            ]
        );
    }

    #[test]
    fn the_dark_theme_may_overlay_any_table() {
        let root = project(&[(
            "book",
            "[editor.dark.typography.headings]\nheading_color = \"#ffffff\"\n",
        )]);
        let (_, issues) = resolve(root.path(), None);

        assert_eq!(issues, []);
    }
}
