//! The workspace: a vault open in the window, its files in the sidebar on
//! the left, the open note on the desk beside it, and a status bar along
//! the bottom. Everything here is in points from the window's top-left
//! corner, so it is tested without a window.

use std::path::{Path, PathBuf};
use std::time::Instant;

use pinax::document::layout::pages::Item;

use crate::note::{MARGIN, NotePane};
use crate::quick_open::{Hit, QuickOpen};
use crate::sidebar::Sidebar;
use crate::ui::{self, BORDER, CHROME, LabelLook, MUTED, Ui};
use crate::vault::Vault;

/// The status bar's height.
pub const STATUS: f32 = 26.0;

/// Where a press began, so a drag goes on where it started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Region {
    /// The file tree.
    Sidebar,
    /// The desk the note lies on.
    Desk,
    /// The status bar.
    Status,
}

/// A vault open in the window.
pub struct Workspace {
    /// The vault.
    pub vault: Vault,
    /// Its file tree.
    pub sidebar: Sidebar,
    /// The note open, if any.
    pub note: Option<NotePane>,
    /// The chrome's fonts.
    pub ui: Ui,
    /// The window's size.
    pub size: (f32, f32),
    /// Where the press now held began.
    pressed: Option<Region>,
    /// The quick open panel, while it is open.
    pub quick_open: Option<QuickOpen>,
    /// What went wrong last, shown in the status bar until the next file
    /// opens.
    pub message: Option<String>,
}

impl Workspace {
    /// The vault at `root` open in a window `size` big, with no note open.
    #[must_use]
    pub fn new(root: &Path, size: (f32, f32)) -> Self {
        Self {
            vault: Vault::read(root),
            sidebar: Sidebar::default(),
            note: None,
            ui: Ui::new(),
            size,
            pressed: None,
            quick_open: None,
            message: None,
        }
    }

    /// Opens the file at `path`: a note for editing, the note open before
    /// saved first if it has changes.
    pub fn open(&mut self, path: &Path) {
        let is_note = path.extension().is_some_and(|extension| extension == "md");
        if is_note {
            self.open_note(path);
        } else {
            let name = path
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
            self.message = Some(format!(
                "{name} opens in the viewer, which is still to come"
            ));
        }
    }

    fn open_note(&mut self, path: &Path) {
        self.save();
        let opened = NotePane::open(path.to_owned());
        match opened {
            Ok(mut pane) => {
                pane.reveal_cursor(f64::from(self.desk_height()));
                self.note = Some(pane);
                self.message = None;
                self.sidebar.set_active(&self.vault.root, Some(path));
            }
            Err(error) => {
                self.message = Some(format!("{}: {error}", path.display()));
            }
        }
    }

    /// Saves the open note if it has changes.
    pub fn save(&mut self) {
        if let Some(pane) = self.note.as_mut()
            && pane.is_dirty()
        {
            pane.save();
        }
    }

    /// The window's title: the note's name and the vault's.
    #[must_use]
    pub fn title(&self) -> String {
        let vault = self.vault.name();

        self.note
            .as_ref()
            .map_or(vault.clone(), |pane| format!("{} — {vault}", pane.title()))
    }

    /// The desk's left edge and width.
    #[must_use]
    pub fn desk(&self) -> (f32, f32) {
        let left = self.sidebar.width();

        (left, (self.size.0 - left).max(0.0))
    }

    /// The desk's height: the window's above the status bar.
    #[must_use]
    pub fn desk_height(&self) -> f32 {
        (self.size.1 - STATUS).max(0.0)
    }

    /// Where the page the note lies on begins across the window: centered
    /// on the desk, or at its edge when the desk is narrower than the page.
    #[must_use]
    pub fn sheet_left(&self) -> f32 {
        let (left, width) = self.desk();
        let sheet = self
            .note
            .as_ref()
            .map_or(0.0, |pane| pane.view.width + 2.0 * MARGIN);

        left + (0.5 * (width - sheet)).max(0.0)
    }

