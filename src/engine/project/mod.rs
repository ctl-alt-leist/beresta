//! Projects and their documents.
//!
//! Four things make up the writer's files. A *vault* is any folder opened,
//! which may hold projects side by side at any depth. A [`Project`] is a
//! folder holding `.beresta/`: one history, one sync, its profiles and fonts,
//! and one [`Document`] or more, its root's and each folder's within it that
//! holds `+document.toml`. A note belongs to the nearest document above it.
//! A document read into the model is a [`crate::document::model::Text`]. A document's contents and their order
//! come from the file tree ([`roles`], [`order`], [`tree`]) under the path rule
//! ([`paths`]); what the document is comes from `+document.toml`
//! ([`document_info`]); how it is set comes from its profile ([`profile`]);
//! and its citations from the bibliography the profile names
//! ([`bibliography`]). See `docs/2. Developer Guide/3. Projects.md`.

pub mod bibliography;
pub(crate) mod document_info;
pub(crate) mod error;
pub mod images;
pub mod links;
pub mod order;
pub mod paths;
pub mod portable;
pub mod profile;
pub mod roles;
pub mod structure;
pub mod titles;
pub(crate) mod tree;
pub mod unsynced;

use crate::files::{DOCUMENT_FILE, PROJECT_DIRECTORY, REFERENCES_FILE};
use std::path::{Path, PathBuf};

use toml::Value;

pub use bibliography::{Bibliography, Reference};
pub use document_info::{Author, Cover, DocumentInfo};
pub use error::ProjectError;
pub use profile::{Profile, ProfileSource};
pub use tree::{Entry, EntryKind, NotePlace};

use crate::issues::Issue;
use crate::project::paths::normalize;

/// A project: a folder holding `.beresta/`, with one history, one sync, its
/// profiles and fonts, and one document or more.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Project {
    /// The folder holding `.beresta/`.
    pub root: PathBuf,
}

impl Project {
    /// The project `start`, a file or folder, belongs to: the nearest folder
    /// from `start` upward that holds `.beresta/`.
    ///
    /// # Errors
    ///
    /// As [`find_root`].
    pub fn find(start: &Path) -> Result<Self, ProjectError> {
        find_root(start).map(|root| Self { root })
    }

    /// Its documents, each by its folder from the root: the root's own
    /// first, then each folder holding `+document.toml`.
    #[must_use]
    pub fn documents(&self) -> Vec<PathBuf> {
        documents(&self.root)
    }

    /// The projects within it, each by its folder. A project does not hold
    /// another: one within is left out of this one's contents, history, and
    /// sync, and is reported as a problem, since one folder tree with two
    /// histories and two syncs is never what the writer means. A document,
    /// a folder holding `+document.toml`, is how a project holds several.
    #[must_use]
    pub fn within(&self) -> Vec<PathBuf> {
        let mut found = Vec::new();
        projects_under(&self.root, Path::new(""), &mut found);

        found
    }

    /// The project it lies within, when it lies within one.
    #[must_use]
    pub fn around(&self) -> Option<Self> {
        self.root
            .parent()
            .and_then(|parent| Self::find(parent).ok())
    }
}

/// Gathers into `found` the projects in the folder `relative` of the project
/// at `root`, not looking within one found.
fn projects_under(root: &Path, relative: &Path, found: &mut Vec<PathBuf>) {
    let mut inner: Vec<PathBuf> = std::fs::read_dir(root.join(relative))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|item| item.path().is_dir())
        .map(|item| relative.join(item.file_name()))
        .filter(|path| paths::Membership::of(path).is_shared())
        .collect();
    inner.sort();
    for path in inner {
        if root.join(&path).join(PROJECT_DIRECTORY).is_dir() {
            found.push(path);
        } else {
            projects_under(root, &path, found);
        }
    }
}

/// A document of a project, read from its files: its information, its
/// profile, its bibliography, and its contents in document order.
#[derive(Clone, Debug)]
pub struct Document {
    /// The project it belongs to.
    pub project: Project,
    /// The document's folder, from the root: empty for the root's own
    /// document, or a folder holding `+document.toml`.
    pub base: PathBuf,
    /// What the document is, from `+document.toml`.
    pub info: DocumentInfo,
    /// How it is set.
    pub profile: Profile,
    /// What it cites from, when the profile names a bibliography.
    pub bibliography: Option<Bibliography>,
    /// The directories and notes of the document, in document order.
    pub contents: Vec<Entry>,
    /// The notes, in the order they compile, each with its place.
    pub notes: Vec<NotePlace>,
    /// The note a notebook was opened at, from the root: a notebook's note
    /// is a document of its own, so the document holds that note alone.
    pub alone: Option<PathBuf>,
    /// Problems found while reading that do not stop the work.
    pub issues: Vec<Issue>,
}

