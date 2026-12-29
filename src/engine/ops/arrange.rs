//! Arranging the writer's files: moving a note or folder among its siblings
//! or into another folder, the numbered names around it renumbered so their
//! numerals keep the order, and the links to whatever moved mended; and
//! undoing it; and making and trashing a note or folder in its place among
//! the names. The app's drag and drop and `beresta move` both arrange
//! through here. A move made with the shell's own `mv` is as good to history
//! and sync, only without the renumbering and the mended links.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::files::{FileError, write_atomically};
use crate::project::paths::{Prefix, is_note_name};
use crate::project::roles::{self, Division, Role};

/// Why an arrangement could not be made.
#[derive(Debug, thiserror::Error)]
pub enum ArrangeError {
    /// A file could not be read, written, or renamed.
    #[error(transparent)]
    File(#[from] FileError),
    /// What was to move is not there.
    #[error("{} is not there", .0.display())]
    Missing(PathBuf),
    /// A folder was to move within itself.
    #[error("{} cannot move within itself", .0.display())]
    IntoItself(PathBuf),
    /// The name it would take is another's.
    #[error("{} is there already", .0.display())]
    Taken(PathBuf),
    /// The folder it was to move into is not there.
    #[error("{} is not a folder", .0.display())]
    NoFolder(PathBuf),
}

/// Where in a folder a moved name goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// Among the folder's names of `role`, `position` from the first: its
    /// numeral is the one its place gives it, and the names after it are
    /// numbered on.
    Among {
        /// The role it takes, a chapter or an appendix, say.
        role: Role,
        /// Its place in the run, from 0.
        position: usize,
    },
    /// Without a numeral, its title alone.
    Unnumbered,
}

/// A file or folder renamed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rename {
    /// Where it was.
    pub from: PathBuf,
    /// Where it went.
    pub to: PathBuf,
}

/// A note rewritten, as it was and as it became.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    /// The note.
    pub path: PathBuf,
    /// Its text before.
    pub before: String,
    /// Its text after.
    pub after: String,
}

/// What an arrangement did, in the order it did it, so that it can be
/// undone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Change {
    /// The renames, in order.
    pub renames: Vec<Rename>,
    /// The notes whose links were mended.
    pub edits: Vec<Edit>,
}

impl Change {
    /// Where a path that was at `old` before the change is after it.
    #[must_use]
    pub fn new_place(&self, old: &Path) -> PathBuf {
        self.renames
            .iter()
            .fold(old.to_path_buf(), |path, rename| moved(&path, rename))
    }
}

/// `path` after `rename`: itself, or within what was renamed, where that went.
fn moved(path: &Path, rename: &Rename) -> PathBuf {
    path.strip_prefix(&rename.from).map_or_else(
        |_| path.to_path_buf(),
        |within| {
            if within.as_os_str().is_empty() {
                rename.to.clone()
            } else {
                rename.to.join(within)
            }
        },
    )
}

/// A name in a folder that its numbering counts: a note or a folder, neither
/// hidden, scratch, nor auxiliary.
#[derive(Clone, Debug)]
struct Sibling {
    path: PathBuf,
    title: String,
    division: Division,
    is_dir: bool,
}

impl Sibling {
    /// Its name numbered as the `number`th of `role`.
    fn name_as(&self, role: Role, number: u32) -> String {
        let is_upper = self
            .division
            .letter
            .map_or(self.is_dir, |letter| letter.is_ascii_uppercase());
        let numeral = roles::numeral(role, number, is_upper);
        let extension = if self.is_dir { "" } else { ".md" };
        let name = if numeral.is_empty() {
            format!("{}{extension}", self.title)
        } else {
            format!("{numeral}. {}{extension}", self.title)
        };

        name
    }
}

