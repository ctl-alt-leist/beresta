//! Profiles: how a document is set. A profile is a file, `<name>.toml`, in a
//! profiles folder, and its name is its path there without the extension:
//! `article`, or `journals/prl` for `journals/prl.toml`. A name is found
//! nearest first: in the project's `.pinax/profiles/`, then in the writer's
//! `profiles/` in the configuration folder, then among pinax's defaults,
//! built into it. `defaults/<name>` always names pinax's own.
//!
//! A profile may extend others by name, and every profile rests on the base,
//! which sets every key, so every key has a value and every value has one
//! source. A profile that extends its own name extends the next one of that
//! name further out: a project's `article` that extends `article` extends the
//! writer's, or pinax's. A document's own `[style]`, in its `+document.toml`,
//! is laid over the profile last.
//!
//! A profile says how a document is set, and names no file of any one
//! document, so it can be handed from one writer, or one journal, to another.

use std::fmt;
use std::path::{Path, PathBuf};

use toml::{Table, Value};

use crate::defaults::{self, BASE_TABLE, DEFAULTS_FOLDER};
use crate::issues::Issue;
use crate::project::error::ProjectError;
use crate::project::paths::{
    DOCUMENT_FILE, LEXICON_DIRECTORY, PROFILES_DIRECTORY, PROJECT_DIRECTORY, PROJECT_FILE,
};

/// Where a project's lexicon was kept before it was a folder.
const OLD_LEXICON_FILE: &str = "lexicon.txt";

/// The profile used when neither `--as` nor `+document.toml` names one.
pub const DEFAULT_PROFILE: &str = "article";

/// The table whose keys the editor alone reads, and which may overlay any
/// table for the dark theme under `[editor.dark]`.
const EDITOR_TABLE: &str = "editor";
const DARK_TABLE: &str = "dark";

/// Keys that belong to a document rather than to a profile, with where they
/// now go, so a profile that still sets one is told so.
const DOCUMENT_KEYS: [(&str, &str); 1] = [(
    "bibliography.references_file",
    "the references belong to the document: name the file as `references` in the [document] table of +document.toml",
)];

/// A resolved profile: its name, where it came from, and its settings.
#[derive(Clone, Debug)]
pub struct Profile {
    /// The profile's name, as `--as` and `+document.toml` name it.
    pub name: String,
    /// Its file, or none when it is one of pinax's defaults.
    pub file: Option<PathBuf>,
    /// Every source laid together, the base first and the document's own
    /// style last.
    pub sources: Vec<ProfileSource>,
    /// The settings, with every key the base defines.
    pub settings: Table,
}

/// A source of settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProfileSource {
    /// The base, beneath every profile.
    Base,
    /// One of pinax's default profiles, `defaults/<name>`.
    Default(String),
    /// A profile file.
    File(PathBuf),
    /// The document's own style, the `[style]` table of `+document.toml`.
    Document,
}

impl fmt::Display for ProfileSource {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Base => write!(formatter, "the base"),
            Self::Default(name) => write!(formatter, "{DEFAULTS_FOLDER}/{name}"),
            Self::File(path) => write!(formatter, "{}", path.display()),
            Self::Document => write!(formatter, "{DOCUMENT_FILE} [style]"),
        }
    }
}

/// How far out a profile was found: the project's, the writer's, or
/// pinax's. A profile that extends its own name looks further out than its
/// own place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Place {
    Project,
    Writer,
    Defaults,
}

/// A profile found: its source, its name, and how far out it was found.
#[derive(Clone, Debug)]
struct Found {
    source: ProfileSource,
    name: String,
    place: Place,
}

/// The folders profiles are found in.
#[derive(Clone, Debug)]
struct Folders {
    project: Option<PathBuf>,
    writer: Option<PathBuf>,
}

