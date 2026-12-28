//! What a key and a menu choice do to the workspace, the same for the Mac's
//! window and the iPad's keyboard: each shell turns its own presses into a
//! [`Press`] and hands them here, and does itself only what the workspace
//! cannot, such as opening a folder or sizing a window.

use std::time::Instant;

use crate::files::FileAction;
use crate::keys::{Key, NamedKey};
use crate::menus::{Choice, Deed, Press};
use crate::note::{self, Action, NotePane};
use crate::view::{LINE, PageView};
use crate::workspace::{
    DEFAULT_ZOOM, Desk, FieldChange, Focus, Overlay, Panel, Workspace, ZOOM_STEPS,
};

/// The system's clipboard, as the shell reaches it.
pub trait Clipboard {
    /// The text on the clipboard, if it holds text.
    fn text(&mut self) -> Option<String>;

    /// Puts `text` on the clipboard; false when it could not.
    fn set_text(&mut self, text: String) -> bool;
}

/// What a menu choice leaves to the shell, which the workspace cannot do
/// itself.
#[derive(Clone, Debug, PartialEq)]
pub enum Chosen {
    /// The workspace did it; true when anything changed.
    Done(bool),
    /// The shell is to do this.
    Shell(Deed),
}

impl Workspace {
    /// What a key does to the workspace; false when it does nothing. A key
    /// that asks for a folder asks [`Effect::ChooseVault`] of the shell.
    pub fn key(&mut self, press: &Press, clipboard: &mut dyn Clipboard) -> bool {
        let modifiers = press.modifiers;
        let command = modifiers.command || modifiers.control;
        let choice = Choice::of_press(press);

        if let Some(pressed) = self.menus_mut().map(|menus| menus.key(press)) {
            // The menus drawn in the window take every key while open.
            self.take_menus_pressed(pressed);
            true
        } else if self.draws_menus && press.key == Key::Named(NamedKey::F10) {
            self.toggle_menus();
            true
        } else if self.appearance_card.is_some() && press.key == Key::Named(NamedKey::Escape) {
            self.appearance_card = None;
            true
        } else if let Some(choice @ (Choice::Lighter | Choice::Darker)) = choice {
            // The appearance steps whatever else is open, the devices card too.
            self.perform(choice)
        } else if self.export_card().is_some() {
            export_key(self, press);
            true
        } else if self.settings_card().is_some() {
            settings_key(self, press);
            true
        } else if self.devices().is_some() {
            // The card takes every key; Escape closes it.
            if press.key == Key::Named(NamedKey::Escape) {
                self.overlay = None;
            }
            true
        } else if self.quick_open().is_some() {
            quick_open_key(self, press);
            true
        } else if self.context_menu().is_some() && !command {
            // A key closes the context menu and does nothing more.
            self.overlay = None;
            true
        } else if self.sidebar.renaming.is_some() && !command {
            rename_key(self, press);
            true
        } else if let Some(choice) = choice {
            self.perform(choice)
        } else if self.focus == Focus::Find && !command {
            find_key(self, press, modifiers.shift);
            true
        } else if self.focus == Focus::Search && !command {
            search_key(self, press);
            true
        } else if self.focus == Focus::Library
            && (!command || press.key == Key::Named(NamedKey::Enter))
        {
            library_key(self, press, command);
            true
        } else if command
            && !modifiers.shift
            && press.key == Key::Character("z".into())
            && self.undo_arrangement()
        {
            // ⌘Z takes back a drag in the tree made since the last typing.
            true
        } else if self.reading.is_some() {
            reading_key(self, &press.key, command)
        } else if let Some(paged) = self.paged.as_mut() {
            page_key(&mut paged.view, press)
        } else {
            let height = self.visible_height();
            self.note.as_mut().is_some_and(|pane| {
                let handled = note_key(pane, press, clipboard);
                pane.reveal_cursor(height);
                handled
            })
        }
    }

