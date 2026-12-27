//! The project's contents: the directories and notes that make up the
//! document, in document order, and each note's place in the outline.

use crate::files::{DOCUMENT_FILE, PROJECT_DIRECTORY};
use std::path::{Path, PathBuf};

use crate::project::error::ProjectError;
use crate::project::order::sort_in_document_order;
use crate::project::paths::{Membership, is_note_name};
use crate::project::roles::{Division, Role};

/// A directory or note of the document.
#[derive(Clone, Debug)]
pub struct Entry {
    /// Its name in its directory.
    pub name: String,
    /// Its path from the project root.
    pub relative: PathBuf,
    /// Its role in the outline, read beside its siblings.
    pub division: Division,
    /// Whether it is a directory, with its contents, or a note.
    pub kind: EntryKind,
}

/// What an entry is.
#[derive(Clone, Debug)]
pub enum EntryKind {
    /// A directory, with its contents in document order.
    Directory(Vec<Entry>),
    /// A note.
    Note,
}

/// Where a note sits in the document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotePlace {
    /// The note's path from the project root.
    pub relative: PathBuf,
    /// How many levels its headings move down. The directories around it
    /// give [`NotePlace::directory_offset`]; in a document of several notes
    /// the document moves the note's outermost heading to the level its
    /// place gives it.
    pub heading_offset: usize,
    /// How many levels the directories around it add: one for each
    /// chapter, sub-chapter, appendix, or front-matter directory.
    pub directory_offset: usize,
    /// The nearest directory around it that adds a level, from the project
    /// root, or the root itself: the division its sections are counted in.
    pub division: PathBuf,
    /// The number of its first section: a note numbered `5.` in a chapter
    /// holds section 5, as consecutive notes are numbered; otherwise 1.
    pub first_section: u32,
    /// The letter its equations are labeled by, (a.1), when it is an
    /// appendix or sits in one.
    pub appendix: Option<char>,
}

/// Reads the content of the directory `relative` within `root`, a document's
/// folder: the directories and notes the path rule counts as content, in
/// document order. The rule is read from the document's folder down, so a
/// document kept in an auxiliary folder, as `+samples/` keeps one, holds
/// its notes as any other does.
///
/// # Errors
///
/// When a directory cannot be read.
pub fn read_contents(root: &Path, relative: &Path) -> Result<Vec<Entry>, ProjectError> {
    contents_below(root, relative, relative)
}

/// The content of `relative`, within the document whose folder is `base`.
fn contents_below(root: &Path, base: &Path, relative: &Path) -> Result<Vec<Entry>, ProjectError> {
    let directory = root.join(relative);
    let read_error = |source| ProjectError::Read {
        path: directory.clone(),
        source,
    };
    let mut found: Vec<(String, bool)> = Vec::new();

    for item in std::fs::read_dir(&directory).map_err(read_error)? {
        let item = item.map_err(read_error)?;
        let name = item.file_name().to_string_lossy().into_owned();
        // Follow symlinks, so a linked chapter reads as the directory it is.
        let is_directory = item.path().is_dir();
        // A folder that is a document of its own, or a project of its own,
        // is set apart from the document around it.
        let is_apart = is_directory && is_apart(&item.path());
        let within = relative.join(&name);
        let within = within.strip_prefix(base).unwrap_or(&within);
        let is_content = Membership::of(within) == Membership::Content && !is_apart;

        if is_content && (is_directory || is_note_name(&name)) {
            found.push((name, is_directory));
        }
    }

    sort_in_document_order(&mut found, |(name, _)| name);
    let siblings: Vec<&str> = found.iter().map(|(name, _)| name.as_str()).collect();
    let entries = found
        .iter()
        .map(|(name, is_directory)| {
            let entry_relative = relative.join(name);
            let kind = if *is_directory {
                EntryKind::Directory(contents_below(root, base, &entry_relative)?)
            } else {
                EntryKind::Note
            };

            Ok(Entry {
                name: name.clone(),
                relative: entry_relative,
                division: Division::of(name, &siblings),
                kind,
            })
        })
        .collect();

    entries
}

/// Whether `directory` is set apart from the document around it: a
/// document of its own, holding `+document.toml`, or a project of its own,
/// holding `.beresta/`.
#[must_use]
pub fn is_apart(directory: &Path) -> bool {
    directory.join(DOCUMENT_FILE).is_file() || directory.join(PROJECT_DIRECTORY).is_dir()
}

/// The entry at `relative` among `contents`, or within one of them, as it
/// stands there.
#[must_use]
pub fn entry_at(contents: &[Entry], relative: &Path) -> Option<Entry> {
    contents.iter().find_map(|entry| {
        if entry.relative == relative {
            Some(entry.clone())
        } else if let EntryKind::Directory(children) = &entry.kind {
            entry_at(children, relative).filter(|_| relative.starts_with(&entry.relative))
        } else {
            None
        }
    })
}

/// The notes of `contents`, in document order, each with its place.
#[must_use]
pub fn note_places(contents: &[Entry]) -> Vec<NotePlace> {
    let mut places = Vec::new();
    collect_places(contents, &[], &mut places);

    places
}

fn collect_places(entries: &[Entry], directories: &[Division], places: &mut Vec<NotePlace>) {
    for entry in entries {
        match &entry.kind {
            EntryKind::Directory(children) => {
                let inside: Vec<Division> = directories
                    .iter()
                    .copied()
                    .chain(std::iter::once(entry.division))
                    .collect();
                collect_places(children, &inside, places);
            }
            EntryKind::Note => places.push(place_of(entry, directories)),
        }
    }
}

fn place_of(note: &Entry, directories: &[Division]) -> NotePlace {
    let heading_offset = directories
        .iter()
        .filter(|division| division.role.adds_heading_level())
        .count();
    // The directories around the note, from the root down, are the note's
    // ancestors in order, so the deepest that adds a level is the division.
    let division = note
        .relative
        .ancestors()
        .skip(1)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .skip(1)
        .zip(directories)
        .rfind(|(_, division)| division.role.adds_heading_level())
        .map_or_else(PathBuf::new, |(path, _)| path.to_path_buf());
    let first_section = match note.division {
        Division {
            role: Role::Chapter,
            number,
            ..
        } if heading_offset > 0 => number,
        _ => 1,
    };
    let appendix = std::iter::once(&note.division)
        .chain(directories.iter().rev())
        .find_map(|division| division.letter.filter(|_| division.role == Role::Appendix));

    NotePlace {
        relative: note.relative.clone(),
        heading_offset,
        directory_offset: heading_offset,
        division,
        first_section,
        appendix,
    }
}
