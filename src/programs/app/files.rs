//! Managing files from the sidebar: a new note or folder, a file renamed
//! (through the engine, which mends the links to it),
//! one moved to the Trash, one shown in the Finder, as the context menu of
//! a row offers them.

use std::path::{Path, PathBuf};

use beresta::ops::arrange::{self, Place};
use beresta::project::paths::Prefix;
use beresta::project::roles::Role;

/// What can be done to a file or folder of the sidebar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileAction {
    /// A new note in the folder, or beside the file.
    NewNote,
    /// A new folder in the folder, or beside the file.
    NewFolder,
    /// The name changed, written in place in its row.
    Rename,
    /// Moved to the Trash.
    Trash,
    /// Shown in the Finder.
    Reveal,
}

impl FileAction {
    /// What a row's context menu offers, in order.
    pub const OFFERED: [Self; 5] = [
        Self::NewNote,
        Self::NewFolder,
        Self::Rename,
        Self::Trash,
        Self::Reveal,
    ];

    /// What the menu calls it.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::NewNote => "New Note",
            Self::NewFolder => "New Folder",
            Self::Rename => "Rename",
            Self::Trash => "Move to Trash",
            Self::Reveal => beresta::platform::System::THIS.show_in().0,
        }
    }
}

/// A name being written for a file or folder, in place in its row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Renaming {
    /// The file or folder.
    pub path: PathBuf,
    /// The name written so far: a note's without its `.md`.
    pub field: String,
}

impl Renaming {
    /// Starts renaming `path`, its name as it is shown in the field.
    #[must_use]
    pub fn of(path: &Path) -> Self {
        let name = path
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let field = if is_note(path) {
            name.strip_suffix(".md").unwrap_or(&name).to_owned()
        } else {
            name
        };

        Self {
            path: path.to_owned(),
            field,
        }
    }

    /// Where the file goes under the name written: a note keeps its `.md`.
    ///
    /// # Errors
    ///
    /// When the name is empty or names a folder, not a file.
    pub fn target(&self) -> Result<PathBuf, String> {
        let name = self.field.trim();
        let has_extension = Path::new(name)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("md"));
        let full = if is_note(&self.path) && !has_extension {
            format!("{name}.md")
        } else {
            name.to_owned()
        };
        let parent = self.path.parent().unwrap_or(Path::new(""));
        let is_plain = !name.is_empty()
            && name != "."
            && name != ".."
            && !name.contains('/')
            && !name.contains('\0');

        if is_plain {
            Ok(parent.join(full))
        } else {
            Err(format!("“{name}” is not a name for a file"))
        }
    }
}

/// Whether `path` names a note.
fn is_note(path: &Path) -> bool {
    !path.is_dir() && path.extension().is_some_and(|extension| extension == "md")
}

/// The first free name for a new note, or folder, in `folder`: `Untitled`,
/// then `Untitled 2`, and on.
#[must_use]
pub fn untitled(folder: &Path, is_folder: bool) -> PathBuf {
    let name = |n: usize| {
        let stem = if n == 1 {
            "Untitled".to_owned()
        } else {
            format!("Untitled {n}")
        };
        if is_folder {
            stem
        } else {
            format!("{stem}.md")
        }
    };

    // A folder holds far fewer files than this.
    (1..100_000)
        .map(|n| folder.join(name(n)))
        .find(|path| !path.exists())
        .unwrap_or_else(|| folder.join(name(1)))
}

/// Makes a new empty note, or folder, at `path`.
///
/// # Errors
///
/// When the file system refuses.
pub fn make(path: &Path, is_folder: bool) -> Result<(), String> {
    let made = if is_folder {
        std::fs::create_dir(path)
    } else {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map(drop)
    };

    made.map_err(|error| format!("{}: {error}", path.display()))
}

/// The folder `moving` goes into, and its place there, landed as `landing`
/// says: into a folder, after the names of its role; beside a row, taking
/// that row's role and its place above or below it, so a note let go just
/// below the last chapter is the next chapter and one let go just above the
/// first appendix is the first appendix. A name numbering does not count,
/// or one beside such a name, keeps or takes no numeral.
#[must_use]
pub fn landing_place(moving: &Path, landing: &crate::sidebar::Landing) -> Option<(PathBuf, Place)> {
    use crate::sidebar::Landing;
    let moving_role = arrange::role_of(moving).ok()?;
    let is_counted = moving
        .file_name()
        .is_some_and(|name| Prefix::of(&name.to_string_lossy()) == Prefix::Plain);
    let at_end = |role: Role| {
        if is_counted && role != Role::Plain {
            Place::Among {
                role,
                position: usize::MAX,
            }
        } else {
            Place::Unnumbered
        }
    };
    let landed = match landing {
        Landing::Into(folder) => Some((folder.clone(), at_end(moving_role))),
        Landing::Beside { path, is_below } => {
            let folder = path.parent()?.to_path_buf();
            let beside = arrange::role_of(path).ok()?;
            let place = if is_counted && beside != Role::Plain {
                let run: Vec<PathBuf> = arrange::run_of(&folder, beside)
                    .ok()?
                    .into_iter()
                    .filter(|sibling| sibling != moving)
                    .collect();
                let position =
                    run.iter().position(|sibling| sibling == path)? + usize::from(*is_below);
                Place::Among {
                    role: beside,
                    position,
                }
            } else {
                at_end(moving_role)
            };
            Some((folder, place))
        }
    };

    landed
}

