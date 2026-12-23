//! A library: a folder of works to read and cite, kept apart from any
//! project. What makes a folder a library is `.beresta/library.toml`, which
//! holds its settings; beside it are three files, each with one kind of
//! thing in it:
//!
//! - `+library.toml`, the catalog: every work, books and articles alike, as
//!   a `[[papers]]` entry, in the format a project's references are kept in;
//! - `+vocabulary.toml`, the words the catalog's entries are filed under:
//!   its areas, kinds, and tags, each defined in a line;
//! - `+groups.toml`, the groups: a name and the handles of the works in it,
//!   so a group points at works and holds no file.
//!
//! The files themselves lie anywhere in the folder, under any name: an entry
//! names its file by its path from the library's root. A name pattern is a
//! standard to rename by when asked, never a rule a file must keep.

pub mod names;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer, Serialize};

use crate::issues::Issue;
use crate::project::paths::{LIBRARY_FILE, PROJECT_DIRECTORY};

/// The catalog's file, at the library's root.
pub const CATALOG_FILE: &str = "+library.toml";

/// The vocabulary's file, at the library's root.
pub const VOCABULARY_FILE: &str = "+vocabulary.toml";

/// The groups' file, at the library's root.
pub const GROUPS_FILE: &str = "+groups.toml";

/// The endings of the files a library holds works in.
pub const WORK_EXTENSIONS: [&str; 3] = ["pdf", "djvu", "epub"];

/// What the groups' file says of itself.
const GROUPS_HEADER: &str = "# The groups of this library: each a name and the handles of the works in it.\n\
# A group points at works; deleting one deletes no file.\n";

/// A failure to read or change a library.
#[derive(Debug, thiserror::Error)]
pub enum LibraryError {
    /// The folder has no `.beresta/library.toml`.
    #[error("{0} is not a library: it has no .beresta/library.toml")]
    NotALibrary(PathBuf),
    /// A file could not be read.
    #[error("could not read {path}: {source}")]
    Read {
        /// The file.
        path: PathBuf,
        /// Why.
        source: std::io::Error,
    },
    /// A file could not be written, or a work's file moved.
    #[error("could not write {path}: {source}")]
    Write {
        /// The file.
        path: PathBuf,
        /// Why.
        source: std::io::Error,
    },
    /// A file is not TOML of the shape expected.
    #[error("{path}: {message}")]
    Toml {
        /// The file.
        path: PathBuf,
        /// What is wrong with it.
        message: String,
    },
    /// No work has the handle.
    #[error("no work in the library is called {0}")]
    NoWork(String),
    /// No group has the name.
    #[error("no group is called {0}")]
    NoGroup(String),
    /// A group already has the name, or the name is empty.
    #[error("a group cannot be called {0:?}: the name is empty or taken")]
    GroupName(String),
}

/// One work of the catalog.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Work {
    /// The handle a citation names it by: `[@page-1993]`.
    pub handle: String,
    /// Its file, by its path from the library's root; none when the library
    /// has no copy. A work kept elsewhere names it from the home folder,
    /// written from `~`.
    #[serde(default, alias = "file_name", deserialize_with = "nonempty")]
    pub file: Option<String>,
    /// Whether its file is kept outside the library, on this device alone,
    /// as `local = false` says: `local`, the default, means the file is in
    /// the library, and so in its sync.
    #[serde(default, rename = "local", deserialize_with = "elsewhere")]
    pub is_kept_elsewhere: bool,
    /// The year, written as a number or as text.
    #[serde(default, deserialize_with = "year")]
    pub year: Option<String>,
    /// The title.
    #[serde(default)]
    pub title: String,
    /// The authors, as they are printed.
    #[serde(default)]
    pub authors: String,
    /// Where it appeared: a journal and its volume and pages, or a publisher.
    #[serde(default, deserialize_with = "nonempty")]
    pub publication: Option<String>,
    /// Its arXiv identifier.
    #[serde(default, deserialize_with = "nonempty")]
    pub arxiv: Option<String>,
    /// Its DOI.
    #[serde(default, deserialize_with = "nonempty")]
    pub doi: Option<String>,
    /// Its address.
    #[serde(default, deserialize_with = "nonempty")]
    pub url: Option<String>,
    /// The one area it is filed under.
    #[serde(default, deserialize_with = "nonempty")]
    pub area: Option<String>,
    /// What kind of work it is: `article`, `book`, `lectures`, and so on.
    #[serde(default, deserialize_with = "nonempty")]
    pub kind: Option<String>,
    /// Its tags, the most telling first.
    #[serde(default)]
    pub tags: Vec<String>,
}

