//! The menu bar: what each item does, and on macOS the menus themselves.
//!
//! The menus catch the keys their items show before the window sees them,
//! so an item with a key replays that key's press through the same path a
//! press takes, and the key it shows is built from that press: the menu and
//! the keyboard cannot drift apart.

use pinax::document::model::CitationStyle;
use pinax::editor::Command;
use pinax::editor::jumps::Landmark;

use pinax_app::export::Scope;
use pinax_app::files::FileAction;
use pinax_app::sync::When;
use pinax_app::workspace::{Desk, Panel, Shown, View};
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
    /// Shows the workspace this way, whatever it showed before.
    Show(View),
    /// Marks misspelled words, or stops marking them.
    ToggleSpelling,
    /// Sets the notes through the profile in this place of the open
    /// note's project's list.
    Profile(usize),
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
    /// Syncs the vault's projects now.
    SyncNow,
    /// Has the vault's projects sync when the choice says.
    Sync(When),
    /// Shows the devices that have written to the vault.
    ViewDevices,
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
    /// Syncs the vault's projects now.
    SyncNow,
    /// Has the vault's projects sync when the choice says.
    Sync(When),
    /// Shows the devices that have written to the vault.
    ViewDevices,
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
    /// Shows this in the sidebar; with a key, the key's switch.
    Panel(Panel),
    /// Shows this on the desk; with a key, the key's switch.
    Desk(Desk),
    /// Prints citations this way while editing.
    Citations(CitationStyle),
    /// Marks misspelled words, or stops marking them.
    Spelling,
    /// Sets the notes through the open note's project's profile in this
    /// place of its list.
    Profile(usize),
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
            Self::SyncNow => Deed::SyncNow,
            Self::Sync(when) => Deed::Sync(when),
            Self::ViewDevices => Deed::ViewDevices,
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
            Self::Panel(Panel::Files) => Deed::Show(View::Panel(Panel::Files)),
            Self::Panel(Panel::Outline) => press("h", COMMAND | shift),
            Self::Panel(Panel::Search) => press("f", COMMAND | shift),
            Self::Desk(Desk::Editor) => Deed::Show(View::Desk(Desk::Editor)),
            Self::Desk(Desk::Pages) => press("p", COMMAND | shift),
            Self::Desk(Desk::Reader) => press("r", COMMAND),
            Self::Citations(style) => Deed::Show(View::Citations(style)),
            Self::Spelling => Deed::ToggleSpelling,
            Self::Profile(n) => Deed::Profile(n),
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

impl Choice {
    /// For a choice of what is shown, whether it is what `shown` shows;
    /// `None` for a choice that does something instead.
    #[must_use]
    pub fn is_marked(self, shown: Shown) -> Option<bool> {
        match self {
            Self::Sidebar => Some(shown.is_sidebar_shown),
            Self::Panel(panel) => Some(shown.panel == panel),
            Self::Desk(desk) => Some(shown.desk == desk),
            Self::Citations(style) => Some(shown.citations == style),
            Self::Spelling => Some(shown.is_spelling),
            Self::Profile(n) => Some(shown.profile == Some(n)),
            Self::Sync(when) => Some(shown.syncs.when() == when),
            _ => None,
        }
    }
}

