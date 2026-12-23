//! Profiles: how a document is set. A profile's name says where it is kept,
//! before a colon: `user:` for the project's own, in its `.beresta/profiles/`,
//! and the writer's, in `profiles/` in the configuration folder; `beresta:` for
//! beresta's own, `beresta:article` and `beresta:book`; `external:` for the library
//! of journals' and publishers' built into beresta, as
//! `external:physical-review`. Within its place a profile is named by its
//! path there without the extension, as `user:journals/prl` for
//! `journals/prl.toml`. A name without a colon is looked for nearest first:
//! the project's, the writer's, beresta's own, then the external library.
//! Names are read in any case.
//!
//! A profile may extend others by name, and every profile rests on the base,
//! which sets every key, so every key has a value and every value has one
//! source. A profile that extends its own name extends the next one of that
//! name further out: a project's `article` that extends `article` extends the
//! writer's, or beresta's. A document's own `[style]`, in its `+document.toml`,
//! is laid over the profile last.
//!
//! A profile says how a document is set, and names no file of any one
//! document, so it can be handed from one writer, or one journal, to another.

use std::fmt;
use std::path::{Path, PathBuf};

use toml::{Table, Value};

use crate::defaults::{self, BASE_TABLE, Builtin, DEFAULTS_FOLDER, Shelf};
use crate::issues::Issue;
use crate::project::error::ProjectError;
use crate::project::paths::{
    DOCUMENT_FILE, LEXICON_DIRECTORY, LIBRARY_FILE, PROFILES_DIRECTORY, PROJECT_DIRECTORY,
    PROJECT_FILE,
};

/// Where a project's lexicon was kept before it was a folder.
const OLD_LEXICON_FILE: &str = "lexicon.txt";

/// The profile used when neither `--as` nor `+document.toml` names one.
pub const DEFAULT_PROFILE: &str = "article";

/// Keys that belong elsewhere than a profile, with where they now go, so a
/// profile that still sets one is told so: the references to the document,
/// and the window's dark colors to the theme.
const MOVED_KEYS: [(&str, &str); 4] = [
    (
        "bibliography.references_file",
        "the references belong to the document: name the file as `references` in the [document] table of +document.toml",
    ),
    (
        "editor.dark",
        "the window's dark colors belong to the theme, chosen under View › Appearance; a profile's colors are print's",
    ),
    (
        "editor.theme",
        "the theme is chosen under View › Appearance, not by the profile",
    ),
    (
        "editor.page_background",
        "the paper the window shows is the theme's, chosen under View › Appearance",
    ),
];

/// Where a profile is kept: the word before the colon of its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Collection {
    /// The project's own and the writer's, `user:<name>`.
    User,
    /// beresta's own, `beresta:<name>`.
    Beresta,
    /// The journals' and publishers' built into beresta, `external:<name>`.
    External,
}

impl Collection {
    /// Every collection, in the order a name without a colon is looked for.
    pub const ALL: [Self; 3] = [Self::User, Self::Beresta, Self::External];

    /// The word before the colon.
    #[must_use]
    pub const fn prefix(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Beresta => "beresta",
            Self::External => "external",
        }
    }

    /// What a person reads, as a menu heads the collection's profiles.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::User => "User",
            Self::Beresta => "Beresta",
            Self::External => "External",
        }
    }

    /// The collection whose word is `prefix`, whatever its case.
    fn from_prefix(prefix: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|collection| collection.prefix().eq_ignore_ascii_case(prefix))
    }

    /// The collection that is `shelf`.
    const fn of_shelf(shelf: Shelf) -> Self {
        match shelf {
            Shelf::Beresta => Self::Beresta,
            Shelf::External => Self::External,
        }
    }
}

/// A profile the project can be set through, as a menu lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    /// Its full name, as `beresta:article` or `user:journals/prl`.
    pub name: String,
    /// What a person reads, as `Article`, or the name within its place for
    /// the writer's own.
    pub title: String,
    /// Where it is kept.
    pub collection: Collection,
}