impl Work {
    /// Whether it is a book, which the library shelves apart.
    #[must_use]
    pub fn is_book(&self) -> bool {
        self.kind.as_deref() == Some("book")
    }

    /// Its text as a search reads it: its handle, year, authors, title,
    /// publication, and tags, folded to lowercase ASCII.
    fn searched(&self) -> String {
        let parts = [
            self.handle.as_str(),
            self.year.as_deref().unwrap_or_default(),
            self.authors.as_str(),
            self.title.as_str(),
            self.publication.as_deref().unwrap_or_default(),
            &self.tags.join(" "),
        ];

        folded(&parts.join(" "))
    }
}

/// A word of the vocabulary, with its definition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Term {
    /// The word, as entries write it.
    pub name: String,
    /// What it means, in a line.
    pub description: String,
}

/// The words a library's entries are filed under.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Vocabulary {
    /// The areas, one to a work.
    pub areas: Vec<Term>,
    /// The kinds of work.
    pub kinds: Vec<Term>,
    /// The tags.
    pub tags: Vec<Term>,
}

/// A group: a name, and the handles of the works in it, in the order they
/// were added.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    /// Its name.
    pub name: String,
    /// The handles of its works.
    #[serde(default)]
    pub works: Vec<String>,
}

/// Which shelf a search looks on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shelf {
    /// Every work.
    #[default]
    All,
    /// The books.
    Books,
    /// Everything but the books.
    Articles,
}

/// What a search asks for: every word of `text` somewhere in a work, every
/// tag on it, on the shelf, and in the group when one is named.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    /// Words, each to be found in the handle, year, authors, title,
    /// publication, or tags.
    pub text: String,
    /// Tags, each of which the work must carry.
    pub tags: Vec<String>,
    /// The shelf.
    pub shelf: Shelf,
    /// A group, by name, the work must be in.
    pub group: Option<String>,
}

/// One file to rename, and the name it would take.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rename {
    /// The work.
    pub handle: String,
    /// Its file now, from the library's root.
    pub from: String,
    /// The file it would become, in the same folder.
    pub to: String,
}

/// A library, read.
#[derive(Clone, Debug)]
pub struct Library {
    /// Its folder.
    pub root: PathBuf,
    /// The pattern its files are named by.
    pub pattern: String,
    /// Its works, in the catalog's order.
    pub works: Vec<Work>,
    /// Its words.
    pub vocabulary: Vocabulary,
    /// Its groups.
    pub groups: Vec<Group>,
    /// The files in its folder no work names, from its root.
    pub loose: Vec<String>,
    /// What is wrong in it, short of stopping it from being read.
    pub issues: Vec<Issue>,
    /// The catalog's text, which a change edits in place so that its
    /// layout and comments are kept.
    catalog: String,
}

#[derive(Deserialize, Default)]
struct Settings {
    #[serde(default)]
    names: NameSettings,
}

#[derive(Deserialize, Default)]
struct NameSettings {
    pattern: Option<String>,
}

#[derive(Deserialize)]
struct CatalogFile {
    #[serde(default)]
    papers: Vec<Work>,
}

#[derive(Deserialize, Default)]
struct VocabularyFile {
    #[serde(default)]
    areas: BTreeMap<String, String>,
    #[serde(default)]
    kinds: BTreeMap<String, String>,
    #[serde(default)]
    tags: BTreeMap<String, String>,
}

