//! The menu bar: what each item does, and on macOS the menus themselves.
//!
//! The menus catch the keys their items show before the window sees them,
//! so an item with a key replays that key's press through the same path a
//! press takes, and the key it shows is built from that press: the menu and
//! the keyboard cannot drift apart.

use pinax::editor::Command;
use pinax::editor::jumps::Landmark;

use pinax_app::export::Scope;
use pinax_app::files::FileAction;
use winit::keyboard::{Key, ModifiersState};

/// ⌘ on a Mac, Control elsewhere.
const COMMAND: ModifiersState = if cfg!(target_os = "macos") {
    ModifiersState::SUPER
} else {
    ModifiersState::CONTROL
};

/// The modifier that jumps: Control on a Mac, ⌥ elsewhere.
const JUMP: ModifiersState = if cfg!(target_os = "macos") {
    ModifiersState::CONTROL
} else {
    ModifiersState::ALT
};

/// A key and the modifiers held with it, as the window reports a press or
/// as a menu item replays one.
#[derive(Clone, Debug, PartialEq)]
pub struct Press {
    /// The key.
    pub key: Key,
    /// The text it types, if any.
    pub text: Option<String>,
    /// The modifiers held.
    pub modifiers: ModifiersState,
}

impl Press {
    /// The press of a key that types `text` and nothing more, as an input
    /// method gives it.
    #[must_use]
    pub fn typed(text: &str) -> Self {
        Self {
            key: Key::Character(text.into()),
            text: Some(text.to_owned()),
            modifiers: ModifiersState::empty(),
        }
    }

    /// A press of the key named `key`, a character, with `modifiers`.
    fn of(key: &str, modifiers: ModifiersState) -> Self {
        Self {
            key: Key::Character(key.into()),
            text: None,
            modifiers,
        }
    }
}

/// What choosing a menu item does.
#[derive(Clone, Debug, PartialEq)]
pub enum Deed {
    /// What pressing this key does.
    Press(Press),
    /// Runs an editor command that no key runs.
    Run(Command),
    /// Switches the citations between keys and numbers.
    ToggleCitations,
    /// Sizes the window, the menu showing `key` and answering it itself.
    Fit {
        /// The size.
        fit: Fit,
        /// The key the item shows.
        key: Press,
    },
    /// Does something to the open note's file.
    File(FileAction),
    /// Builds the open note's document, or the note alone, to a PDF.
    Export(Scope),
    /// Saves and quits.
    Quit,
}

impl Deed {
    /// The key its item shows, if any.
    #[must_use]
    pub fn shown_key(&self) -> Option<&Press> {
        match self {
            Self::Press(press) | Self::Fit { key: press, .. } => Some(press),
            _ => None,
        }
    }
}

/// A size the window can be set to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    /// Just wider than the page, the sidebar hidden.
    Document,
    /// Just wider than the page, with the sidebar beside it.
    DocumentAndFiles,
    /// The whole of the screen that windows may take, short of full screen.
    Screen,
}

/// A menu item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// Saves and quits.
    Quit,
    /// Opens a vault.
    OpenVault,
    /// Opens a note by name.
    QuickOpen,
    /// Makes a new note beside the open one, and starts naming it.
    NewNote,
    /// Makes a new folder beside the open note, and starts naming it.
    NewFolder,
    /// Does something to the open note's file.
    File(FileAction),
    /// Builds the open note's document, or the note alone, to a PDF.
    Export(Scope),
    /// Saves the note.
    Save,
    /// Undoes.
    Undo,
    /// Redoes.
    Redo,
    /// Cuts.
    Cut,
    /// Copies.
    Copy,
    /// Pastes.
    Paste,
    /// Selects the whole note.
    SelectAll,
    /// Finds in the note.
    Find,
    /// Steps to the next match.
    FindNext,
    /// Steps to the match before.
    FindPrevious,
    /// Searches the vault.
    SearchVault,
    /// Toggles bold.
    Bold,
    /// Toggles italic.
    Italic,
    /// Toggles strikethrough.
    Strike,
    /// Toggles inline code.
    Code,
    /// Toggles inline math.
    Math,
    /// Makes a display equation.
    DisplayMath,
    /// Makes a link.
    Link,
    /// Toggles a bulleted list.
    BulletList,
    /// Toggles a numbered list.
    NumberedList,
    /// Toggles a quote.
    Quote,
    /// Makes the line a paragraph, taking its heading off.
    Paragraph,
    /// Makes the line a heading of a level.
    Heading(u8),
    /// Shows or hides the sidebar.
    Sidebar,
    /// Shows the note's pages, or the note again.
    Pages,
    /// Shows the outline in the sidebar, or the files again.
    Outline,
    /// Reads the project as one document, or edits the note again.
    Read,
    /// Switches the citations between keys and numbers.
    Citations,
    /// Zooms in.
    ZoomIn,
    /// Zooms out.
    ZoomOut,
    /// Zooms to the usual size.
    ActualSize,
    /// Sizes the window.
    Size(Fit),
    /// Jumps to the next landmark of a kind, or the one before.
    Jump(Landmark, bool),
}