impl Document {
    /// Reads the document that `start`, a file or directory, belongs to,
    /// in its project, set with the profile called `profile`, or else the
    /// one its `+document.toml` names.
    ///
    /// # Errors
    ///
    /// When `start` is in no project, or the project's configuration or
    /// the document's contents cannot be read.
    pub fn open(start: &Path, profile: Option<&str>) -> Result<Self, ProjectError> {
        let project = Project::find(start)?;
        let root = project.root.clone();
        let folder = find_document(start)?;
        let base = folder.strip_prefix(&root).map_or_default(Path::to_path_buf);
        let mut issues = Vec::new();
        let info = DocumentInfo::read(&folder, &mut issues)?;
        let profile = Profile::resolve(&root, profile.or(info.profile.as_deref()), &mut issues)?
            .with_style(info.style.as_ref(), &mut issues);
        issues.extend(profile::misplaced(&root));
        // A references file that cannot be had, such as one another device
        // keeps, leaves the citations unresolved rather than the document
        // unbuilt.
        let references = references_of(&info, &root, &folder);
        let bibliography = references.and_then(
                |file| match Bibliography::read(&file, &mut issues) {
                    Ok(bibliography) => Some(bibliography),
                    Err(error) => {
                        issues.push(Issue::new(
                            crate::files::DOCUMENT_FILE,
                            format!("its references cannot be read, so citations are left unresolved: {error}"),
                        ));
                        None
                    }
                },
            );
        let mut contents = tree::read_contents(&root, &base)?;
        let mut notes = tree::note_places(&contents);
        let absolute = std::path::absolute(start)
            .map_or_else(|_| start.to_path_buf(), |path| normalize(&path));
        let relative = absolute
            .strip_prefix(&root)
            .map_or_default(Path::to_path_buf);
        let alone = notes
            .iter()
            .any(|place| place.relative == relative)
            .then_some(relative)
            .filter(|_| info.notebook);
        if let Some(note) = &alone {
            contents = tree::entry_at(&contents, note).into_iter().collect();
            notes.retain(|place| &place.relative == note);
        }

        Ok(Self {
            project,
            base,
            info,
            profile,
            bibliography,
            contents,
            notes,
            alone,
            issues,
        })
    }

    /// What builds as this document: its folder, or the note a notebook was
    /// opened at.
    #[must_use]
    pub fn target(&self) -> PathBuf {
        self.alone
            .as_ref()
            .map_or_else(|| self.folder(), |note| self.project.root.join(note))
    }

    /// The longest a paragraph's source line runs, from `[source]
    /// line_length`.
    #[must_use]
    pub fn line_length(&self) -> usize {
        let length = self
            .profile
            .setting("source.line_length")
            .and_then(Value::as_integer)
            .and_then(|length| usize::try_from(length).ok())
            .filter(|length| *length > 0)
            .unwrap_or(crate::document::format::wrap::DEFAULT_LINE_LENGTH);

        length
    }

    /// A note no document holds, as a document of its own: a scratch or
    /// auxiliary note in a project, or a note in a folder of no project. In
    /// a project it is set through the project's profile, `profile` when
    /// the project has one by that name, its references and figures found as
    /// the project's are; elsewhere through the defaults, as
    /// [`Document::in_defaults`] sets it.
    ///
    /// # Errors
    ///
    /// When the note's project cannot be read, among its faults a profile
    /// asked for that it lacks, or the path names no note.
    pub fn loose(note: &Path, profile: Option<&str>) -> Result<Self, ProjectError> {
        let absolute = absolute_note(note)?;
        // Only a note in no project is set in the defaults; any other fault
        // is the project's to say.
        let opened = Self::open(&absolute, profile).or_else(|error| match error {
            ProjectError::NotInProject(_) => Self::bare(&absolute),
            error => Err(error),
        });

        opened.map(|document| document.holding_alone(&absolute))
    }

    /// The note at `note` alone, set in the defaults from its own folder,
    /// whatever project it is in: how a note is shown when its project
    /// cannot be read.
    ///
    /// # Errors
    ///
    /// When the path names no note.
    pub fn in_defaults(note: &Path) -> Result<Self, ProjectError> {
        let absolute = absolute_note(note)?;

        Self::bare(&absolute).map(|document| document.holding_alone(&absolute))
    }

    /// An empty document in the defaults, rooted at the folder of `note`.
    fn bare(note: &Path) -> Result<Self, ProjectError> {
        let root = note
            .parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| ProjectError::NotInProject(note.to_path_buf()))?;