/// The names of `folder` its numbering counts, each read beside the others.
fn siblings(folder: &Path) -> Result<Vec<Sibling>, ArrangeError> {
    let read = std::fs::read_dir(folder).map_err(|source| FileError::new(folder, source))?;
    let found: Vec<(String, PathBuf, bool)> = read
        .filter_map(Result::ok)
        .map(|item| {
            let name = item.file_name().to_string_lossy().into_owned();
            let is_dir = item.path().is_dir();
            (name, item.path(), is_dir)
        })
        .filter(|(name, _, is_dir)| {
            Prefix::of(name) == Prefix::Plain && (*is_dir || is_note_name(name))
        })
        .collect();
    let names: Vec<&str> = found.iter().map(|(name, _, _)| name.as_str()).collect();
    let siblings = found
        .iter()
        .map(|(name, path, is_dir)| {
            let stem = name.strip_suffix(".md").unwrap_or(name);
            Sibling {
                path: path.clone(),
                title: roles::title_of(name).to_owned(),
                division: Division::of(stem, &names),
                is_dir: *is_dir,
            }
        })
        .collect();

    Ok(siblings)
}

/// Renames `item` to `name`, a note's `.md` taken as written or added, and
/// mends the links to every note renamed in the notes under `links_root`:
/// by path, by name, and, when the title changed, by title.
///
/// # Errors
///
/// When `item` is not there, `name` is another's, or a file cannot be
/// renamed or written.
pub fn rename(item: &Path, name: &str, links_root: &Path) -> Result<Change, ArrangeError> {
    let mut change = Change::default();
    let is_note = !item.is_dir();
    let name = if is_note && !is_note_name(name) {
        format!("{name}.md")
    } else {
        name.to_owned()
    };
    let to = item.with_file_name(name);
    let before = notes_under(item);
    let renamed = if item.exists() {
        rename_all(&[(item.to_path_buf(), to)], &mut change)
    } else {
        Err(ArrangeError::Missing(item.to_path_buf()))
    };
    let mended = renamed.and_then(|()| mend_links(links_root, &before, &change));
    let result = match mended {
        Ok(edits) => Ok(Change { edits, ..change }),
        Err(error) => {
            drop(undo(&change));
            Err(error)
        }
    };

    result
}

/// The names of `folder` that are `role`'s, in the order of their numbers.
///
/// # Errors
///
/// When the folder cannot be read.
pub fn run_of(folder: &Path, role: Role) -> Result<Vec<PathBuf>, ArrangeError> {
    let mut run: Vec<Sibling> = siblings(folder)?
        .into_iter()
        .filter(|sibling| sibling.division.role == role)
        .collect();
    run.sort_by_key(|sibling| sibling.division.number);

    Ok(run.into_iter().map(|sibling| sibling.path).collect())
}

/// The role `item`'s name gives it among its siblings: none of a name
/// numbering does not count, such as `+figures` or `_drafts`.
///
/// # Errors
///
/// When its folder cannot be read, or it is not there.
pub fn role_of(item: &Path) -> Result<Role, ArrangeError> {
    Ok(sibling_of(item)?.division.role)
}

/// `item` as a sibling of the names in its folder; one numbering does not
/// count is plain.
fn sibling_of(item: &Path) -> Result<Sibling, ArrangeError> {
    let folder = item.parent().map_or_else(PathBuf::new, Path::to_path_buf);
    let counted = siblings(&folder)?
        .into_iter()
        .find(|sibling| sibling.path == item);
    let sibling = match counted {
        Some(sibling) => Some(sibling),
        None if item.exists() => {
            let name = file_name(item);
            Some(Sibling {
                path: item.to_path_buf(),
                title: name.strip_suffix(".md").unwrap_or(&name).to_owned(),
                division: Division::of("", &[]),
                is_dir: item.is_dir(),
            })
        }
        None => None,
    };

    sibling.ok_or_else(|| ArrangeError::Missing(item.to_path_buf()))
}

/// Moves `item` into `folder` at `place`, renumbering the run it leaves and
/// the run it joins, and mends the links to every note that moved in the
/// notes under `links_root`. Gives what it did. A move that fails partway is
/// taken back, so the files stand as they did.
///
/// # Errors
///
/// When `item` is not there, a folder would move within itself, a name
/// would be another's, or a file cannot be renamed or written.
pub fn move_to(
    item: &Path,
    folder: &Path,
    place: Place,
    links_root: &Path,
) -> Result<Change, ArrangeError> {
    let mut change = Change::default();
    let moved = arrange(item, folder, place, &mut change)
        .and_then(|moved| mend_links(links_root, &moved, &change));
    let result = match moved {
        Ok(edits) => Ok(Change { edits, ..change }),
        Err(error) => {
            // What was done is taken back; the failure is what is told.
            drop(undo(&change));
            Err(error)
        }
    };

    result
}