    /// The point `(x, y)` of the window in the note's column.
    #[must_use]
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a note scrolls a few thousand points"
    )]
    pub fn in_column(&self, (x, y): (f32, f32)) -> (f32, f32) {
        let scroll = self.note.as_ref().map_or(0.0, |pane| pane.scroll as f32);

        (x - self.sheet_left() - MARGIN, y + scroll - MARGIN)
    }

    /// The part of the window a point is in.
    #[must_use]
    pub fn region_at(&self, (x, y): (f32, f32)) -> Region {
        if y >= self.desk_height() {
            Region::Status
        } else if x < self.sidebar.width() {
            Region::Sidebar
        } else {
            Region::Desk
        }
    }

    /// Opens the quick open panel over the vault's notes.
    pub fn show_quick_open(&mut self) {
        self.quick_open = Some(QuickOpen::new(&self.vault));
    }

    /// Opens the note chosen in place `n` of the quick open panel, and
    /// closes it.
    pub fn choose_quick_open(&mut self, n: usize) {
        let chosen = self.quick_open.take().and_then(|panel| panel.choice(n));
        if let Some(path) = chosen {
            self.open(&path);
        }
    }

    /// A press at `point`; `extend` when Shift is held. True when anything
    /// changed. With the quick open panel up, a press on a note opens it
    /// and one beside the panel closes it.
    pub fn press(&mut self, point: (f32, f32), extend: bool) -> bool {
        let panel = self
            .quick_open
            .as_ref()
            .map(|panel| panel.hit(point, self.size));
        match panel {
            Some(Hit::Row(n)) => self.choose_quick_open(n),
            Some(Hit::Outside) => self.quick_open = None,
            Some(Hit::Panel) | None => {}
        }

        panel.is_some() || self.press_beneath(point, extend)
    }

    fn press_beneath(&mut self, point: (f32, f32), extend: bool) -> bool {
        let region = self.region_at(point);
        self.pressed = Some(region);
        let column = self.in_column(point);

        match region {
            Region::Sidebar => {
                let file = self.sidebar.click(&self.vault, point.1);
                if let Some(path) = file {
                    self.open(&path);
                }
                true
            }
            Region::Desk => self.note.as_mut().is_some_and(|pane| {
                pane.click(column.0, column.1, extend);
                // While the button is held the preview stays as it was, so
                // nothing moves under the pointer.
                pane.editor.set_pointer_down(true);
                true
            }),
            Region::Status => false,
        }
    }

    /// The pointer moved to `point` with the button held. True when
    /// anything changed.
    pub fn drag(&mut self, point: (f32, f32)) -> bool {
        let column = self.in_column(point);
        let on_desk = self.pressed == Some(Region::Desk);

        on_desk
            && self.note.as_mut().is_some_and(|pane| {
                pane.click(column.0, column.1, true);
                true
            })
    }

    /// The pointer moved to `point`; true when what is drawn changed.
    pub fn hover(&mut self, point: (f32, f32)) -> bool {
        let over_sidebar = self.region_at(point) == Region::Sidebar;

        self.sidebar
            .hover(&self.vault, over_sidebar.then_some(point.1))
    }

    /// The button was let go.
    pub fn release(&mut self) {
        if let Some(pane) = self.note.as_mut() {
            pane.editor.set_pointer_down(false);
            pane.relayout();
        }
        self.pressed = None;
    }

    /// Scrolls what is under `point` by `amount`.
    pub fn wheel(&mut self, point: (f32, f32), amount: f32) {
        let height = self.desk_height();
        match self.region_at(point) {
            Region::Sidebar => self.sidebar.scroll_by(&self.vault, amount, self.size.1),
            Region::Desk => {
                if let Some(pane) = self.note.as_mut() {
                    let most = (pane.column_height() - f64::from(height)).max(0.0);
                    pane.scroll = (pane.scroll + f64::from(amount)).clamp(0.0, most);
                }
            }
            Region::Status => {}
        }
    }

    /// The window was resized to `size`.
    pub fn resize(&mut self, size: (f32, f32)) {
        self.size = size;
        let height = f64::from(self.desk_height());
        if let Some(pane) = self.note.as_mut() {
            pane.reveal_cursor(height);
        }
    }

    /// Shows or hides the sidebar.
    pub fn toggle_sidebar(&mut self) {
        self.sidebar.is_hidden = !self.sidebar.is_hidden;
    }

    /// Takes in files changed on disk: the tree is read again when a file
    /// appeared or went, the open note takes in an edit made elsewhere, and
    /// a changed profile sets it again. True when anything shown changed.
    pub fn take_in(&mut self, paths: &[PathBuf]) -> bool {
        let is_shown = |path: &Path| {
            !path
                .strip_prefix(&self.vault.root)
                .unwrap_or(path)
                .components()
                .any(|part| part.as_os_str().to_string_lossy().starts_with('.'))
        };
        let tree_changed = paths
            .iter()
            .any(|path| is_shown(path) && path.exists() != self.vault.find(path).is_some());
        let profile_changed = paths.iter().any(|path| is_profile(path));
        if tree_changed {
            self.vault = Vault::read(&self.vault.root);
        }
        let note_changed = self.note.as_mut().is_some_and(|pane| {
            let was_changed = paths.contains(&pane.path) && pane.take_in_disk();
            if profile_changed {
                pane.restyle();
            }
            was_changed || profile_changed
        });

        tree_changed || note_changed
    }

    /// The note's path within the vault, as the status bar shows it.
    #[must_use]
    pub fn relative_path(&self, path: &Path) -> String {
        let relative = path.strip_prefix(&self.vault.root).unwrap_or(path);
        let shown = relative.with_extension("");

        shown.display().to_string()
    }

    /// The chrome: the sidebar, the status bar, and a word on an empty desk.
    pub fn chrome_items(&mut self) -> Vec<Item> {
        let width = self.size.0;
        let desk_height = self.desk_height();
        let mut items = Vec::new();
        if self.note.is_none() {
            let (left, desk_width) = self.desk();
            let look = LabelLook::PLAIN.in_color(MUTED);
            let hint = "Choose a note from the sidebar";
            let hint_width = self.ui.width(hint, look);
            let x = left + 0.5 * (desk_width - hint_width).max(0.0);
            items.extend(
                self.ui
                    .label(hint, look, (x, 0.5 * desk_height), desk_width),
            );
        }
        if !self.sidebar.is_hidden {
            items.extend(self.sidebar.items(&mut self.ui, &self.vault, desk_height));
        }
        items.push(ui::fill((0.0, desk_height), (width, STATUS), CHROME));
        items.push(ui::fill((0.0, desk_height), (width, 1.0), BORDER));
        let look = LabelLook::PLAIN.in_color(MUTED).at_weight(400);
        let left_text = self.message.clone().unwrap_or_else(|| {
            self.note
                .as_ref()
                .map_or_else(String::new, |pane| self.relative_path(&pane.path))
        });
        let baseline = ui::baseline_in(desk_height, STATUS, look);
        let panel = self
            .quick_open
            .as_ref()
            .map_or_else(Vec::new, |panel| panel.items(&mut self.ui, self.size));
        let right_text = self
            .note
            .as_ref()
            .map_or_else(String::new, |pane| pane.profile.clone());
        let right_width = self.ui.width(&right_text, look);
        items.extend(self.ui.label(
            &left_text,
            look,
            (12.0, baseline),
            width - right_width - 36.0,
        ));
        items.extend(self.ui.label(
            &right_text,
            look,
            (width - right_width - 12.0, baseline),
            right_width + 1.0,
        ));
        items.extend(panel);

        items
    }

    /// Saves when the writer has paused long enough by `now`; true when
    /// it did.
    pub fn save_if_due(&mut self, now: Instant) -> bool {
        self.note.as_mut().is_some_and(|pane| pane.save_if_due(now))
    }

    /// The open note's path.
    #[must_use]
    pub fn note_path(&self) -> Option<PathBuf> {
        self.note.as_ref().map(|pane| pane.path.clone())
    }
}