    /// Does what the workspace's choice `choice` asks, as its key does; false when it does
    /// nothing, as finding the next match does with nothing being found.
    fn perform(&mut self, choice: Choice) -> bool {
        let is_done = match choice {
            Choice::OpenVault => {
                self.ask(crate::workspace::Effect::ChooseVault);
                true
            }
            Choice::QuickOpen => {
                self.show_quick_open();
                true
            }
            Choice::Export => {
                self.show_export(None);
                true
            }
            Choice::Settings => {
                self.show_settings();
                true
            }
            Choice::Close => {
                self.close();
                true
            }
            Choice::NewNote | Choice::NewFolder => {
                self.make_new_here(choice == Choice::NewFolder);
                true
            }
            Choice::Find => {
                self.show_find();
                true
            }
            Choice::FindNext | Choice::FindPrevious => {
                let is_finding = self.find.is_some();
                if is_finding {
                    self.step_find(choice == Choice::FindNext);
                }
                is_finding
            }
            Choice::Sidebar => {
                self.toggle_sidebar();
                true
            }
            Choice::Panel(Panel::Search) => {
                self.show_search();
                true
            }
            Choice::Panel(Panel::Outline) => {
                self.toggle_panel(Panel::Outline);
                true
            }
            Choice::Panel(Panel::Problems) => {
                self.toggle_panel(Panel::Problems);
                true
            }
            Choice::Desk(Desk::Pages) => {
                self.toggle_pages();
                true
            }
            Choice::Desk(Desk::Reader) => {
                self.toggle_reading();
                true
            }
            Choice::Desk(Desk::Library) => {
                self.toggle_library();
                true
            }
            Choice::Desk(Desk::Editor) => {
                self.show_desk(Desk::Editor);
                true
            }
            Choice::ZoomIn | Choice::ZoomOut | Choice::ActualSize => {
                let step = zoomed(self.zoom_step, choice);
                if let Some(step) = step {
                    self.zoom_to(step);
                }
                step.is_some()
            }
            Choice::Lighter | Choice::Darker => {
                self.appearance.step(choice == Choice::Lighter);
                true
            }
            _ => false,
        };

        is_done
    }

    /// Does what the menu item `choice` asks, as far as the workspace can,
    /// and says what is left to the shell.
    pub fn choose(&mut self, choice: Choice, clipboard: &mut dyn Clipboard) -> Chosen {
        match choice.deed() {
            Deed::Press(press) => Chosen::Done(self.key(&press, clipboard)),
            Deed::Run(command) => {
                let height = self.visible_height();
                Chosen::Done(self.note.as_mut().is_some_and(|pane| {
                    let handled = pane.key(Action::Run(command), Instant::now());
                    pane.reveal_cursor(height);
                    handled
                }))
            }
            Deed::Profile(n) => {
                let name = self
                    .note
                    .as_ref()
                    .and_then(|pane| pane.profiles.get(n).map(|listed| listed.name.clone()));
                if let Some(name) = name {
                    self.choose_profile(name);
                }
                Chosen::Done(true)
            }
            Deed::ToggleSpelling => {
                self.spelling.is_on = !self.spelling.is_on;
                Chosen::Done(true)
            }
            Deed::Show(view) => {
                self.show(view);
                Chosen::Done(true)
            }
            Deed::ViewDevices => {
                self.show_devices();
                Chosen::Done(true)
            }
            Deed::Appearance(n) => {
                self.appearance.rest_on(n);
                Chosen::Done(true)
            }
            Deed::Theme(n) => {
                self.appearance.choose(n);
                Chosen::Done(true)
            }
            Deed::StepNote(forward) => {
                self.step_note(forward);
                Chosen::Done(true)
            }
            Deed::ShowAppearance => {
                self.toggle_appearance_card();
                Chosen::Done(true)
            }
            Deed::SetDefaultView => {
                self.set_default_view();
                Chosen::Done(true)
            }
            Deed::File(FileAction::Rename) => {
                self.rename_open();
                Chosen::Done(true)
            }
            Deed::File(action) => {
                if let Some(path) = self.note_path() {
                    self.act(action, &path);
                }
                Chosen::Done(true)
            }
            deed @ (Deed::Fit { .. }
            | Deed::SyncNow
            | Deed::Sync(_)
            | Deed::NewVault
            | Deed::Quit) => Chosen::Shell(deed),
        }
    }
}

/// A key while the export card is open, which takes every key: the arrows
/// choose, Return exports, and Escape closes it.
fn export_key(workspace: &mut Workspace, press: &Press) {
    match &press.key {
        Key::Named(NamedKey::ArrowDown | NamedKey::ArrowUp) => {
            if let Some(Overlay::Export(card)) = workspace.overlay.as_mut() {
                card.step(press.key == Key::Named(NamedKey::ArrowDown));
            }
        }
        Key::Named(NamedKey::Enter) => workspace.export_chosen(),
        Key::Named(NamedKey::Escape) => workspace.overlay = None,
        _ => {}
    }
}