/// A resolved profile: its name, where it came from, and its settings.
#[derive(Clone, Debug)]
pub struct Profile {
    /// The profile's full name, as `beresta:article` or `user:article`.
    pub name: String,
    /// Its file, or none when it is built into beresta.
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
    /// A profile built into beresta: its shelf and its name there.
    Builtin(Shelf, String),
    /// A profile file.
    File(PathBuf),
    /// The document's own style, the `[style]` table of `+document.toml`.
    Document,
}

impl fmt::Display for ProfileSource {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Base => write!(formatter, "the base"),
            Self::Builtin(place, name) => write!(formatter, "{}:{name}", place.prefix()),
            Self::File(path) => write!(formatter, "{}", path.display()),
            Self::Document => write!(formatter, "{DOCUMENT_FILE} [style]"),
        }
    }
}

/// How far out a profile was found: the project's, the writer's, beresta's
/// own, or the external library's. A profile that extends its own name looks
/// further out than its own place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Place {
    Project,
    Writer,
    Beresta,
    External,
}

impl Place {
    const fn collection(self) -> Collection {
        match self {
            Self::Project | Self::Writer => Collection::User,
            Self::Beresta => Collection::Beresta,
            Self::External => Collection::External,
        }
    }
}

/// A profile's name as written, read: the collection it names, if it names
/// one, and its name there.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Asked {
    collection: Option<Collection>,
    name: String,
}

impl Asked {
    /// Reads the name `written`, which `origin` wrote. The old name of a
    /// profile built into beresta, `defaults/<name>`, is still read, and
    /// added to `issues` with the name to write instead.
    fn read(written: &str, origin: &str, issues: &mut Vec<Issue>) -> Result<Self, ProjectError> {
        let invalid = || ProjectError::InvalidProfileName {
            origin: origin.to_owned(),
            name: written.to_owned(),
        };
        let old = written
            .get(..DEFAULTS_FOLDER.len() + 1)
            .filter(|start| start.eq_ignore_ascii_case(&format!("{DEFAULTS_FOLDER}/")))
            .map(|start| &written[start.len()..]);
        let (collection, name) = match (written.split_once(':'), old) {
            (Some((prefix, name)), _) => (
                Some(Collection::from_prefix(prefix).ok_or_else(invalid)?),
                name,
            ),
            (None, Some(name)) => {
                let shelf = Shelf::ALL
                    .into_iter()
                    .find(|shelf| shelf.find(name).is_some())
                    .unwrap_or(Shelf::Beresta);
                let collection = Collection::of_shelf(shelf);
                issues.push(Issue::new(
                    written,
                    format!(
                        "is the old name of {}:{}: write that instead",
                        collection.prefix(),
                        name.to_ascii_lowercase()
                    ),
                ));
                (Some(collection), name)
            }
            (None, None) => (None, written),
        };
        let is_part =
            |part: &str| !part.is_empty() && !part.starts_with('.') && !part.contains('\\');
        let is_name = name.split('/').all(is_part)
            && Path::new(name)
                .extension()
                .is_none_or(|extension| !extension.eq_ignore_ascii_case("toml"));
        if is_name {
            Ok(Self {
                collection,
                name: name.to_owned(),
            })
        } else {
            Err(invalid())
        }
    }

    /// Whether this names `found` by its own name, so that it means the next
    /// one of that name further out.
    fn is_own_name_of(&self, found: &Found) -> bool {
        self.name.eq_ignore_ascii_case(&found.name)
    }

    /// The name as written in full, for a message.
    fn written(&self) -> String {
        self.collection.map_or_else(
            || self.name.clone(),
            |collection| format!("{}:{}", collection.prefix(), self.name),
        )
    }
}

/// A profile found: its source, its name within its place, and how far out
/// it was found.
#[derive(Clone, Debug)]
struct Found {
    source: ProfileSource,
    name: String,
    place: Place,
}

impl Found {
    /// Its full name, as `beresta:article`.
    fn full_name(&self) -> String {
        format!("{}:{}", self.place.collection().prefix(), self.name)
    }
}