/// Whether `path` is a file the note's style comes from: a profile in a
/// `.pinax` folder, or a document's `+document.toml`.
fn is_profile(path: &Path) -> bool {
    let is_toml = path
        .extension()
        .is_some_and(|extension| extension == "toml");
    let in_anchor = path
        .parent()
        .and_then(Path::file_name)
        .is_some_and(|folder| folder == ".pinax");
    let is_document = path
        .file_name()
        .is_some_and(|name| name == "+document.toml");

    (is_toml && in_anchor) || is_document
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sidebar::{HEADER, ROW, WIDTH};
    use crate::vault::tests::vault_of;

    fn workspace(files: &[&str]) -> (tempfile::TempDir, Workspace) {
        let root = vault_of(files);
        let workspace = Workspace::new(root.path(), (1200.0, 800.0));

        (root, workspace)
    }

    /// A point in the middle of sidebar row `n`.
    fn row(n: u16) -> (f32, f32) {
        (40.0, HEADER + 6.0 + (f32::from(n) + 0.5) * ROW)
    }

    #[test]
    fn a_click_on_a_note_in_the_sidebar_opens_it() {
        let (root, mut workspace) = workspace(&["Part/One.md", "Two.md"]);
        assert!(workspace.note.is_none());
        workspace.press(row(1), false);
        workspace.release();
        assert_eq!(workspace.note_path(), Some(root.path().join("Two.md")));
        assert_eq!(workspace.sidebar.active, Some(root.path().join("Two.md")));
        assert!(workspace.title().starts_with("Two — "));
    }

    #[test]
    fn opening_another_note_saves_the_one_before() {
        let (root, mut workspace) = workspace(&["One.md", "Two.md"]);
        workspace.open(&root.path().join("One.md"));
        let pane = workspace.note.as_mut().expect("a note");
        pane.key(crate::note::Action::Type("!".to_owned()), Instant::now());
        workspace.open(&root.path().join("Two.md"));
        let written = std::fs::read_to_string(root.path().join("One.md")).expect("it reads");
        assert!(written.contains('!'));
    }

    #[test]
    fn a_note_that_cannot_be_read_leaves_a_message_and_the_open_note() {
        let (root, mut workspace) = workspace(&["One.md"]);
        workspace.open(&root.path().join("One.md"));
        workspace.open(&root.path().join("Gone.md"));
        assert_eq!(workspace.note_path(), Some(root.path().join("One.md")));
        assert!(
            workspace
                .message
                .as_deref()
                .is_some_and(|text| text.contains("Gone.md"))
        );
    }

    #[test]
    fn a_file_that_is_not_a_note_leaves_the_note_open() {
        let (root, mut workspace) = workspace(&["One.md", "data.toml"]);
        workspace.open(&root.path().join("One.md"));
        workspace.open(&root.path().join("data.toml"));
        assert_eq!(workspace.note_path(), Some(root.path().join("One.md")));
        assert!(
            workspace
                .message
                .as_deref()
                .is_some_and(|text| text.starts_with("data.toml"))
        );
    }

    #[test]
    fn quick_open_opens_the_note_chosen_and_a_press_beside_it_closes_it() {
        let (root, mut workspace) = workspace(&["Book/Fibers.md", "Book/Field.md"]);
        workspace.show_quick_open();
        let panel = workspace.quick_open.as_mut().expect("the panel");
        panel.type_text("fie");
        let (left, top, _) = QuickOpen::frame(workspace.size);
        let first_row = (left + 20.0, top + crate::quick_open::FIELD + 6.0 + 10.0);
        workspace.press(first_row, false);
        assert!(workspace.quick_open.is_none());
        assert_eq!(
            workspace.note_path(),
            Some(root.path().join("Book/Field.md"))
        );
        workspace.show_quick_open();
        workspace.press((2.0, 2.0), false);
        assert!(workspace.quick_open.is_none());
        assert_eq!(
            workspace.note_path(),
            Some(root.path().join("Book/Field.md"))
        );
    }

    #[test]
    fn files_made_and_removed_elsewhere_appear_and_go_in_the_tree() {
        let (root, mut workspace) = workspace(&["One.md"]);
        let new = root.path().join("New.md");
        std::fs::write(&new, "new").expect("written");
        assert!(workspace.take_in(std::slice::from_ref(&new)));
        assert!(workspace.vault.find(&new).is_some());
        assert!(!workspace.take_in(std::slice::from_ref(&new)));
        std::fs::remove_file(&new).expect("removed");
        assert!(workspace.take_in(std::slice::from_ref(&new)));
        assert!(workspace.vault.find(&new).is_none());
        let hidden = root.path().join(".git/HEAD");
        std::fs::create_dir_all(hidden.parent().expect("a parent")).expect("made");
        std::fs::write(&hidden, "x").expect("written");
        assert!(!workspace.take_in(&[hidden]));
    }

    #[test]
    fn the_open_note_takes_in_an_edit_and_a_profile_restyles_it() {
        let (root, mut workspace) = workspace(&[".pinax/book.toml", "One.md"]);
        let one = root.path().join("One.md");
        workspace.open(&one);
        std::fs::write(&one, "changed").expect("written");
        assert!(workspace.take_in(std::slice::from_ref(&one)));
        assert_eq!(
            workspace.note.as_ref().expect("a note").editor.text(),
            "changed"
        );
        let profile = root.path().join(".pinax/book.toml");
        assert!(workspace.take_in(&[profile]));
        assert!(is_profile(&root.path().join("+document.toml")));
        assert!(!is_profile(&root.path().join("data.toml")));
    }

    #[test]
    fn the_window_divides_into_sidebar_desk_and_status_bar() {
        let (_root, mut workspace) = workspace(&["One.md"]);
        assert_eq!(workspace.region_at((WIDTH - 1.0, 10.0)), Region::Sidebar);
        assert_eq!(workspace.region_at((WIDTH + 1.0, 10.0)), Region::Desk);
        assert_eq!(
            workspace.region_at((WIDTH + 1.0, 800.0 - 1.0)),
            Region::Status
        );
        workspace.toggle_sidebar();
        assert_eq!(workspace.region_at((1.0, 10.0)), Region::Desk);
        assert_eq!(workspace.desk(), (0.0, 1200.0));
    }

    #[test]
    fn the_page_is_centered_on_the_desk_and_a_click_lands_in_its_column() {
        let (root, mut workspace) = workspace(&["One.md"]);
        workspace.open(&root.path().join("One.md"));
        let pane = workspace.note.as_ref().expect("a note");
        let sheet = pane.view.width + 2.0 * MARGIN;
        let (left, width) = workspace.desk();
        let sheet_left = workspace.sheet_left();
        assert!((sheet_left - (left + 0.5 * (width - sheet))).abs() < 1e-3);
        let column = workspace.in_column((sheet_left + MARGIN + 5.0, MARGIN + 7.0));
        assert!((column.0 - 5.0).abs() < 1e-3 && (column.1 - 7.0).abs() < 1e-3);
    }

    #[test]
    fn a_drag_selects_only_when_the_press_began_on_the_desk() {
        let (root, mut workspace) = workspace(&["One.md"]);
        std::fs::write(root.path().join("One.md"), "one two three four").expect("written");
        workspace.open(&root.path().join("One.md"));
        let top = MARGIN + 5.0;
        let start = workspace.sheet_left() + MARGIN + 1.0;
        workspace.press((start, top), false);
        assert!(workspace.drag((start + 60.0, top)));
        workspace.release();
        let range = workspace
            .note
            .as_ref()
            .expect("a note")
            .editor
            .selection()
            .main();
        assert!(!range.is_empty());
        workspace.press(row(0), false);
        assert!(!workspace.drag((start + 90.0, top)));
    }
}
