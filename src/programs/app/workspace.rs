//! The workspace: a vault open in the window, its files in the sidebar on
//! the left and beside it the main column, as the earlier editor laid it
//! out: a title bar with the sidebar's button and the note's name, the open
//! note on the desk, and a status bar along the bottom. Everything here is in points from the window's top-left
//! corner, so it is tested without a window.

use std::path::{Path, PathBuf};
use std::time::Instant;

use pinax::document::layout::pages::Item;

use crate::note::{GUTTER, NotePane};
use crate::quick_open::{Hit, QuickOpen};
use crate::sidebar::Sidebar;
use crate::ui::{self, Button, FAINT, LabelLook, MUTED, Ui};
use crate::vault::Vault;
use pinax::document::render::screen::PAPER;

/// The title bar's height.
pub const TITLE: f32 = 38.0;

/// The status bar's height.
pub const STATUS: f32 = 24.0;

/// The status bar's text size.
const STATUS_SIZE: f32 = 11.0;

/// The zoom steps, as multiples of the note's own size: the earlier
/// editor's.
pub const ZOOM_STEPS: [f32; 10] = [0.67, 0.75, 0.83, 0.92, 1.0, 1.1, 1.2, 1.35, 1.5, 1.7];

/// The step at which the note is at its own size.
pub const DEFAULT_ZOOM: usize = 4;

/// The narrowest the note is set, in points, however narrow the window.
const NARROWEST: f32 = 120.0;

/// A button of the chrome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    /// The sidebar header's button, which opens another vault.
    Vault,
    /// The title bar's button, which shows or hides the sidebar.
    Sidebar,
}