impl Folders {
    /// The profile called `name`, looked for nearest first and, when
    /// `beyond` is given, only further out than it.
    fn find(&self, name: &str, beyond: Option<Place>) -> Option<Found> {
        let file_name = format!("{name}.toml");
        let default = name.strip_prefix(&format!("{DEFAULTS_FOLDER}/"));
        let candidates: Vec<(Place, ProfileSource)> = if let Some(default) = default {
            vec![(Place::Defaults, ProfileSource::Default(default.to_owned()))]
        } else {
            let files = [
                (Place::Project, self.project.as_ref()),
                (Place::Writer, self.writer.as_ref()),
            ];
            files
                .into_iter()
                .filter_map(|(place, folder)| {
                    folder.map(|folder| (place, ProfileSource::File(folder.join(&file_name))))
                })
                .chain([(Place::Defaults, ProfileSource::Default(name.to_owned()))])
                .collect()
        };

        candidates
            .into_iter()
            .filter(|(place, _)| beyond.is_none_or(|beyond| *place > beyond))
            .find(|(_, source)| match source {
                ProfileSource::File(path) => path.is_file(),
                ProfileSource::Default(name) => defaults::profile(name).is_some(),
                ProfileSource::Base | ProfileSource::Document => false,
            })
            .map(|(place, source)| Found {
                source,
                name: name.to_owned(),
                place,
            })
    }

    /// Where a profile named `name` was looked for, for a message.
    fn looked_in(&self) -> String {
        let folders: Vec<String> = [&self.project, &self.writer]
            .into_iter()
            .flatten()
            .map(|folder| format!("{}", folder.display()))
            .chain(["pinax's defaults".to_owned()])
            .collect();

        folders.join(", ")
    }
}

impl Profile {
    /// Resolves the profile called `name` for the project at `root`, or
    /// [`DEFAULT_PROFILE`] when none is named, which pinax always has. Keys a
    /// source sets that pinax does not read, or sets to a value of the wrong
    /// kind, are added to `issues`.
    ///
    /// # Errors
    ///
    /// When the profile, or one it extends, does not exist or is not a
    /// profile's name, a file cannot be read or parsed, or profiles extend
    /// one another in a cycle.
    pub fn resolve(
        root: &Path,
        name: Option<&str>,
        issues: &mut Vec<Issue>,
    ) -> Result<Self, ProjectError> {
        Self::resolve_among(root, crate::config::profiles().as_deref(), name, issues)
    }

    /// Resolves the profile called `name` as [`Profile::resolve`] does,
    /// with the writer's profiles in `writer`.
    ///
    /// # Errors
    ///
    /// As [`Profile::resolve`].
    pub fn resolve_among(
        root: &Path,
        writer: Option<&Path>,
        name: Option<&str>,
        issues: &mut Vec<Issue>,
    ) -> Result<Self, ProjectError> {
        let folders = Folders {
            project: Some(profiles_folder(root)),
            writer: writer.map(Path::to_path_buf),
        };

        let profile = resolve_in(
            &folders,
            name.unwrap_or(DEFAULT_PROFILE),
            "the profile named",
            issues,
        )?;
        // The writer's folder is this device's and does not sync, so a
        // project set through a profile there is set otherwise, or not at
        // all, where it is opened on another device.
        let device_only = profile.sources.iter().filter_map(|source| match source {
            ProfileSource::File(path) if writer.is_some_and(|writer| path.starts_with(writer)) => {
                Some(Issue::new(
                    path.display().to_string(),
                    format!(
                        "is on this device only, so another device will not find it: copy it \
                         into {PROJECT_DIRECTORY}/{PROFILES_DIRECTORY}/ for the project to carry it"
                    ),
                ))
            }
            _ => None,
        });
        issues.extend(device_only);

        Ok(profile)
    }

    /// pinax's own default profile alone, as a note in no project is set.
    #[must_use]
    pub fn defaults() -> Self {
        let folders = Folders {
            project: None,
            writer: None,
        };
        let name = format!("{DEFAULTS_FOLDER}/{DEFAULT_PROFILE}");

        resolve_in(&folders, &name, "the default", &mut Vec::new()).unwrap_or_else(|_| Self {
            name: DEFAULT_PROFILE.to_owned(),
            file: None,
            sources: vec![ProfileSource::Base],
            settings: BASE_TABLE.clone(),
        })
    }

    /// The profile with the document's own `style` laid over it last, its
    /// keys checked as a profile's are.
    #[must_use]
    pub fn with_style(mut self, style: Option<&Table>, issues: &mut Vec<Issue>) -> Self {
        if let Some(style) = style {
            let origin = ProfileSource::Document.to_string();
            lint(style, &BASE_TABLE, "", &origin, issues);
            merge(&mut self.settings, style.clone());
            self.sources.push(ProfileSource::Document);
        }

        self
    }