/// The folders profiles are found in.
#[derive(Clone, Debug)]
struct Folders {
    project: Option<PathBuf>,
    writer: Option<PathBuf>,
}

impl Folders {
    /// The profile `asked` names, looked for nearest first and, when
    /// `beyond` is given, only further out than it.
    fn find(&self, asked: &Asked, beyond: Option<Place>) -> Option<Found> {
        let files = [
            (Place::Project, self.project.as_ref()),
            (Place::Writer, self.writer.as_ref()),
        ];
        let in_files = files.into_iter().filter_map(|(place, folder)| {
            let file = folder.and_then(|folder| file_in(folder, &asked.name));
            file.map(|(path, name)| Found {
                source: ProfileSource::File(path),
                name,
                place,
            })
        });
        let built_in = [
            (Place::Beresta, Shelf::Beresta),
            (Place::External, Shelf::External),
        ]
        .into_iter()
        .filter_map(|(place, shelf)| {
            shelf.find(&asked.name).map(|builtin| Found {
                source: ProfileSource::Builtin(shelf, builtin.name.to_owned()),
                name: builtin.name.to_owned(),
                place,
            })
        });
        let found = in_files.chain(built_in).find(|found| {
            beyond.is_none_or(|beyond| found.place > beyond)
                && asked
                    .collection
                    .is_none_or(|collection| collection == found.place.collection())
        });

        found
    }

    /// Where a profile `asked` names was looked for, for a message.
    fn looked_in(&self, asked: &Asked) -> String {
        let is_looked =
            |collection: Collection| asked.collection.is_none_or(|asked| asked == collection);
        let folders: Vec<String> = [&self.project, &self.writer]
            .into_iter()
            .flatten()
            .filter(|_| is_looked(Collection::User))
            .map(|folder| format!("{}", folder.display()))
            .chain(
                [
                    (Collection::Beresta, "beresta's own"),
                    (Collection::External, "the external library"),
                ]
                .into_iter()
                .filter(|(collection, _)| is_looked(*collection))
                .map(|(_, place)| place.to_owned()),
            )
            .collect();

        folders.join(", ")
    }
}

/// The profile file called `name` in `folder`, whatever its case, and its
/// name as the folder writes it.
fn file_in(folder: &Path, name: &str) -> Option<(PathBuf, String)> {
    let found = names_in(folder, "")
        .into_iter()
        .find(|each| each.eq_ignore_ascii_case(name))
        .map(|each| (folder.join(format!("{each}.toml")), each));

    found
}

/// Whether the name, within the writer's folder, is one of beresta's
/// profiles written out there, for reading, which are not the writer's.
fn is_written_out(name: &str) -> bool {
    Shelf::ALL
        .iter()
        .map(|shelf| shelf.prefix())
        .chain([DEFAULTS_FOLDER])
        .any(|folder| {
            name.split_once('/')
                .is_some_and(|(first, _)| first.eq_ignore_ascii_case(folder))
        })
}

impl Profile {
    /// Resolves the profile called `name` for the project at `root`, or
    /// [`DEFAULT_PROFILE`] when none is named, which beresta always has. Keys a
    /// source sets that beresta does not read, or sets to a value of the wrong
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

