//! The menus: what each item does, item by item, for the Mac's menu bar and
//! the iPad's alike, each drawing them in its own way.
//!
//! The menus catch the keys their items show before the window sees them,
//! so an item with a key replays that key's press through the same path a
//! press takes, and the key it shows is built from that press: the menu and
//! the keyboard cannot drift apart.

use beresta::document::model::CitationStyle;
use beresta::editor::Command;
use beresta::editor::jumps::Landmark;

use crate::files::FileAction;
use crate::keys::{Key, Modifiers, NamedKey};
use crate::sync::When;
use crate::workspace::{Desk, Panel, Shown, View};

/// Whether the keyboard is Apple's, a Mac's or an iPad's.
pub const IS_APPLE: bool = cfg!(any(target_os = "macos", target_os = "ios"));

/// ⌘ on Apple's keyboards, Control elsewhere.
pub const COMMAND: Modifiers = if IS_APPLE {
    Modifiers::COMMAND
} else {
    Modifiers::CONTROL
};

/// The modifier that jumps: Control on Apple's keyboards, ⌥ elsewhere.
pub const JUMP: Modifiers = if IS_APPLE {
    Modifiers::CONTROL
} else {
    Modifiers::ALT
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
    pub modifiers: Modifiers,
}

impl Press {
    /// The press of a key that types `text` and nothing more, as an input
    /// method gives it.
    #[must_use]
    pub fn typed(text: &str) -> Self {
        Self {
            key: Key::Character(text.to_owned()),
            text: Some(text.to_owned()),
            modifiers: Modifiers::NONE,
        }
    }

    /// A press of the key named `key`, a character, with `modifiers`.
    #[must_use]
    pub fn of(key: &str, modifiers: Modifiers) -> Self {
        Self {
            key: Key::Character(key.to_owned()),
            text: None,
            modifiers,
        }
    }