/// An entry in a menu.
#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    /// An item that does something when chosen.
    Item(&'static str, Choice),
    /// An item marked while what it chooses is shown. Of the marked items
    /// in one group, as many may be marked as the choices allow: one of
    /// the desk's three, any of the sidebar's switch and its panel.
    Mark(&'static str, Choice),
    /// A menu within the menu, opened beside it.
    Menu(&'static str, Vec<Entry>),
    /// The open note's project's profiles, the one in force marked, filled
    /// in as the note's project has them.
    Profiles,
    /// A line between groups of items.
    Separator,
}

/// The menus, item by item: each menu's title and its entries. Related
/// items share a menu within the menu, so each menu stays short; what is
/// shown is marked rather than named by what choosing it would do. The
/// system's own items are added where macOS expects them.
#[must_use]
#[allow(
    clippy::too_many_lines,
    reason = "the menus are listed whole, in order"
)]
pub fn layout() -> Vec<(&'static str, Vec<Entry>)> {
    use Entry::{Item, Mark, Menu, Separator};
    let jumps = |forward: bool| {
        vec![
            Item("Word", Choice::Jump(Landmark::Word, forward)),
            Item("Paragraph", Choice::Jump(Landmark::Paragraph, forward)),
            Item("Equation", Choice::Jump(Landmark::Equation, forward)),
            Separator,
            Item("Section", Choice::Jump(Landmark::Heading(1), forward)),
            Item("Subsection", Choice::Jump(Landmark::Heading(2), forward)),
            Item("Heading", Choice::Jump(Landmark::Heading(6), forward)),
        ]
    };
    let headings =
        (1..=6).map(|level| Item(HEADINGS[usize::from(level) - 1], Choice::Heading(level)));
    vec![
        (
            "File",
            vec![
                Item("New Note", Choice::NewNote),
                Item("New Folder", Choice::NewFolder),
                Separator,
                Item("Open Note…", Choice::QuickOpen),
                Item("Open Vault…", Choice::OpenVault),
                Separator,
                Item("Save", Choice::Save),
                Menu(
                    "Export",
                    vec![
                        Item("Document as PDF", Choice::Export(Scope::Document)),
                        Item("Note as PDF", Choice::Export(Scope::Note)),
                    ],
                ),
                Menu(
                    "Sync",
                    vec![
                        Mark("Off", Choice::Sync(When::Off)),
                        Mark("While Open", Choice::Sync(When::WhileOpen)),
                        Mark("In Background", Choice::Sync(When::InBackground)),
                        Separator,
                        Item("Sync Now", Choice::SyncNow),
                        Separator,
                        Item("Devices", Choice::ViewDevices),
                    ],
                ),
                Separator,
                Item("Rename Note…", Choice::File(FileAction::Rename)),
                Item("Move Note to Trash", Choice::File(FileAction::Trash)),
                Item("Show Note in Finder", Choice::File(FileAction::Reveal)),
            ],
        ),
        (
            "Edit",
            vec![
                Item("Undo", Choice::Undo),
                Item("Redo", Choice::Redo),
                Separator,
                Item("Cut", Choice::Cut),
                Item("Copy", Choice::Copy),
                Item("Paste", Choice::Paste),
                Item("Select All", Choice::SelectAll),
                Separator,
                Menu(
                    "Find",
                    vec![
                        Item("Find in Note…", Choice::Find),
                        Item("Find Next", Choice::FindNext),
                        Item("Find Previous", Choice::FindPrevious),
                        Separator,
                        Item("Search the Vault…", Choice::Panel(Panel::Search)),
                    ],
                ),
                Menu(
                    "Spelling",
                    vec![Mark("Mark Misspelled Words", Choice::Spelling)],
                ),
            ],
        ),
        (
            "Format",
            vec![
                Menu(
                    "Text",
                    vec![
                        Item("Bold", Choice::Bold),
                        Item("Italic", Choice::Italic),
                        Item("Strikethrough", Choice::Strike),
                        Item("Code", Choice::Code),
                        Separator,
                        Item("Link", Choice::Link),
                    ],
                ),
                Menu(
                    "Math",
                    vec![
                        Item("Inline Math", Choice::Math),
                        Item("Display Equation", Choice::DisplayMath),
                    ],
                ),
                Menu(
                    "Line",
                    [Item("Paragraph", Choice::Paragraph)]
                        .into_iter()
                        .chain(headings)
                        .chain([
                            Separator,
                            Item("Bulleted List", Choice::BulletList),
                            Item("Numbered List", Choice::NumberedList),
                            Item("Quote", Choice::Quote),
                        ])
                        .collect(),
                ),
            ],
        ),
        (
            "View",
            vec![
                Menu(
                    "Sidebar",
                    vec![
                        Mark("Show Sidebar", Choice::Sidebar),
                        Separator,
                        Mark("Files", Choice::Panel(Panel::Files)),
                        Mark("Outline", Choice::Panel(Panel::Outline)),
                        Mark("Search", Choice::Panel(Panel::Search)),
                    ],
                ),
                Menu(
                    "Document",
                    vec![
                        Mark("Editor", Choice::Desk(Desk::Editor)),
                        Mark("Pages", Choice::Desk(Desk::Pages)),
                        Mark("Reader", Choice::Desk(Desk::Reader)),
                    ],
                ),
                Menu("Profile", vec![Entry::Profiles]),
                Menu(
                    "Citations",
                    vec![
                        Mark("By Key", Choice::Citations(CitationStyle::Key)),
                        Mark("By Number", Choice::Citations(CitationStyle::Numbered)),
                    ],
                ),
                Separator,
                Menu(
                    "Zoom",
                    vec![
                        Item("Zoom In", Choice::ZoomIn),
                        Item("Zoom Out", Choice::ZoomOut),
                        Item("Actual Size", Choice::ActualSize),
                    ],
                ),
            ],
        ),
        (
            "Go",
            vec![Menu("Next", jumps(true)), Menu("Previous", jumps(false))],
        ),
        (
            "Window",
            vec![
                Item("Fit the Document", Choice::Size(Fit::Document)),
                Item(
                    "Fit the Document and Files",
                    Choice::Size(Fit::DocumentAndFiles),
                ),
                Item("Fill the Screen", Choice::Size(Fit::Screen)),
            ],
        ),
    ]
}