    /// beresta's own default profile alone, as a note in no project is set.
    #[must_use]
    pub fn defaults() -> Self {
        let folders = Folders {
            project: None,
            writer: None,
        };
        let name = format!("{}:{DEFAULT_PROFILE}", Collection::Beresta.prefix());

        resolve_in(&folders, &name, "the default", &mut Vec::new()).unwrap_or_else(|_| Self {
            name,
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
    let asked = Asked::read(name, origin, issues)?;
    let found = folders
        .find(&asked, None)
        .ok_or_else(|| ProjectError::ProfileNotFound {
            name: asked.written(),
            looked_in: folders.looked_in(&asked),
        })?;
    let file = match &found.source {
        ProfileSource::File(path) => Some(path.clone()),
        _ => None,
    };
    let full_name = found.full_name();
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
        name: full_name,
        file,
        sources,
        settings,
    })
}

/// The folder of the project's own profiles, `.beresta/profiles/`.
#[must_use]
pub fn profiles_folder(root: &Path) -> PathBuf {
    root.join(PROJECT_DIRECTORY).join(PROFILES_DIRECTORY)
}

/// The profiles the project at `root` can be set through, in the order a
/// menu lists them: beresta's own, then the project's and the writer's, each
/// name once, then the external library.
#[must_use]
pub fn available(root: &Path) -> Vec<Listed> {
    available_among(root, crate::config::profiles().as_deref())
}

/// The profiles as [`available`] gives them, with the writer's profiles in
/// `writer`.
#[must_use]
pub fn available_among(root: &Path, writer: Option<&Path>) -> Vec<Listed> {
    let mut names = names_in(&profiles_folder(root), "");
    if let Some(writer) = writer {
        names.extend(
            names_in(writer, "")
                .into_iter()
                .filter(|name| !is_written_out(name)),
        );
    }
    names.sort_by_key(|name| name.to_lowercase());
    names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    let user = names.into_iter().map(|name| Listed {
        name: format!("{}:{name}", Collection::User.prefix()),
        title: name,
        collection: Collection::User,
    });
    let shelved = |shelf: Shelf| {
        let collection = Collection::of_shelf(shelf);
        shelf
            .profiles()
            .iter()
            .map(move |builtin: &Builtin| Listed {
                name: format!("{}:{}", collection.prefix(), builtin.name),
                title: builtin.title.to_owned(),
                collection,
            })
    };

    shelved(Shelf::Beresta)
        .chain(user)
        .chain(shelved(Shelf::External))
        .collect()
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
/// words: a profile, or a lexicon, left loose in `.beresta/`, which is no
/// longer read.
#[must_use]
pub fn misplaced(root: &Path) -> Vec<Issue> {
    let anchor = root.join(PROJECT_DIRECTORY);
    let mut issues: Vec<Issue> = std::fs::read_dir(&anchor)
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
                && name != LIBRARY_FILE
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
        })
        .collect();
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
            let asked = Asked::read(&parent, &origin, self.issues)?;
            // A profile extending its own name extends the next one out.
            let beyond = asked.is_own_name_of(&found).then_some(found.place);
            let parent_found =
                self.folders
                    .find(&asked, beyond)
                    .ok_or_else(|| ProjectError::ProfileNotFound {
                        name: asked.written(),
                        looked_in: self.folders.looked_in(&asked),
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
        ProfileSource::Builtin(shelf, name) => shelf
            .find(name)
            .map_or_else(String::new, |builtin| builtin.text.to_owned()),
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
/// values whose kind differs from the base's.
fn lint(table: &Table, defaults: &Table, path: &str, origin: &str, issues: &mut Vec<Issue>) {
    for (key, value) in table {
        let key_path = if path.is_empty() {
            key.clone()
        } else {
            format!("{path}.{key}")
        };
        match (defaults.get(key), value) {
            (None, _) => {
                let moved = MOVED_KEYS
                    .iter()
                    .find(|(moved, _)| *moved == key_path)
                    .map(|(_, to)| format!("{key_path}: {to}"));
                issues.push(Issue::new(
                    origin,
                    moved.unwrap_or_else(|| format!("{key_path} is not read by beresta")),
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
    fn a_project_without_a_profile_is_set_as_berestas_article() {
        let root = project(&[]);
        let resolved = resolve(root.path(), None).0.unwrap();
        let defaults = Profile::defaults();
        assert_eq!(resolved.name, "beresta:article");
        assert_eq!(resolved.file, None);
        assert_eq!(
            resolved.sources,
            [
                ProfileSource::Base,
                ProfileSource::Builtin(Shelf::Beresta, "article".to_owned())
            ]
        );
        assert_eq!(defaults.name, "beresta:article");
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
                    "extends = \"external:physical-review\"\n[typography]\nbase_size = \"10pt\"\n",
                ),
                ("beresta/book", "[typography]\nbase_size = \"30pt\"\n"),
                ("external/jhep", ""),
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
            size(Some("beresta:book")).as_deref(),
            Some("11pt"),
            "beresta: is beresta's own, whatever the writer's folder holds"
        );
        let listed = available_among(root.path(), Some(writer.path()));
        let names: Vec<&str> = listed.iter().map(|each| each.name.as_str()).collect();
        assert_eq!(
            names[..4],
            [
                "beresta:article",
                "beresta:book",
                "user:article",
                "user:journals/prl",
            ],
            "beresta's own written out in the writer's folder are not the writer's"
        );
        assert!(names[4..].iter().all(|name| name.starts_with("external:")));
        assert!(names.contains(&"external:physical-review"));
        assert_eq!(
            (listed[1].title.as_str(), listed[1].collection),
            ("Book", Collection::Beresta)
        );
        assert_eq!(
            (listed[3].title.as_str(), listed[3].collection),
            ("journals/prl", Collection::User)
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
        assert!(issues[0].message.contains(".beresta/profiles/"));

        let extending = project(&[("mine", "extends = \"thesis\"\n")]);
        assert_eq!(
            issues_for(extending.path(), "mine").len(),
            1,
            "one it extends"
        );

        let own = project(&[("thesis", "")]);
        assert_eq!(issues_for(own.path(), "thesis"), []);
        assert_eq!(issues_for(own.path(), "beresta:book"), []);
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
                ProfileSource::Builtin(Shelf::Beresta, "article".to_owned()),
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
            "beresta's article beneath both"
        );
        let bare = project(&[]);
        let article = resolve(bare.path(), Some("article")).0.unwrap();
        assert_eq!(
            article.sources[1],
            ProfileSource::Builtin(Shelf::Beresta, "article".to_owned())
        );
        assert_eq!(profile.name, "user:article");
    }

    #[test]
    fn a_profile_is_named_and_never_by_its_file() {
        let root = project(&[("journal", "extends = \"book.toml\"\n")]);
        assert!(matches!(
            resolve(root.path(), Some("journal")).0,
            Err(ProjectError::InvalidProfileName { .. })
        ));
        for name in [
            "book.toml",
            "book.TOML",
            "../book",
            "journals//prl",
            ".hidden",
            "defaults:book",
            "beresta:",
        ] {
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
        assert!(message.contains("beresta's own"), "{message}");
        assert!(message.contains("the external library"), "{message}");
        let message = resolve(root.path(), Some("beresta:nature"))
            .0
            .err()
            .map_or_else(String::new, |error| error.to_string());
        assert_eq!(
            message,
            "no profile named beresta:nature: looked in beresta's own"
        );
        assert!(matches!(
            resolve(root.path(), Some("defaults/nature")).0,
            Err(ProjectError::ProfileNotFound { .. })
        ));
        assert!(
            matches!(
                resolve(root.path(), Some("user:article")).0,
                Err(ProjectError::ProfileNotFound { .. })
            ),
            "user: is the project's and the writer's alone"
        );
    }

    #[test]
    fn a_cycle_of_extends_is_an_error() {
        let root = project(&[("a", "extends = \"b\"\n"), ("b", "extends = \"a\"\n")]);
        let (profile, _) = resolve(root.path(), Some("a"));

        assert!(matches!(profile, Err(ProjectError::ExtendsCycle(_))));
    }

    #[test]
    fn keys_beresta_does_not_read_and_keys_of_a_document_are_reported() {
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
        assert_eq!(messages[1], "output is not read by beresta");
        assert_eq!(
            messages[2],
            "typography.base_size should be a string, not a number"
        );
    }

    #[test]
    fn a_profile_that_sets_dark_colors_is_told_they_belong_to_the_theme() {
        let root = project(&[(
            "article",
            "[editor.dark.typography.headings]\nheading_color = \"#ffffff\"\n",
        )]);
        let (_, issues) = resolve(root.path(), None);
        let messages: Vec<&str> = issues.iter().map(|issue| issue.message.as_str()).collect();

        assert_eq!(messages.len(), 1);
        assert!(
            messages[0].starts_with("editor.dark: the window's dark colors belong to the theme")
        );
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
    fn a_name_says_where_the_profile_is_kept_in_any_case_and_bare_looks_nearest_first() {
        let root = project(&[
            ("Thesis", "[typography]\nbase_size = \"13pt\"\n"),
            ("jhep", "[typography]\nbase_size = \"14pt\"\n"),
        ]);
        let named = |name: &str| {
            let profile = resolve(root.path(), Some(name)).0.unwrap();
            (profile.name.clone(), text(&profile, "typography.base_size"))
        };
        assert_eq!(
            named("user:thesis"),
            ("user:Thesis".to_owned(), Some("13pt".to_owned())),
            "the file's own name"
        );
        assert_eq!(named("THESIS").0, "user:Thesis");
        assert_eq!(
            named("jhep"),
            ("user:jhep".to_owned(), Some("14pt".to_owned())),
            "the project's own before the library"
        );
        assert_eq!(
            named("External:JHEP"),
            ("external:jhep".to_owned(), Some("10.95pt".to_owned()))
        );
        assert_eq!(named("Beresta:Book").0, "beresta:book");
        assert_eq!(named("physical-review").0, "external:physical-review");
    }

    #[test]
    fn every_built_in_profile_resolves_with_no_problems() {
        let root = project(&[]);
        for listed in available_among(root.path(), None) {
            let (profile, issues) = resolve(root.path(), Some(&listed.name));
            assert_eq!(
                profile.map(|profile| profile.name).ok(),
                Some(listed.name.clone())
            );
            assert_eq!(issues, [], "{}", listed.name);
        }
    }

    #[test]
    fn the_old_name_of_a_built_in_profile_is_read_and_reported() {
        let root = project(&[("journal", "extends = \"defaults/jhep\"\n")]);
        let (profile, issues) = resolve(root.path(), Some("defaults/Physical-Review"));
        assert_eq!(profile.unwrap().name, "external:physical-review");
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].origin, "defaults/Physical-Review");
        assert_eq!(
            issues[0].message,
            "is the old name of external:physical-review: write that instead"
        );
        let (profile, issues) = resolve(root.path(), Some("journal"));
        assert_eq!(
            profile.unwrap().sources[1],
            ProfileSource::Builtin(Shelf::External, "jhep".to_owned())
        );
        assert_eq!(
            issues[0].message,
            "is the old name of external:jhep: write that instead"
        );
        let (profile, issues) = resolve(root.path(), Some("defaults/book"));
        assert_eq!(profile.unwrap().name, "beresta:book");
        assert!(issues[0].message.contains("beresta:book"));
    }

    #[test]
    fn a_profile_left_loose_is_reported() {
        let root = project(&[("book", "")]);
        std::fs::write(root.path().join(".beresta/article.toml"), "").unwrap();
        std::fs::write(root.path().join(".beresta/lexicon.txt"), "").unwrap();
        std::fs::write(root.path().join(".beresta/notes.md"), "").unwrap();
        // The project's own file, its id and whether it syncs, is no profile.
        std::fs::write(root.path().join(".beresta/project.toml"), "").unwrap();
        // Nor is the file that makes a folder a library.
        std::fs::write(root.path().join(".beresta/library.toml"), "").unwrap();
        let issues = misplaced(root.path());
        let origins: Vec<&str> = issues.iter().map(|issue| issue.origin.as_str()).collect();

        assert_eq!(origins, [".beresta/article.toml", ".beresta/lexicon.txt"]);
        assert!(issues[0].message.contains(".beresta/profiles/"));
        assert!(issues[1].message.contains(".beresta/lexicon/"));
        assert_eq!(misplaced(project(&[("book", "")]).path()), []);
    }
}