#[derive(Deserialize, Serialize, Default)]
struct GroupsFile {
    #[serde(default)]
    groups: Vec<Group>,
}

/// Whether `folder` is a library.
#[must_use]
pub fn is_library(folder: &Path) -> bool {
    folder.join(PROJECT_DIRECTORY).join(LIBRARY_FILE).is_file()
}

/// The first library directly inside `folder`, by name: where a device
/// keeps the library its projects cite from.
#[must_use]
pub fn find_in(folder: &Path) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| is_library(path))
        .collect();
    found.sort();

    found.into_iter().next()
}

/// `text` folded for search: lowercase ASCII.
fn folded(text: &str) -> String {
    deunicode::deunicode(text).to_lowercase()
}

fn read_optional(path: &Path) -> Result<Option<String>, LibraryError> {
    let text = if path.is_file() {
        Some(
            fs::read_to_string(path).map_err(|source| LibraryError::Read {
                path: path.to_path_buf(),
                source,
            })?,
        )
    } else {
        None
    };

    Ok(text)
}

fn parsed<T: for<'de> Deserialize<'de>>(path: &Path, text: &str) -> Result<T, LibraryError> {
    toml::from_str(text).map_err(|error| LibraryError::Toml {
        path: path.to_path_buf(),
        message: error.message().to_owned(),
    })
}

fn write(path: &Path, text: &str) -> Result<(), LibraryError> {
    fs::write(path, text).map_err(|source| LibraryError::Write {
        path: path.to_path_buf(),
        source,
    })
}

fn terms(map: BTreeMap<String, String>) -> Vec<Term> {
    map.into_iter()
        .map(|(name, description)| Term { name, description })
        .collect()
}

impl Library {
    /// Reads the library at `root`. A catalog, vocabulary, or groups file
    /// that is missing is read as empty.
    ///
    /// # Errors
    ///
    /// The folder is not a library, or one of its files cannot be read or is
    /// not of the shape expected.
    pub fn open(root: &Path) -> Result<Self, LibraryError> {
        let settings_path = root.join(PROJECT_DIRECTORY).join(LIBRARY_FILE);
        let settings: Settings = match read_optional(&settings_path)? {
            Some(text) => parsed(&settings_path, &text)?,
            None => Err(LibraryError::NotALibrary(root.to_path_buf()))?,
        };
        let catalog_path = root.join(CATALOG_FILE);
        let catalog = read_optional(&catalog_path)?.unwrap_or_default();
        let works = parsed::<CatalogFile>(&catalog_path, &catalog)?.papers;
        let vocabulary_path = root.join(VOCABULARY_FILE);
        let vocabulary = match read_optional(&vocabulary_path)? {
            Some(text) => parsed::<VocabularyFile>(&vocabulary_path, &text)?,
            None => VocabularyFile::default(),
        };
        let groups_path = root.join(GROUPS_FILE);
        let groups = match read_optional(&groups_path)? {
            Some(text) => parsed::<GroupsFile>(&groups_path, &text)?.groups,
            None => Vec::new(),
        };
        let mut library = Self {
            root: root.to_path_buf(),
            pattern: settings
                .names
                .pattern
                .unwrap_or_else(|| names::DEFAULT_PATTERN.to_owned()),
            works,
            vocabulary: Vocabulary {
                areas: terms(vocabulary.areas),
                kinds: terms(vocabulary.kinds),
                tags: terms(vocabulary.tags),
            },
            groups,
            loose: Vec::new(),
            issues: Vec::new(),
            catalog,
        };
        library.loose = library.loose_files();
        library.issues = library.checked();

        Ok(library)
    }

    /// The work called `handle`.
    #[must_use]
    pub fn work(&self, handle: &str) -> Option<&Work> {
        self.works.iter().find(|work| work.handle == handle)
    }