    /// The named key `key`, an arrow or the like, with `modifiers` held.
    #[must_use]
    pub fn named(key: NamedKey, modifiers: Modifiers) -> Self {
        Self {
            key: Key::Named(key),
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
    /// Syncs the vault's projects now.
    SyncNow,
    /// Has the vault's projects sync when the choice says.
    Sync(When),
    /// Shows the devices that have written to the vault.
    ViewDevices,
    /// Rests the appearance slider on a stop, by its place among the theme's stops.
    Appearance(usize),
    /// Puts a theme in force, by its place among the themes offered.
    Theme(usize),
    /// Opens the appearance card, or closes it.
    ShowAppearance,
    /// Makes the view showing the one notes open in.
    SetDefaultView,
    /// Opens the note after the open one in its document, or the one before.
    StepNote(bool),
    /// Makes a new folder, which the writer names, and opens it as the
    /// vault.
    NewVault,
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

/// The choices the workspace answers by key, whatever has focus: the keyboard finds what a
/// press does among the keys these items show, so a key is written once, here, for the menus
/// and the keyboard alike.
const WORKSPACE_KEYS: [Choice; 23] = [
    Choice::OpenVault,
    Choice::Settings,
    Choice::QuickOpen,
    Choice::Close,
    Choice::Export,
    Choice::NewNote,
    Choice::NewFolder,
    Choice::Find,
    Choice::FindNext,
    Choice::FindPrevious,
    Choice::Sidebar,
    Choice::Panel(Panel::Outline),
    Choice::Panel(Panel::Search),
    Choice::Panel(Panel::Problems),
    Choice::Desk(Desk::Editor),
    Choice::Desk(Desk::Pages),
    Choice::Desk(Desk::Reader),
    Choice::Desk(Desk::Library),
    Choice::ZoomIn,
    Choice::ZoomOut,
    Choice::ActualSize,
    Choice::Lighter,
    Choice::Darker,
];

/// Keys that make a choice beside the one its item shows, which a menu cannot show: ⌘O
/// opens quickly as ⌘P does, and ⌘+ zooms in as ⌘= does.
const ALSO_KEYS: [(&str, bool, Choice); 2] = [
    ("o", false, Choice::QuickOpen),
    ("+", false, Choice::ZoomIn),
];

/// A press as the workspace's keys are told apart: its key's character, folded to lower
/// case, and whether ⇧ is held; none without ⌘, or Control, held.
fn workspace_key(press: &Press) -> Option<(String, bool)> {
    let modifiers = press.modifiers;
    let is_command = modifiers.command || modifiers.control;
    let key = match &press.key {
        Key::Character(text) if is_command => Some((text.to_lowercase(), modifiers.shift)),
        _ => None,
    };

    key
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
    /// Closes the open note, or the reader, PDF, or image shown, leaving
    /// the desk empty.
    Close,
    /// Makes a new note beside the open one, and starts naming it.
    NewNote,
    /// Makes a new folder beside the open note, and starts naming it.
    NewFolder,
    /// Does something to the open note's file.
    File(FileAction),
    /// Opens the card that asks what of the open note to export.
    Export,
    /// Opens the card that shows the device's folders and sets them.
    Settings,
    /// Makes a new folder and opens it as the vault.
    NewVault,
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
    /// Rests the appearance slider on a stop, by its place among the theme's stops.
    Appearance(usize),
    /// Puts a theme in force, by its place among the themes offered.
    Theme(usize),
    /// Moves the appearance slider a step toward light.
    Lighter,
    /// Moves the appearance slider a step toward dark.
    Darker,
    /// Opens the appearance card, with its slider.
    ShowAppearance,
    /// Makes the view showing the one notes open in.
    SetDefaultView,
    /// Opens the note after the open one in its document, or the one before.
    StepNote(bool),
}

impl Choice {
    /// The workspace's choice that `press` makes, if it makes one.
    #[must_use]
    pub fn of_press(press: &Press) -> Option<Self> {
        let pressed = workspace_key(press);
        let shown = WORKSPACE_KEYS.iter().copied().find(|choice| {
            pressed.is_some() && choice.deed().shown_key().and_then(workspace_key) == pressed
        });

        shown.or_else(|| {
            ALSO_KEYS
                .iter()
                .find(|(key, shift, _)| pressed == Some(((*key).to_owned(), *shift)))
                .map(|(_, _, choice)| *choice)
        })
    }

    /// What choosing it does.
    #[must_use]
    pub fn deed(self) -> Deed {
        let shift = Modifiers::SHIFT;
        let press = |key: &str, modifiers| Deed::Press(Press::of(key, modifiers));
        match self {
            Self::Quit => Deed::Quit,
            Self::OpenVault => press("o", COMMAND | shift),
            Self::QuickOpen => press("p", COMMAND),
            Self::Close => press("w", COMMAND),
            Self::NewNote => press("n", COMMAND),
            Self::NewFolder => press("n", COMMAND | shift),
            Self::File(action) => Deed::File(action),
            Self::Export => press("e", COMMAND),
            Self::Settings => press(",", COMMAND),
            Self::NewVault => Deed::NewVault,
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
            Self::Math => press("m", COMMAND),
            Self::DisplayMath => press("m", COMMAND | shift),
            Self::Link => press("k", COMMAND),
            // A list continues itself as it is written, so it needs no key.
            Self::BulletList => Deed::Run(Command::BulletList),
            Self::NumberedList => Deed::Run(Command::NumberedList),
            Self::Quote => press(".", COMMAND | shift),
            // ⌘0 is the usual size, so a paragraph has no key.
            Self::Paragraph => Deed::Run(Command::Heading(0)),
            Self::Heading(level) => press(&level.to_string(), COMMAND),
            Self::Sidebar => press("\\", COMMAND),
            Self::Panel(Panel::Files) => Deed::Show(View::Panel(Panel::Files)),
            Self::Panel(Panel::Outline) => press("h", COMMAND | shift),
            Self::Panel(Panel::Search) => press("f", COMMAND | shift),
            Self::Panel(Panel::Problems) => press("k", COMMAND | shift),
            Self::Desk(Desk::Editor) => press("e", COMMAND | shift),
            Self::Desk(Desk::Pages) => press("p", COMMAND | shift),
            Self::Desk(Desk::Reader) => press("r", COMMAND | shift),
            Self::Desk(Desk::Library) => press("l", COMMAND | shift),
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
                    key: Press::of(digit, COMMAND | Modifiers::ALT),
                }
            }
            Self::Appearance(stop) => Deed::Appearance(stop),
            Self::Theme(n) => Deed::Theme(n),
            Self::Lighter => press("]", COMMAND),
            Self::Darker => press("[", COMMAND),
            Self::ShowAppearance => Deed::ShowAppearance,
            Self::SetDefaultView => Deed::SetDefaultView,
            Self::StepNote(forward) => Deed::StepNote(forward),
            Self::Jump(landmark, forward) => Deed::Press(jump_press(landmark, forward)),
        }
    }
}

/// The key that jumps to `landmark`, forward or back. On Apple's keyboards
/// ⌃ and a letter or digit; on a PC Control and the arrows move by word and
/// paragraph, as Windows's own text does, and Alt with a letter or digit
/// jumps to the rest.
fn jump_press(landmark: Landmark, forward: bool) -> Press {
    let back = if forward {
        Modifiers::default()
    } else {
        Modifiers::SHIFT
    };
    let arrow = |ahead, behind| {
        let key = if forward { ahead } else { behind };
        Press::named(key, COMMAND)
    };

    match landmark {
        Landmark::Word if !IS_APPLE => arrow(NamedKey::ArrowRight, NamedKey::ArrowLeft),
        Landmark::Paragraph if !IS_APPLE => arrow(NamedKey::ArrowDown, NamedKey::ArrowUp),
        Landmark::Word => Press::of("w", JUMP | back),
        Landmark::Paragraph => Press::of("p", JUMP | back),
        Landmark::Equation => Press::of("m", JUMP | back),
        Landmark::Heading(level) => Press::of(&level.to_string(), JUMP | back),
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
            Self::Appearance(stop) => Some(shown.appearance == Some(stop)),
            Self::Theme(n) => Some(shown.theme == n),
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
    /// The stops of the theme in force, the one the slider rests on marked,
    /// filled in as the theme has them.
    Stops,
    /// The themes offered, the one in force marked, under headings of where
    /// each is kept, filled in as they are found.
    Themes,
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
                Item("New Vault…", Choice::NewVault),
                Item("Open Note…", Choice::QuickOpen),
                Item("Open Vault…", Choice::OpenVault),
                Separator,
                Item("Close Note", Choice::Close),
                Item("Save", Choice::Save),
                Item("Export…", Choice::Export),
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
                Item(
                    beresta::platform::System::THIS.show_in().1,
                    Choice::File(FileAction::Reveal),
                ),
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
            ]
            .into_iter()
            // macOS keeps Settings in the app's own menu, which the Mac's
            // menu bar adds; elsewhere it ends the Edit menu.
            .chain(
                (!cfg!(target_os = "macos"))
                    .then_some([Separator, Item("Settings…", Choice::Settings)])
                    .into_iter()
                    .flatten(),
            )
            .collect(),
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
                        Mark("Problems", Choice::Panel(Panel::Problems)),
                    ],
                ),
                Menu(
                    "Document",
                    vec![
                        Mark("Editor", Choice::Desk(Desk::Editor)),
                        Mark("Pages", Choice::Desk(Desk::Pages)),
                        Mark("Reader", Choice::Desk(Desk::Reader)),
                        Separator,
                        Item("Set as Default", Choice::SetDefaultView),
                    ],
                ),
                Mark("Library", Choice::Desk(Desk::Library)),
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
                    "Appearance",
                    vec![
                        Menu("Theme", vec![Entry::Themes]),
                        Separator,
                        Entry::Stops,
                        Separator,
                        Item("Lighter", Choice::Lighter),
                        Item("Darker", Choice::Darker),
                        Separator,
                        Item("Show Slider…", Choice::ShowAppearance),
                    ],
                ),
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
            vec![
                Item("Next Note", Choice::StepNote(true)),
                Item("Previous Note", Choice::StepNote(false)),
                Separator,
                Menu("Next", jumps(true)),
                Menu("Previous", jumps(false)),
            ],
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::note::{self, Action};

    #[test]
    fn what_an_input_method_gives_is_typed_into_the_note() {
        for text in ["é", "日本語", "$"] {
            let press = Press::typed(text);
            let action = note::action(&press.key, press.text.as_deref(), press.modifiers);
            assert_eq!(action, Action::Type(text.to_owned()));
        }
    }

    #[test]
    fn every_key_a_workspace_item_shows_makes_that_choice_and_no_other() {
        for choice in WORKSPACE_KEYS {
            let press = choice.deed().shown_key().cloned();
            let Some(press) = press else {
                panic!("{choice:?} shows a key");
            };
            assert_eq!(Choice::of_press(&press), Some(choice), "{press:?}");
        }
        for (key, shift, choice) in ALSO_KEYS {
            let modifiers = if shift {
                COMMAND | Modifiers::SHIFT
            } else {
                COMMAND
            };
            assert_eq!(Choice::of_press(&Press::of(key, modifiers)), Some(choice));
        }
        assert_eq!(
            Choice::of_press(&Press::of("b", COMMAND)),
            None,
            "the editor's"
        );
        assert_eq!(
            Choice::of_press(&Press::typed("p")),
            None,
            "typed, not chosen"
        );
    }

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
        assert_eq!(Choice::BulletList.deed(), Deed::Run(Command::BulletList));
        assert_eq!(
            Choice::NumberedList.deed(),
            Deed::Run(Command::NumberedList)
        );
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
                Entry::Separator | Entry::Profiles | Entry::Stops | Entry::Themes => Vec::new(),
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
            syncs: crate::sync::Syncs {
                is_vault_synced: true,
                is_in_background: false,
            },
            appearance: Some(1),
            theme: 2,
        };
        let marks: Vec<&str> = marked
            .iter()
            .filter(|(_, choice, _)| choice.is_marked(shown) == Some(true))
            .map(|(text, _, _)| *text)
            .collect();
        assert_eq!(marks, ["Outline", "Reader", "By Number"]);
        assert_eq!(Choice::Appearance(1).is_marked(shown), Some(true));
        assert_eq!(Choice::Appearance(2).is_marked(shown), Some(false));
        assert_eq!(Choice::Theme(2).is_marked(shown), Some(true));
        assert_eq!(Choice::Theme(0).is_marked(shown), Some(false));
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
}