/// What a key does on the settings card: while a folder is typed, Enter
/// sets it, Escape leaves it as it was, and the rest write; otherwise
/// Escape or Enter closes the card.
fn settings_key(workspace: &mut Workspace, press: &Press) {
    let is_typing = workspace
        .settings_card()
        .is_some_and(|card| card.typing.is_some());
    match (&press.key, is_typing) {
        (Key::Named(NamedKey::Enter), true) => workspace.commit_folder(),
        (Key::Named(NamedKey::Escape), true) => {
            if let Some(card) = workspace.settings_card_mut() {
                card.typing = None;
                card.problem = None;
            }
        }
        (Key::Named(NamedKey::Enter | NamedKey::Escape), false) => workspace.overlay = None,
        (_, true) => {
            if let (Some(change), Some(card)) = (field_change(press), workspace.settings_card_mut())
                && let Some(typing) = card.typing.as_mut()
            {
                change.apply(&mut typing.field);
            }
        }
        _ => {}
    }
}

/// The zoom step `choice` moves to from `step`: in, out, or back to the usual size; none
/// for a choice that does not zoom.
#[must_use]
pub fn zoomed(step: usize, choice: Choice) -> Option<usize> {
    match choice {
        Choice::ZoomIn => Some((step + 1).min(ZOOM_STEPS.len() - 1)),
        Choice::ZoomOut => Some(step.saturating_sub(1)),
        Choice::ActualSize => Some(DEFAULT_ZOOM),
        _ => None,
    }
}

/// What a key does in the paged view; false when it does nothing.
pub fn page_key(view: &mut PageView, press: &Press) -> bool {
    let command = press.modifiers.command || press.modifiers.control;
    let page = view.window.1 / view.zoom - 2.0 * LINE;
    let mut handled = true;
    match (&press.key, command) {
        (Key::Character(text), true) if text == "=" || text == "+" => view.zoom_step(true),
        (Key::Character(text), true) if text == "-" => view.zoom_step(false),
        (Key::Named(NamedKey::ArrowDown), false) => view.scroll_by(LINE),
        (Key::Named(NamedKey::ArrowUp), false) => view.scroll_by(-LINE),
        (Key::Named(NamedKey::PageDown | NamedKey::Space), false) => view.scroll_by(page),
        (Key::Named(NamedKey::PageUp), false) => view.scroll_by(-page),
        (Key::Named(NamedKey::Home), _) => view.scroll = 0.0,
        (Key::Named(NamedKey::End), _) => view.scroll = view.max_scroll(),
        _ => handled = false,
    }

    handled
}

/// What a key does with the quick open panel up: it types into its field,
/// moves the choice, opens the note chosen, or closes the panel.
fn quick_open_key(workspace: &mut Workspace, press: &Press) {
    match (&press.key, workspace.quick_open_mut()) {
        (Key::Named(NamedKey::Escape), _) => workspace.overlay = None,
        (Key::Named(NamedKey::Enter), Some(panel)) => {
            let selected = panel.selected;
            workspace.choose_quick_open(selected);
        }
        (Key::Named(NamedKey::ArrowDown), Some(panel)) => panel.step(1),
        (Key::Named(NamedKey::ArrowUp), Some(panel)) => panel.step(-1),
        (Key::Named(NamedKey::Backspace), Some(panel)) => panel.backspace(),
        (_, Some(panel)) => {
            if let Some(text) = printable(press) {
                panel.type_text(text);
            }
        }
        (_, None) => {}
    }
}

/// The text a press types, if it types any that can be shown.
fn printable(press: &Press) -> Option<&str> {
    press
        .text
        .as_deref()
        .filter(|text| !text.is_empty() && !text.chars().any(char::is_control))
}

/// The change a key makes to a field: printable text typed, or
/// Backspace; none for any other key.
fn field_change(press: &Press) -> Option<FieldChange> {
    match (&press.key, printable(press)) {
        (Key::Named(NamedKey::Backspace), _) => Some(FieldChange::Backspace),
        (_, Some(text)) => Some(FieldChange::Type(text.to_owned())),
        _ => None,
    }
}