    /// Where the file of `work` is on this device, when it is here.
    #[must_use]
    pub fn path_of(&self, work: &Work) -> Option<PathBuf> {
        self.place_of(work).filter(|path| path.is_file())
    }

    /// Where the file of `work` belongs, here or not: in the library, or,
    /// for a work kept elsewhere, under the home folder.
    fn place_of(&self, work: &Work) -> Option<PathBuf> {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        work.file.as_ref().and_then(|file| {
            if work.is_kept_elsewhere {
                elsewhere_at(file, home.as_deref())
            } else {
                Some(self.root.join(file))
            }
        })
    }

    /// The works the query asks for, oldest first, and by authors within a
    /// year.
    #[must_use]
    pub fn find(&self, query: &Query) -> Vec<&Work> {
        let words: Vec<String> = folded(&query.text)
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        let group: Option<BTreeSet<&str>> = query.group.as_ref().map(|name| {
            self.groups
                .iter()
                .filter(|group| &group.name == name)
                .flat_map(|group| group.works.iter().map(String::as_str))
                .collect()
        });
        let mut found: Vec<&Work> = self
            .works
            .iter()
            .filter(|work| match query.shelf {
                Shelf::All => true,
                Shelf::Books => work.is_book(),
                Shelf::Articles => !work.is_book(),
            })
            .filter(|work| {
                group
                    .as_ref()
                    .is_none_or(|group| group.contains(work.handle.as_str()))
            })
            .filter(|work| query.tags.iter().all(|tag| work.tags.contains(tag)))
            .filter(|work| {
                let searched = work.searched();
                words.iter().all(|word| searched.contains(word.as_str()))
            })
            .collect();
        found.sort_by(|a, b| {
            let key = |work: &Work| {
                (
                    work.year.clone().unwrap_or_default(),
                    names::authors_token(&work.authors),
                )
            };
            key(a).cmp(&key(b))
        });

        found
    }

    /// The tags among `works`, each with how many of them carry it, the most
    /// carried first.
    #[must_use]
    pub fn tags_among(works: &[&Work]) -> Vec<(String, usize)> {
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for tag in works.iter().flat_map(|work| work.tags.iter()) {
            *counts.entry(tag.as_str()).or_default() += 1;
        }
        let mut tags: Vec<(String, usize)> = counts
            .into_iter()
            .map(|(tag, count)| (tag.to_owned(), count))
            .collect();
        tags.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

        tags
    }

    /// The entry of `handle` as the catalog writes it, from its `[[papers]]`
    /// line, for copying into a project's references.
    #[must_use]
    pub fn entry_text(&self, handle: &str) -> Option<String> {
        entry_span(&self.catalog, handle).map(|(start, end)| {
            let mut text = self.catalog[start..end].trim_end().to_owned();
            text.push('\n');
            text
        })
    }

    // ------------------------------------------------------------------
    // Groups
    // ------------------------------------------------------------------

    /// Makes a group called `name` of the works `handles`.
    ///
    /// # Errors
    ///
    /// The name is empty or taken, a handle names no work, or the groups'
    /// file cannot be written.
    pub fn make_group(&mut self, name: &str, handles: &[String]) -> Result<(), LibraryError> {
        let name = name.trim();
        if name.is_empty() || self.groups.iter().any(|group| group.name == name) {
            Err(LibraryError::GroupName(name.to_owned()))?;
        }
        self.known(handles)?;
        self.groups.push(Group {
            name: name.to_owned(),
            works: Vec::new(),
        });
        self.add_to_group(name, handles)
    }

    /// Adds the works `handles` to the group `name`, after the works it has;
    /// a work already in it stays where it is.
    ///
    /// # Errors
    ///
    /// There is no such group, a handle names no work, or the groups' file
    /// cannot be written.
    pub fn add_to_group(&mut self, name: &str, handles: &[String]) -> Result<(), LibraryError> {
        self.known(handles)?;
        let group = self.group_mut(name)?;
        for handle in handles {
            if !group.works.contains(handle) {
                group.works.push(handle.clone());
            }
        }
        self.save_groups()
    }