impl Choice {
    /// What choosing it does.
    #[must_use]
    pub fn deed(self) -> Deed {
        let shift = ModifiersState::SHIFT;
        let press = |key: &str, modifiers| Deed::Press(Press::of(key, modifiers));
        match self {
            Self::Quit => Deed::Quit,
            Self::OpenVault => press("o", COMMAND | shift),
            Self::QuickOpen => press("p", COMMAND),
            Self::NewNote => press("n", COMMAND),
            Self::NewFolder => press("n", COMMAND | shift),
            Self::File(action) => Deed::File(action),
            Self::Export(scope) => Deed::Export(scope),
            Self::Save => press("s", COMMAND),
            Self::Undo => press("z", COMMAND),
            Self::Redo => press("z", COMMAND | shift),
            Self::Cut => press("x", COMMAND),
            Self::Copy => press("c", COMMAND),
            Self::Paste => press("v", COMMAND),
            Self::SelectAll => press("a", COMMAND),
            Self::Find => press("f", COMMAND),
            Self::FindNext => press("g", COMMAND),
            Self::FindPrevious => press("g", COMMAND | shift),
            Self::SearchVault => press("f", COMMAND | shift),
            Self::Bold => press("b", COMMAND),
            Self::Italic => press("i", COMMAND),
            Self::Strike => press("x", COMMAND | shift),
            Self::Code => press("c", COMMAND | shift),
            Self::Math => press("e", COMMAND),
            Self::DisplayMath => press("e", COMMAND | shift),
            Self::Link => press("k", COMMAND),
            Self::BulletList => press("l", COMMAND),
            Self::NumberedList => press("l", COMMAND | shift),
            Self::Quote => press(".", COMMAND | shift),
            // ⌘0 is the usual size, so a paragraph has no key.
            Self::Paragraph => Deed::Run(Command::Heading(0)),
            Self::Heading(level) => press(&level.to_string(), COMMAND),
            Self::Sidebar => press("\\", COMMAND),
            Self::Pages => press("p", COMMAND | shift),
            Self::Outline => press("h", COMMAND | shift),
            Self::Read => press("r", COMMAND),
            Self::Citations => Deed::ToggleCitations,
            Self::ZoomIn => press("=", COMMAND),
            Self::ZoomOut => press("-", COMMAND),
            Self::ActualSize => press("0", COMMAND),
            Self::Size(fit) => {
                let digit = match fit {
                    Fit::Document => "1",
                    Fit::DocumentAndFiles => "2",
                    Fit::Screen => "3",
                };
                Deed::Fit {
                    fit,
                    key: Press::of(digit, COMMAND | ModifiersState::ALT),
                }
            }
            Self::Jump(landmark, forward) => {
                let key = match landmark {
                    Landmark::Word => "w".to_owned(),
                    Landmark::Paragraph => "p".to_owned(),
                    Landmark::Equation => "e".to_owned(),
                    Landmark::Heading(level) => level.to_string(),
                };
                let modifiers = if forward { JUMP } else { JUMP | shift };
                Deed::Press(Press::of(&key, modifiers))
            }
        }
    }
}