    /// The setting at a dotted key path, such as `bibliography.citation_style`.
    #[must_use]
    pub fn setting(&self, key_path: &str) -> Option<&Value> {
        let mut parts = key_path.split('.');
        let first = parts.next().and_then(|key| self.settings.get(key));

        parts.fold(first, |value, key| value.and_then(|value| value.get(key)))
    }
}

/// Resolves the profile called `name` among `folders`; `origin` says who
/// named it, for a message.
fn resolve_in(
    folders: &Folders,
    name: &str,
    origin: &str,
    issues: &mut Vec<Issue>,
) -> Result<Profile, ProjectError> {
    check_name(name, origin)?;
    let found = folders
        .find(name, None)
        .ok_or_else(|| ProjectError::ProfileNotFound {
            name: name.to_owned(),
            looked_in: folders.looked_in(),
        })?;
    let file = match &found.source {
        ProfileSource::File(path) => Some(path.clone()),
        _ => None,
    };
    let mut sources = vec![ProfileSource::Base];
    let mut settings = BASE_TABLE.clone();
    let mut loader = Loader {
        folders,
        chain: Vec::new(),
        sources: &mut sources,
        issues,
    };
    merge(&mut settings, loader.load(found)?);

    Ok(Profile {
        name: name.to_owned(),
        file,
        sources,
        settings,
    })
}

/// Whether `name` is a profile's name: parts joined by `/`, none of them
/// empty, hidden, or a step up, and no `.toml` at the end.
fn check_name(name: &str, origin: &str) -> Result<(), ProjectError> {
    let is_part = |part: &str| !part.is_empty() && !part.starts_with('.') && !part.contains('\\');
    let is_name = name.split('/').all(is_part)
        && Path::new(name)
            .extension()
            .is_none_or(|extension| extension != "toml");
    if is_name {
        Ok(())
    } else {
        Err(ProjectError::InvalidProfileName {
            origin: origin.to_owned(),
            name: name.to_owned(),
        })
    }
}

/// The folder of the project's own profiles, `.pinax/profiles/`.
#[must_use]
pub fn profiles_folder(root: &Path) -> PathBuf {
    root.join(PROJECT_DIRECTORY).join(PROFILES_DIRECTORY)
}

/// The names of the profiles the project at `root` can be set through, in
/// order: its own and the writer's, each name once, then pinax's defaults.
#[must_use]
pub fn available(root: &Path) -> Vec<String> {
    available_among(root, crate::config::profiles().as_deref())
}

/// The names of the profiles as [`available`] gives them, with the
/// writer's profiles in `writer`.
#[must_use]
pub fn available_among(root: &Path, writer: Option<&Path>) -> Vec<String> {
    let mut names = names_in(&profiles_folder(root), "");
    if let Some(writer) = writer {
        names.extend(
            names_in(writer, "")
                .into_iter()
                .filter(|name| !name.starts_with(&format!("{DEFAULTS_FOLDER}/"))),
        );
    }
    names.sort();
    names.dedup();
    names.extend(defaults::profile_names().map(|name| format!("{DEFAULTS_FOLDER}/{name}")));

    names
}

/// The names of the profiles in `folder`, each `prefix` and its path there,
/// looking into folders that are neither hidden nor scratch.
fn names_in(folder: &Path, prefix: &str) -> Vec<String> {
    let items = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(Result::ok);
    let mut names = Vec::new();
    for path in items.map(|item| item.path()) {
        let name = path
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let is_seen = !name.starts_with('.') && !name.starts_with('_');
        if is_seen && path.is_dir() {
            names.extend(names_in(&path, &format!("{prefix}{name}/")));
        } else if let Some(stem) = name
            .strip_suffix(".toml")
            .filter(|_| is_seen && path.is_file())
        {
            names.push(format!("{prefix}{stem}"));
        }
    }

    names
}