    /// Takes the works `handles` out of the group `name`.
    ///
    /// # Errors
    ///
    /// There is no such group, or the groups' file cannot be written.
    pub fn remove_from_group(
        &mut self,
        name: &str,
        handles: &[String],
    ) -> Result<(), LibraryError> {
        let group = self.group_mut(name)?;
        group.works.retain(|handle| !handles.contains(handle));
        self.save_groups()
    }

    /// Renames the group `name` to `new_name`.
    ///
    /// # Errors
    ///
    /// There is no such group, the new name is empty or taken, or the
    /// groups' file cannot be written.
    pub fn rename_group(&mut self, name: &str, new_name: &str) -> Result<(), LibraryError> {
        let new_name = new_name.trim();
        let is_taken = self.groups.iter().any(|group| group.name == new_name);
        if new_name.is_empty() || (is_taken && new_name != name) {
            Err(LibraryError::GroupName(new_name.to_owned()))?;
        }
        new_name.clone_into(&mut self.group_mut(name)?.name);
        self.save_groups()
    }

    /// Deletes the group `name`: its list of works, never their files.
    ///
    /// # Errors
    ///
    /// There is no such group, or the groups' file cannot be written.
    pub fn delete_group(&mut self, name: &str) -> Result<(), LibraryError> {
        let count = self.groups.len();
        self.groups.retain(|group| group.name != name);
        if self.groups.len() == count {
            Err(LibraryError::NoGroup(name.to_owned()))?;
        }
        self.save_groups()
    }

    fn group_mut(&mut self, name: &str) -> Result<&mut Group, LibraryError> {
        self.groups
            .iter_mut()
            .find(|group| group.name == name)
            .ok_or_else(|| LibraryError::NoGroup(name.to_owned()))
    }

    fn known(&self, handles: &[String]) -> Result<(), LibraryError> {
        let unknown = handles.iter().find(|handle| self.work(handle).is_none());

        unknown.map_or(Ok(()), |handle| Err(LibraryError::NoWork(handle.clone())))
    }

    fn save_groups(&self) -> Result<(), LibraryError> {
        let file = GroupsFile {
            groups: self.groups.clone(),
        };
        let body = toml::to_string(&file).map_err(|error| LibraryError::Toml {
            path: self.root.join(GROUPS_FILE),
            message: error.to_string(),
        })?;

        write(
            &self.root.join(GROUPS_FILE),
            &format!("{GROUPS_HEADER}\n{body}"),
        )
    }

    // ------------------------------------------------------------------
    // Names
    // ------------------------------------------------------------------

    /// The renames that would bring every file on this device to the name
    /// `pattern` gives its work, each kept in its folder and its ending:
    /// none for a file already so named, and none where two works would take
    /// one name or a file of that name is already there, which are left as
    /// they are and said in the issues returned.
    #[must_use]
    pub fn renames(&self, pattern: &str) -> (Vec<Rename>, Vec<Issue>) {
        let mut renames = Vec::new();
        let mut issues = Vec::new();
        let mut taken: BTreeSet<String> = BTreeSet::new();
        // A work kept elsewhere is named where it is kept, not here.
        for work in self
            .works
            .iter()
            .filter(|work| !work.is_kept_elsewhere && self.path_of(work).is_some())
        {
            let from = work.file.clone().unwrap_or_default();
            let path = Path::new(&from);
            let ending = path.extension().map_or_else(String::new, |extension| {
                format!(".{}", extension.to_string_lossy())
            });
            let folder = path
                .parent()
                .map(|folder| folder.to_string_lossy().into_owned())
                .filter(|folder| !folder.is_empty());
            let to = names::name_for(work, pattern).map(|name| match &folder {
                Some(folder) => format!("{folder}/{name}{ending}"),
                None => format!("{name}{ending}"),
            });
            match to {
                None => issues.push(Issue::new(
                    &work.handle,
                    format!("the pattern {pattern} cannot name it"),
                )),
                Some(to) if to == from => {}
                Some(to) if taken.contains(&to) || self.root.join(&to).exists() => {
                    issues.push(Issue::new(
                        &work.handle,
                        format!("{to} is taken, so {from} keeps its name"),
                    ));
                }
                Some(to) => {
                    taken.insert(to.clone());
                    renames.push(Rename {
                        handle: work.handle.clone(),
                        from,
                        to,
                    });
                }
            }
        }

        (renames, issues)
    }