/// A key while the find bar has the keyboard: Enter steps to the next
/// match, or the one before with Shift; Escape closes the bar.
fn find_key(workspace: &mut Workspace, press: &Press, shift: bool) {
    match &press.key {
        Key::Named(NamedKey::Escape) => workspace.close_find(),
        Key::Named(NamedKey::Enter) => workspace.step_find(!shift),
        _ => {
            if let Some(change) = field_change(press) {
                workspace.edit_find(&change);
            }
        }
    }
}

/// What a key does while a file's new name is written: Enter gives it the
/// name, Escape leaves it its own, and the rest write.
fn rename_key(workspace: &mut Workspace, press: &Press) {
    match &press.key {
        Key::Named(NamedKey::Enter) => workspace.commit_rename(),
        Key::Named(NamedKey::Escape) => workspace.cancel_rename(),
        _ => {
            if let Some(change) = field_change(press) {
                workspace.edit_rename(&change);
            }
        }
    }
}

/// A key while the vault search has the keyboard: the arrows choose a
/// hit, Enter opens it, Escape closes the search.
fn search_key(workspace: &mut Workspace, press: &Press) {
    match &press.key {
        Key::Named(NamedKey::Escape) => workspace.close_search(),
        Key::Named(NamedKey::Enter) => {
            let chosen = workspace.search().and_then(|panel| panel.chosen().cloned());
            if let Some(hit) = chosen {
                workspace.open_hit(&hit);
            }
        }
        Key::Named(NamedKey::ArrowDown) => {
            if let Some(panel) = workspace.search_mut() {
                panel.step(1);
            }
        }
        Key::Named(NamedKey::ArrowUp) => {
            if let Some(panel) = workspace.search_mut() {
                panel.step(-1);
            }
        }
        _ => {
            if let Some(change) = field_change(press) {
                workspace.edit_search(&change);
            }
        }
    }
}

/// A key while the library has the keyboard: the arrows choose a work,
/// Enter opens it, and ⌘Enter cites it in the note beneath; Escape lets go
/// of a name being written, then of the words sought, and then of the
/// library, when a note lies beneath it. The rest write.
fn library_key(workspace: &mut Workspace, press: &Press, command: bool) {
    let height = workspace.desk().3;
    let naming = workspace
        .library
        .as_ref()
        .is_some_and(|view| view.naming.is_some());
    let chosen = workspace
        .library
        .as_ref()
        .and_then(|view| view.chosen().map(|work| work.handle.clone()));
    let has_query = workspace
        .library
        .as_ref()
        .is_some_and(|view| !view.query.is_empty());
    match &press.key {
        Key::Named(NamedKey::Escape) if naming => {
            if let Some(view) = workspace.library.as_mut() {
                view.naming = None;
            }
        }
        Key::Named(NamedKey::Escape) if has_query => {
            if let Some(view) = workspace.library.as_mut() {
                view.query.clear();
                view.find();
            }
        }
        Key::Named(NamedKey::Escape) => {
            if workspace.is_showing() {
                workspace.toggle_library();
            }
        }
        Key::Named(NamedKey::Enter) if naming => workspace.commit_library_naming(),
        Key::Named(NamedKey::Enter) => {
            if let Some(handle) = chosen {
                if command {
                    workspace.cite_work(&handle);
                } else {
                    workspace.open_work(&handle);
                }
            }
        }
        Key::Named(NamedKey::ArrowDown) => {
            if let Some(view) = workspace.library.as_mut() {
                view.step(1, height);
            }
        }
        Key::Named(NamedKey::ArrowUp) => {
            if let Some(view) = workspace.library.as_mut() {
                view.step(-1, height);
            }
        }
        _ => {
            if let Some(change) = field_change(press) {
                workspace.edit_library(&change);
            }
        }
    }
}

/// What a key does to a note, reaching the clipboard for copy, cut, and
/// paste; false when it does nothing.
fn note_key(pane: &mut NotePane, press: &Press, clipboard: &mut dyn Clipboard) -> bool {
    let now = Instant::now();
    let action = note::action(&press.key, press.text.as_deref(), press.modifiers);

    match action {
        Action::Copy => clipboard.set_text(pane.editor.copy()),
        Action::Cut => clipboard.set_text(pane.cut(now)),
        Action::Paste => {
            let pasted = clipboard.text();
            if let Some(text) = &pasted {
                pane.paste(text, now);
            }
            pasted.is_some()
        }
        action => pane.key(action, now),
    }
}