/// What is wrong with where the project at `root` keeps its profiles and
/// words: a profile, or a lexicon, left loose in `.pinax/`, which is no
/// longer read, and a profile in `.pinax/profiles/defaults/`, a name pinax
/// keeps for its own.
#[must_use]
pub fn misplaced(root: &Path) -> Vec<Issue> {
    let anchor = root.join(PROJECT_DIRECTORY);
    let loose = std::fs::read_dir(&anchor)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|item| item.path())
        .filter(|path| path.is_file())
        .filter_map(|path| {
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let home = if name == OLD_LEXICON_FILE {
                Some(LEXICON_DIRECTORY)
            } else if name != PROJECT_FILE
                && path
                    .extension()
                    .is_some_and(|extension| extension == "toml")
            {
                Some(PROFILES_DIRECTORY)
            } else {
                None
            };
            home.map(|home| {
                Issue::new(
                    format!("{PROJECT_DIRECTORY}/{name}"),
                    format!("is not read: move it into {PROJECT_DIRECTORY}/{home}/"),
                )
            })
        });
    let shadowed = names_in(&profiles_folder(root).join(DEFAULTS_FOLDER), "")
        .into_iter()
        .map(|name| {
            Issue::new(
                format!("{PROJECT_DIRECTORY}/{PROFILES_DIRECTORY}/{DEFAULTS_FOLDER}/{name}.toml"),
                format!("is never found: {DEFAULTS_FOLDER}/ names pinax's own profiles; move it up a level"),
            )
        });
    let mut issues: Vec<Issue> = loose.chain(shadowed).collect();
    issues.sort_by(|a, b| a.origin.cmp(&b.origin));

    issues
}

/// Loads profiles through their `extends`, remembering the chain being
/// followed so that a cycle is reported rather than followed forever.
struct Loader<'a> {
    folders: &'a Folders,
    chain: Vec<ProfileSource>,
    sources: &'a mut Vec<ProfileSource>,
    issues: &'a mut Vec<Issue>,
}

impl Loader<'_> {
    /// The settings `found` makes: its parents', in order, with its own
    /// laid over them.
    fn load(&mut self, found: Found) -> Result<Table, ProjectError> {
        let settings = if self.chain.contains(&found.source) {
            let cycle: Vec<String> = self
                .chain
                .iter()
                .chain(std::iter::once(&found.source))
                .map(ToString::to_string)
                .collect();

            Err(ProjectError::ExtendsCycle(cycle.join(" → ")))
        } else {
            self.load_unvisited(found)
        };

        settings
    }

    fn load_unvisited(&mut self, found: Found) -> Result<Table, ProjectError> {
        let origin = found.source.to_string();
        let mut table = read_source(&found.source)?;
        let parents = take_extends(&mut table, &origin)?;
        lint(&table, &BASE_TABLE, "", &origin, self.issues);

        self.chain.push(found.source.clone());
        let mut settings = Table::new();
        for parent in parents {
            check_name(&parent, &origin)?;
            // A profile extending its own name extends the next one out.
            let beyond = (parent == found.name).then_some(found.place);
            let parent_found = self.folders.find(&parent, beyond).ok_or_else(|| {
                ProjectError::ProfileNotFound {
                    name: parent.clone(),
                    looked_in: self.folders.looked_in(),
                }
            })?;
            merge(&mut settings, self.load(parent_found)?);
        }
        self.chain.pop();

        self.sources.push(found.source);
        merge(&mut settings, table);

        Ok(settings)
    }
}

fn read_source(source: &ProfileSource) -> Result<Table, ProjectError> {
    let origin = source.to_string();
    let text = match source {
        ProfileSource::Base => defaults::BASE.to_owned(),
        ProfileSource::Default(name) => defaults::profile(name).unwrap_or_default().to_owned(),
        ProfileSource::File(path) => {
            std::fs::read_to_string(path).map_err(|error| ProjectError::Read {
                path: path.clone(),
                source: error,
            })?
        }
        ProfileSource::Document => String::new(),
    };
    let table = text.parse::<Table>().map_err(|error| ProjectError::Toml {
        origin,
        source: Box::new(error),
    })?;

    Ok(table)
}

/// Removes `extends` from a profile and returns the names it gives.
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