/// A menu entry: an item's text and its choice, or `None` for a separator.
pub type Entry = Option<(&'static str, Choice)>;

/// The menus, item by item: each menu's title and its entries, with the
/// system's own items added where macOS expects them.
#[must_use]
#[allow(
    clippy::too_many_lines,
    reason = "the menus are listed whole, in order"
)]
pub fn layout() -> Vec<(&'static str, Vec<Entry>)> {
    let jumps = |landmark, forward: bool| Choice::Jump(landmark, forward);
    vec![
        (
            "File",
            vec![
                Some(("New Note", Choice::NewNote)),
                Some(("New Folder", Choice::NewFolder)),
                None,
                Some(("Open Vault…", Choice::OpenVault)),
                Some(("Quick Open…", Choice::QuickOpen)),
                None,
                Some(("Save", Choice::Save)),
                Some(("Export Document as PDF", Choice::Export(Scope::Document))),
                Some(("Export Note as PDF", Choice::Export(Scope::Note))),
                None,
                Some(("Rename Note…", Choice::File(FileAction::Rename))),
                Some(("Move Note to Trash", Choice::File(FileAction::Trash))),
                Some(("Show Note in Finder", Choice::File(FileAction::Reveal))),
            ],
        ),
        (
            "Edit",
            vec![
                Some(("Undo", Choice::Undo)),
                Some(("Redo", Choice::Redo)),
                None,
                Some(("Cut", Choice::Cut)),
                Some(("Copy", Choice::Copy)),
                Some(("Paste", Choice::Paste)),
                Some(("Select All", Choice::SelectAll)),
                None,
                Some(("Find…", Choice::Find)),
                Some(("Find Next", Choice::FindNext)),
                Some(("Find Previous", Choice::FindPrevious)),
                Some(("Search Vault…", Choice::SearchVault)),
            ],
        ),
        (
            "Format",
            vec![
                Some(("Bold", Choice::Bold)),
                Some(("Italic", Choice::Italic)),
                Some(("Strikethrough", Choice::Strike)),
                Some(("Code", Choice::Code)),
                None,
                Some(("Inline Math", Choice::Math)),
                Some(("Display Equation", Choice::DisplayMath)),
                Some(("Link", Choice::Link)),
                None,
                Some(("Bulleted List", Choice::BulletList)),
                Some(("Numbered List", Choice::NumberedList)),
                Some(("Quote", Choice::Quote)),
                None,
                Some(("Paragraph", Choice::Paragraph)),
                Some(("Heading 1", Choice::Heading(1))),
                Some(("Heading 2", Choice::Heading(2))),
                Some(("Heading 3", Choice::Heading(3))),
                Some(("Heading 4", Choice::Heading(4))),
                Some(("Heading 5", Choice::Heading(5))),
                Some(("Heading 6", Choice::Heading(6))),
            ],
        ),
        (
            "View",
            vec![
                Some(("Show Sidebar", Choice::Sidebar)),
                Some(("Show Outline", Choice::Outline)),
                Some(("Show Pages", Choice::Pages)),
                Some(("Read the Document", Choice::Read)),
                Some(("Citations as Numbers", Choice::Citations)),
                None,
                Some(("Zoom In", Choice::ZoomIn)),
                Some(("Zoom Out", Choice::ZoomOut)),
                Some(("Actual Size", Choice::ActualSize)),
                None,
                Some(("Fit the Document", Choice::Size(Fit::Document))),
                Some((
                    "Fit the Document and Files",
                    Choice::Size(Fit::DocumentAndFiles),
                )),
                Some(("Fill the Screen", Choice::Size(Fit::Screen))),
            ],
        ),
        (
            "Go",
            vec![
                Some(("Next Word", jumps(Landmark::Word, true))),
                Some(("Previous Word", jumps(Landmark::Word, false))),
                None,
                Some(("Next Paragraph", jumps(Landmark::Paragraph, true))),
                Some(("Previous Paragraph", jumps(Landmark::Paragraph, false))),
                None,
                Some(("Next Equation", jumps(Landmark::Equation, true))),
                Some(("Previous Equation", jumps(Landmark::Equation, false))),
                None,
                Some(("Next Section", jumps(Landmark::Heading(1), true))),
                Some(("Previous Section", jumps(Landmark::Heading(1), false))),
                Some(("Next Subsection", jumps(Landmark::Heading(2), true))),
                Some(("Previous Subsection", jumps(Landmark::Heading(2), false))),
                Some(("Next Heading", jumps(Landmark::Heading(6), true))),
                Some(("Previous Heading", jumps(Landmark::Heading(6), false))),
                None,
                Some(("Quick Open…", Choice::QuickOpen)),
            ],
        ),
    ]
}

#[cfg(target_os = "macos")]
pub use bar::Menus;

#[cfg(target_os = "macos")]
mod bar {
    use muda::accelerator::{Accelerator, Code, Modifiers};
    use muda::{AboutMetadata, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu};
    use winit::keyboard::{Key, ModifiersState};

    use super::{Choice, Deed, layout};

    /// The menu bar, kept alive while the app runs.
    pub struct Menus {
        _menu: Menu,
        citations: Option<MenuItem>,
    }