    /// Makes the renames `renames`, moving each file and writing its new
    /// path into its entry, the catalog otherwise kept as written.
    ///
    /// # Errors
    ///
    /// A file cannot be moved, or the catalog written; the renames made
    /// before it are kept in the catalog.
    pub fn rename(&mut self, renames: &[Rename]) -> Result<(), LibraryError> {
        let mut failure = None;
        for rename in renames {
            if failure.is_none() {
                let to = self.root.join(&rename.to);
                let moved = fs::rename(self.root.join(&rename.from), &to);
                match moved {
                    Ok(()) => self.set_file(&rename.handle, &rename.to),
                    Err(source) => failure = Some(LibraryError::Write { path: to, source }),
                }
            }
        }
        write(&self.root.join(CATALOG_FILE), &self.catalog)?;
        self.loose = self.loose_files();

        failure.map_or(Ok(()), Err)
    }

    /// Makes `pattern` the one the library's files are named by.
    ///
    /// # Errors
    ///
    /// The settings cannot be written.
    pub fn set_pattern(&mut self, pattern: &str) -> Result<(), LibraryError> {
        let path = self.root.join(PROJECT_DIRECTORY).join(LIBRARY_FILE);
        let text = read_optional(&path)?.unwrap_or_default();
        let line = format!("pattern = {}", toml::Value::String(pattern.to_owned()));
        let lines: Vec<&str> = text.lines().collect();
        let at = lines
            .iter()
            .position(|line| line.trim_start().starts_with("pattern"));
        let table = lines.iter().position(|line| line.trim() == "[names]");
        let mut lines: Vec<String> = lines.iter().map(|line| (*line).to_owned()).collect();
        match (at, table) {
            (Some(at), _) => lines[at] = line,
            (None, Some(table)) => lines.insert(table + 1, line),
            (None, None) => {
                lines.push("[names]".to_owned());
                lines.push(line);
            }
        }
        let written = lines.join("\n") + "\n";
        write(&path, written.trim_start())?;
        pattern.clone_into(&mut self.pattern);

        Ok(())
    }

    /// Writes `file` as the path of `handle`'s file in the catalog's text,
    /// in place of the path it had, or after its handle when it had none.
    fn set_file(&mut self, handle: &str, file: &str) {
        if let Some((start, end)) = entry_span(&self.catalog, handle) {
            let line = format!("file = {}", toml::Value::String(file.to_owned()));
            let entry = &self.catalog[start..end];
            let mut lines: Vec<String> = entry.lines().map(str::to_owned).collect();
            let at = lines.iter().position(|line| {
                let trimmed = line.trim_start();
                trimmed.starts_with("file =") || trimmed.starts_with("file_name =")
            });
            if let Some(at) = at {
                lines[at] = line;
            } else {
                let after = lines
                    .iter()
                    .position(|line| line.trim_start().starts_with("handle"))
                    .map_or(lines.len(), |at| at + 1);
                lines.insert(after, line);
            }
            let mut replaced = lines.join("\n");
            if entry.ends_with('\n') {
                replaced.push('\n');
            }
            self.catalog.replace_range(start..end, &replaced);
            if let Some(work) = self.works.iter_mut().find(|work| work.handle == handle) {
                work.file = Some(file.to_owned());
            }
        }
    }

    // ------------------------------------------------------------------
    // Checks
    // ------------------------------------------------------------------