/// Reports the keys of `table` that the base does not define, and the
/// values whose kind differs from the base's. `[editor.dark]` may overlay
/// any table, so it is checked against the whole of the base.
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
                lint(value_table, &BASE_TABLE, &key_path, origin, issues);
            }
            (None, _) => {
                let moved = DOCUMENT_KEYS
                    .iter()
                    .find(|(moved, _)| *moved == key_path)
                    .map(|(_, to)| format!("{key_path}: {to}"));
                issues.push(Issue::new(
                    origin,
                    moved.unwrap_or_else(|| format!("{key_path} is not read by pinax")),
                ));
            }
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

    /// A project holding `profiles`, each a name and its text.
    fn project(profiles: &[(&str, &str)]) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        write_all(&profiles_folder(root.path()), profiles);

        root
    }

    /// Writes each profile into `folder`, making the folders its name needs.
    fn write_all(folder: &Path, profiles: &[(&str, &str)]) {
        std::fs::create_dir_all(folder).unwrap();
        for (name, text) in profiles {
            let path = folder.join(format!("{name}.toml"));
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
    }

    fn resolve(root: &Path, name: Option<&str>) -> (Result<Profile, ProjectError>, Vec<Issue>) {
        let mut issues = Vec::new();
        let profile = Profile::resolve_among(root, None, name, &mut issues);

        (profile, issues)
    }

    fn text(profile: &Profile, key: &str) -> Option<String> {
        profile
            .setting(key)
            .and_then(Value::as_str)
            .map(str::to_owned)
    }

    #[test]
    fn a_project_without_a_profile_is_set_as_pinaxs_article() {
        let root = project(&[]);
        let resolved = resolve(root.path(), None).0.unwrap();
        let defaults = Profile::defaults();
        assert_eq!(resolved.name, "article");
        assert_eq!(resolved.file, None);
        assert_eq!(
            resolved.sources,
            [
                ProfileSource::Base,
                ProfileSource::Default("article".to_owned())
            ]
        );
        assert_eq!(defaults.settings, resolved.settings);
        assert_eq!(defaults.sources, resolved.sources);
    }

    #[test]
    fn a_profile_overrides_the_base_and_keeps_the_rest() {
        let root = project(&[("article", "[typography]\nbase_size = \"12pt\"\n")]);
        let (profile, issues) = resolve(root.path(), None);
        let profile = profile.unwrap();

        assert_eq!(
            text(&profile, "typography.base_size").as_deref(),
            Some("12pt")
        );
        assert_eq!(
            profile
                .setting("typography.line_height")
                .and_then(Value::as_float),
            Some(1.55)
        );
        assert_eq!(
            profile.file,
            Some(profiles_folder(root.path()).join("article.toml"))
        );
        assert_eq!(issues, []);
    }

    #[test]
    fn extends_names_a_profile_lays_it_beneath_and_the_child_wins() {
        let root = project(&[
            (
                "house",
                "[typography]\nbase_size = \"12pt\"\nline_height = 1.4\n",
            ),
            (
                "letter",
                "extends = \"house\"\n[typography]\nbase_size = \"10pt\"\n",
            ),
        ]);
        let profile = resolve(root.path(), Some("letter")).0.unwrap();

        assert_eq!(
            text(&profile, "typography.base_size").as_deref(),
            Some("10pt")
        );
        assert_eq!(
            profile
                .setting("typography.line_height")
                .and_then(Value::as_float),
            Some(1.4)
        );
        let folder = profiles_folder(root.path());
        assert_eq!(
            profile.sources,
            [
                ProfileSource::Base,
                ProfileSource::File(folder.join("house.toml")),
                ProfileSource::File(folder.join("letter.toml")),
            ]
        );
    }

    #[test]
    fn the_writers_profiles_serve_every_project_and_a_projects_own_comes_first() {
        let root = project(&[("article", "[typography]\nbase_size = \"12pt\"\n")]);
        let writer = tempfile::tempdir().unwrap();
        write_all(
            writer.path(),
            &[
                ("article", "[typography]\nbase_size = \"9pt\"\n"),
                (
                    "journals/prl",
                    "extends = \"defaults/physical-review\"\n[typography]\nbase_size = \"10pt\"\n",
                ),
                ("defaults/book", "[typography]\nbase_size = \"30pt\"\n"),
            ],
        );
        std::fs::write(writer.path().join("notes.txt"), "").unwrap();
        write_all(writer.path(), &[("_old/book", ""), (".hidden", "")]);
        let resolve_with = |root: &Path, name: Option<&str>| {
            Profile::resolve_among(root, Some(writer.path()), name, &mut Vec::new())
        };
        let size = |name: Option<&str>| {
            text(
                &resolve_with(root.path(), name).unwrap(),
                "typography.base_size",
            )
        };
        assert_eq!(
            size(None).as_deref(),
            Some("12pt"),
            "the project's own first"
        );
        assert_eq!(size(Some("journals/prl")).as_deref(), Some("10pt"));
        assert_eq!(
            size(Some("defaults/book")).as_deref(),
            Some("11pt"),
            "defaults/ is pinax's own, whatever the folder holds"
        );
        assert_eq!(
            available_among(root.path(), Some(writer.path())),
            [
                "article",
                "journals/prl",
                "defaults/article",
                "defaults/book",
                "defaults/jhep",
                "defaults/physical-review",
            ]
        );

        let bare = project(&[]);
        let profile = resolve_with(bare.path(), None).unwrap();
        assert_eq!(profile.file, Some(writer.path().join("article.toml")));
        assert!(matches!(
            Profile::resolve_among(bare.path(), None, Some("journals/prl"), &mut Vec::new()),
            Err(ProjectError::ProfileNotFound { .. })
        ));
    }

    #[test]
    fn a_profile_only_this_device_has_is_reported_and_a_projects_own_is_not() {
        let writer = tempfile::tempdir().unwrap();
        write_all(writer.path(), &[("thesis", "")]);
        let issues_for = |root: &Path, name: &str| {
            let mut issues = Vec::new();
            Profile::resolve_among(root, Some(writer.path()), Some(name), &mut issues).unwrap();

            issues
        };

        let bare = project(&[]);
        let issues = issues_for(bare.path(), "thesis");
        assert_eq!(issues.len(), 1);
        assert_eq!(
            issues[0].origin,
            writer.path().join("thesis.toml").display().to_string()
        );
        assert!(issues[0].message.contains(".pinax/profiles/"));

        let extending = project(&[("mine", "extends = \"thesis\"\n")]);
        assert_eq!(
            issues_for(extending.path(), "mine").len(),
            1,
            "one it extends"
        );

        let own = project(&[("thesis", "")]);
        assert_eq!(issues_for(own.path(), "thesis"), []);
        assert_eq!(issues_for(own.path(), "defaults/book"), []);
    }

    #[test]
    fn a_profile_extending_its_own_name_extends_the_next_one_out() {
        let root = project(&[(
            "article",
            "extends = \"article\"\n[typography]\nbase_size = \"12pt\"\n",
        )]);
        let writer = tempfile::tempdir().unwrap();
        write_all(
            writer.path(),
            &[(
                "article",
                "extends = \"article\"\n[typography]\nline_height = 1.3\n",
            )],
        );
        let profile = Profile::resolve_among(
            root.path(),
            Some(writer.path()),
            Some("article"),
            &mut Vec::new(),
        )
        .unwrap();

        assert_eq!(
            profile.sources,
            [
                ProfileSource::Base,
                ProfileSource::Default("article".to_owned()),
                ProfileSource::File(writer.path().join("article.toml")),
                ProfileSource::File(profiles_folder(root.path()).join("article.toml")),
            ]
        );
        assert_eq!(
            text(&profile, "typography.base_size").as_deref(),
            Some("12pt")
        );
        assert_eq!(
            profile
                .setting("typography.line_height")
                .and_then(Value::as_float),
            Some(1.3)
        );
        assert_eq!(
            profile
                .setting("layout.design.title_pages")
                .and_then(Value::as_bool),
            Some(false),
            "pinax's article beneath both"
        );
        let bare = project(&[]);
        let article = resolve(bare.path(), Some("article")).0.unwrap();
        assert_eq!(
            article.sources[1],
            ProfileSource::Default("article".to_owned())
        );
    }

    #[test]
    fn a_profile_is_named_and_never_by_its_file() {
        let root = project(&[("journal", "extends = \"book.toml\"\n")]);
        assert!(matches!(
            resolve(root.path(), Some("journal")).0,
            Err(ProjectError::InvalidProfileName { .. })
        ));
        for name in ["book.toml", "../book", "journals//prl", ".hidden"] {
            assert!(
                matches!(
                    resolve(root.path(), Some(name)).0,
                    Err(ProjectError::InvalidProfileName { .. })
                ),
                "{name}"
            );
        }
    }

    #[test]
    fn a_profile_that_is_nowhere_is_an_error_whoever_names_it() {
        let root = project(&[("journal", "extends = \"nature\"\n")]);
        assert!(matches!(
            resolve(root.path(), Some("journal")).0,
            Err(ProjectError::ProfileNotFound { .. })
        ));
        let missing = resolve(root.path(), Some("thesis")).0;
        let message = missing
            .err()
            .map_or_else(String::new, |error| error.to_string());
        assert!(message.contains("pinax's defaults"), "{message}");
        assert!(matches!(
            resolve(root.path(), Some("defaults/nature")).0,
            Err(ProjectError::ProfileNotFound { .. })
        ));
    }

    #[test]
    fn a_cycle_of_extends_is_an_error() {
        let root = project(&[("a", "extends = \"b\"\n"), ("b", "extends = \"a\"\n")]);
        let (profile, _) = resolve(root.path(), Some("a"));

        assert!(matches!(profile, Err(ProjectError::ExtendsCycle(_))));
    }

    #[test]
    fn keys_pinax_does_not_read_and_keys_of_a_document_are_reported() {
        let root = project(&[(
            "article",
            "[typography]\nbase_size = 11\nline_height = 2\n[output.pdf]\nengine = \"weasyprint\"\n\
             [bibliography]\nreferences_file = \"works.toml\"\n",
        )]);
        let (_, issues) = resolve(root.path(), None);
        let messages: Vec<&str> = issues.iter().map(|issue| issue.message.as_str()).collect();

        assert_eq!(messages.len(), 3, "{messages:?}");
        assert!(
            messages[0]
                .starts_with("bibliography.references_file: the references belong to the document")
        );
        assert_eq!(messages[1], "output is not read by pinax");
        assert_eq!(
            messages[2],
            "typography.base_size should be a string, not a number"
        );
    }

    #[test]
    fn the_dark_theme_may_overlay_any_table() {
        let root = project(&[(
            "article",
            "[editor.dark.typography.headings]\nheading_color = \"#ffffff\"\n",
        )]);
        let (_, issues) = resolve(root.path(), None);

        assert_eq!(issues, []);
    }

    #[test]
    fn a_documents_own_style_is_laid_over_its_profile_last() {
        let root = project(&[(
            "article",
            "[typography]\nbase_size = \"12pt\"\nline_height = 1.4\n",
        )]);
        let style: Table = "[typography]\nbase_size = \"13pt\"\n[nonsense]\nkey = 1\n"
            .parse()
            .unwrap();
        let mut issues = Vec::new();
        let profile = resolve(root.path(), None)
            .0
            .unwrap()
            .with_style(Some(&style), &mut issues);

        assert_eq!(
            text(&profile, "typography.base_size").as_deref(),
            Some("13pt")
        );
        assert_eq!(
            profile
                .setting("typography.line_height")
                .and_then(Value::as_float),
            Some(1.4)
        );
        assert_eq!(profile.sources.last(), Some(&ProfileSource::Document));
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].origin, "+document.toml [style]");
        let plain = resolve(root.path(), None)
            .0
            .unwrap()
            .with_style(None, &mut issues);
        assert_ne!(plain.sources.last(), Some(&ProfileSource::Document));
    }

    #[test]
    fn a_profile_left_loose_or_under_defaults_is_reported() {
        let root = project(&[("defaults/book", ""), ("book", "")]);
        std::fs::write(root.path().join(".pinax/article.toml"), "").unwrap();
        std::fs::write(root.path().join(".pinax/lexicon.txt"), "").unwrap();
        std::fs::write(root.path().join(".pinax/notes.md"), "").unwrap();
        // The project's own file, its id and whether it syncs, is no profile.
        std::fs::write(root.path().join(".pinax/project.toml"), "").unwrap();
        let issues = misplaced(root.path());
        let origins: Vec<&str> = issues.iter().map(|issue| issue.origin.as_str()).collect();

        assert_eq!(
            origins,
            [
                ".pinax/article.toml",
                ".pinax/lexicon.txt",
                ".pinax/profiles/defaults/book.toml"
            ]
        );
        assert!(issues[0].message.contains(".pinax/profiles/"));
        assert!(issues[1].message.contains(".pinax/lexicon/"));
        assert_eq!(misplaced(project(&[("book", "")]).path()), []);
    }
}