    impl Menus {
        /// Builds the menu bar and makes it the app's, sending each choice
        /// to `send` as it is made.
        pub fn install(send: impl Fn(Choice) + Send + Sync + 'static) -> Self {
            let menu = Menu::new();
            let mut choices = Vec::new();
            let mut citations = None;

            let app = Submenu::new("pinax", true);
            let quit = MenuItem::new(
                "Quit pinax",
                true,
                Some(Accelerator::new(Some(Modifiers::SUPER), Code::KeyQ)),
            );
            choices.push((quit.id().clone(), Choice::Quit));
            let about = AboutMetadata {
                name: Some("pinax".to_owned()),
                version: Some(env!("CARGO_PKG_VERSION").to_owned()),
                ..AboutMetadata::default()
            };
            append(
                &app,
                &PredefinedMenuItem::about(Some("About pinax"), Some(about)),
            );
            append(&app, &PredefinedMenuItem::separator());
            append(&app, &PredefinedMenuItem::services(None));
            append(&app, &PredefinedMenuItem::separator());
            append(&app, &PredefinedMenuItem::hide(Some("Hide pinax")));
            append(&app, &PredefinedMenuItem::hide_others(None));
            append(&app, &PredefinedMenuItem::show_all(None));
            append(&app, &PredefinedMenuItem::separator());
            append(&app, &quit);
            append_menu(&menu, &app);

            for (title, entries) in layout() {
                let submenu = Submenu::new(title, true);
                for entry in entries {
                    match entry {
                        Some((text, choice)) => {
                            let item = MenuItem::new(text, true, accelerator(&choice.deed()));
                            choices.push((item.id().clone(), choice));
                            append(&submenu, &item);
                            if choice == Choice::Citations {
                                citations = Some(item);
                            }
                        }
                        None => append(&submenu, &PredefinedMenuItem::separator()),
                    }
                }
                if title == "View" {
                    append(&submenu, &PredefinedMenuItem::separator());
                    append(&submenu, &PredefinedMenuItem::fullscreen(None));
                }
                append_menu(&menu, &submenu);
            }

            let window = Submenu::new("Window", true);
            append(&window, &PredefinedMenuItem::minimize(None));
            append(&window, &PredefinedMenuItem::maximize(None));
            append(&window, &PredefinedMenuItem::separator());
            append(&window, &PredefinedMenuItem::bring_all_to_front(None));
            append_menu(&menu, &window);
            window.set_as_windows_menu_for_nsapp();

            MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
                let chosen = choices
                    .iter()
                    .find(|(item, _)| *item == event.id)
                    .map(|(_, choice): &(MenuId, Choice)| *choice);
                if let Some(choice) = chosen {
                    send(choice);
                }
            }));
            menu.init_for_nsapp();

            Self {
                _menu: menu,
                citations,
            }
        }

        /// Names the citations item for the switch it would make.
        pub fn show_citations(&self, are_numbers: bool) {
            if let Some(item) = &self.citations {
                item.set_text(if are_numbers {
                    "Citations as Keys"
                } else {
                    "Citations as Numbers"
                });
            }
        }
    }

    fn append(submenu: &Submenu, item: &dyn muda::IsMenuItem) {
        // Appending fails only for an item already in another menu, which
        // a fresh item never is.
        drop(submenu.append(item));
    }

    fn append_menu(menu: &Menu, submenu: &Submenu) {
        drop(menu.append(submenu));
    }

    /// The key an item shows: the one whose press it replays.
    fn accelerator(deed: &Deed) -> Option<Accelerator> {
        deed.shown_key().and_then(|press| match &press.key {
            Key::Character(key) => super::code(key)
                .map(|code| Accelerator::new(Some(modifiers(press.modifiers)), code)),
            _ => None,
        })
    }

    fn modifiers(state: ModifiersState) -> Modifiers {
        let pairs = [
            (ModifiersState::SUPER, Modifiers::SUPER),
            (ModifiersState::CONTROL, Modifiers::CONTROL),
            (ModifiersState::SHIFT, Modifiers::SHIFT),
            (ModifiersState::ALT, Modifiers::ALT),
        ];
        pairs
            .iter()
            .filter(|(held, _)| state.contains(*held))
            .fold(Modifiers::empty(), |all, (_, modifier)| all | *modifier)
    }
}