        Ok(Self {
            project: Project { root },
            base: PathBuf::new(),
            info: DocumentInfo::default(),
            profile: Profile::defaults(),
            bibliography: None,
            contents: Vec::new(),
            notes: Vec::new(),
            alone: None,
            issues: Vec::new(),
        })
    }

    /// This document made to hold the note at `note` and nothing else,
    /// numbered from the start and titled by its name unless it opens with
    /// a title of its own.
    fn holding_alone(mut self, note: &Path) -> Self {
        let relative = note
            .strip_prefix(&self.project.root)
            .map_or_else(|_| note.to_path_buf(), Path::to_path_buf);
        let name = relative
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        self.contents = vec![Entry {
            division: roles::Division::of(&name, &[name.as_str()]),
            name: name.clone(),
            relative: relative.clone(),
            kind: EntryKind::Note,
        }];
        self.notes = tree::note_places(&self.contents);
        self.base = PathBuf::new();
        // What builds as this document is the note itself.
        self.alone = Some(relative);
        self.info.title = Some(roles::title_of(&name).to_owned());
        // The project's cover is the document's, not this note's.
        self.info.cover = None;

        self
    }

    /// The document's folder.
    #[must_use]
    pub fn folder(&self) -> PathBuf {
        self.project.root.join(&self.base)
    }

    /// The document's title, or its folder's name when it has none, the
    /// order's prefix left off a document within the project.
    #[must_use]
    pub fn title(&self) -> String {
        let title = self.info.title.clone().unwrap_or_else(|| {
            let name = self
                .folder()
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
            if self.base.as_os_str().is_empty() {
                name
            } else {
                roles::title_of(&name).to_owned()
            }
        });

        title
    }
}

/// The folder of the document `start` belongs to: the nearest directory,
/// from `start` upward within its project, that holds `+document.toml`, or
/// else the project's root, whose document holds what no other does.
///
/// # Errors
///
/// As [`find_root`].
pub fn find_document(start: &Path) -> Result<PathBuf, ProjectError> {
    let root = find_root(start)?;
    let absolute =
        std::path::absolute(start).map_or_else(|_| start.to_path_buf(), |path| normalize(&path));
    let folder = absolute
        .ancestors()
        .take_while(|directory| directory.starts_with(&root) && *directory != root)
        .find(|directory| directory.join(DOCUMENT_FILE).is_file())
        .map_or(root.clone(), Path::to_path_buf);

    Ok(folder)
}

/// What builds as the document `note` belongs to: its document's folder, or
/// the note itself when that document is a notebook, whose notes are each a
/// document of their own.
///
/// # Errors
///
/// As [`find_document`].
pub fn document_target(note: &Path) -> Result<PathBuf, ProjectError> {
    let folder = find_document(note)?;
    let is_notebook = DocumentInfo::read(&folder, &mut Vec::new()).is_ok_and(|info| info.notebook);
    let target = if is_notebook && note.is_file() {
        note.to_path_buf()
    } else {
        folder
    };

    Ok(target)
}

/// The documents of the project at `root`, each by its folder from the
/// root: the root's own first, then each folder holding `+document.toml`,
/// in the order the tree lists them. A project within it is its own, and
/// its documents are not listed.
#[must_use]
pub fn documents(root: &Path) -> Vec<PathBuf> {
    let mut found = vec![PathBuf::new()];
    documents_under(root, Path::new(""), &mut found);

    found
}

/// Gathers into `found` the documents in the folder `relative` of the
/// project at `root`, in the order the tree lists them.
fn documents_under(root: &Path, relative: &Path, found: &mut Vec<PathBuf>) {
    let mut inner: Vec<String> = std::fs::read_dir(root.join(relative))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|item| item.path().is_dir())
        .map(|item| item.file_name().to_string_lossy().into_owned())
        .filter(|name| paths::Membership::of(&relative.join(name)).is_shared())
        .filter(|name| {
            !root
                .join(relative)
                .join(name)
                .join(PROJECT_DIRECTORY)
                .is_dir()
        })
        .collect();
    order::sort_in_document_order(&mut inner, |name| name);
    for name in inner {
        let path = relative.join(name);
        if root.join(&path).join(DOCUMENT_FILE).is_file() {
            found.push(path.clone());
        }
        documents_under(root, &path, found);
    }
}

