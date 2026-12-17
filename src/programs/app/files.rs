//! Managing files from the sidebar: a new note or folder, a file renamed,
//! one moved to the Trash, one shown in the Finder; and the small menu a
//! right click on a row opens to offer them.

use std::path::{Path, PathBuf};

use pinax::document::layout::pages::Item;
use pinax::document::render::screen::PAPER;

use crate::ui::{self, BORDER, HOVER, LabelLook, Ui};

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
    /// What the menu calls it.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::NewNote => "New Note",
            Self::NewFolder => "New Folder",
            Self::Rename => "Rename",
            Self::Trash => "Move to Trash",
            Self::Reveal => "Show in Finder",
        }
    }
}

/// The menu a right click on a row opens.
#[derive(Clone, Debug, PartialEq)]
pub struct FileMenu {
    /// The file or folder it acts on.
    pub path: PathBuf,
    /// Its top left corner in the window.
    pub origin: (f32, f32),
    /// The item under the pointer, by its place.
    pub hovered: Option<usize>,
}

/// The menu's width.
const MENU_WIDTH: f32 = 170.0;
/// The height of an item of the menu.
const MENU_ROW: f32 = 24.0;
/// The space above and below the items.
const MENU_PAD: f32 = 5.0;

impl FileMenu {
    /// What the menu offers, in order.
    pub const ACTIONS: [FileAction; 5] = [
        FileAction::NewNote,
        FileAction::NewFolder,
        FileAction::Rename,
        FileAction::Trash,
        FileAction::Reveal,
    ];

    /// The menu for `path`, its corner at `point` and kept inside a window
    /// `size` big.
    #[must_use]
    pub fn new(path: PathBuf, point: (f32, f32), size: (f32, f32)) -> Self {
        let (width, height) = Self::size();
        let origin = (
            point.0.min(size.0 - width).max(0.0),
            point.1.min(size.1 - height).max(0.0),
        );

        Self {
            path,
            origin,
            hovered: None,
        }
    }

    /// How big the menu is.
    #[must_use]
    pub fn size() -> (f32, f32) {
        #[allow(clippy::cast_precision_loss, reason = "the menu has a few items")]
        let rows = Self::ACTIONS.len() as f32;

        (MENU_WIDTH, 2.0 * MENU_PAD + rows * MENU_ROW)
    }

    /// The place of the item at `point`, if one is there.
    #[must_use]
    pub fn index_at(&self, point: (f32, f32)) -> Option<usize> {
        let x = point.0 - self.origin.0;
        let y = point.1 - self.origin.1 - MENU_PAD;
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the point is checked to be over the items"
        )]
        let index = ((0.0..MENU_WIDTH).contains(&x) && y >= 0.0).then(|| (y / MENU_ROW) as usize);

        index.filter(|index| *index < Self::ACTIONS.len())
    }

    /// The action at `point`, if one is there.
    #[must_use]
    pub fn action_at(&self, point: (f32, f32)) -> Option<FileAction> {
        self.index_at(point).map(|index| Self::ACTIONS[index])
    }

    /// What is drawn.
    pub fn items(&self, ui: &mut Ui) -> Vec<Item> {
        let (left, top) = self.origin;
        let (width, height) = Self::size();
        let mut items = vec![
            ui::fill((left - 1.0, top - 1.0), (width + 2.0, height + 2.0), BORDER),
            ui::fill((left, top), (width, height), PAPER),
        ];
        for (n, action) in Self::ACTIONS.iter().enumerate() {
            #[allow(clippy::cast_precision_loss, reason = "the menu has a few items")]
            let row_top = top + MENU_PAD + n as f32 * MENU_ROW;
            if self.hovered == Some(n) {
                items.push(ui::fill(
                    (left + 4.0, row_top),
                    (width - 8.0, MENU_ROW),
                    HOVER,
                ));
            }
            let baseline = ui::baseline_in(row_top, MENU_ROW, LabelLook::PLAIN);
            items.extend(ui.label(
                action.label(),
                LabelLook::PLAIN,
                (left + 14.0, baseline),
                width - 28.0,
            ));
        }

        items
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

/// Renames `from` to `to`, never over another file; a change of case alone
/// is a rename of the same file.
///
/// # Errors
///
/// When `to` is another file that exists, or the file system refuses.
pub fn rename(from: &Path, to: &Path) -> Result<(), String> {
    let is_same_file = from
        .canonicalize()
        .ok()
        .zip(to.canonicalize().ok())
        .is_some_and(|(one, two)| one == two);
    let name = to
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());

    if to.exists() && !is_same_file {
        Err(format!("Rename failed: “{name}” is already there"))
    } else {
        std::fs::rename(from, to).map_err(|error| format!("Rename failed: {error}"))
    }
}

/// Moves `path` to the Trash.
///
/// # Errors
///
/// When the Trash refuses it.
pub fn trash(path: &Path) -> Result<(), String> {
    discard(path).map_err(|error| format!("Move to Trash failed: {error}"))
}

#[cfg(not(test))]
fn discard(path: &Path) -> Result<(), trash::Error> {
    trash::delete(path)
}

// Tests reach the Trash through `discard` below, never the crate itself.
#[cfg(test)]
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

    #[test]
    fn the_menu_stays_in_the_window_and_finds_its_items() {
        let menu = FileMenu::new(PathBuf::from("a.md"), (990.0, 790.0), (1000.0, 800.0));
        let (width, height) = FileMenu::size();
        assert!((menu.origin.0 - (1000.0 - width)).abs() < 0.01);
        assert!((menu.origin.1 - (800.0 - height)).abs() < 0.01);
        let at = |n: f32| {
            menu.action_at((
                menu.origin.0 + 10.0,
                menu.origin.1 + MENU_PAD + (n + 0.5) * MENU_ROW,
            ))
        };
        assert_eq!(at(0.0), Some(FileAction::NewNote));
        assert_eq!(at(3.0), Some(FileAction::Trash));
        assert_eq!(at(5.0), None);
        assert_eq!(
            menu.action_at((menu.origin.0 - 1.0, menu.origin.1 + 10.0)),
            None
        );
    }
}