/// The heading items' names, by level.
const HEADINGS: [&str; 6] = [
    "Heading 1",
    "Heading 2",
    "Heading 3",
    "Heading 4",
    "Heading 5",
    "Heading 6",
];

#[cfg(target_os = "macos")]
pub use bar::Menus;

#[cfg(target_os = "macos")]
mod bar {
    use muda::accelerator::{Accelerator, Code, Modifiers};
    use muda::{
        AboutMetadata, CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem,
        Submenu,
    };
    use std::sync::{Arc, Mutex};

    use pinax::project::profile::{Collection, Listed};
    use pinax_app::workspace::Shown;
    use winit::keyboard::{Key, ModifiersState};

    use super::{Choice, Deed, Entry, layout};

    /// The menu bar, kept alive while the app runs, with its marked items
    /// and the menu of profiles, refilled as the open note's project
    /// changes.
    pub struct Menus {
        _menu: Menu,
        marks: Vec<(CheckMenuItem, Choice)>,
        choices: Arc<Mutex<Vec<(MenuId, Choice)>>>,
        profiles: Option<Submenu>,
        profile_items: Vec<(CheckMenuItem, usize)>,
        profile_headings: Vec<MenuItem>,
        profile_rules: Vec<PredefinedMenuItem>,
        profile_names: Option<Vec<Listed>>,
        marked: Option<Shown>,
    }

    /// What building the menus gathers: each item's choice, by its id, the
    /// marked items, and the menu of profiles.
    #[derive(Default)]
    struct Built {
        choices: Vec<(MenuId, Choice)>,
        marks: Vec<(CheckMenuItem, Choice)>,
        profiles: Option<Submenu>,
    }

    impl Menus {
        /// Builds the menu bar and makes it the app's, sending each choice
        /// to `send` as it is made.
        pub fn install(send: impl Fn(Choice) + Send + Sync + 'static) -> Self {
            let menu = Menu::new();
            let mut built = Built::default();

            let app = Submenu::new("pinax", true);
            let quit = MenuItem::new(
                "Quit pinax",
                true,
                Some(Accelerator::new(Some(Modifiers::SUPER), Code::KeyQ)),
            );
            built.choices.push((quit.id().clone(), Choice::Quit));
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
                if title == "Window" {
                    append(&submenu, &PredefinedMenuItem::minimize(None));
                    append(&submenu, &PredefinedMenuItem::maximize(None));
                    append(&submenu, &PredefinedMenuItem::separator());
                }
                for entry in &entries {
                    add(&submenu, entry, &mut built);
                }
                if title == "View" {
                    append(&submenu, &PredefinedMenuItem::separator());
                    append(&submenu, &PredefinedMenuItem::fullscreen(None));
                }
                if title == "Window" {
                    append(&submenu, &PredefinedMenuItem::separator());
                    append(&submenu, &PredefinedMenuItem::bring_all_to_front(None));
                    submenu.set_as_windows_menu_for_nsapp();
                }
                append_menu(&menu, &submenu);
            }