/// Where a press began, so a drag goes on where it started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Region {
    /// The file tree.
    Sidebar,
    /// The title bar above the note.
    Title,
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
    /// The zoom step, a place in `ZOOM_STEPS`.
    pub zoom_step: usize,
    /// The button the pointer is over.
    hovered: Option<Control>,
    /// Whether a press asked for another vault, which the app chooses.
    pub wants_vault: bool,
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
            zoom_step: DEFAULT_ZOOM,
            hovered: None,
            wants_vault: false,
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
            Ok(pane) => {
                self.note = Some(pane);
                self.fit_note();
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

    /// The desk the note lies on: its left edge, top, width, and height.
    #[must_use]
    pub fn desk(&self) -> (f32, f32, f32, f32) {
        let left = self.sidebar.width();

        (
            left,
            TITLE,
            (self.size.0 - left).max(0.0),
            (self.size.1 - TITLE - STATUS).max(0.0),
        )
    }

    /// The zoom: how many window points a point of the note takes.
    #[must_use]
    pub fn zoom(&self) -> f32 {
        ZOOM_STEPS.get(self.zoom_step).copied().unwrap_or(1.0)
    }

    /// Zooms to step `step`, kept within the steps there are.
    pub fn zoom_to(&mut self, step: usize) {
        self.zoom_step = step.min(ZOOM_STEPS.len() - 1);
        self.fit_note();
    }

    /// The desk's height in the note's points.
    #[must_use]
    pub fn visible_height(&self) -> f64 {
        f64::from(self.desk().3 / self.zoom())
    }

    /// Sets the note as wide as it prints, or as the desk allows in a
    /// narrow window, and keeps the cursor in view.
    pub fn fit_note(&mut self) {
        let zoom = self.zoom();
        let room = self.desk().2 / zoom - 2.0 * GUTTER;
        let height = self.visible_height();
        if let Some(pane) = self.note.as_mut() {
            pane.set_width(pane.measure().min(room).max(NARROWEST));
            pane.reveal_cursor(height);
        }
    }

    /// Where the note's text begins in the window, as scrolled: centered
    /// on the desk.
    #[must_use]
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a note scrolls a few thousand points"
    )]
    pub fn column_origin(&self) -> (f32, f32) {
        let (left, top, width, _) = self.desk();
        let zoom = self.zoom();

        self.note.as_ref().map_or((left, top), |pane| {
            (
                left + (0.5 * (width - pane.width * zoom)).max(0.0),
                top + (pane.top() - pane.scroll as f32) * zoom,
            )
        })
    }

    /// The point `(x, y)` of the window in the note's column.
    #[must_use]
    pub fn in_column(&self, (x, y): (f32, f32)) -> (f32, f32) {
        let (left, top) = self.column_origin();
        let zoom = self.zoom();

        ((x - left) / zoom, (y - top) / zoom)
    }

    /// The part of the window a point is in.
    #[must_use]
    pub fn region_at(&self, (x, y): (f32, f32)) -> Region {
        if x < self.sidebar.width() {
            Region::Sidebar
        } else if y >= self.size.1 - STATUS {
            Region::Status
        } else if y < TITLE {
            Region::Title
        } else {
            Region::Desk
        }
    }

    /// The title bar's button, which shows or hides the sidebar.
    #[must_use]
    pub fn sidebar_button(&self) -> Button {
        Button::in_bar("☰", self.sidebar.width() + 10.0, 0.0, TITLE)
    }

    /// The button at `point`, if any.
    #[must_use]
    pub fn control_at(&self, point: (f32, f32)) -> Option<Control> {
        let on_vault = !self.sidebar.is_hidden && Sidebar::vault_button().contains(point);
        if on_vault {
            Some(Control::Vault)
        } else if self.sidebar_button().contains(point) {
            Some(Control::Sidebar)
        } else {
            None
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

        match (region, self.control_at(point)) {
            (_, Some(Control::Vault)) => {
                self.wants_vault = true;
                true
            }
            (_, Some(Control::Sidebar)) => {
                self.toggle_sidebar();
                true
            }
            (Region::Sidebar, None) => {
                let file = self.sidebar.click(&self.vault, point.1);
                if let Some(path) = file {
                    self.open(&path);
                }
                true
            }
            (Region::Desk, None) => self.note.as_mut().is_some_and(|pane| {
                pane.click(column.0, column.1, extend);
                // While the button is held the preview stays as it was, so
                // nothing moves under the pointer.
                pane.editor.set_pointer_down(true);
                true
            }),
            (Region::Title | Region::Status, None) => false,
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
        let control = self.control_at(point);
        let control_changed = control != self.hovered;
        self.hovered = control;
        let row_changed = self
            .sidebar
            .hover(&self.vault, over_sidebar.then_some(point.1));

        control_changed || row_changed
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
        let height = self.visible_height();
        let zoom = self.zoom();
        match self.region_at(point) {
            Region::Sidebar => self.sidebar.scroll_by(&self.vault, amount, self.size.1),
            Region::Desk | Region::Title => {
                if let Some(pane) = self.note.as_mut() {
                    pane.scroll_by(f64::from(amount / zoom), height);
                }
            }
            Region::Status => {}
        }
    }

    /// The window was resized to `size`.
    pub fn resize(&mut self, size: (f32, f32)) {
        self.size = size;
        self.fit_note();
    }

    /// Shows or hides the sidebar.
    pub fn toggle_sidebar(&mut self) {
        self.sidebar.is_hidden = !self.sidebar.is_hidden;
        self.fit_note();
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
        if profile_changed {
            self.fit_note();
        }

        tree_changed || note_changed
    }

    /// The chrome: the sidebar, the title bar, the status bar, a word on
    /// an empty desk, and the quick open panel over them all.
    pub fn chrome_items(&mut self) -> Vec<Item> {
        let (left, _, width, desk_height) = self.desk();
        let mut items = Vec::new();
        if self.note.is_none() {
            let look = LabelLook {
                size: 15.0,
                ..LabelLook::PLAIN.in_color(MUTED)
            };
            let hint = "Open a note from the sidebar, or press ⌘O.";
            let hint_width = self.ui.width(hint, look);
            let x = left + 0.5 * (width - hint_width).max(0.0);
            items.extend(self.ui.label(
                hint,
                look,
                (x, ui::baseline_in(TITLE, desk_height, look)),
                width,
            ));
        }
        if !self.sidebar.is_hidden {
            let is_hovered = self.hovered == Some(Control::Vault);
            items.extend(
                self.sidebar
                    .items(&mut self.ui, &self.vault, self.size.1, is_hovered),
            );
        }
        items.extend(self.title_bar());
        items.extend(self.status_bar());
        if let Some(panel) = self.quick_open.as_ref() {
            items.extend(panel.items(&mut self.ui, self.size));
        }

        items
    }

    /// The title bar: the sidebar's button, and the note's name centered
    /// over the main column.
    fn title_bar(&mut self) -> Vec<Item> {
        let (left, _, width, _) = self.desk();
        let look = LabelLook::PLAIN.in_color(MUTED);
        let mut items = vec![
            ui::fill((left, 0.0), (width, TITLE), PAPER),
            ui::fill((left, TITLE - 1.0), (width, 1.0), FAINT),
        ];
        let is_hovered = self.hovered == Some(Control::Sidebar);
        items.extend(self.sidebar_button().items(&mut self.ui, is_hovered));
        let name = self.note.as_ref().map_or_else(String::new, NotePane::name);
        // The name is kept clear of the button on either side.
        let room = width - 2.0 * (18.0 + Button::SIZE.0);
        let name_width = self.ui.width(&name, look).min(room);
        items.extend(self.ui.label(
            &name,
            look,
            (
                left + 0.5 * (width - name_width),
                ui::baseline_in(0.0, TITLE, look),
            ),
            room,
        ));

        items
    }

    /// The status bar: the profile and any message on the left; the words,
    /// the cursor's place, and whether the note is saved on the right.
    fn status_bar(&mut self) -> Vec<Item> {
        let (left, _, width, _) = self.desk();
        let top = self.size.1 - STATUS;
        let look = LabelLook {
            size: STATUS_SIZE,
            ..LabelLook::PLAIN.in_color(MUTED)
        };
        let baseline = ui::baseline_in(top, STATUS, look);
        let mut items = vec![
            ui::fill((left, top), (width, STATUS), PAPER),
            ui::fill((left, top), (width, 1.0), FAINT),
        ];
        let right = self.note.as_ref().map_or_else(Vec::new, |pane| {
            let (line, column) = pane.line_and_column();
            let state = if pane.is_dirty() { "unsaved" } else { "saved" };
            vec![
                format!("{} words", pane.word_count()),
                format!("Ln {line}, Col {column}"),
                state.to_owned(),
            ]
        });
        let mut x = left + width - 12.0;
        for text in right.iter().rev() {
            let text_width = self.ui.width(text, look);
            x -= text_width;
            items.extend(self.ui.label(text, look, (x, baseline), text_width + 1.0));
            x -= 16.0;
        }
        let profile = self
            .note
            .as_ref()
            .map(|pane| format!("profile: {}", pane.profile));
        let left_texts: Vec<String> = profile.into_iter().chain(self.message.clone()).collect();
        let mut from = left + 12.0;
        for text in &left_texts {
            let room = (x - from).max(0.0);
            let text_width = self.ui.width(text, look).min(room);
            items.extend(self.ui.label(text, look, (from, baseline), room));
            from += text_width + 16.0;
        }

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
    fn the_window_divides_into_sidebar_title_desk_and_status_bar() {
        let (_root, mut workspace) = workspace(&["One.md"]);
        assert_eq!(workspace.region_at((WIDTH - 1.0, 10.0)), Region::Sidebar);
        assert_eq!(workspace.region_at((WIDTH + 1.0, 10.0)), Region::Title);
        assert_eq!(
            workspace.region_at((WIDTH + 1.0, TITLE + 1.0)),
            Region::Desk
        );
        assert_eq!(
            workspace.region_at((WIDTH + 1.0, 800.0 - 1.0)),
            Region::Status
        );
        assert_eq!(
            workspace.region_at((WIDTH - 1.0, 800.0 - 1.0)),
            Region::Sidebar
        );
        workspace.toggle_sidebar();
        assert_eq!(workspace.region_at((1.0, TITLE + 1.0)), Region::Desk);
        assert_eq!(
            workspace.desk(),
            (0.0, TITLE, 1200.0, 800.0 - TITLE - STATUS)
        );
    }

    #[test]
    fn the_buttons_open_a_vault_and_hide_the_sidebar() {
        let (_root, mut workspace) = workspace(&["One.md"]);
        let (x, y) = Sidebar::vault_button().origin;
        assert!(workspace.press((x + 2.0, y + 2.0), false));
        assert!(workspace.wants_vault);
        let (x, y) = workspace.sidebar_button().origin;
        assert!(x > WIDTH);
        assert!(workspace.hover((x + 2.0, y + 2.0)));
        assert!(!workspace.hover((x + 3.0, y + 2.0)));
        workspace.press((x + 2.0, y + 2.0), false);
        assert!(workspace.sidebar.is_hidden);
        assert!(workspace.sidebar_button().origin.0 < WIDTH);
    }

    #[test]
    fn the_column_is_centered_and_a_click_lands_in_it_at_any_zoom() {
        let (root, mut workspace) = workspace(&["One.md"]);
        workspace.open(&root.path().join("One.md"));
        for step in [DEFAULT_ZOOM, DEFAULT_ZOOM + 3] {
            workspace.zoom_to(step);
            let zoom = workspace.zoom();
            let pane = workspace.note.as_ref().expect("a note");
            let (left, _, width, _) = workspace.desk();
            let (x, y) = workspace.column_origin();
            assert!((x - (left + 0.5 * (width - pane.width * zoom))).abs() < 1e-3);
            let column = workspace.in_column((x + 5.0 * zoom, y + 7.0 * zoom));
            assert!((column.0 - 5.0).abs() < 1e-3 && (column.1 - 7.0).abs() < 1e-3);
        }
        workspace.zoom_to(99);
        assert_eq!(workspace.zoom_step, ZOOM_STEPS.len() - 1);
    }

    #[test]
    fn a_narrow_window_narrows_the_column_and_a_wide_one_keeps_the_printed_width() {
        let (root, mut workspace) = workspace(&["One.md"]);
        workspace.open(&root.path().join("One.md"));
        let measure = workspace.note.as_ref().expect("a note").measure();
        assert!((workspace.note.as_ref().expect("a note").width - measure).abs() < 1e-3);
        workspace.resize((WIDTH + 300.0, 800.0));
        let narrow = workspace.note.as_ref().expect("a note").width;
        assert!((narrow - (300.0 - 2.0 * GUTTER)).abs() < 1e-3);
        workspace.resize((3000.0, 800.0));
        assert!((workspace.note.as_ref().expect("a note").width - measure).abs() < 1e-3);
    }

    #[test]
    fn a_drag_selects_only_when_the_press_began_on_the_desk() {
        let (root, mut workspace) = workspace(&["One.md"]);
        std::fs::write(root.path().join("One.md"), "one two three four").expect("written");
        workspace.open(&root.path().join("One.md"));
        let (left, top) = workspace.column_origin();
        let (start, top) = (left + 1.0, top + 5.0);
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