/// Makes a new empty note, or folder, at `path`, and when `place` numbers
/// it, moves it there among its folder's names, renumbering the names after
/// it and mending the links to them. Gives where it is and what was renamed.
///
/// # Errors
///
/// When a file is already at `path`, the file system refuses, or the move
/// cannot be made, which takes the new file away again.
pub fn create(
    path: &Path,
    is_folder: bool,
    place: Place,
    links_root: &Path,
) -> Result<(PathBuf, Change), ArrangeError> {
    let made = if path.exists() {
        Err(ArrangeError::Taken(path.to_path_buf()))
    } else if is_folder {
        fs::create_dir(path).map_err(|source| FileError::new(path, source).into())
    } else {
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map(drop)
            .map_err(|source| FileError::new(path, source).into())
    };
    // Only a file this made is taken away again, never one already there.
    let is_made = made.is_ok();
    let folder = path.parent().map_or_else(PathBuf::new, Path::to_path_buf);
    let placed = made.and_then(|()| match place {
        Place::Among { .. } => move_to(path, &folder, place, links_root),
        Place::Unnumbered => Ok(Change::default()),
    });
    let result = match placed {
        Ok(change) => Ok((change.new_place(path), change)),
        Err(error) => {
            if is_made {
                drop(remove(path));
            }
            Err(error)
        }
    };

    result
}

/// Takes `item` away with `discard`, the system's Trash for the writer,
/// and closes up the run it leaves, mending the links to the names
/// renumbered; the links to what went are left, for `beresta check` to
/// report. Gives what was renamed.
///
/// # Errors
///
/// When `item` is not there, `discard` refuses, or a name around it cannot
/// be renumbered.
pub fn trash(
    item: &Path,
    links_root: &Path,
    discard: impl FnOnce(&Path) -> std::io::Result<()>,
) -> Result<Change, ArrangeError> {
    let mut change = Change::default();
    let source = item.parent().map_or_else(PathBuf::new, Path::to_path_buf);
    let role = sibling_of(item).map(|sibling| sibling.division.role);
    let trashed = role.and_then(|role| {
        discard(item).map_err(|source| FileError::new(item, source))?;
        let leaving: Vec<Sibling> = siblings(&source)?
            .into_iter()
            .filter(|sibling| sibling.division.role == role)
            .collect();
        let before: Vec<PathBuf> = leaving
            .iter()
            .flat_map(|sibling| notes_under(&sibling.path))
            .collect();
        rename_all(&numbered(&leaving, role, None), &mut change)?;
        mend_links(links_root, &before, &change)
    });

    trashed.map(|edits| Change { edits, ..change })
}

