//! Managing files from the sidebar: a new note or folder, a file renamed
//! (through the engine, which mends the links to it),
//! one moved to the Trash, one shown in the Finder, as the context menu of
//! a row offers them; and a file from elsewhere copied in.

use std::path::{Path, PathBuf};

use beresta::ops::arrange::{self, Place};
use beresta::project::paths::Prefix;
use beresta::project::roles::Role;
use unicode_normalization::UnicodeNormalization;

/// What can be done to a file or folder of the sidebar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileAction {
    /// A new note in the folder, or beside the file.
    NewNote,
    /// A new folder in the folder, or beside the file.
    NewFolder,
    /// The name changed, written in place in its row.
    Rename,
    /// Exported, through the card that asks what of it and how; a note's.
    Export,
    /// Moved to the Trash.
    Trash,
    /// Shown in the Finder.
    Reveal,
}

impl FileAction {
    /// What a row's context menu offers, in order.
    pub const OFFERED: [Self; 6] = [
        Self::NewNote,
        Self::NewFolder,
        Self::Rename,
        Self::Export,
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
            Self::Export => "Export…",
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
#[must_use]
pub fn is_note(path: &Path) -> bool {
    !path.is_dir() && path.extension().is_some_and(|extension| extension == "md")
}

/// The first free name for a new note, or folder, in `folder`: `Untitled`,
/// then `Untitled 2`, and on.
#[must_use]
pub fn untitled(folder: &Path, is_folder: bool) -> PathBuf {
    let name = if is_folder { "Untitled" } else { "Untitled.md" };

    free_place(folder, name)
}

/// The first free place in `folder` for a file called `name`: the name
/// itself, then with ` 2`, ` 3`, and on, before its extension.
#[must_use]
pub fn free_place(folder: &Path, name: &str) -> PathBuf {
    let named = Path::new(name);
    let stem = named
        .file_stem()
        .map_or_else(|| name.into(), |stem| stem.to_string_lossy());
    let extension = named.extension().map_or_else(String::new, |extension| {
        format!(".{}", extension.to_string_lossy())
    });
    let numbered = |n: usize| {
        if n == 1 {
            name.to_owned()
        } else {
            format!("{stem} {n}{extension}")
        }
    };

    // A folder holds far fewer files than this.
    (1..100_000)
        .map(|n| folder.join(numbered(n)))
        .find(|path| !path.exists())
        .unwrap_or_else(|| folder.join(name))
}

/// Copies `source`, a file or a whole folder from outside the vault, into
/// `folder` under its own name, composed, or the first free one after it,
/// unnumbered, so it waits among the names as an aside until it is dragged
/// into its place. The original is left where it was.
///
/// # Errors
///
/// When `source` has no name or the file system refuses.
pub fn copy_in(source: &Path, folder: &Path) -> Result<PathBuf, String> {
    let copied = source
        .file_name()
        .map(|name| free_place(folder, &name.to_string_lossy().nfc().collect::<String>()))
        .ok_or_else(|| format!("{} has no name to copy", source.display()))
        .and_then(|target| {
            copy_whole(source, &target)
                .map(|()| target)
                .map_err(|error| format!("Could not copy {}: {error}", source.display()))
        });

    copied
}

/// Copies the file or folder `source` to `target`, folders whole.
fn copy_whole(source: &Path, target: &Path) -> std::io::Result<()> {
    let result = if source.is_dir() {
        std::fs::create_dir(target).and_then(|()| {
            std::fs::read_dir(source)?.try_for_each(|entry| {
                let entry = entry?;
                copy_whole(&entry.path(), &target.join(entry.file_name()))
            })
        })
    } else {
        std::fs::copy(source, target).map(drop)
    };

    result
}

/// Makes a new empty note, or folder, at `path`, unnumbered.
///
/// # Errors
///
/// When the file system refuses.
pub fn make(path: &Path, is_folder: bool) -> Result<(), String> {
    let links_root = path.parent().unwrap_or(path);
    beresta::ops::arrange::create(path, is_folder, Place::Unnumbered, links_root)
        .map(drop)
        .map_err(|error| error.to_string())
}

/// The folder `moving` goes into, and its place there, landed as `landing`
/// says: into a folder, after the names of its role; beside a row, taking
/// that row's role and its place above or below it, so a note let go just
/// below the last chapter is the next chapter and one let go just above the
/// first appendix is the first appendix; first of a role a folder has none
/// of yet, the first front matter or the first appendix. A name numbering does not count,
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
        Landing::First { folder, role } => {
            let place = if is_counted {
                Place::Among {
                    role: *role,
                    position: 0,
                }
            } else {
                Place::Unnumbered
            };
            Some((folder.clone(), place))
        }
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

/// Moves `path` to the Trash and closes up the run it leaves, mending the
/// links under `links_root` to the names renumbered; gives the renames.
///
/// # Errors
///
/// When the Trash refuses it, or a name around it cannot be renumbered.
pub fn trash(path: &Path, links_root: &Path) -> Result<beresta::ops::arrange::Change, String> {
    beresta::ops::arrange::trash(path, links_root, discard)
        .map_err(|error| format!("Move to Trash failed: {error}"))
}

#[cfg(not(test))]
fn discard(path: &Path) -> std::io::Result<()> {
    beresta::platform::trash(path)
}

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
    fn a_folder_copied_in_comes_whole_under_a_free_composed_name() {
        let outside = tempfile::tempdir().expect("a folder");
        let source = outside.path().join("Cafe\u{301}");
        std::fs::create_dir_all(source.join("Inner")).expect("made");
        std::fs::write(source.join("Inner/Note.md"), "x").expect("written");
        let vault = tempfile::tempdir().expect("a folder");
        std::fs::create_dir(vault.path().join("Café")).expect("made");
        let copied = copy_in(&source, vault.path()).expect("copied");
        assert_eq!(copied, vault.path().join("Café 2"));
        assert!(copied.join("Inner/Note.md").is_file());
        assert!(source.join("Inner/Note.md").is_file());
        assert_eq!(
            free_place(vault.path(), "Figure.svg"),
            vault.path().join("Figure.svg")
        );
    }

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