/// The file of the references of the document in `folder`, of the project
/// at `root`: the one its `+document.toml` names, from its folder, or else
/// the nearest `+references.toml`, from its folder up to the project's
/// root, so that one at the project serves every document under it.
#[must_use]
pub fn references_of(document: &DocumentInfo, root: &Path, folder: &Path) -> Option<PathBuf> {
    let named = document
        .references
        .as_deref()
        .map(|file| (!file.is_empty()).then(|| normalize(&folder.join(file))));

    named.unwrap_or_else(|| {
        folder
            .ancestors()
            .take_while(|directory| directory.starts_with(root))
            .map(|directory| directory.join(REFERENCES_FILE))
            .find(|file| file.is_file())
    })
}

/// Makes a project named `name` in the folder `projects`, as a document of one
/// note: its `.beresta/`, a `+document.toml` titled with its name, and a note
/// of that name opening with it as its heading. Gives the note.
///
/// # Errors
///
/// The name is empty, is a path, or is hidden, scratch, or auxiliary; a file
/// of that name is there already; or the project cannot be written.
pub fn make(projects: &Path, name: &str) -> Result<PathBuf, ProjectError> {
    let name = name.trim();
    // A project syncs to every system, so its name is one every system keeps.
    let is_plain =
        !name.is_empty() && portable::fault(name).is_none() && !name.starts_with(['.', '+', '_']);
    let root = projects.join(name);
    let made = if !is_plain {
        Err(ProjectError::Unnamable(name.to_owned()))
    } else if root.exists() {
        Err(ProjectError::Taken(name.to_owned()))
    } else {
        write_new(&root, name)
    };

    made
}

/// Writes the files of a new project named `name` at `root`; gives its note.
fn write_new(root: &Path, name: &str) -> Result<PathBuf, ProjectError> {
    let anchor = root.join(PROJECT_DIRECTORY);
    std::fs::create_dir_all(&anchor)
        .map_err(|source| crate::files::FileError::new(&anchor, source))?;
    let information =
        titles::with_title("", name).map_err(|source| ProjectError::Unchangeable {
            origin: DOCUMENT_FILE.to_owned(),
            source: Box::new(source),
        })?;
    crate::files::write_atomically(&root.join(DOCUMENT_FILE), information.as_bytes())?;
    let note = root.join(format!("{name}.md"));
    let heading = titles::with_heading("", name);
    crate::files::write_atomically(&note, format!("{heading}\n").as_bytes())?;

    Ok(note)
}

/// The root of the project `start` belongs to: the nearest directory, from
/// `start` upward, that holds `.beresta/`. A relative `start` is taken from
/// the current directory, and symlinks keep the names they were given.
///
/// # Errors
///
/// When the current directory cannot be read, or no directory above
/// `start` holds `.beresta/`.
pub fn find_root(start: &Path) -> Result<PathBuf, ProjectError> {
    let absolute = std::path::absolute(start).map_err(|source| ProjectError::Read {
        path: start.to_path_buf(),
        source,
    })?;
    let absolute = normalize(&absolute);
    let root = absolute
        .ancestors()
        .find(|directory| directory.join(PROJECT_DIRECTORY).is_dir())
        .map(Path::to_path_buf);

    root.ok_or(ProjectError::NotInProject(absolute))
}

/// The whole path of `note`, when it names a note that is there.
fn absolute_note(note: &Path) -> Result<PathBuf, ProjectError> {
    let absolute = std::path::absolute(note)
        .map(|path| normalize(&path))
        .map_err(|source| ProjectError::Read {
            path: note.to_path_buf(),
            source,
        })?;
    let is_note = absolute.is_file() && paths::is_note_name(&absolute.to_string_lossy());

    if is_note {
        Ok(absolute)
    } else {
        Err(ProjectError::NotInProject(absolute))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_made_reads_back_titled_and_one_of_its_name_is_not_made_twice() {
        let folder = tempfile::tempdir().expect("a folder");
        let note = make(folder.path(), " Field 'Notes' ").expect("made");
        let root = folder.path().join("Field 'Notes'");
        assert_eq!(note, root.join("Field 'Notes'.md"));
        let project = Document::open(&note, None).expect("a project");
        assert_eq!(project.info.title.as_deref(), Some("Field 'Notes'"));
        assert_eq!(
            titles::heading_of(&std::fs::read_to_string(&note).expect("read")),
            Some("Field 'Notes'")
        );
        assert!(matches!(
            make(folder.path(), "Field 'Notes'"),
            Err(ProjectError::Taken(_))
        ));
        for bad in ["", "a/b", "a\"b", "a:b", ".hidden", "_scratch", "+aside"] {
            assert!(
                matches!(make(folder.path(), bad), Err(ProjectError::Unnamable(_))),
                "{bad:?}"
            );
        }
    }
}