/// The name `moving` would take, gone to `place` in `folder`, as the row
/// shows it: a note's without its `.md`.
#[must_use]
pub fn landed_name(moving: &Path, folder: &Path, place: Place) -> String {
    let name = moving
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let title = if Prefix::of(&name) == Prefix::Plain {
        beresta::project::roles::title_of(&name).to_owned()
    } else {
        name.strip_suffix(".md").unwrap_or(&name).to_owned()
    };
    let shown = match place {
        Place::Among { role, position } => {
            let others = arrange::run_of(folder, role).map_or(0, |run| {
                run.iter().filter(|sibling| *sibling != moving).count()
            });
            let number = u32::try_from(position.min(others) + 1).unwrap_or(u32::MAX);
            format!(
                "{}. {title}",
                beresta::project::roles::numeral(role, number, false)
            )
        }
        Place::Unnumbered => title,
    };

    shown
}

/// Moves `path` to the Trash.
///
/// # Errors
///
/// When the Trash refuses it.
pub fn trash(path: &Path) -> Result<(), String> {
    discard(path).map_err(|error| format!("Move to Trash failed: {error}"))
}

#[cfg(all(not(test), not(target_os = "ios")))]
fn discard(path: &Path) -> Result<(), trash::Error> {
    trash::delete(path)
}

/// iPadOS keeps no Trash an app can reach; until its shell offers one, a
/// file is never removed in its place.
#[cfg(all(not(test), target_os = "ios"))]
fn discard(_path: &Path) -> Result<(), String> {
    Err("this device has no Trash".to_owned())
}

// Tests reach the Trash through `discard` below, never the crate itself.
#[cfg(all(test, not(target_os = "ios")))]
use trash as _;

/// Tests remove what they would trash, so as not to fill the Trash.
#[cfg(test)]
fn discard(path: &Path) -> std::io::Result<()> {
    if path.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
}

/// Where `path` is after `from` moved to `to`: the same place under `to`
/// when it was `from` or under it, and nothing otherwise.
#[must_use]
pub fn moved(path: &Path, from: &Path, to: &Path) -> Option<PathBuf> {
    path.strip_prefix(from).ok().map(|rest| {
        if rest.as_os_str().is_empty() {
            to.to_owned()
        } else {
            to.join(rest)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_name_is_the_first_untitled_one_free() {
        let root = tempfile::tempdir().expect("a folder");
        assert_eq!(
            untitled(root.path(), false),
            root.path().join("Untitled.md")
        );
        make(&untitled(root.path(), false), false).expect("made");
        make(&root.path().join("Untitled 2.md"), false).expect("made");
        assert_eq!(
            untitled(root.path(), false),
            root.path().join("Untitled 3.md")
        );
        assert_eq!(untitled(root.path(), true), root.path().join("Untitled"));
        assert!(
            make(&root.path().join("Untitled.md"), false).is_err(),
            "never over a file"
        );
    }

    #[test]
    fn a_rename_keeps_a_note_a_note_and_never_overwrites() {
        let root = tempfile::tempdir().expect("a folder");
        let start = root.path().join("Start.md");
        std::fs::write(&start, "start").expect("written");
        std::fs::write(root.path().join("Other.md"), "keep me").expect("written");
        let mut renaming = Renaming::of(&start);
        assert_eq!(renaming.field, "Start");

        // The engine renames, as the workspace has it do.
        let rename = |from: &Path, to: &Path| {
            let name = to
                .file_name()
                .map(|name| name.to_string_lossy().into_owned());
            beresta::ops::arrange::rename(from, &name.unwrap_or_default(), root.path())
                .map(drop)
                .map_err(|error| error.to_string())
        };
        renaming.field = "Other".to_owned();
        let target = renaming.target().expect("a name");
        assert_eq!(target, root.path().join("Other.md"));
        let refused = rename(&start, &target).expect_err("refused");
        assert!(refused.contains("Other.md"), "{refused}");
        let kept = std::fs::read_to_string(root.path().join("Other.md")).expect("read");
        assert_eq!(kept, "keep me");

        renaming.field = "start".to_owned();
        let lower = renaming.target().expect("a name");
        rename(&start, &lower).expect("a change of case renames");
        let names: Vec<String> = std::fs::read_dir(root.path())
            .expect("listed")
            .map(|entry| {
                entry
                    .expect("an entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert!(names.contains(&"start.md".to_owned()), "{names:?}");

        for bad in ["", "  ", "a/b", ".."] {
            renaming.field = bad.to_owned();
            assert!(renaming.target().is_err(), "{bad:?}");
        }
        let text = root.path().join("notes.txt");
        std::fs::write(&text, "").expect("written");
        assert_eq!(
            Renaming::of(&text).field,
            "notes.txt",
            "other files keep their extension"
        );
    }

    #[test]
    fn a_path_under_a_moved_folder_moves_with_it() {
        let (from, to) = (Path::new("/v/Part"), Path::new("/v/Book"));
        assert_eq!(
            moved(Path::new("/v/Part/One.md"), from, to),
            Some(PathBuf::from("/v/Book/One.md"))
        );
        assert_eq!(moved(from, from, to), Some(to.to_owned()));
        assert_eq!(moved(Path::new("/v/Partial.md"), from, to), None);
    }
}