    /// The files of works in the folder no entry names, from its root,
    /// leaving out hidden and `_` paths.
    fn loose_files(&self) -> Vec<String> {
        let named: BTreeSet<&str> = self
            .works
            .iter()
            .filter_map(|work| work.file.as_deref())
            .collect();
        let mut loose = Vec::new();
        let mut pending = vec![(String::new(), self.root.clone())];
        while let Some((prefix, folder)) = pending.pop() {
            for entry in fs::read_dir(&folder)
                .into_iter()
                .flatten()
                .filter_map(Result::ok)
            {
                let name = entry.file_name().to_string_lossy().into_owned();
                let path = format!("{prefix}{name}");
                let is_seen = !name.starts_with('.') && !name.starts_with('_');
                let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
                let is_work = Path::new(&name).extension().is_some_and(|extension| {
                    WORK_EXTENSIONS.contains(&extension.to_string_lossy().to_lowercase().as_str())
                });
                if is_seen && is_folder {
                    pending.push((format!("{path}/"), entry.path()));
                } else if is_seen && is_work && !named.contains(path.as_str()) {
                    loose.push(path);
                }
            }
        }
        loose.sort();

        loose
    }

    /// What is wrong in the library: a handle given twice, a file named
    /// that is not there, a word no vocabulary defines, a group naming a
    /// work the catalog lacks.
    fn checked(&self) -> Vec<Issue> {
        let mut issues = Vec::new();
        let mut seen = BTreeSet::new();
        let defined = |terms: &[Term], word: &str| terms.iter().any(|term| term.name == word);
        let has_vocabulary = !self.vocabulary.tags.is_empty();
        for work in &self.works {
            let origin = &work.handle;
            if !seen.insert(work.handle.as_str()) {
                issues.push(Issue::new(origin, "this handle appears more than once"));
            }
            if let Some(file) = &work.file
                && self.path_of(work).is_none()
            {
                issues.push(Issue::new(origin, format!("its file {file} is not here")));
            }
            if has_vocabulary {
                let words = [
                    (
                        &self.vocabulary.areas,
                        work.area.iter().collect::<Vec<_>>(),
                        "area",
                    ),
                    (&self.vocabulary.kinds, work.kind.iter().collect(), "kind"),
                    (&self.vocabulary.tags, work.tags.iter().collect(), "tag"),
                ];
                for (terms, used, what) in words {
                    for word in used.into_iter().filter(|word| !defined(terms, word)) {
                        issues.push(Issue::new(
                            origin,
                            format!("the {what} {word} is not in the vocabulary"),
                        ));
                    }
                }
            }
        }
        for group in &self.groups {
            for handle in group
                .works
                .iter()
                .filter(|handle| self.work(handle).is_none())
            {
                issues.push(Issue::new(
                    &group.name,
                    format!("the group names {handle}, which is not in the catalog"),
                ));
            }
        }

        issues
    }
}

/// Where the entry of `handle` lies in a catalog's text: from its
/// `[[papers]]` line to the next one, or to the end.
fn entry_span(catalog: &str, handle: &str) -> Option<(usize, usize)> {
    let mut starts: Vec<usize> = catalog
        .match_indices("[[papers]]")
        .map(|(at, _)| at)
        .filter(|at| *at == 0 || catalog[..*at].ends_with('\n'))
        .collect();
    starts.push(catalog.len());
    let wanted = format!("handle = {}", toml::Value::String(handle.to_owned()));
    let span = starts
        .windows(2)
        .map(|pair| (pair[0], pair[1]))
        .find(|(start, end)| {
            catalog[*start..*end]
                .lines()
                .any(|line| line.trim() == wanted)
        });

    span
}

/// Copies the entry `entry`, a catalog's text for one work, into the
/// references file at `path`, made when there is none, unless a work of that
/// handle is in it already. Whether it was copied.
///
/// # Errors
///
/// The file cannot be read or written, or is not of the catalog's shape.
pub fn add_reference(path: &Path, handle: &str, entry: &str) -> Result<bool, LibraryError> {
    let text = read_optional(path)?.unwrap_or_default();
    let present = parsed::<CatalogFile>(path, &text)?
        .papers
        .iter()
        .any(|work| work.handle == handle);
    if !present {
        let mut written = text.trim_end().to_owned();
        if !written.is_empty() {
            written.push_str("\n\n");
        }
        written.push_str(entry.trim_end());
        written.push('\n');
        write(path, &written)?;
    }

    Ok(!present)
}