/// What a key does in the reader, which nothing is typed into: Escape
/// leaves it, and the arrows, the page keys, and the space scroll it. Every
/// other key without ⌘ is taken and does nothing, so none reaches the note
/// beneath.
fn reading_key(workspace: &mut Workspace, key: &Key, command: bool) -> bool {
    let height = workspace.visible_height();
    let page = height - 2.0 * LINE;
    if *key == Key::Named(NamedKey::Escape) {
        workspace.toggle_reading();
    } else if let Some(reading) = workspace.reading.as_mut() {
        match key {
            Key::Named(NamedKey::ArrowDown) => reading.scroll_by(LINE, height),
            Key::Named(NamedKey::ArrowUp) => reading.scroll_by(-LINE, height),
            Key::Named(NamedKey::PageDown | NamedKey::Space) => reading.scroll_by(page, height),
            Key::Named(NamedKey::PageUp) => reading.scroll_by(-page, height),
            Key::Named(NamedKey::Home) => reading.scroll = 0.0,
            Key::Named(NamedKey::End) => reading.scroll_by(f64::MAX, height),
            _ => {}
        }
    }

    !command
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::menus::COMMAND;
    use crate::workspace::Focus;

    /// A clipboard of its own, for a test.
    #[derive(Default)]
    pub struct Held(pub Option<String>);

    impl Clipboard for Held {
        fn text(&mut self) -> Option<String> {
            self.0.clone()
        }

        fn set_text(&mut self, text: String) -> bool {
            self.0 = Some(text);
            true
        }
    }

    #[test]
    fn the_zoom_keys_step_in_out_and_back() {
        let zoom = |step: usize, key: &str, modifiers| {
            Choice::of_press(&Press::of(key, modifiers)).and_then(|choice| zoomed(step, choice))
        };
        let command = crate::menus::COMMAND;
        assert_eq!(zoom(4, "=", command), Some(5));
        assert_eq!(zoom(4, "+", command), Some(5));
        assert_eq!(zoom(4, "-", command), Some(3));
        assert_eq!(zoom(0, "-", command), Some(0));
        assert_eq!(zoom(7, "0", command), Some(DEFAULT_ZOOM));
        assert_eq!(
            zoom(ZOOM_STEPS.len() - 1, "=", command),
            Some(ZOOM_STEPS.len() - 1)
        );
        assert_eq!(zoom(4, "=", crate::keys::Modifiers::NONE), None);
        assert_eq!(zoom(4, "a", command), None);
    }

    #[test]
    fn keys_and_choices_reach_the_note_and_leave_the_shell_its_own() {
        let vault = tempfile::tempdir().expect("a folder");
        let note = vault.path().join("Note.md");
        std::fs::write(&note, "Text.\n").expect("written");
        let mut workspace = Workspace::new(vault.path(), (800.0, 600.0));
        workspace.open(&note);
        let mut clipboard = Held::default();

        assert_eq!(
            workspace.choose(Choice::SelectAll, &mut clipboard),
            Chosen::Done(true)
        );
        assert!(workspace.key(&Press::of("c", COMMAND), &mut clipboard));
        assert_eq!(clipboard.0.as_deref(), Some("Text."));

        assert_eq!(workspace.take_effects(), []);
        assert_eq!(
            workspace.choose(Choice::OpenVault, &mut clipboard),
            Chosen::Done(true)
        );
        assert_eq!(
            workspace.take_effects(),
            [crate::workspace::Effect::ChooseVault],
            "the shell is asked for a folder"
        );

        assert_eq!(
            workspace.choose(Choice::ZoomIn, &mut clipboard),
            Chosen::Done(true)
        );
        assert_eq!(workspace.zoom_step, DEFAULT_ZOOM + 1);

        assert_eq!(
            workspace.choose(Choice::SyncNow, &mut clipboard),
            Chosen::Shell(Deed::SyncNow)
        );
    }

    fn named(key: NamedKey, modifiers: crate::keys::Modifiers) -> Press {
        Press {
            key: Key::Named(key),
            text: None,
            modifiers,
        }
    }

    #[test]
    fn a_library_opens_to_its_works_and_its_keys_find_them_and_let_go() {
        let folder = crate::library::tests::library_of_three();
        let mut workspace = Workspace::new(folder.path(), (1200.0, 800.0));
        let mut clipboard = Held::default();
        assert_eq!(workspace.desk_shows(), crate::workspace::Desk::Library);
        assert_eq!(workspace.focus, Focus::Library);
        assert_eq!(workspace.title(), workspace.vault.name());
        for letter in ["q", "u", "a", "n"] {
            workspace.key(&Press::typed(letter), &mut clipboard);
        }
        let view = workspace.library.as_ref().expect("the library");
        assert_eq!(view.query, "quan");
        assert_eq!(view.found.len(), 2);
        let none = crate::keys::Modifiers::NONE;
        workspace.key(&named(NamedKey::ArrowDown, none), &mut clipboard);
        assert_eq!(
            workspace.library.as_ref().map(|view| view.selected),
            Some(1)
        );
        workspace.key(&named(NamedKey::Escape, none), &mut clipboard);
        assert_eq!(
            workspace.library.as_ref().map(|view| view.found.len()),
            Some(3)
        );
        // With nothing beneath it, the library stays.
        workspace.key(&named(NamedKey::Escape, none), &mut clipboard);
        assert!(workspace.is_library_shown());
        let shift = COMMAND | crate::keys::Modifiers::SHIFT;
        workspace.key(&Press::of("l", COMMAND), &mut clipboard);
        assert!(workspace.is_library_shown(), "⌘L, with ⇧, is the library's");
        workspace.key(&Press::of("l", shift), &mut clipboard);
        assert!(!workspace.is_library_shown());
        assert_eq!(workspace.focus, Focus::Note);
        workspace.key(&Press::of("l", shift), &mut clipboard);
        assert!(workspace.is_library_shown());
        assert_eq!(workspace.focus, Focus::Library);
        // ⌘⇧E leaves the library for the editor, as from the reader and pages.
        workspace.key(&Press::of("e", shift), &mut clipboard);
        assert!(!workspace.is_library_shown());
        assert_eq!(workspace.shown().desk, Desk::Editor);
    }

    #[test]
    fn command_enter_cites_the_chosen_work_in_the_note_and_its_project() {
        let library = crate::library::tests::library_of_three();
        let project = tempfile::tempdir().expect("a folder");
        std::fs::create_dir_all(project.path().join(".beresta/profiles")).expect("made");
        let note = project.path().join("One.md");
        std::fs::write(&note, "See .\n").expect("written");
        let mut workspace = Workspace::new(project.path(), (1200.0, 800.0));
        let mut clipboard = Held::default();
        workspace.open(&note);
        if let Some(pane) = workspace.note.as_mut() {
            pane.select(4, 4, 600.0);
        }
        workspace.show_library_at(library.path());
        assert_eq!(
            workspace.title(),
            format!("Library — {}", workspace.vault.name())
        );
        for letter in ["z", "e", "e"] {
            workspace.key(&Press::typed(letter), &mut clipboard);
        }
        workspace.key(&named(NamedKey::Enter, COMMAND), &mut clipboard);
        assert!(!workspace.is_library_shown());
        assert_eq!(workspace.focus, Focus::Note);
        let text = workspace
            .note
            .as_ref()
            .map(|pane| pane.editor.text().to_owned());
        assert_eq!(text.as_deref(), Some("See [@zee-2010]."));
        let references =
            std::fs::read_to_string(project.path().join("+references.toml")).expect("written");
        assert!(references.contains("handle = \"zee-2010\""), "{references}");
        let document =
            std::fs::read_to_string(project.path().join("+document.toml")).expect("written");
        assert!(
            document.contains("references = \"+references.toml\""),
            "{document}"
        );
    }

    #[test]
    fn close_note_and_its_key_leave_the_desk_empty() {
        let vault = tempfile::tempdir().expect("a folder");
        let note = vault.path().join("Note.md");
        std::fs::write(&note, "Text.\n").expect("written");
        let mut workspace = Workspace::new(vault.path(), (800.0, 600.0));
        let mut clipboard = Held::default();

        workspace.open(&note);
        assert!(workspace.key(&Press::of("w", COMMAND), &mut clipboard));
        assert!(!workspace.is_showing());

        workspace.open(&note);
        assert_eq!(
            workspace.choose(Choice::Close, &mut clipboard),
            Chosen::Done(true)
        );
        assert!(!workspace.is_showing());
    }
}