            let choices = Arc::new(Mutex::new(built.choices));
            let known = Arc::clone(&choices);
            MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
                let chosen = known.lock().ok().and_then(|known| {
                    known
                        .iter()
                        .find(|(item, _)| *item == event.id)
                        .map(|(_, choice)| *choice)
                });
                if let Some(choice) = chosen {
                    send(choice);
                }
            }));
            menu.init_for_nsapp();

            Self {
                _menu: menu,
                marks: built.marks,
                choices,
                profiles: built.profiles,
                profile_items: Vec::new(),
                profile_headings: Vec::new(),
                profile_rules: Vec::new(),
                profile_names: None,
                marked: None,
            }
        }

        /// Fills the menu of profiles with `profiles`, the open note's
        /// project's, each under a heading of where it is kept, when they
        /// differ from those it holds.
        pub fn show_profiles(&mut self, profiles: &[Listed]) {
            let is_new = self.profile_names.as_deref() != Some(profiles);
            if let (true, Some(submenu)) = (is_new, &self.profiles) {
                for (item, _) in self.profile_items.drain(..) {
                    drop(submenu.remove(&item));
                }
                for heading in self.profile_headings.drain(..) {
                    drop(submenu.remove(&heading));
                }
                for rule in self.profile_rules.drain(..) {
                    drop(submenu.remove(&rule));
                }
                let mut choices = self.choices.lock().ok();
                if let Some(choices) = choices.as_mut() {
                    choices.retain(|(_, choice)| !matches!(choice, Choice::Profile(_)));
                }
                for collection in [Collection::Pinax, Collection::User, Collection::External] {
                    let held = profiles
                        .iter()
                        .enumerate()
                        .filter(|(_, listed)| listed.collection == collection);
                    for (k, (n, listed)) in held.enumerate() {
                        if k == 0 {
                            if !self.profile_headings.is_empty() {
                                let rule = PredefinedMenuItem::separator();
                                append(submenu, &rule);
                                self.profile_rules.push(rule);
                            }
                            let heading = MenuItem::new(collection.title(), false, None);
                            append(submenu, &heading);
                            self.profile_headings.push(heading);
                        }
                        let item = CheckMenuItem::new(&listed.title, true, false, None);
                        if let Some(choices) = choices.as_mut() {
                            choices.push((item.id().clone(), Choice::Profile(n)));
                        }
                        append(submenu, &item);
                        self.profile_items.push((item, n));
                    }
                }
                if profiles.is_empty() {
                    let empty = MenuItem::new("No profiles in this project", false, None);
                    append(submenu, &empty);
                    self.profile_headings.push(empty);
                }
                self.profile_names = Some(profiles.to_vec());
                // The new items are marked afresh.
                self.marked = None;
            }
        }

        /// Marks the items that choose what `shown` shows, and only those.
        pub fn show(&mut self, shown: Shown) {
            if self.marked != Some(shown) {
                for (item, choice) in &self.marks {
                    item.set_checked(choice.is_marked(shown).unwrap_or(false));
                }
                for (item, n) in &self.profile_items {
                    item.set_checked(Choice::Profile(*n).is_marked(shown).unwrap_or(false));
                }
                self.marked = Some(shown);
            }
        }
    }

    /// Adds `entry` to `submenu`, gathering what it holds into `built`.
    fn add(submenu: &Submenu, entry: &Entry, built: &mut Built) {
        match entry {
            Entry::Item(text, choice) => {
                let item = MenuItem::new(text, true, accelerator(&choice.deed()));
                built.choices.push((item.id().clone(), *choice));
                append(submenu, &item);
            }
            Entry::Mark(text, choice) => {
                let item = CheckMenuItem::new(text, true, false, accelerator(&choice.deed()));
                built.choices.push((item.id().clone(), *choice));
                append(submenu, &item);
                built.marks.push((item, *choice));
            }
            Entry::Menu(title, entries) => {
                let inner = Submenu::new(title, true);
                for entry in entries {
                    add(&inner, entry, built);
                }
                append(submenu, &inner);
            }
            Entry::Separator => append(submenu, &PredefinedMenuItem::separator()),
            Entry::Profiles => built.profiles = Some(submenu.clone()),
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
            let action = note::action(
                &crate::app::pinax_key(&press.key),
                press.text.as_deref(),
                crate::app::pinax_modifiers(press.modifiers),
            );
            assert_eq!(action, Action::Type(text.to_owned()));
        }
    }
    use pinax_app::note::{self, Action};
    use pinax_app::workspace::{Desk, Panel, Shown};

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
            let action = note::action(
                &crate::app::pinax_key(&press.key),
                press.text.as_deref(),
                crate::app::pinax_modifiers(press.modifiers),
            );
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
            let action = note::action(
                &crate::app::pinax_key(&press.key),
                press.text.as_deref(),
                crate::app::pinax_modifiers(press.modifiers),
            );
            assert_eq!(action, expected, "{choice:?}");
        }
        assert_eq!(Choice::Paragraph.deed(), Deed::Run(Command::Heading(0)));
    }

    /// Every item in `entries` and the menus within them, with its text
    /// and whether it is marked.
    fn items(entries: &[Entry]) -> Vec<(&'static str, Choice, bool)> {
        entries
            .iter()
            .flat_map(|entry| match entry {
                Entry::Item(text, choice) => vec![(*text, *choice, false)],
                Entry::Mark(text, choice) => vec![(*text, *choice, true)],
                Entry::Menu(_, entries) => items(entries),
                Entry::Separator | Entry::Profiles => Vec::new(),
            })
            .collect()
    }

    #[test]
    fn what_is_shown_is_marked_and_of_each_set_of_choices_exactly_one() {
        let menus = layout();
        let view = &menus.iter().find(|(title, _)| *title == "View").unwrap().1;
        let marked: Vec<_> = items(view)
            .into_iter()
            .filter(|(_, _, is_marked)| *is_marked)
            .collect();
        let shown = Shown {
            is_sidebar_shown: false,
            panel: Panel::Outline,
            desk: Desk::Reader,
            citations: CitationStyle::Numbered,
            is_spelling: false,
            profile: Some(1),
            syncs: pinax_app::sync::Syncs {
                is_vault_synced: true,
                is_in_background: false,
            },
        };
        let marks: Vec<&str> = marked
            .iter()
            .filter(|(_, choice, _)| choice.is_marked(shown) == Some(true))
            .map(|(text, _, _)| *text)
            .collect();
        assert_eq!(marks, ["Outline", "Reader", "By Number"]);
        assert_eq!(Choice::Sync(When::WhileOpen).is_marked(shown), Some(true));
        assert_eq!(Choice::Sync(When::Off).is_marked(shown), Some(false));
        assert_eq!(
            Choice::Sync(When::InBackground).is_marked(shown),
            Some(false)
        );
        assert_eq!(Choice::ViewDevices.is_marked(shown), None);
        assert_eq!(Choice::Profile(1).is_marked(shown), Some(true));
        assert_eq!(Choice::Profile(0).is_marked(shown), Some(false));
        let unmarked: Vec<_> = menus
            .iter()
            .flat_map(|(_, entries)| items(entries))
            .filter(|(_, _, is_marked)| *is_marked)
            .filter(|(_, choice, _)| choice.is_marked(shown).is_none())
            .collect();
        assert!(unmarked.is_empty(), "{unmarked:?} cannot be marked");
    }

    #[test]
    fn no_menu_runs_long() {
        fn longest(entries: &[Entry]) -> usize {
            entries
                .iter()
                .map(|entry| match entry {
                    Entry::Menu(_, inner) => longest(inner),
                    _ => 0,
                })
                .fold(entries.len(), usize::max)
        }
        for (title, entries) in layout() {
            assert!(longest(&entries) <= 14, "{title} runs long");
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn every_item_with_a_key_shows_one_and_no_two_share_it() {
        let mut shown = Vec::new();
        for (_, entries) in layout() {
            for (text, choice, _) in items(&entries) {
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
