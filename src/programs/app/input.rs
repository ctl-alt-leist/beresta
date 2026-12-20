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
use crate::workspace::{DEFAULT_ZOOM, FieldChange, Focus, Workspace, ZOOM_STEPS};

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
    /// that asks for a folder sets [`Workspace::wants_vault`] for the shell.
    pub fn key(&mut self, press: &Press, clipboard: &mut dyn Clipboard) -> bool {
        let modifiers = press.modifiers;
        let command = modifiers.command || modifiers.control;
        let letter = match &press.key {
            Key::Character(text) if command => text.to_lowercase(),
            _ => String::new(),
        };
        let is_quick_open_key = command && !modifiers.shift && (letter == "o" || letter == "p");
        let is_open_vault_key = command && modifiers.shift && letter == "o";

        if self.devices.is_some() {
            // The card takes every key; Escape closes it.
            if press.key == Key::Named(NamedKey::Escape) {
                self.devices = None;
            }
            true
        } else if self.quick_open.is_some() {
            quick_open_key(self, press);
            true
        } else if self.context_menu.is_some() && !command {
            // A key closes the context menu and does nothing more.
            self.context_menu = None;
            true
        } else if self.sidebar.renaming.is_some() && !command {
            rename_key(self, press);
            true
        } else if letter == "n" {
            self.make_new_here(modifiers.shift);
            true
        } else if letter == "w" && !modifiers.shift {
            self.close();
            true
        } else if letter == "f" {
            if modifiers.shift {
                self.show_search();
            } else {
                self.show_find();
            }
            true
        } else if letter == "p" && modifiers.shift {
            self.toggle_pages();
            true
        } else if letter == "h" && modifiers.shift {
            self.toggle_outline();
            true
        } else if letter == "g" && self.find.is_some() {
            self.step_find(!modifiers.shift);
            true
        } else if self.focus == Focus::Find && !command {
            find_key(self, press, modifiers.shift);
            true
        } else if self.focus == Focus::Search && !command {
            search_key(self, press);
            true
        } else if is_open_vault_key {
            self.wants_vault = true;
            true
        } else if is_quick_open_key {
            self.show_quick_open();
            true
        } else if command && letter == "\\" {
            self.toggle_sidebar();
            true
        } else if let Some(step) = zoom_key(self.zoom_step, &press.key, command) {
            self.zoom_to(step);
            true
        } else if letter == "r" && !modifiers.shift {
            self.toggle_reading();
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
            | Deed::Export(_)
            | Deed::SyncNow
            | Deed::Sync(_)
            | Deed::Quit) => Chosen::Shell(deed),
        }
    }
}

/// The zoom step a key moves to from `step`: in, out, or back to the usual
/// size, with ⌘ held; none for any other key.
#[must_use]
pub fn zoom_key(step: usize, key: &Key, command: bool) -> Option<usize> {
    match key {
        Key::Character(text) if command && (text == "=" || text == "+") => {
            Some((step + 1).min(ZOOM_STEPS.len() - 1))
        }
        Key::Character(text) if command && text == "-" => Some(step.saturating_sub(1)),
        Key::Character(text) if command && text == "0" => Some(DEFAULT_ZOOM),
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
    match (&press.key, workspace.quick_open.as_mut()) {
        (Key::Named(NamedKey::Escape), _) => workspace.quick_open = None,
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
            let chosen = workspace
                .search
                .as_ref()
                .and_then(|panel| panel.chosen().cloned());
            if let Some(hit) = chosen {
                workspace.open_hit(&hit);
            }
        }
        Key::Named(NamedKey::ArrowDown) => {
            if let Some(panel) = workspace.search.as_mut() {
                panel.step(1);
            }
        }
        Key::Named(NamedKey::ArrowUp) => {
            if let Some(panel) = workspace.search.as_mut() {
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
mod tests {
    use super::*;
    use crate::menus::COMMAND;

    /// A clipboard of its own, for a test.
    #[derive(Default)]
    struct Held(Option<String>);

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
        let key = |text: &str| Key::Character(text.to_owned());
        assert_eq!(zoom_key(4, &key("="), true), Some(5));
        assert_eq!(zoom_key(4, &key("+"), true), Some(5));
        assert_eq!(zoom_key(4, &key("-"), true), Some(3));
        assert_eq!(zoom_key(0, &key("-"), true), Some(0));
        assert_eq!(zoom_key(7, &key("0"), true), Some(DEFAULT_ZOOM));
        assert_eq!(zoom_key(4, &key("="), false), None);
        assert_eq!(zoom_key(4, &key("a"), true), None);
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

        assert!(!workspace.wants_vault);
        assert_eq!(
            workspace.choose(Choice::OpenVault, &mut clipboard),
            Chosen::Done(true)
        );
        assert!(workspace.wants_vault, "the shell is asked for a folder");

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