/// The references file a project new to citing is given.
pub use crate::project::paths::REFERENCES_FILE;

/// The library this device's projects cite from: the first library in the
/// folder projects arrive in, `~/Beresta` unless the settings say otherwise.
#[must_use]
pub fn of_device(settings: &crate::history::Settings) -> Option<PathBuf> {
    settings
        .projects_folder()
        .and_then(|folder| find_in(&folder))
}

impl Library {
    /// Cites the work `handle` in the document at `project`: copies its
    /// entry into the document's references, the file its `+document.toml`
    /// names, or, when it names none, the nearest `+references.toml` up to
    /// the project's root, or else a new one beside it, which it is then
    /// made to name. A project keeps its own copy of what it cites, so that it builds
    /// on a device without the library. Whether the entry was copied, which
    /// it is not when the project has it already.
    ///
    /// # Errors
    ///
    /// No work has the handle, or the project's files cannot be read or
    /// written.
    pub fn cite(&self, project: &Path, handle: &str) -> Result<bool, LibraryError> {
        let entry = self
            .entry_text(handle)
            .ok_or_else(|| LibraryError::NoWork(handle.to_owned()))?;
        let document_path = project.join(crate::project::paths::DOCUMENT_FILE);
        let document = read_optional(&document_path)?.unwrap_or_default();
        let named = parsed::<toml::Table>(&document_path, &document)?
            .get("document")
            .and_then(|table| table.get("references"))
            .and_then(|value| value.as_str())
            .map(str::to_owned);
        // A references file nearer than the project's root, such as one the
        // project keeps for all its documents, is found without being named.
        let root = crate::project::find_root(project).unwrap_or_else(|_| project.to_path_buf());
        let nearest = project
            .ancestors()
            .take_while(|directory| directory.starts_with(&root))
            .map(|directory| directory.join(REFERENCES_FILE))
            .find(|file| file.is_file());
        if named.is_none() && nearest.is_none() {
            let line = format!(
                "references = {}",
                toml::Value::String(REFERENCES_FILE.to_owned())
            );
            let written = if document.lines().any(|line| line.trim() == "[document]") {
                document.replacen("[document]", &format!("[document]\n{line}"), 1)
            } else {
                format!("[document]\n{line}\n\n{document}")
            };
            write(&document_path, &(written.trim_end().to_owned() + "\n"))?;
        }
        let references = named.as_deref().map_or_else(
            || nearest.unwrap_or_else(|| project.join(REFERENCES_FILE)),
            |file| project.join(file),
        );

        add_reference(&references, handle, &entry)
    }
}

fn nonempty<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    let text = Option::<String>::deserialize(deserializer)?;

    Ok(text.filter(|text| !text.trim().is_empty()))
}

/// Where a file kept outside the library is: `file` itself when it is a
/// whole path, under `home` when written from `~`, and nowhere otherwise.
fn elsewhere_at(file: &str, home: Option<&Path>) -> Option<PathBuf> {
    match file.strip_prefix("~/") {
        Some(within) => home.map(|home| home.join(within)),
        None => Some(PathBuf::from(file)).filter(|path| path.is_absolute()),
    }
}

/// `local = false`, read as the work being kept elsewhere.
fn elsewhere<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    bool::deserialize(deserializer).map(|is_local| !is_local)
}

fn year<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Year {
        Number(i64),
        Text(String),
    }

    let year = Option::<Year>::deserialize(deserializer)?.map(|year| match year {
        Year::Number(number) => number.to_string(),
        Year::Text(text) => text,
    });

    Ok(year)
}

#[cfg(test)]
mod tests;