/// The physical key a menu shows for the key named `key`.
#[cfg(target_os = "macos")]
fn code(key: &str) -> Option<muda::accelerator::Code> {
    use muda::accelerator::Code;
    let letters = [
        Code::KeyA,
        Code::KeyB,
        Code::KeyC,
        Code::KeyD,
        Code::KeyE,
        Code::KeyF,
        Code::KeyG,
        Code::KeyH,
        Code::KeyI,
        Code::KeyJ,
        Code::KeyK,
        Code::KeyL,
        Code::KeyM,
        Code::KeyN,
        Code::KeyO,
        Code::KeyP,
        Code::KeyQ,
        Code::KeyR,
        Code::KeyS,
        Code::KeyT,
        Code::KeyU,
        Code::KeyV,
        Code::KeyW,
        Code::KeyX,
        Code::KeyY,
        Code::KeyZ,
    ];
    let digits = [
        Code::Digit0,
        Code::Digit1,
        Code::Digit2,
        Code::Digit3,
        Code::Digit4,
        Code::Digit5,
        Code::Digit6,
        Code::Digit7,
        Code::Digit8,
        Code::Digit9,
    ];
    let mut characters = key.chars();
    let only = characters.next().filter(|_| characters.next().is_none());

    match only {
        Some(letter @ 'a'..='z') => letters.get(usize::from(letter as u8 - b'a')).copied(),
        Some(digit @ '0'..='9') => digits.get(usize::from(digit as u8 - b'0')).copied(),
        Some('=') => Some(Code::Equal),
        Some('-') => Some(Code::Minus),
        Some('.') => Some(Code::Period),
        Some('\\') => Some(Code::Backslash),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_an_input_method_gives_is_typed_into_the_note() {
        for text in ["é", "日本語", "$"] {
            let press = Press::typed(text);
            let action = note::action(&press.key, press.text.as_deref(), press.modifiers);
            assert_eq!(action, Action::Type(text.to_owned()));
        }
    }
    use pinax_app::note::{self, Action};

    #[test]
    fn every_editing_item_replays_the_key_that_runs_its_command() {
        let expected = [
            (Choice::Bold, Command::Bold),
            (Choice::Italic, Command::Italic),
            (Choice::Strike, Command::Strike),
            (Choice::Code, Command::Code),
            (Choice::Math, Command::Math),
            (Choice::DisplayMath, Command::DisplayMath),
            (Choice::Link, Command::Link),
            (Choice::BulletList, Command::BulletList),
            (Choice::NumberedList, Command::NumberedList),
            (Choice::Quote, Command::Quote),
            (Choice::Heading(3), Command::Heading(3)),
            (Choice::Undo, Command::Undo),
            (Choice::Redo, Command::Redo),
            (Choice::SelectAll, Command::SelectAll),
            (
                Choice::Jump(Landmark::Equation, false),
                Command::Jump {
                    landmark: Landmark::Equation,
                    forward: false,
                },
            ),
            (
                Choice::Jump(Landmark::Heading(2), true),
                Command::Jump {
                    landmark: Landmark::Heading(2),
                    forward: true,
                },
            ),
        ];
        for (choice, command) in expected {
            let Deed::Press(press) = choice.deed() else {
                panic!("{choice:?} presses a key");
            };
            let action = note::action(&press.key, press.text.as_deref(), press.modifiers);
            assert_eq!(action, Action::Run(command), "{choice:?}");
        }
        let clipboard = [
            (Choice::Copy, Action::Copy),
            (Choice::Cut, Action::Cut),
            (Choice::Paste, Action::Paste),
            (Choice::Save, Action::Save),
        ];
        for (choice, expected) in clipboard {
            let Deed::Press(press) = choice.deed() else {
                panic!("{choice:?} presses a key");
            };
            let action = note::action(&press.key, press.text.as_deref(), press.modifiers);
            assert_eq!(action, expected, "{choice:?}");
        }
        assert_eq!(Choice::Paragraph.deed(), Deed::Run(Command::Heading(0)));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn every_item_with_a_key_shows_one_and_no_two_share_it() {
        let mut shown = Vec::new();
        for (_, entries) in layout() {
            for (text, choice) in entries.into_iter().flatten() {
                if let Some(press) = choice.deed().shown_key() {
                    let Key::Character(key) = &press.key else {
                        panic!("{text} presses a character");
                    };
                    assert!(code(key).is_some(), "{text} shows its key {key}");
                    shown.push((key.to_string(), press.modifiers, choice));
                }
            }
        }
        for (n, (key, modifiers, choice)) in shown.iter().enumerate() {
            let clash = shown[n + 1..]
                .iter()
                .find(|(other, held, again)| other == key && held == modifiers && again != choice);
            assert!(clash.is_none(), "{choice:?} and {clash:?} share a key");
        }
    }
}