/// Takes away `path`, a note or a folder just made.
fn remove(path: &Path) -> std::io::Result<()> {
    if path.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

/// Makes the renames of [`move_to`], recording them in `change`; gives the
/// notes that were at or under `item`, where they were.
fn arrange(
    item: &Path,
    folder: &Path,
    place: Place,
    change: &mut Change,
) -> Result<Vec<PathBuf>, ArrangeError> {
    let source = item.parent().map_or_else(PathBuf::new, Path::to_path_buf);
    let movable = if !item.exists() {
        Err(ArrangeError::Missing(item.to_path_buf()))
    } else if item.is_dir() && folder.starts_with(item) {
        Err(ArrangeError::IntoItself(item.to_path_buf()))
    } else if !folder.is_dir() {
        // Checked before anything moves: found later, the note would be
        // left under the hidden name it is set aside by.
        Err(ArrangeError::NoFolder(folder.to_path_buf()))
    } else {
        Ok(())
    };
    movable?;
    let moving = sibling_of(item)?;
    let before = notes_under(item);

    // Set aside under a hidden name, so neither run counts it.
    let aside = source.join(format!(".beresta-moving-{}", file_name(item)));
    rename_all(&[(item.to_path_buf(), aside.clone())], change)?;
    // The run it leaves closes up.
    let leaving: Vec<Sibling> = siblings(&source)?
        .into_iter()
        .filter(|sibling| sibling.division.role == moving.division.role)
        .collect();
    rename_all(&numbered(&leaving, moving.division.role, None), change)?;
    // The run it joins opens for it, in the folder wherever closing up put it.
    let folder = change.new_place(folder);
    let arriving = Sibling {
        path: aside.clone(),
        ..moving.clone()
    };
    let joined = match place {
        Place::Among { role, position } => {
            let run: Vec<Sibling> = siblings(&folder)?
                .into_iter()
                .filter(|sibling| sibling.division.role == role)
                .collect();
            numbered(&run, role, Some(&(position, (arriving, folder.clone()))))
        }
        Place::Unnumbered => vec![(aside, folder.join(moving.name_as(Role::Plain, 0)))],
    };
    rename_all(&joined, change)?;

    Ok(before)
}

/// Numbers each run of `folder`'s names, its Parts, chapters, appendices,
/// and front matter, from one without a gap (chapters from zero when one is
/// `0.`), keeping their order, and mends
/// the links to every note renamed in the notes under `links_root`.
///
/// # Errors
///
/// When a name would be another's, or a file cannot be renamed or written.
pub fn renumber(folder: &Path, links_root: &Path) -> Result<Change, ArrangeError> {
    let mut change = Change::default();
    let present = siblings(folder)?;
    let before: Vec<PathBuf> = present
        .iter()
        .flat_map(|sibling| notes_under(&sibling.path))
        .collect();
    let renames: Vec<(PathBuf, PathBuf)> =
        [Role::FrontMatter, Role::Part, Role::Chapter, Role::Appendix]
            .into_iter()
            .flat_map(|role| {
                let run: Vec<Sibling> = present
                    .iter()
                    .filter(|sibling| {
                        sibling.division.role == role
                            && (sibling.division.number > 0 || role == Role::Chapter)
                    })
                    .cloned()
                    .collect();
                numbered(&run, role, None)
            })
            .collect();
    let mended =
        rename_all(&renames, &mut change).and_then(|()| mend_links(links_root, &before, &change));
    let result = match mended {
        Ok(edits) => Ok(Change { edits, ..change }),
        Err(error) => {
            drop(undo(&change));
            Err(error)
        }
    };

    result
}

/// The renames that number `run`, the names of one role in one folder, from
/// one in the order of their numbers, with `arriving` put in at its place
/// when there is one. Chapters run from zero when one of them is `0.`.
fn numbered(
    run: &[Sibling],
    role: Role,
    arriving: Option<&(usize, (Sibling, PathBuf))>,
) -> Vec<(PathBuf, PathBuf)> {
    let mut ordered: Vec<(&Sibling, Option<&Path>)> =
        run.iter().map(|sibling| (sibling, None)).collect();
    ordered.sort_by_key(|(sibling, _)| sibling.division.number);
    if let Some((position, (sibling, folder))) = arriving {
        ordered.insert(
            (*position).min(ordered.len()),
            (sibling, Some(folder.as_path())),
        );
    }

    let opens_at_zero = role == Role::Chapter
        && ordered.iter().any(|(sibling, _)| {
            sibling.division.role == Role::Chapter && sibling.division.number == 0
        });
    let first = u32::from(!opens_at_zero);

    ordered
        .iter()
        .zip(first..)
        .filter_map(|((sibling, folder), number)| {
            let folder = folder
                .map(Path::to_path_buf)
                .or_else(|| sibling.path.parent().map(Path::to_path_buf))
                .unwrap_or_default();
            let to = folder.join(sibling.name_as(role, number));
            (to != sibling.path).then(|| (sibling.path.clone(), to))
        })
        .collect()
}

/// Makes every rename of `renames` at once, through hidden names, so one
/// taking another's old name finds it gone; records them in `change`.
fn rename_all(renames: &[(PathBuf, PathBuf)], change: &mut Change) -> Result<(), ArrangeError> {
    // A name leaving is free to take, and so is one that is the same file
    // as one leaving, as a change of case alone is on a disk that ignores
    // case.
    let leaving: Vec<PathBuf> = renames
        .iter()
        .flat_map(|(from, _)| [Some(from.clone()), from.canonicalize().ok()])
        .flatten()
        .collect();
    let is_free = |to: &PathBuf| {
        !to.exists()
            || leaving.contains(to)
            || to.canonicalize().is_ok_and(|real| leaving.contains(&real))
    };
    let taken = renames.iter().find(|(_, to)| !is_free(to));
    if let Some((_, to)) = taken {
        Err(ArrangeError::Taken(to.clone()))?;
    }
    let between: Vec<PathBuf> = renames
        .iter()
        .zip(0_usize..)
        .map(|((from, _), n)| {
            from.with_file_name(format!(".beresta-renaming-{n}-{}", file_name(from)))
        })
        .collect();
    for ((from, _), hidden) in renames.iter().zip(&between) {
        rename_one(from, hidden)?;
    }
    for ((from, to), hidden) in renames.iter().zip(&between) {
        rename_one(hidden, to)?;
        change.renames.push(Rename {
            from: from.clone(),
            to: to.clone(),
        });
    }

    Ok(())
}

fn rename_one(from: &Path, to: &Path) -> Result<(), ArrangeError> {
    std::fs::rename(from, to).map_err(|source| ArrangeError::File(FileError::new(from, source)))
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

/// The notes at or under `path`.
fn notes_under(path: &Path) -> Vec<PathBuf> {
    let mut notes = Vec::new();
    let mut folders = vec![path.to_path_buf()];
    while let Some(next) = folders.pop() {
        if next.is_dir() {
            let items = std::fs::read_dir(&next)
                .into_iter()
                .flatten()
                .filter_map(Result::ok);
            for item in items {
                let name = item.file_name().to_string_lossy().into_owned();
                if Prefix::of(&name) != Prefix::Hidden {
                    folders.push(item.path());
                }
            }
        } else if is_note_name(&file_name(&next)) {
            notes.push(next);
        }
    }
    notes.sort();

    notes
}

/// Rewrites, in every note under `root`, each wikilink that named a note
/// that moved: one written as a path from `root` takes the new path, and one
/// written as a bare name takes the new name when the name changed. A link
/// by title, the name without its numeral, still finds the note and is left
/// as it is, unless the title itself changed. Gives the notes rewritten.
fn mend_links(
    root: &Path,
    moved_notes: &[PathBuf],
    change: &Change,
) -> Result<Vec<Edit>, ArrangeError> {
    let mut by_path: BTreeMap<String, String> = BTreeMap::new();
    let mut by_name: BTreeMap<String, String> = BTreeMap::new();
    let others_moved: Vec<PathBuf> = change
        .renames
        .iter()
        .flat_map(|rename| {
            notes_under(&rename.to)
                .into_iter()
                .map(move |now| (rename, now))
        })
        .filter_map(|(rename, now)| {
            let was = now
                .strip_prefix(&rename.to)
                .ok()
                .map(|within| rename.from.join(within))?;
            (!moved_notes.contains(&was)).then_some(was)
        })
        .collect();
    for old in moved_notes.iter().chain(&others_moved) {
        let new = change.new_place(old);
        let relative = |path: &Path| {
            path.strip_prefix(root).ok().map(|relative| {
                relative
                    .with_extension("")
                    .to_string_lossy()
                    .replace('\\', "/")
            })
        };
        if let (Some(was), Some(now)) = (relative(old), relative(&new)) {
            by_path.insert(was, now);
        }
        let stem = |path: &Path| {
            path.file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
        };
        if let (Some(was), Some(now)) = (stem(old), stem(&new)) {
            let (was_title, now_title) = (roles::title_of(&was), roles::title_of(&now));
            // A link by title is mended only when the title changed, as a
            // rename changes it and a renumbering does not.
            if was_title != now_title {
                by_name
                    .entry(was_title.to_owned())
                    .or_insert_with(|| now_title.to_owned());
            }
            if was != now {
                by_name.insert(was, now);
            }
        }
    }
    let mut edits = Vec::new();
    for note in notes_under(root) {
        let before =
            std::fs::read_to_string(&note).map_err(|source| FileError::new(&note, source))?;
        let after = with_links_mended(&before, &by_path, &by_name);
        if after != before {
            write_atomically(&note, after.as_bytes())?;
            edits.push(Edit {
                path: note,
                before,
                after,
            });
        }
    }

    Ok(edits)
}

/// `source` with each wikilink's target rewritten as `by_path` or `by_name`
/// says, the shown text after a `|` kept as written.
fn with_links_mended(
    source: &str,
    by_path: &BTreeMap<String, String>,
    by_name: &BTreeMap<String, String>,
) -> String {
    let targets = crate::project::links::targets(source);
    let mut mended = source.to_owned();
    for (start, end) in targets.into_iter().rev() {
        let target = &source[start..end];
        let trimmed = target.trim().trim_end_matches(".md");
        let replacement = by_path
            .get(trimmed)
            .or_else(|| by_name.get(trimmed).filter(|_| !trimmed.contains('/')));
        if let Some(replacement) = replacement {
            mended.replace_range(start..end, replacement);
        }
    }

    mended
}

/// Undoes `change`: its renames taken back in the reverse order, and each
/// note it rewrote given back its text, unless it was written since. Gives
/// what the undoing did, which undoes it in turn.
///
/// # Errors
///
/// When a file cannot be renamed or written.
pub fn undo(change: &Change) -> Result<Change, ArrangeError> {
    let mut undone = Change::default();
    for edit in &change.edits {
        let now = std::fs::read_to_string(&edit.path).ok();
        if now.as_deref() == Some(edit.after.as_str()) {
            write_atomically(&edit.path, edit.before.as_bytes())?;
            undone.edits.push(Edit {
                path: edit.path.clone(),
                before: edit.after.clone(),
                after: edit.before.clone(),
            });
        }
    }
    for rename in change.renames.iter().rev() {
        let back = [(rename.to.clone(), rename.from.clone())];
        rename_all(&back, &mut undone)?;
    }

    Ok(undone)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder holding `files`, each a note of a line or, ending in `/`, a
    /// folder.
    fn folder_of(files: &[&str]) -> tempfile::TempDir {
        let folder = tempfile::tempdir().expect("a folder");
        for file in files {
            let path = folder.path().join(file);
            if file.ends_with('/') {
                std::fs::create_dir_all(&path).expect("made");
            } else {
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent).expect("made");
                }
                std::fs::write(&path, "Text.\n").expect("written");
            }
        }

        folder
    }

    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(folder)
            .expect("read")
            .filter_map(Result::ok)
            .map(|item| item.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();

        names
    }

    #[test]
    fn a_move_into_a_folder_not_there_leaves_everything_as_it_was() {
        let folder = folder_of(&["1. One.md", "Idea.md"]);
        let root = folder.path();
        for place in [
            Place::Unnumbered,
            Place::Among {
                role: Role::Chapter,
                position: 0,
            },
        ] {
            assert!(matches!(
                move_to(
                    &root.join("Idea.md"),
                    &root.join("No Such Folder"),
                    place,
                    root
                ),
                Err(ArrangeError::NoFolder(_))
            ));
            assert_eq!(names(root), ["1. One.md", "Idea.md"]);
        }
    }

    #[test]
    fn a_note_made_at_a_number_opens_its_run_there() {
        let folder = folder_of(&["1. One.md", "2. Two.md", "Notes.md"]);
        let root = folder.path();
        let place = Place::Among {
            role: Role::Chapter,
            position: 1,
        };

        let (made, _) = create(&root.join("New.md"), false, place, root).expect("made");
        assert_eq!(made, root.join("2. New.md"));
        assert_eq!(
            names(root),
            ["1. One.md", "2. New.md", "3. Two.md", "Notes.md"]
        );
        let (made, _) = create(&root.join("Figures"), true, Place::Unnumbered, root).expect("made");
        assert!(made.is_dir());
        assert!(matches!(
            create(&root.join("Notes.md"), false, Place::Unnumbered, root),
            Err(ArrangeError::Taken(_))
        ));
        assert_eq!(
            std::fs::read_to_string(root.join("Notes.md")).expect("kept"),
            "Text.\n"
        );
    }

    #[test]
    fn a_note_trashed_closes_up_its_run_and_mends_the_links_to_the_rest() {
        let folder = folder_of(&["1. One.md", "2. Two.md", "3. Three.md", "Links.md"]);
        let root = folder.path();
        std::fs::write(root.join("Links.md"), "See [[3. Three]] and [[2. Two]].\n")
            .expect("written");

        trash(&root.join("2. Two.md"), root, |path| {
            std::fs::remove_file(path)
        })
        .expect("trashed");
        assert_eq!(names(root), ["1. One.md", "2. Three.md", "Links.md"]);
        assert_eq!(
            std::fs::read_to_string(root.join("Links.md")).expect("read"),
            "See [[2. Three]] and [[2. Two]].\n"
        );
        assert!(matches!(
            trash(&root.join("9. Gone.md"), root, |path| std::fs::remove_file(
                path
            )),
            Err(ArrangeError::Missing(_))
        ));
    }

    #[test]
    fn a_note_moved_up_its_run_takes_its_place_and_the_rest_number_on() {
        let folder = folder_of(&["1. One.md", "2. Two.md", "3. Three.md", "a. Notes.md"]);
        let root = folder.path();
        let place = Place::Among {
            role: Role::Chapter,
            position: 0,
        };

        move_to(&root.join("3. Three.md"), root, place, root).expect("moved");
        assert_eq!(
            names(root),
            ["1. Three.md", "2. One.md", "3. Two.md", "a. Notes.md"]
        );
    }

    #[test]
    fn chapters_that_open_at_zero_keep_counting_from_zero() {
        let folder = folder_of(&["i. Preface.md", "0. Abstract.md", "1. One.md", "2. Two.md"]);
        let root = folder.path();

        // The front matter rearranged leaves the chapters as they were.
        let first_front = Place::Among {
            role: Role::FrontMatter,
            position: 0,
        };
        move_to(&root.join("2. Two.md"), root, first_front, root).expect("moved");
        assert_eq!(
            names(root),
            ["0. Abstract.md", "1. One.md", "i. Two.md", "ii. Preface.md"]
        );

        // A chapter put first takes zero, and the rest number on from it.
        let first_chapter = Place::Among {
            role: Role::Chapter,
            position: 0,
        };
        move_to(&root.join("i. Two.md"), root, first_chapter, root).expect("moved");
        assert_eq!(
            names(root),
            ["0. Two.md", "1. Abstract.md", "2. One.md", "i. Preface.md"]
        );

        // Without a zero, the chapters count from one.
        let last_front = Place::Among {
            role: Role::FrontMatter,
            position: 1,
        };
        move_to(&root.join("0. Two.md"), root, last_front, root).expect("moved");
        assert_eq!(
            names(root),
            ["1. Abstract.md", "2. One.md", "i. Preface.md", "ii. Two.md"]
        );
    }

    #[test]
    fn a_chapter_dropped_past_the_chapters_becomes_the_next_appendix() {
        let folder = folder_of(&["1. One.md", "2. Two.md", "a. Notes.md"]);
        let root = folder.path();
        let place = Place::Among {
            role: Role::Appendix,
            position: 1,
        };

        move_to(&root.join("1. One.md"), root, place, root).expect("moved");
        assert_eq!(names(root), ["1. Two.md", "a. Notes.md", "b. One.md"]);
    }

    #[test]
    fn a_note_moved_into_a_folder_closes_its_run_and_opens_the_other() {
        let folder = folder_of(&["1. One.md", "2. Two/1. Inner.md", "3. Three.md"]);
        let root = folder.path();
        let place = Place::Among {
            role: Role::Chapter,
            position: 0,
        };

        let change =
            move_to(&root.join("1. One.md"), &root.join("2. Two"), place, root).expect("moved");
        assert_eq!(names(root), ["1. Two", "2. Three.md"]);
        assert_eq!(names(&root.join("1. Two")), ["1. One.md", "2. Inner.md"]);

        undo(&change).expect("undone");
        assert_eq!(names(root), ["1. One.md", "2. Two", "3. Three.md"]);
        assert_eq!(names(&root.join("2. Two")), ["1. Inner.md"]);
    }

    #[test]
    fn links_to_what_moved_are_mended_and_a_link_by_title_is_left() {
        let folder = folder_of(&["1. One.md", "2. Two.md", "Notes/3. Three.md"]);
        let root = folder.path();
        let linking = root.join("Notes/3. Three.md");
        std::fs::write(
            &linking,
            "See [[2. Two]], [[Notes/3. Three|this]], [[Two]], and `[[2. Two]]`.\n",
        )
        .expect("written");
        let place = Place::Among {
            role: Role::Chapter,
            position: 0,
        };

        let change = move_to(&root.join("2. Two.md"), root, place, root).expect("moved");
        let text = std::fs::read_to_string(&linking).expect("read");
        assert_eq!(
            text,
            "See [[1. Two]], [[Notes/3. Three|this]], [[Two]], and `[[2. Two]]`.\n"
        );
        undo(&change).expect("undone");
        assert!(
            std::fs::read_to_string(&linking)
                .expect("read")
                .starts_with("See [[2. Two]]")
        );
    }

    #[test]
    fn a_rename_mends_links_by_path_name_and_title() {
        let folder = folder_of(&["1. One.md", "2. Two.md"]);
        let root = folder.path();
        let linking = root.join("1. One.md");
        std::fs::write(
            &linking,
            "[[2. Two]], [[Two]], [[2. Two|shown]], [[One]].\n",
        )
        .expect("written");

        let change = rename(&root.join("2. Two.md"), "2. Second", root).expect("renamed");
        assert_eq!(names(root), ["1. One.md", "2. Second.md"]);
        assert_eq!(
            std::fs::read_to_string(&linking).expect("read"),
            "[[2. Second]], [[Second]], [[2. Second|shown]], [[One]].\n"
        );
        let taken = rename(&root.join("2. Second.md"), "1. One", root);
        assert!(matches!(taken, Err(ArrangeError::Taken(_))));
        rename(&root.join("2. Second.md"), "2. second", root).expect("a change of case");
        rename(&root.join("2. second.md"), "2. Second", root).expect("and back");
        undo(&change).expect("undone");
        assert_eq!(names(root), ["1. One.md", "2. Two.md"]);
    }

    #[test]
    fn a_folder_renumbered_runs_without_gaps_in_its_order() {
        let folder = folder_of(&[
            "0. Front.md",
            "2. Two.md",
            "5. Five/",
            "c. Notes.md",
            "Loose.md",
        ]);
        let root = folder.path();

        renumber(root, root).expect("renumbered");
        assert_eq!(
            names(root),
            [
                "0. Front.md",
                "1. Two.md",
                "2. Five",
                "Loose.md",
                "a. Notes.md"
            ]
        );
    }

    #[test]
    fn a_folder_does_not_move_within_itself_nor_onto_another_name() {
        let folder = folder_of(&["1. One/1. Inner.md", "Two.md", "Three/Two.md"]);
        let root = folder.path();
        let into_itself = move_to(
            &root.join("1. One"),
            &root.join("1. One"),
            Place::Unnumbered,
            root,
        );
        assert!(matches!(into_itself, Err(ArrangeError::IntoItself(_))));

        let onto = move_to(
            &root.join("Two.md"),
            &root.join("Three"),
            Place::Unnumbered,
            root,
        );
        assert!(matches!(onto, Err(ArrangeError::Taken(_))));
        assert!(root.join("Two.md").is_file(), "{:?}", names(root));
    }
}
