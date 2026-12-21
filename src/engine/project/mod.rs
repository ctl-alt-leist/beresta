//! Projects: a folder of notes read as one document.
//!
//! A project is a directory holding `.beresta/`. Its contents and their order
//! come from the file tree ([`roles`], [`order`], [`tree`]) under the path rule
//! ([`paths`]); what the document is comes from `+document.toml`
//! ([`document_info`]); how it is set comes from its profile ([`profile`]);
//! and its citations from the bibliography the profile names
//! ([`bibliography`]). See `docs/3. Projects.md`.

pub mod bibliography;
pub mod document_info;
pub mod error;
pub mod images;
pub mod order;
pub mod paths;
pub mod profile;
pub mod roles;
pub mod tree;
pub mod unsynced;

use std::path::{Path, PathBuf};

use toml::Value;

pub use bibliography::{Bibliography, Reference};
pub use document_info::{Author, DocumentInfo};
pub use error::ProjectError;
pub use profile::{Profile, ProfileSource};
pub use tree::{Entry, EntryKind, NotePlace};

use crate::issues::Issue;
use crate::project::paths::{PROJECT_DIRECTORY, normalize};

/// A project, read: its document's information, its profile, its
/// bibliography, and its contents in document order.
#[derive(Clone, Debug)]
pub struct Project {
    /// The directory holding `.beresta/`.
    pub root: PathBuf,
    /// What the document is, from `+document.toml`.
    pub document: DocumentInfo,
    /// How it is set.
    pub profile: Profile,
    /// What it cites from, when the profile names a bibliography.
    pub bibliography: Option<Bibliography>,
    /// The directories and notes of the document, in document order.
    pub contents: Vec<Entry>,
    /// The notes, in the order they compile, each with its place.
    pub notes: Vec<NotePlace>,
    /// Problems found while reading that do not stop the work.
    pub issues: Vec<Issue>,
}

impl Project {
    /// Reads the project that `start`, a file or directory, belongs to,
    /// set with the profile called `profile`, or else the one
    /// `+document.toml` names.
    ///
    /// # Errors
    ///
    /// When `start` is in no project, or the project's configuration or
    /// contents cannot be read.
    pub fn open(start: &Path, profile: Option<&str>) -> Result<Self, ProjectError> {
        let root = find_root(start)?;
        let mut issues = Vec::new();
        let document = DocumentInfo::read(&root, &mut issues)?;
        let profile =
            Profile::resolve(&root, profile.or(document.profile.as_deref()), &mut issues)?
                .with_style(document.style.as_ref(), &mut issues);
        issues.extend(profile::misplaced(&root));
        // A references file that cannot be had, such as one another device
        // keeps, leaves the citations unresolved rather than the document
        // unbuilt.
        let bibliography = document
            .references
            .as_deref()
            .filter(|file| !file.is_empty())
            .and_then(
                |file| match Bibliography::read(&normalize(&root.join(file)), &mut issues) {
                    Ok(bibliography) => Some(bibliography),
                    Err(error) => {
                        issues.push(Issue::new(
                            "+document.toml",
                            format!("its references cannot be read, so citations are left unresolved: {error}"),
                        ));
                        None
                    }
                },
            );
        let contents = tree::read_contents(&root, Path::new(""))?;
        let notes = tree::note_places(&contents);

        Ok(Self {
            root,
            document,
            profile,
            bibliography,
            contents,
            notes,
            issues,
        })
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

    /// The note at `path`, which belongs to no project, as a project of
    /// its own: rooted at its folder, set in the default profile, with the
    /// note as its whole document, so it is set alone as it would print.
    ///
    /// # Errors
    ///
    /// When the note's folder cannot be read, or holds no such note.
    pub fn of_note(path: &Path) -> Result<Self, ProjectError> {
        let absolute = std::path::absolute(path).map_err(|source| ProjectError::Read {
            path: path.to_path_buf(),
            source,
        })?;
        let absolute = normalize(&absolute);
        let root = absolute
            .parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| ProjectError::NotInProject(absolute.clone()))?;
        let name = absolute.file_name().map(std::ffi::OsStr::to_os_string);
        // Read beside its siblings, so its name gives it the role it would
        // have among them.
        let contents: Vec<Entry> = tree::read_contents(&root, Path::new(""))?
            .into_iter()
            .filter(|entry| Some(entry.relative.as_os_str().to_os_string()) == name)
            .collect();
        let notes = tree::note_places(&contents);
        let project = Self {
            root,
            document: DocumentInfo::default(),
            profile: Profile::defaults(),
            bibliography: None,
            contents,
            notes,
            issues: Vec::new(),
        };

        if project.notes.is_empty() {
            Err(ProjectError::NotInProject(absolute))
        } else {
            Ok(project)
        }
    }

    /// The document's title, or the root directory's name when it has none.
    #[must_use]
    pub fn title(&self) -> String {
        let title = self.document.title.clone().unwrap_or_else(|| {
            self.root
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
        });

        title
    }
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
