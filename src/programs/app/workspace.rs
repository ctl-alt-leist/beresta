//! The workspace: a vault open in the window, its files in the sidebar on
//! the left and beside it the main column, as the earlier editor laid it
//! out: a title bar with the sidebar's button and the note's name, the open
//! note on the desk, and a status bar along the bottom. Everything here is in points from the window's top-left
//! corner, so it is tested without a window.

use beresta::files::{DOCUMENT_FILE, LEXICON_DIRECTORY, PROFILES_DIRECTORY, PROJECT_DIRECTORY};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::Instant;

use beresta::document::layout::pages::{Item, Page};
use beresta::document::layout::units::Color;
use beresta::document::model::CitationStyle;

use crate::backdrop;
use crate::context_menu::{ContextMenu, Offer};
use crate::files::{self, FileAction, Renaming};
use crate::find::{FindBar, SearchPanel};
use crate::library::{LibraryOffer, LibraryView, Spot};
use crate::note::{GUTTER, NotePane, Opened};
use crate::outline::Outline;
use crate::pdf::PdfPages;
use crate::problems::ProblemsPanel;
use crate::quick_open::{self, QuickOpen};
use crate::reading::Reading;
use crate::search::Hit;
use crate::sidebar::Sidebar;
use crate::sidebar::{HEADER, Landing, WIDTH};
use crate::spelling::{Sources, Spelling};
use crate::ui::{self, Button, FAINT, LabelLook, MUTED, Ui};
use crate::vault::Vault;
use crate::view::{DESK, PageView};
use beresta::document::layout::fonts::FontBook;
use beresta::document::layout::pages::Leads;
use beresta::document::render::screen::PAPER;
use beresta::editor::Editor;
use beresta::editor::follow::Destination;
use beresta::editor::outline::{self, Heading};
use beresta::project::titles;

/// The title bar's height.
pub const TITLE: f32 = 38.0;

/// The status bar's height.
pub const STATUS: f32 = 24.0;

/// The status bar's text size.
const STATUS_SIZE: f32 = 11.0;
/// The empty desk's hint, a step softer than the muted gray, so that the
/// bark is what the eye finds first.
const HINT: Color = Color {
    red: 0xad,
    green: 0xa6,
    blue: 0x9e,
};

/// How far the empty desk's hint sits from its lower-left corner.
const HINT_MARGIN: f32 = 22.0;

/// The sync light: a dot, its size, and the slot at the status bar's right
/// end where the pointer finds it.
const LIGHT: &str = "●";
const LIGHT_SIZE: f32 = 12.0;
const LIGHT_SLOT: f32 = 28.0;

/// The zoom steps, as multiples of the note's own size: the earlier
/// editor's.
pub const ZOOM_STEPS: [f32; 10] = [0.67, 0.75, 0.83, 0.92, 1.0, 1.1, 1.2, 1.35, 1.5, 1.7];

/// The step at which the note is at its own size.
pub const DEFAULT_ZOOM: usize = 4;

/// The narrowest the note is set, in points, however narrow the window.
const NARROWEST: f32 = 120.0;

/// What has the keyboard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Focus {
    /// The note.
    #[default]
    Note,
    /// The find bar.
    Find,
    /// The vault search.
    Search,
    /// The library's search field, or a group's name being written.
    Library,
}

/// What a press lands on.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Target {
    /// A button of the chrome.
    Control(Control),
    /// The find bar.
    FindBar,
    /// The vault search's field and summary.
    SearchField,
    /// A hit of the vault search.
    SearchHit(Hit),
    /// The vault search's empty space.
    SearchSpace,
    /// A heading's row in the outline, by its place among the headings.
    OutlineRow(usize),
    /// The outline's empty space.
    OutlineSpace,
    /// A problem's row in the problems list, by its place among them.
    ProblemRow(usize),
    /// The problems list's empty space.
    ProblemSpace,
    /// The file tree.
    Tree,
    /// The library, shown in place of the note: what of it is there, if
    /// anything.
    Library(Option<Spot>),
    /// The note.
    Note,
    /// Nothing that answers a press.
    Nothing,
}

/// A change to a field: text typed at its end, or its last character
/// taken away.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldChange {
    /// Text typed.
    Type(String),
    /// Backspace.
    Backspace,
}

impl FieldChange {
    /// Changes `field`.
    pub fn apply(&self, field: &mut String) {
        match self {
            Self::Type(text) => field.push_str(text),
            Self::Backspace => {
                field.pop();
            }
        }
    }
}

/// How many notes edited and left keep their undo history.
const KEPT_NOTES: usize = 32;

/// The status bar's view button's glyphs: the editor's, the pages', and
/// the reader's, each showing the view it is in.
const EDITOR_GLYPH: &str = "¶";
const PAGES_GLYPH: &str = "❐";
const READER_GLYPH: &str = "☷";

/// The status bar's profile button's glyph.
const PROFILE_GLYPH: &str = "❖";

/// The size of the profile button's glyph, which is small for its font size.
const PROFILE_SIZE: f32 = 20.0;

/// The title bar's buttons to the note before the open one and the note
/// after it, in the document's order.
const PREVIOUS_GLYPH: &str = "‹";
const NEXT_GLYPH: &str = "›";

/// The light grey of the buttons to the notes on either side, and the
/// fainter grey of one with no note on its side.
const STEP: Color = ui::color(0xb4, 0xad, 0xa5);
const STEP_NONE: Color = ui::color(0xde, 0xd8, 0xd2);

/// The size of their glyphs, which are small for their font size.
const STEP_SIZE: f32 = 24.0;

/// The open note's pages, as they print, shown in place of the note.
pub struct Paged {
    /// The fonts the pages use; none for a PDF's or an image's, which
    /// draw no text of their own.
    pub book: Option<FontBook>,
    /// What the pages are.
    pub source: Source,
    /// Every page's size, in points.
    pub page_size: (f32, f32),
    /// The pages, and where the desk looks at them.
    pub view: PageView,
}

/// How far down the window, as a share of its height, a heading is read as
/// reached, so the title bar names its note.
const READING_LINE: f64 = 0.4;

/// The room left either side of the page when the window is fitted to it,
/// in window points.
const PAGE_CUSHION: f32 = 36.0;

/// The width of a US Letter page, in points: the page a window is fitted
/// to when nothing is open.
const LETTER_WIDTH: f32 = 612.0;

/// What the desk shows of the open note: one of three, as the View menu's
/// Document items mark it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Desk {
    /// The note, edited.
    Editor,
    /// The note's pages, as they print.
    Pages,
    /// The note's whole project, read as one document.
    Reader,
    /// The library, its works listed to be found, read, and cited.
    Library,
}

/// What the sidebar shows: one of three, as the View menu's Sidebar items
/// mark it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    /// The vault's file tree.
    Files,
    /// The open note's headings.
    Outline,
    /// The vault search.
    Search,
    /// The problems of the open note's document.
    Problems,
}

/// What the sidebar shows, with the state of its panel: the file tree, or one panel, which
/// holds where it is scrolled and what it has found.
pub enum Side {
    /// The vault's file tree.
    Files,
    /// The open note's headings.
    Outline(Outline),
    /// The vault search.
    Search(SearchPanel),
    /// The problems of the open note's document.
    Problems(ProblemsPanel),
}

impl Side {
    /// Which panel it is.
    #[must_use]
    pub fn panel(&self) -> Panel {
        match self {
            Self::Files => Panel::Files,
            Self::Outline(_) => Panel::Outline,
            Self::Search(_) => Panel::Search,
            Self::Problems(_) => Panel::Problems,
        }
    }
}

/// A way of showing the workspace that a menu item chooses outright,
/// where its key would switch it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    /// The desk shows this.
    Desk(Desk),
    /// The sidebar, shown, shows this.
    Panel(Panel),
    /// Citations print in this style while editing.
    Citations(CitationStyle),
}

/// What the workspace shows, all at once: what the View menu marks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    /// Whether the sidebar is shown.
    pub is_sidebar_shown: bool,
    /// What the sidebar shows.
    pub panel: Panel,
    /// What the desk shows.
    pub desk: Desk,
    /// How citations print while editing.
    pub citations: CitationStyle,
    /// Whether misspelled words are marked.
    pub is_spelling: bool,
    /// The place of the profile in force in the open note's project's
    /// list, if it is there.
    pub profile: Option<usize>,
    /// How the vault and this device sync.
    pub syncs: crate::sync::Syncs,
    /// The stop the appearance rests on, by its place among the theme's stops, if it rests
    /// on one.
    pub appearance: Option<usize>,
    /// The theme in force, by its place among the themes offered.
    pub theme: usize,
}

/// What the pages on the desk are.
pub enum Source {
    /// The open note's, as they print.
    Note,
    /// A PDF's.
    Pdf(PdfPages),
    /// An image, alone on its page.
    Image(PathBuf),
}

impl Source {
    /// The PDF the pages are drawn from, if they are a PDF's.
    pub fn pdf_mut(&mut self) -> Option<&mut PdfPages> {
        match self {
            Self::Pdf(pdf) => Some(pdf),
            _ => None,
        }
    }
}

/// A button of the chrome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    /// The sidebar header's button, which opens another vault.
    Vault,
    /// The title bar's button, which shows or hides the sidebar.
    Sidebar,
    /// The status bar's switch between the note and its pages.
    View,
    /// The status bar's profile button, which offers the profiles.
    Profile,
    /// The title bar's button to the note before the open one.
    PreviousNote,
    /// The title bar's button to the note after the open one.
    NextNote,
    /// The sync light, which tells what the last sync did while the
    /// pointer is on it.
    Sync,
    /// The problems dot, which tells how many there are while the pointer
    /// is on it, and opens their list.
    Problems,
    /// The title bar's button, which closes what the desk shows.
    Close,
    /// The title bar's button, which opens the appearance card.
    Appearance,
}

const CLICK_DISTANCE: f32 = 4.0;

/// How far the pointer must move, held, before it drags a selection, so a
/// click that shakes a little stays a click.
const DRAG_DISTANCE: f32 = 3.0;

/// The presses on the note in quick succession.
#[derive(Clone, Copy, Debug)]
struct Clicks {
    /// When the last was.
    time: Instant,
    /// Where the last was.
    point: (f32, f32),
    /// How many there have been: 1, 2, or 3.
    count: u8,
    /// Where in the text the first landed.
    offset: usize,
}

/// The last arrangement of the tree, and the open note as it left it: ⌘Z
/// takes the arrangement back while the note is as it left it, as it takes
/// back typing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arranged {
    /// What it did.
    pub change: beresta::ops::arrange::Change,
    /// The open note after it, and its text.
    note: Option<(PathBuf, String)>,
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

/// Something the workspace asks of the shell, which only the shell can do: the platform's own
/// pickers, browser, file manager, and clipboard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// The writer is to choose a folder to open as the vault.
    ChooseVault,
    /// An address to open in the system's handler for it, a web page or a mail.
    Open(String),
    /// A file or folder to show where the platform keeps it.
    Reveal(PathBuf),
    /// Text to put on the clipboard.
    Copy(String),
    /// What of a note to build to a PDF, through which profile.
    Export {
        /// The note.
        note: PathBuf,
        /// What of it.
        scope: crate::export::Scope,
        /// The profile, when not its project's own.
        profile: Option<String>,
    },
    /// The writer is to choose the folder of a setting, starting from the
    /// one in force.
    ChooseFolder(beresta::history::Setting, Option<PathBuf>),
    /// A row of the tree was dragged out of the window: the file or folder
    /// goes on as the system's own drag, to the file manager or any
    /// program that takes a file.
    DragOut(PathBuf),
    /// An item of the menus drawn in the window was chosen: the shell makes
    /// the choice as it makes one from a menu bar.
    Choose(crate::menus::Choice),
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
    /// What stands over the workspace, taking its keys and presses first: the quick open
    /// panel, the devices card, or a context menu, one at a time.
    pub overlay: Option<Overlay>,
    /// What went wrong last, shown in the status bar until the next file
    /// opens.
    pub message: Option<String>,
    /// The log each message is kept in too: the device's, or none in tests,
    /// which keep out of it.
    pub log: Option<PathBuf>,
    /// Whether the menus are drawn in the window, the system giving the app
    /// no menu bar: the ⋯ in the sidebar's header and F10 open them.
    pub draws_menus: bool,
    /// The zoom step, a place in `ZOOM_STEPS`.
    pub zoom_step: usize,
    /// The button the pointer is over.
    hovered: Option<Control>,
    /// What the workspace has asked of the shell and the shell has yet to do, in the order
    /// asked; the shell takes them after every event, through [`Workspace::take_effects`].
    effects: Vec<Effect>,
    /// The find bar, while it is open.
    pub find: Option<FindBar>,
    /// What the sidebar shows, and the state of the panel showing.
    pub side: Side,
    /// The problems of the open note's document and its project, as the
    /// files on disk last said, and the project's root.
    pub problems: (Vec<beresta::issues::Issue>, PathBuf),
    /// How many times the problems have been asked for: the latest asking alone is taken in,
    /// so an answer overtaken by another edit is not shown.
    problems_asked: u64,
    /// The work running beside the UI thread.
    work: crate::work::Work,
    /// The reader, while the project is read in place of the note.
    pub reading: Option<Reading>,
    /// The library, once it is opened, whether or not it is shown.
    pub library: Option<LibraryView>,
    /// The folder this device's projects are in, when the platform says
    /// where, as the iPad keeps them in its own folder; else the settings
    /// say.
    pub projects: Option<PathBuf>,
    /// The dictionary, and whether misspelled words are marked.
    pub spelling: Spelling,
    /// The notes edited and left, most recent last: each with its editor,
    /// so its undo history comes back when it opens again, and where it was
    /// scrolled.
    kept: Vec<(PathBuf, Editor, f64)>,
    /// The text an input method is composing, not yet in the note: a dead
    /// key's accent, or the kana before they become kanji.
    pub composing: String,
    /// What has the keyboard.
    pub focus: Focus,
    /// The note's pages, while they are shown in place of the note.
    pub paged: Option<Paged>,
    /// How citations print while editing, once chosen here; until then,
    /// as each note's profile says.
    pub citations: Option<CitationStyle>,
    /// The sync light at the end of the status bar.
    pub light: crate::light::SyncLight,
    /// How the vault and this device sync, as last read.
    pub syncs: crate::sync::Syncs,
    /// The profile notes are set, paged, and exported through, once chosen
    /// here; until then, and in a project without it, the project's own.
    pub profile: Option<String>,
    /// The presses on the note in quick succession, for double and triple
    /// clicks.
    clicks: Option<Clicks>,
    /// Whether the press held now has moved far enough to drag.
    is_dragging: bool,
    /// Whether the press held now landed on the note's text.
    is_pressing_note: bool,
    /// The row of the tree the press held now landed on, where, and whether
    /// the press opened or closed it, a folder.
    tree_pressed: Option<(PathBuf, (f32, f32), bool)>,
    /// What the last arrangement of the tree did, so that it can be undone.
    pub arranged: Option<Arranged>,
    /// The theme and where along its slider the window rests.
    pub appearance: crate::appearance::Appearance,
    /// The writer's preferences, the view a note opens in among them.
    pub preferences: crate::preferences::Preferences,
    /// Where they are kept; a workspace without the writer's, as a test
    /// makes, keeps them only while it is open.
    pub preferences_file: Option<PathBuf>,
    /// The appearance card, while it is open.
    pub appearance_card: Option<crate::appearance::Card>,
}

/// Writes beresta's defaults, its profiles, its lexicon, and its fonts, into
/// the writer's configuration folder, where they can read them; one that
/// cannot be written is still read from beresta itself.
pub fn write_defaults() {
    if let Some(profiles) = beresta::config::profiles() {
        drop(beresta::defaults::write_profiles(&profiles));
    }
    if let Some(lexicon) = beresta::config::lexicon() {
        drop(beresta::defaults::write_lexicon(&lexicon));
    }
    if let Some(fonts) = beresta::config::fonts() {
        drop(beresta::defaults::write_fonts(&fonts));
    }
}

/// What stands over the workspace and takes its keys and presses before anything beneath:
/// one at a time, so opening one closes another.
pub enum Overlay {
    /// The quick open panel.
    QuickOpen(QuickOpen),
    /// The devices card.
    Devices(crate::devices::Devices),
    /// The menu a right click opened, on a row of the file tree, a misspelled word, or a work.
    ContextMenu(ContextMenu),
    /// The card that asks what of a note to export.
    Export(crate::export::Card),
    /// The card that shows the device's folders and sets them.
    Settings(crate::settings::Card),
    /// The menus drawn in the window, where the system gives no menu bar.
    Menus(crate::drawn_menus::DrawnMenus),
}

impl Overlay {
    /// What it draws, in a window `size` big.
    fn items(&self, ui: &mut Ui, size: (f32, f32)) -> Vec<Item> {
        match self {
            Self::QuickOpen(panel) => panel.items(ui, size),
            Self::Devices(card) => card.items(ui, size),
            Self::ContextMenu(menu) => menu.items(ui),
            Self::Menus(menus) => menus.items(ui),
            Self::Export(card) => card.items(ui, size),
            Self::Settings(card) => card.items(ui, size),
        }
    }
}

impl Workspace {
    /// The vault search, while the sidebar shows it.
    #[must_use]
    pub fn search(&self) -> Option<&SearchPanel> {
        match &self.side {
            Side::Search(panel) => Some(panel),
            _ => None,
        }
    }

    /// The vault search, to change, while the sidebar shows it.
    pub fn search_mut(&mut self) -> Option<&mut SearchPanel> {
        match &mut self.side {
            Side::Search(panel) => Some(panel),
            _ => None,
        }
    }

    /// The outline, while the sidebar shows it.
    #[must_use]
    pub fn outline(&self) -> Option<&Outline> {
        match &self.side {
            Side::Outline(panel) => Some(panel),
            _ => None,
        }
    }

    /// The outline, to change, while the sidebar shows it.
    pub fn outline_mut(&mut self) -> Option<&mut Outline> {
        match &mut self.side {
            Side::Outline(panel) => Some(panel),
            _ => None,
        }
    }

    /// The problems list, while the sidebar shows it.
    #[must_use]
    pub fn problems_panel(&self) -> Option<&ProblemsPanel> {
        match &self.side {
            Side::Problems(panel) => Some(panel),
            _ => None,
        }
    }

    /// The problems list, to change, while the sidebar shows it.
    pub fn problems_panel_mut(&mut self) -> Option<&mut ProblemsPanel> {
        match &mut self.side {
            Side::Problems(panel) => Some(panel),
            _ => None,
        }
    }

    /// The quick open panel, while it stands over the workspace.
    #[must_use]
    pub fn quick_open(&self) -> Option<&QuickOpen> {
        match &self.overlay {
            Some(Overlay::QuickOpen(panel)) => Some(panel),
            _ => None,
        }
    }

    /// The quick open panel, to change, while it stands over the workspace.
    pub fn quick_open_mut(&mut self) -> Option<&mut QuickOpen> {
        match &mut self.overlay {
            Some(Overlay::QuickOpen(panel)) => Some(panel),
            _ => None,
        }
    }

    /// The devices card, while it stands over the workspace.
    #[must_use]
    pub fn devices(&self) -> Option<&crate::devices::Devices> {
        match &self.overlay {
            Some(Overlay::Devices(card)) => Some(card),
            _ => None,
        }
    }

    /// The export card, while it stands over the workspace.
    #[must_use]
    pub fn export_card(&self) -> Option<&crate::export::Card> {
        match &self.overlay {
            Some(Overlay::Export(card)) => Some(card),
            _ => None,
        }
    }

    /// Opens the export card for `note`, or for the open note; says why not
    /// when there is none. The open note's profile in force is the one it is
    /// built through.
    pub fn show_export(&mut self, note: Option<&Path>) {
        let open = self.note_path();
        let chosen = note.map(Path::to_path_buf).or_else(|| open.clone());
        match chosen {
            Some(path) => {
                let profile = self
                    .note
                    .as_ref()
                    .filter(|_| open.as_ref() == Some(&path))
                    .and_then(|pane| pane.profile_in_force().map(str::to_owned));
                self.overlay = Some(Overlay::Export(crate::export::Card::of(&path, profile)));
            }
            None => self.say("Open a note to export it, or its document".to_owned()),
        }
    }

    /// Asks the shell to export what the card chose, and closes it.
    pub fn export_chosen(&mut self) {
        if let Some(Overlay::Export(card)) = self.overlay.take() {
            self.save();
            self.effects.push(Effect::Export {
                note: card.note,
                scope: card.scope,
                profile: card.profile,
            });
        }
    }

    /// The settings card, while it stands over the workspace.
    #[must_use]
    pub fn settings_card(&self) -> Option<&crate::settings::Card> {
        match &self.overlay {
            Some(Overlay::Settings(card)) => Some(card),
            _ => None,
        }
    }

    /// The settings card, to change, while it stands over the workspace.
    pub fn settings_card_mut(&mut self) -> Option<&mut crate::settings::Card> {
        match &mut self.overlay {
            Some(Overlay::Settings(card)) => Some(card),
            _ => None,
        }
    }

    /// Opens the settings card over the device's settings as they are.
    pub fn show_settings(&mut self) {
        // Tests keep out of the device's settings, as they keep out of its log.
        let settings = beresta::history::Settings::load()
            .ok()
            .filter(|_| !cfg!(test))
            .unwrap_or_default();
        self.overlay = Some(Overlay::Settings(crate::settings::Card::of(settings)));
    }

    /// Sets the card's `setting` to `folder`, as the folder dialog chose it,
    /// or with none to its default, and saves the settings when it changed.
    pub fn set_folder(&mut self, setting: beresta::history::Setting, folder: Option<&Path>) {
        let is_changed = self
            .settings_card_mut()
            .is_some_and(|card| card.set(setting, folder));
        if is_changed {
            self.save_settings();
        }
    }

    /// Sets the folder typed on the settings card, and saves the settings
    /// when it changed.
    pub fn commit_folder(&mut self) {
        let is_changed = self
            .settings_card_mut()
            .is_some_and(crate::settings::Card::commit_typing);
        if is_changed {
            self.save_settings();
        }
    }

    /// Saves the card's settings, what failed said on the card.
    fn save_settings(&mut self) {
        let saved = self
            .settings_card()
            .filter(|_| !cfg!(test))
            .map(|card| card.settings.save());
        if let (Some(Err(error)), Some(card)) = (saved, self.settings_card_mut()) {
            card.problem = Some(error.to_string());
        }
    }

    /// A press at `point` while the settings card stands over the
    /// workspace: the card takes it, and one beside it closes it.
    fn press_settings(&mut self, point: (f32, f32)) {
        use crate::settings::Hit;
        let size = self.size;
        let hit = self.settings_card().map(|card| card.hit(point, size));
        let in_force = |workspace: &Self, setting| {
            workspace
                .settings_card()
                .and_then(|card| card.settings.in_force(setting))
        };
        if !matches!(hit, Some(Hit::Field(_))) {
            self.commit_folder();
        }
        match hit {
            Some(Hit::Field(setting)) => {
                if let Some(card) = self.settings_card_mut() {
                    card.start_typing(setting);
                }
            }
            Some(Hit::Choose(setting)) => {
                let start = in_force(self, setting);
                self.effects.push(Effect::ChooseFolder(setting, start));
            }
            Some(Hit::Default(setting)) => self.set_folder(setting, None),
            Some(Hit::Done | Hit::Outside) => self.overlay = None,
            Some(Hit::Card) | None => {}
        }
    }

    /// The context menu, while it stands over the workspace.
    #[must_use]
    pub fn context_menu(&self) -> Option<&ContextMenu> {
        match &self.overlay {
            Some(Overlay::ContextMenu(menu)) => Some(menu),
            _ => None,
        }
    }

    /// The context menu, to change, while it stands over the workspace.
    pub fn context_menu_mut(&mut self) -> Option<&mut ContextMenu> {
        match &mut self.overlay {
            Some(Overlay::ContextMenu(menu)) => Some(menu),
            _ => None,
        }
    }

    /// Takes the quick open panel down, if it stands over the workspace.
    fn take_quick_open(&mut self) -> Option<QuickOpen> {
        match self.overlay.take() {
            Some(Overlay::QuickOpen(panel)) => Some(panel),
            other => {
                self.overlay = other;
                None
            }
        }
    }

    /// Takes the context menu down, if it stands over the workspace.
    fn take_context_menu(&mut self) -> Option<ContextMenu> {
        match self.overlay.take() {
            Some(Overlay::ContextMenu(menu)) => Some(menu),
            other => {
                self.overlay = other;
                None
            }
        }
    }

    /// What the workspace has asked of the shell since it was last asked, in the order asked,
    /// each given once.
    pub fn take_effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.effects)
    }

    /// Asks `effect` of the shell.
    pub fn ask(&mut self, effect: Effect) {
        self.effects.push(effect);
    }

    /// The vault at `root` open in a window `size` big, with no note open.
    #[must_use]
    pub fn new(root: &Path, size: (f32, f32)) -> Self {
        let vault = Vault::read(root);
        let syncs = crate::sync::Syncs::of(&vault);
        let mut workspace = Self {
            vault,
            sidebar: Sidebar::default(),
            note: None,
            ui: Ui::new(),
            size,
            pressed: None,
            overlay: None,
            message: None,
            draws_menus: false,
            log: if cfg!(test) {
                None
            } else {
                beresta::log::file()
            },
            zoom_step: DEFAULT_ZOOM,
            hovered: None,
            effects: Vec::new(),
            find: None,
            side: Side::Files,
            problems: (Vec::new(), PathBuf::new()),
            problems_asked: 0,
            work: crate::work::Work::default(),
            reading: None,
            library: None,
            projects: None,
            spelling: Spelling::new(None),
            composing: String::new(),
            kept: Vec::new(),
            focus: Focus::Note,
            paged: None,
            citations: None,
            profile: None,
            light: crate::light::SyncLight::default(),
            syncs,
            clicks: None,
            is_dragging: false,
            is_pressing_note: false,
            tree_pressed: None,
            arranged: None,
            appearance: crate::appearance::Appearance::default(),
            // Without the writer's preferences, a note opens to be edited.
            preferences: crate::preferences::Preferences {
                opening_view: crate::preferences::OpeningView::Editor,
            },
            preferences_file: None,
            appearance_card: None,
        };
        // A library opens to its works.
        if beresta::library::is_library(root) {
            workspace.show_library_at(root);
        }

        workspace
    }

    /// The vault at `root` opened as the writer left it, in a window `size`
    /// big: at the zoom `remembered` keeps, or the usual one; marking
    /// misspelled words or not, against the writer's lexicon; and with
    /// `note` open, or else the note last open there.
    #[must_use]
    pub fn reopened(
        root: &Path,
        size: (f32, f32),
        remembered: &crate::state::Remembered,
        preferences_file: Option<&Path>,
        note: Option<&Path>,
    ) -> Self {
        let mut workspace = Self::new(root, size);
        workspace.preferences = crate::preferences::Preferences::load(preferences_file);
        workspace.preferences_file = preferences_file.map(Path::to_owned);
        workspace.zoom_to(remembered.zoom_step.unwrap_or(DEFAULT_ZOOM));
        workspace.spelling = Spelling::new(beresta::config::lexicon());
        workspace.spelling.is_on = remembered.spelling.unwrap_or(true);
        workspace.appearance = crate::appearance::Appearance::of_writer(
            remembered.theme.as_deref(),
            remembered.appearance,
        );
        let note = note
            .map(Path::to_owned)
            .or_else(|| remembered.note_in(root));
        if let Some(note) = note {
            workspace.open_to_read(&note);
        }

        workspace
    }

    /// The largest zoom step at which the open note is set as wide as it
    /// prints and still fits the desk; the usual step with no note open.
    #[must_use]
    pub fn filling_zoom_step(&self) -> usize {
        let width = self.desk().2;

        self.note.as_ref().map_or(DEFAULT_ZOOM, |pane| {
            let widest = width / (pane.measure() + 2.0 * GUTTER);
            ZOOM_STEPS
                .iter()
                .rposition(|zoom| *zoom <= widest)
                .unwrap_or(0)
        })
    }

    /// The zoom step nearest `zoom`, as a pinch asks for.
    #[must_use]
    pub fn nearest_zoom_step(zoom: f32) -> usize {
        let distance = |step: &f32| (step.ln() - zoom.max(f32::MIN_POSITIVE).ln()).abs();

        ZOOM_STEPS
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| distance(a).total_cmp(&distance(b)))
            .map_or(DEFAULT_ZOOM, |(step, _)| step)
    }

    /// Opens the file at `path`: a note for editing, the note open before
    /// saved first if it has changes.
    pub fn open(&mut self, path: &Path) {
        self.hide_library();
        // A project's own themes are offered while a file of it is open.
        let project = beresta::project::find_root(path).ok();
        self.appearance.follow(project.as_deref());
        let is_pdf = path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("pdf"));
        if is_pdf {
            self.open_pdf(path);
        } else if is_image(path) {
            self.open_image(path);
        } else if crate::note::is_editable(path) {
            self.open_note(path);
        } else {
            let name = path
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
            self.say(format!(
                "{name} opens in the viewer, which is still to come"
            ));
        }
    }

    /// Opens the file at `path` as the writer chose to open it, at launch or
    /// from the tree, Quick Open, or Recent: a note in the view the
    /// preferences name, unless the reader is showing.
    pub fn open_to_read(&mut self, path: &Path) {
        self.open(path);
        let desk = self.preferences.opening_view.desk();
        let is_open = self.note.as_ref().is_some_and(|pane| pane.path == path);
        if is_open && self.reading.is_none() {
            self.show_desk(desk);
        }
    }

    /// Makes the view showing the one notes open in, kept in the writer's
    /// preferences; the reader and the library are not views a note opens
    /// in, and say so.
    pub fn set_default_view(&mut self) {
        let message = match crate::preferences::OpeningView::of(self.desk_shows()) {
            Some(view) => {
                self.preferences.opening_view = view;
                let saved = self
                    .preferences_file
                    .clone()
                    .map(|file| self.preferences.save(&file))
                    .transpose();
                match saved {
                    Ok(_) => format!("Notes now open in {}", view.name()),
                    Err(error) => format!("The default view could not be kept: {error}"),
                }
            }
            None => "Notes open in the Editor or the Pages; choose one to make it the default"
                .to_owned(),
        };
        self.say(message);
    }

    /// The vault's notes, by their paths within it, as a link names them.
    fn note_names(&self) -> Vec<String> {
        self.vault
            .notes()
            .into_iter()
            .map(|note| {
                note.path
                    .strip_prefix(&self.vault.root)
                    .unwrap_or(&note.path)
                    .display()
                    .to_string()
            })
            .collect()
    }

    /// Shows the PDF at `path` in pages, in place of the open note, which
    /// is saved; one that cannot be read leaves a message.
    fn open_pdf(&mut self, path: &Path) {
        self.save();
        match PdfPages::open(path) {
            Ok(pdf) => {
                let (_, _, width, height) = self.desk();
                let page_size = pdf.sizes[0];
                let pages = vec![Page::default(); pdf.sizes.len()];
                let mut view =
                    PageView::new(pages, page_size, (f64::from(width), f64::from(height)));
                view.zoom = f64::from(self.zoom());
                // Page sizes are a few hundred points, well inside f32.
                #[allow(clippy::cast_possible_truncation)]
                let size = (page_size.0 as f32, page_size.1 as f32);
                self.note = None;
                self.paged = Some(Paged {
                    book: None,
                    source: Source::Pdf(pdf),
                    page_size: size,
                    view,
                });
                self.message = None;
                self.sidebar.set_active(&self.vault.root, Some(path));
                self.vault.read_opened(&self.sidebar.expanded);
            }
            Err(error) => {
                self.say(format!("{}: {error}", path.display()));
            }
        }
    }

    /// Shows the image at `path` alone on a page of its size, made no
    /// wider than the desk, in place of the open note, which is saved; one
    /// that cannot be read leaves a message.
    fn open_image(&mut self, path: &Path) {
        self.save();
        match beresta::project::images::image_size(path) {
            Some((image_width, image_height)) => {
                let (_, _, width, height) = self.desk();
                let room = (width - 2.0 * PAGE_CUSHION) / self.zoom();
                let scale = (room / image_width).min(1.0);
                let size = (scale * image_width, scale * image_height);
                let page = Page {
                    items: vec![Item::Image {
                        path: path.to_owned(),
                        origin: (0.0, 0.0),
                        size,
                    }],
                    marks: Vec::new(),
                };
                let page_size = (f64::from(size.0), f64::from(size.1));
                let mut view =
                    PageView::new(vec![page], page_size, (f64::from(width), f64::from(height)));
                view.zoom = f64::from(self.zoom());
                self.note = None;
                self.paged = Some(Paged {
                    book: None,
                    source: Source::Image(path.to_owned()),
                    page_size: size,
                    view,
                });
                self.message = None;
                self.sidebar.set_active(&self.vault.root, Some(path));
                self.vault.read_opened(&self.sidebar.expanded);
            }
            None => {
                self.say(format!("{} cannot be read as an image", path.display()));
            }
        }
    }

    /// The PDF or the image shown, if one is.
    #[must_use]
    pub fn shown_file(&self) -> Option<PathBuf> {
        self.paged.as_ref().and_then(|paged| match &paged.source {
            Source::Note => None,
            Source::Pdf(pdf) => Some(pdf.path.clone()),
            Source::Image(path) => Some(path.clone()),
        })
    }

    fn open_note(&mut self, path: &Path) {
        self.save();
        // The note's own pages follow it; a PDF's do not.
        let was_paged = self
            .paged
            .take()
            .is_some_and(|paged| matches!(paged.source, Source::Note));
        let opened = NotePane::open_as(path.to_owned(), self.profile.as_deref());
        match opened {
            Ok(mut pane) => {
                if let Some(left) = self.note.take() {
                    self.keep(left);
                }
                self.restore(&mut pane);
                if self.citations.is_some() {
                    pane.set_citations(self.citations);
                }
                pane.notes = self.note_names();
                self.note = Some(pane);
                self.fit_note();
                if was_paged {
                    self.show_pages();
                }
                self.message = None;
                self.sidebar.set_active(&self.vault.root, Some(path));
                self.vault.read_opened(&self.sidebar.expanded);
                self.refresh_problems();
            }
            Err(error) => {
                self.say(format!("{}: {error}", path.display()));
            }
        }
    }

    /// Keeps the editor of a note being left, so its undo history is there
    /// when it opens again; the oldest kept is let go past a few dozen.
    fn keep(&mut self, pane: NotePane) {
        self.kept.retain(|(path, ..)| *path != pane.path);
        if self.kept.len() >= KEPT_NOTES {
            self.kept.remove(0);
        }
        self.kept.push((pane.path, pane.editor, pane.scroll));
    }

    /// Gives a note opening the editor it was left with, its history and
    /// its cursor, when its file still holds what that editor held: a note
    /// changed elsewhere since starts afresh.
    fn restore(&mut self, pane: &mut NotePane) {
        let found = self.kept.iter().position(|(path, editor, _)| {
            *path == pane.path && editor.text() == pane.editor.text()
        });
        if let Some(n) = found {
            let (_, editor, scroll) = self.kept.remove(n);
            pane.editor = editor;
            pane.scroll = scroll;
            pane.relayout();
        }
    }

    /// Saves the open note if it has changes.
    pub fn save(&mut self) {
        if let Some(pane) = self.note.as_mut()
            && pane.is_dirty()
        {
            pane.save();
            self.refresh_problems();
        }
        self.tell_kept_outside();
    }

    /// Takes into the open note what changed on disk among `paths`, its own file or, when
    /// `profile_changed`, its profile; true when the note changed.
    fn take_in_note(&mut self, paths: &[PathBuf], profile_changed: bool) -> bool {
        let note_changed = self.note.as_mut().is_some_and(|pane| {
            // A figure the note draws may be one of the files changed.
            pane.kept.0.clear();
            if let Some(among) = pane.among.as_mut() {
                among.text.measure_images_again();
            }
            let was_changed = paths.contains(&pane.path) && pane.take_in_disk();
            if profile_changed {
                pane.restyle();
            }
            was_changed || profile_changed
        });
        self.tell_kept_outside();

        note_changed
    }

    /// Tells the writer where another editor's clashing version of the note was kept, once.
    fn tell_kept_outside(&mut self) {
        let kept = self.note.as_mut().and_then(|pane| pane.kept_outside.take());
        if let Some(kept) = kept {
            let place = kept
                .strip_prefix(&self.vault.root)
                .unwrap_or(&kept)
                .display()
                .to_string();
            self.say(format!(
                "changed elsewhere on the lines written here; the other version is in {place}"
            ));
        }
    }

    /// The name of the note the pages are read at: the note of the last
    /// heading to pass a reading line two fifths of the way down the
    /// window, so the name follows the reader through a document's pages.
    fn note_read(&self) -> Option<String> {
        self.paged
            .as_ref()
            .filter(|paged| matches!(paged.source, Source::Note))
            .and_then(|paged| paged.view.heading_reached(READING_LINE))
            .and_then(|written| written.note.file_stem())
            .map(|stem| stem.to_string_lossy().into_owned())
    }

    /// The window's title: the note's name and the vault's.
    #[must_use]
    pub fn title(&self) -> String {
        let vault = self.vault.name();
        let library = self.library.as_ref().filter(|view| view.is_shown);
        let reading = self.reading.as_ref().map(|reading| reading.title.clone());
        let shown = reading
            .or_else(|| self.note_read())
            .or_else(|| self.note.as_ref().map(NotePane::title))
            .or_else(|| {
                self.shown_file().and_then(|path| {
                    path.file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                })
            });
        // The library is named unless it is the vault.
        let shown = match library {
            Some(view) if view.library.root == self.vault.root => None,
            Some(_) => Some("Library".to_owned()),
            None => shown,
        };

        shown.map_or(vault.clone(), |name| format!("{name} — {vault}"))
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

    /// The window's width that fits the page shown, at the zoom, with a
    /// little room either side, and the sidebar beside it when
    /// `with_files`; the sidebar is shown or hidden to match.
    pub fn fitting_width(&mut self, with_files: bool) -> f32 {
        self.sidebar.is_hidden = !with_files;
        let page_width = match (&self.paged, &self.note) {
            (Some(paged), _) => paged.page_size.0,
            (None, Some(pane)) => pane.style.page.size.0,
            (None, None) => LETTER_WIDTH,
        };

        self.sidebar.width() + self.zoom() * page_width + 2.0 * PAGE_CUSHION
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
        let zoom = f64::from(self.zoom());
        if let Some(paged) = self.paged.as_mut() {
            let view = &mut paged.view;
            let middle = view.scroll + 0.5 * view.window.1 / view.zoom;
            view.zoom = zoom;
            view.scroll = (middle - 0.5 * view.window.1 / zoom).clamp(0.0, view.max_scroll());
        }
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

    /// Where the note's caret is in the window, its top left corner and its
    /// size, while the note has the keyboard: an input method puts what it
    /// offers beside it.
    #[must_use]
    pub fn caret_area(&self) -> Option<((f32, f32), (f32, f32))> {
        let is_typing = self.focus == Focus::Note
            && self.paged.is_none()
            && self.reading.is_none()
            && self.quick_open().is_none()
            && self.sidebar.renaming.is_none();
        let (left, top) = self.column_origin();
        let zoom = self.zoom();
        let caret = self.note.as_ref().filter(|_| is_typing).and_then(|pane| {
            let head = pane.editor.selection().main().head;
            pane.view.caret(head)
        });

        caret.map(|caret| {
            (
                (left + caret.x * zoom, top + caret.top * zoom),
                (1.0, caret.height * zoom),
            )
        })
    }

    /// What is drawn of the text being composed: set at the caret over the
    /// note, underlined, as macOS shows text not yet given.
    fn composing_items(&mut self) -> Vec<Item> {
        let size = self
            .note
            .as_ref()
            .map_or(ui::SIZE, |pane| pane.style.text.size * self.zoom());
        let area = self.caret_area().filter(|_| !self.composing.is_empty());
        let mut items = Vec::new();
        if let Some(((x, top), (_, height))) = area {
            let look = LabelLook {
                size,
                ..LabelLook::PLAIN
            };
            let width = self.ui.width(&self.composing, look);
            let baseline = ui::baseline_in(top, height, look);
            items.push(ui::fill((x, top), (width + 2.0, height), PAPER));
            items.extend(
                self.ui
                    .label(&self.composing, look, (x + 1.0, baseline), width + 2.0),
            );
            items.push(ui::fill(
                (x + 1.0, baseline + 0.2 * size),
                (width, 1.0),
                ui::TEXT,
            ));
        }

        items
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

    /// The title bar's button beside the sidebar's, to the note before
    /// the open one.
    #[must_use]
    pub fn previous_button(&self) -> Button {
        Button::in_bar(
            PREVIOUS_GLYPH,
            self.sidebar_button().origin.0 + Button::SIZE.0 + 6.0,
            0.0,
            TITLE,
        )
        .at_size(STEP_SIZE)
    }

    /// The title bar's button beside the previous note's, to the note after
    /// the open one.
    #[must_use]
    pub fn next_button(&self) -> Button {
        Button::in_bar(
            NEXT_GLYPH,
            self.previous_button().origin.0 + Button::SIZE.0,
            0.0,
            TITLE,
        )
        .at_size(STEP_SIZE)
    }

    /// Whether the buttons to the notes on either side show: while a note
    /// is open, in the editor or its pages, and not in the reader.
    fn shows_note_steps(&self) -> bool {
        self.note.is_some() && self.reading.is_none()
    }

    /// The status bar's button at its left, which shows the view the desk
    /// is in and switches between the note and its pages.
    #[must_use]
    pub fn view_button(&self) -> Button {
        let (left, _, _, _) = self.desk();
        let glyph = if self.reading.is_some() {
            READER_GLYPH
        } else if self.paged.is_some() {
            PAGES_GLYPH
        } else {
            EDITOR_GLYPH
        };

        Button::in_bar(glyph, left + 8.0, self.size.1 - STATUS, STATUS).in_color(MUTED)
    }

    /// The status bar's button beside the view's, which offers the profiles.
    #[must_use]
    pub fn profile_button(&self) -> Button {
        let view = self.view_button();

        Button::in_bar(
            PROFILE_GLYPH,
            view.origin.0 + Button::SIZE.0 + 4.0,
            self.size.1 - STATUS,
            STATUS,
        )
        .in_color(MUTED)
        .at_size(PROFILE_SIZE)
    }

    /// Opens the note `forward` of the open one, or the one before it, in
    /// the document's order, if there is one.
    pub fn step_note(&mut self, forward: bool) {
        let neighbor = self.note.as_ref().and_then(|pane| pane.neighbor(forward));
        if let Some(path) = neighbor {
            self.open(&path);
        }
    }

    /// The title bar's quiet button at its right, which closes what the
    /// desk shows.
    #[must_use]
    pub fn close_button(&self) -> Button {
        let (left, _, width, _) = self.desk();

        Button::in_bar("×", left + width - 10.0 - Button::SIZE.0, 0.0, TITLE).in_color(MUTED)
    }

    /// The title bar's button beside the close button, or in its place
    /// over an empty desk, which opens the appearance card.
    #[must_use]
    pub fn appearance_button(&self) -> Button {
        let (left, _, width, _) = self.desk();
        let right = if self.is_showing() {
            left + width - 10.0 - Button::SIZE.0 - 4.0
        } else {
            left + width - 10.0
        };

        Button::in_bar("◐", right - Button::SIZE.0, 0.0, TITLE).in_color(MUTED)
    }

    /// Opens the appearance card under its button, or closes it.
    pub fn toggle_appearance_card(&mut self) {
        self.appearance_card = if self.appearance_card.is_some() {
            None
        } else {
            let button = self.appearance_button();
            let corner = (
                button.origin.0 + Button::SIZE.0,
                button.origin.1 + Button::SIZE.1,
            );
            let stops = self.appearance.theme().stops.len();
            Some(crate::appearance::Card::under(corner, self.size, stops))
        };
    }

    /// Whether the desk shows anything: a note, the reader, or a PDF or an
    /// image.
    #[must_use]
    pub fn is_showing(&self) -> bool {
        self.note.is_some() || self.reading.is_some() || self.paged.is_some()
    }

    /// Closes whatever the desk shows, saving the note first and keeping
    /// its editor for when it opens again, and leaves the desk empty.
    pub fn close(&mut self) {
        self.save();
        if let Some(left) = self.note.take() {
            self.keep(left);
        }
        self.reading = None;
        self.paged = None;
        self.find = None;
        self.message = None;
        self.sidebar.active = None;
    }

    /// Tells the writer `message` in place of the note, and keeps it in the
    /// device's log for whoever looks into it later.
    pub fn say(&mut self, message: String) {
        if let Some(log) = &self.log {
            // A log that cannot be written must not stop the app.
            drop(beresta::log::append(log, &message, beresta::log::now()));
        }
        self.message = Some(message);
    }

    /// The button at `point`, if any.
    #[must_use]
    pub fn control_at(&self, (x, y): (f32, f32)) -> Option<Control> {
        let on_vault = !self.sidebar.is_hidden && Sidebar::vault_button().contains((x, y));
        let in_status = self.note.is_some();
        let on_view = in_status && self.view_button().contains((x, y));
        let has_profiles = self
            .note
            .as_ref()
            .is_some_and(|pane| !pane.profiles.is_empty());
        let on_profile = in_status && has_profiles && self.profile_button().contains((x, y));
        let steps = self.shows_note_steps();
        let on_previous = steps && self.previous_button().contains((x, y));
        let on_next = steps && self.next_button().contains((x, y));
        let (desk_left, _, desk_width, _) = self.desk();
        let is_lit = self.light.shown(Instant::now()).is_some();
        let on_light =
            y >= self.size.1 - STATUS && x >= desk_left + desk_width - LIGHT_SLOT && is_lit;
        let dot_right = desk_left + desk_width - if is_lit { LIGHT_SLOT } else { 0.0 };
        let on_problems = y >= self.size.1 - STATUS
            && !self.problems.0.is_empty()
            && x >= dot_right - LIGHT_SLOT
            && x < dot_right;
        let on_close = self.is_showing() && self.close_button().contains((x, y));
        let on_appearance = self.appearance_button().contains((x, y));
        if on_vault {
            Some(Control::Vault)
        } else if on_close {
            Some(Control::Close)
        } else if on_appearance {
            Some(Control::Appearance)
        } else if self.sidebar_button().contains((x, y)) {
            Some(Control::Sidebar)
        } else if on_previous {
            Some(Control::PreviousNote)
        } else if on_next {
            Some(Control::NextNote)
        } else if on_view {
            Some(Control::View)
        } else if on_profile {
            Some(Control::Profile)
        } else if on_light {
            Some(Control::Sync)
        } else if on_problems {
            Some(Control::Problems)
        } else {
            None
        }
    }

    /// Sets the open note, and every note opened after it, through the
    /// profile `name`, the pages and the reader laid out again through it.
    pub fn choose_profile(&mut self, name: String) {
        self.profile = Some(name);
        if let Some(pane) = self.note.as_mut() {
            pane.set_profile(self.profile.clone());
        }
        if self.desk_shows() == Desk::Pages {
            self.show_pages();
        }
        if self.reading.is_some() {
            self.refresh_reading();
        }
    }

    /// Prints citations by number while editing if they print by key, and
    /// by key if by number, in this note and every note opened after it.
    /// The pages keep the profile's style, as they print.
    pub fn toggle_citations(&mut self) {
        if let Some(pane) = self.note.as_mut() {
            let style = match pane.citation_style() {
                CitationStyle::Key => CitationStyle::Numbered,
                CitationStyle::Numbered => CitationStyle::Key,
            };
            self.citations = Some(style);
            pane.set_citations(self.citations);
        }
    }

    /// Shows the open note's pages in place of the note, or the note again.
    pub fn toggle_pages(&mut self) {
        let desk = if self.desk_shows() == Desk::Pages {
            Desk::Editor
        } else {
            Desk::Pages
        };
        self.show_desk(desk);
    }

    /// The first note of the document whose own folder is `folder`: a
    /// project's root, or a folder holding `+document.toml`; none for any
    /// other folder, or a document with no notes.
    fn first_note_of(&self, folder: &Path) -> Option<PathBuf> {
        let project = beresta::project::Document::open(folder, self.profile.as_deref()).ok();

        project
            .filter(|project| project.project.root.join(&project.base) == folder)
            .and_then(|project| {
                project
                    .notes
                    .first()
                    .map(|place| project.project.root.join(&place.relative))
            })
    }

    /// What the workspace shows, all at once.
    #[must_use]
    pub fn shown(&self) -> Shown {
        let citations = self.note.as_ref().map_or_else(
            || self.citations.unwrap_or_default(),
            NotePane::citation_style,
        );
        Shown {
            is_sidebar_shown: !self.sidebar.is_hidden,
            panel: self.panel_shows(),
            desk: self.desk_shows(),
            citations,
            is_spelling: self.spelling.is_on,
            profile: self.note.as_ref().and_then(|pane| {
                pane.profiles
                    .iter()
                    .position(|listed| listed.name == pane.profile)
            }),
            syncs: self.syncs,
            appearance: self.appearance.stop(),
            theme: self.appearance.theme,
        }
    }

    /// What the desk shows. A PDF or an image open on the desk is the file
    /// itself, which counts as the editor's place.
    #[must_use]
    pub fn desk_shows(&self) -> Desk {
        let is_paged = self
            .paged
            .as_ref()
            .is_some_and(|paged| matches!(paged.source, Source::Note));
        if self.is_library_shown() {
            Desk::Library
        } else if self.reading.is_some() {
            Desk::Reader
        } else if is_paged {
            Desk::Pages
        } else {
            Desk::Editor
        }
    }

    /// What the sidebar shows, whether or not it is hidden.
    #[must_use]
    pub fn panel_shows(&self) -> Panel {
        self.side.panel()
    }

    /// Shows the workspace as `view` says, whatever it showed before.
    pub fn show(&mut self, view: View) {
        match view {
            View::Desk(desk) => self.show_desk(desk),
            View::Panel(panel) => self.show_panel(panel),
            View::Citations(style) => {
                if self.shown().citations != style {
                    self.toggle_citations();
                }
            }
        }
    }

    /// Shows `desk` on the desk. Leaving the reader opens the note it was
    /// at; the pages need an open note.
    pub fn show_desk(&mut self, desk: Desk) {
        if desk != self.desk_shows() {
            if self.is_library_shown() {
                self.hide_library();
            }
            if self.reading.is_some() {
                self.leave_reading(None);
            }
            if self.desk_shows() == Desk::Pages {
                self.paged = None;
            }
            match desk {
                Desk::Pages if self.note.is_some() => self.show_pages(),
                Desk::Reader => self.toggle_reading(),
                Desk::Library => self.toggle_library(),
                // The note the reader left may have opened in its pages.
                Desk::Editor => self.paged = None,
                Desk::Pages => {}
            }
        }
    }

    /// Brings the heading written at `offset` in the open note into view, a
    /// fifth of the way down: in the note, and on its pages when they are
    /// shown.
    fn place_heading(&mut self, offset: usize) {
        let height = self.visible_height();
        let written = self.note.as_mut().map(|pane| {
            pane.place_at(offset, height);
            let root = pane
                .among
                .as_ref()
                .map(|among| among.document.project.root.clone());
            root.and_then(|root| pane.path.strip_prefix(root).ok().map(Path::to_path_buf))
        });
        let paged = self
            .paged
            .as_mut()
            .filter(|paged| matches!(paged.source, Source::Note));
        if let (Some(Some(note)), Some(paged)) = (written, paged) {
            let found = paged.view.pages.iter().enumerate().find_map(|(n, page)| {
                page.marks
                    .iter()
                    .find(|mark| mark.written.offset == offset && mark.written.note == note)
                    .map(|mark| (n, f64::from(mark.y)))
            });
            if let Some((n, y)) = found {
                paged.view.place(n, y);
            }
        }
    }

    /// Shows `panel` in the sidebar, showing the sidebar if it was hidden; a panel already
    /// showing keeps its state, and the search takes the keyboard.
    pub fn show_panel(&mut self, panel: Panel) {
        if self.side.panel() != panel {
            self.leave_panel();
            self.side = match panel {
                Panel::Files => Side::Files,
                Panel::Outline => Side::Outline(Outline::default()),
                Panel::Search => Side::Search(SearchPanel::default()),
                Panel::Problems => Side::Problems(ProblemsPanel::default()),
            };
        }
        if panel == Panel::Search {
            self.focus = Focus::Search;
        }
        if self.sidebar.is_hidden {
            self.toggle_sidebar();
        }
    }

    /// Shows `panel` in the sidebar, or the file tree when it shows already.
    pub fn toggle_panel(&mut self, panel: Panel) {
        let shown = if self.side.panel() == panel && !self.sidebar.is_hidden {
            Panel::Files
        } else {
            panel
        };
        self.show_panel(shown);
    }

    /// What the panel showing draws over the sidebar; nothing for the file tree, which the
    /// sidebar draws itself.
    fn panel_items(&mut self) -> Vec<Item> {
        let headings = match self.side {
            Side::Outline(_) => self.headings(),
            _ => Vec::new(),
        };
        let current = self
            .note
            .as_ref()
            .and_then(|pane| outline::current(&headings, pane.editor.selection().main().head));
        let mut items = Vec::new();
        match &self.side {
            Side::Search(panel) => {
                let below = (WIDTH - 1.0, self.size.1 - HEADER);
                items.push(ui::fill((0.0, HEADER), below, ui::CHROME));
                let is_focused = self.focus == Focus::Search;
                items.extend(panel.items(&mut self.ui, &self.vault.root, self.size.1, is_focused));
            }
            Side::Outline(panel) => {
                items.extend(panel.items(&mut self.ui, &headings, current, self.size.1));
            }
            Side::Problems(panel) => {
                let (problems, root) = &self.problems;
                items.extend(panel.items(&mut self.ui, problems, root, self.size.1));
            }
            Side::Files => {}
        }

        items
    }

    /// Lets the panel showing go, the file tree in its place, the keyboard leaving the search.
    fn leave_panel(&mut self) {
        if self.focus == Focus::Search {
            self.focus = Focus::Note;
        }
        self.side = Side::Files;
    }

    /// Lays out the open note's document as it prints, saving the note
    /// first, and shows its pages at the place of the note's cursor; a
    /// note in no project is its own document. One that cannot be laid out
    /// leaves a message.
    pub fn show_pages(&mut self) {
        self.save();
        let target = self.note.as_ref().map(|pane| {
            let project = pane.among.as_ref().map(|among| &among.document);
            let head = pane.editor.selection().main().head;
            let relative = project.and_then(|project| {
                pane.path
                    .strip_prefix(&project.project.root)
                    .ok()
                    .map(Path::to_path_buf)
            });
            let folder =
                project.map_or_else(|| pane.path.clone(), beresta::project::Document::target);
            (folder, relative, head)
        });
        let laid_out = target.as_ref().map(|(path, _, _)| {
            let profile = self.note.as_ref().and_then(NotePane::profile_in_force);
            beresta::build::lay_out(path, profile)
        });
        let (_, _, width, height) = self.desk();
        match laid_out {
            Some(Ok(laid_out)) => {
                let size = laid_out.style.page.size;
                let page_size = (f64::from(size.0), f64::from(size.1));
                let mut view = PageView::new(
                    laid_out.pages,
                    page_size,
                    (f64::from(width), f64::from(height)),
                );
                view.zoom = f64::from(self.zoom());
                let place = target.and_then(|(_, relative, head)| {
                    relative.and_then(|relative| view.place_of(&relative, head))
                });
                if let Some((n, y)) = place {
                    view.place(n, y);
                }
                self.paged = Some(Paged {
                    book: Some(laid_out.book),
                    source: Source::Note,
                    page_size: size,
                    view,
                });
            }
            // A file that is not a note, outside the document, has no
            // pages: said plainly, as no fault.
            Some(Err(beresta::build::BuildError::NotInDocument(path))) => {
                let name = path
                    .file_stem()
                    .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned());
                self.say(format!(
                    "{name} is outside the document, so it has no pages"
                ));
            }
            Some(Err(error)) => {
                self.say(format!("The pages cannot be laid out: {error}"));
            }
            None => {}
        }
    }

    /// Opens the devices card: every device that has written to the
    /// vault's projects, with its last edit. They are gathered beside the
    /// UI thread, and the card opens when they are in.
    pub fn show_devices(&mut self) {
        // What stands open closes at once; the card then opens unless
        // something else is opened while the devices are gathered.
        self.overlay = None;
        let vault = self.vault.root.clone();
        self.work.start(move || {
            let card = crate::devices::Devices::gather(&vault);
            crate::work::Done::Devices { vault, card }
        });
    }

    /// Has `waker` called, from another thread, each time work started
    /// beside the UI thread is done; the shell then takes it in.
    pub fn set_waker(&mut self, waker: crate::work::Waker) {
        self.work.set_waker(waker);
    }

    /// Takes in the work done beside the UI thread; true when what is drawn
    /// changed.
    pub fn take_in_work(&mut self) -> bool {
        let done = self.work.finished();

        self.take_in_done(done)
    }

    /// Waits for the work running beside the UI thread, and takes it in;
    /// true when what is drawn changed.
    pub fn wait_for_work(&mut self) -> bool {
        let done = self.work.wait();

        self.take_in_done(done)
    }

    /// Takes in what work came to that is still wanted: the problems the
    /// latest asking found, and a devices card for the vault still open
    /// with nothing else standing over it.
    fn take_in_done(&mut self, done: Vec<crate::work::Done>) -> bool {
        let mut is_changed = false;
        for piece in done {
            match piece {
                crate::work::Done::Problems { asked, found } if asked == self.problems_asked => {
                    self.problems = found;
                    is_changed = true;
                }
                crate::work::Done::Devices { vault, card }
                    if vault == self.vault.root && self.overlay.is_none() =>
                {
                    self.overlay = Some(Overlay::Devices(card));
                    is_changed = true;
                }
                crate::work::Done::Problems { .. } | crate::work::Done::Devices { .. } => {}
            }
        }

        is_changed
    }

    /// Opens the menu of the open note's profiles, as a click on the
    /// profile's name in the status bar opens it.
    pub fn show_profiles(&mut self) {
        let (left, top) = self.profile_button().origin;
        self.offer_profiles((left, top + 0.5 * Button::SIZE.1));
    }

    /// Opens the quick open panel over the vault's notes.
    pub fn show_quick_open(&mut self) {
        self.overlay = Some(Overlay::QuickOpen(QuickOpen::new(&self.vault)));
    }

    /// Opens the note chosen in place `n` of the quick open panel, and
    /// closes it.
    pub fn choose_quick_open(&mut self, n: usize) {
        let chosen = self.take_quick_open().and_then(|panel| panel.choice(n));
        if let Some(path) = chosen {
            self.open_to_read(&path);
        }
    }

    /// A press at `point`; `extend` when Shift is held. True when anything
    /// changed. With the quick open panel up, a press on a note opens it
    /// and one beside the panel closes it.
    pub fn press(&mut self, point: (f32, f32), extend: bool) -> bool {
        self.press_at(point, extend, Instant::now())
    }

    /// A press on the sidebar's tree at `point`, at the time `now`: a file
    /// opens and a folder opens or closes, and a double click, `is_double`,
    /// on a document's own folder shows its pages, the folder left open as
    /// the first click opened it.
    fn press_tree(&mut self, point: (f32, f32), is_double: bool, now: Instant) {
        let first_note = self
            .sidebar
            .folder_at(&self.vault, point.1)
            .filter(|_| is_double)
            .and_then(|folder| self.first_note_of(&folder).map(|note| (folder, note)));
        let pressed = self
            .sidebar
            .row_at(&self.vault, point.1)
            .map(|row| (row.node.path.clone(), point, row.node.is_dir));
        self.tree_pressed = pressed;
        let file = self.sidebar.click(&self.vault, point.1);
        if let Some((folder, _)) = &first_note {
            self.sidebar.expanded.insert(folder.clone());
        }
        self.vault.read_opened(&self.sidebar.expanded);
        self.clicks = first_note.is_none().then_some(Clicks {
            time: now,
            point,
            count: 1,
            offset: 0,
        });
        if let Some(path) = file {
            self.open_to_read(&path);
        } else if let Some((_, note)) = first_note {
            self.open(&note);
            if self.desk_shows() != Desk::Pages {
                self.show_desk(Desk::Pages);
            }
        }
    }

    /// A press at `point` at the time `now`, which tells a double click
    /// from two clicks.
    pub fn press_at(&mut self, point: (f32, f32), extend: bool, now: Instant) -> bool {
        // The menus drawn in the window take every press while they are open.
        let pressed = self.menus_mut().map(|menus| menus.press(point));

        match pressed {
            Some(pressed) => {
                self.take_menus_pressed(pressed);
                true
            }
            None => self.press_beneath_menus(point, extend, now),
        }
    }

    /// The menus drawn in the window, while they are open.
    pub fn menus_mut(&mut self) -> Option<&mut crate::drawn_menus::DrawnMenus> {
        match &mut self.overlay {
            Some(Overlay::Menus(menus)) => Some(menus),
            _ => None,
        }
    }

    /// Closes the menus drawn in the window or keeps them open, as a press
    /// or a key on them came to, a choice going to the shell to make.
    pub fn take_menus_pressed(&mut self, pressed: crate::drawn_menus::Pressed) {
        use crate::drawn_menus::Pressed;
        match pressed {
            Pressed::Chose(choice) => {
                self.overlay = None;
                self.effects.push(Effect::Choose(choice));
            }
            Pressed::Closed => self.overlay = None,
            Pressed::Kept => {}
        }
    }

    /// What fills in the menus' lists: the profiles, the themes, and the
    /// theme's stops, with what is shown for the marks.
    fn menu_lists(&self) -> crate::drawn_menus::Lists {
        let profiles = self.note.as_ref().map_or_else(Vec::new, |pane| {
            pane.profiles
                .iter()
                .map(|listed| (listed.collection.title().to_owned(), listed.title.clone()))
                .collect()
        });
        let appearance = &self.appearance;

        crate::drawn_menus::Lists {
            shown: self.shown(),
            profiles,
            stops: appearance
                .theme()
                .stops
                .iter()
                .map(|stop| stop.name.clone())
                .collect(),
            themes: appearance
                .themes
                .iter()
                .map(|theme| (theme.source.heading().to_owned(), theme.name.clone()))
                .collect(),
        }
    }

    /// Opens the menus drawn in the window below the sidebar's ⋯, or at the
    /// desk's corner while the sidebar is hidden, or closes them.
    pub fn toggle_menus(&mut self) {
        let is_open = self.menus_mut().is_some();
        let button = crate::sidebar::Sidebar::vault_button();
        let point = if self.sidebar.is_hidden {
            (self.desk().0 + 8.0, TITLE)
        } else {
            (button.origin.0, button.origin.1 + crate::ui::Button::SIZE.1)
        };
        self.overlay = (!is_open).then(|| {
            Overlay::Menus(crate::drawn_menus::DrawnMenus::open(
                self.menu_lists(),
                point,
                self.size,
            ))
        });
    }

    /// A press beneath the menus drawn in the window, which are closed.
    fn press_beneath_menus(&mut self, point: (f32, f32), extend: bool, now: Instant) -> bool {
        // The appearance card takes a press on it; one beside it closes it,
        // and goes on to what is beneath, unless it is on the card's button.
        let card_hit = self.appearance_card.map(|card| card.hit(point));
        let is_on_card = match card_hit {
            Some(crate::appearance::Hit::Stop(n)) => {
                self.appearance.rest_on(n);
                true
            }
            Some(crate::appearance::Hit::Slide(place)) => {
                self.appearance.set_place(place);
                self.appearance.is_sliding = true;
                true
            }
            Some(crate::appearance::Hit::Theme) => {
                self.appearance.next_theme();
                if let Some(card) = self.appearance_card.as_mut() {
                    card.stops = self.appearance.theme().stops.len();
                }
                true
            }
            Some(crate::appearance::Hit::Card) => true,
            Some(crate::appearance::Hit::Outside) => {
                self.appearance_card = None;
                self.control_at(point) == Some(Control::Appearance)
            }
            None => false,
        };

        is_on_card || self.press_beside_card(point, extend, now)
    }

    /// A press that the appearance card does not take.
    fn press_beside_card(&mut self, point: (f32, f32), extend: bool, now: Instant) -> bool {
        // An open context menu takes the press, doing what was chosen or
        // only closing; a name being written is kept by a press on its row
        // and taken by any other.
        let menu = self.take_context_menu();
        let chosen = menu.as_ref().and_then(|menu| menu.offer_at(point).cloned());
        if let Some(offer) = chosen {
            self.take_offer(offer);
        }
        let is_on_renaming = self.sidebar.renaming.as_ref().is_some_and(|renaming| {
            self.target_at(point) == Target::Tree
                && self
                    .sidebar
                    .row_at(&self.vault, point.1)
                    .is_some_and(|row| row.node.path == renaming.path)
        });
        if !is_on_renaming && menu.is_none() {
            self.commit_rename();
        }
        // The devices card takes every press: one beside it closes it.
        let is_on_devices = self.devices().map(|card| card.contains(point, self.size));
        if is_on_devices == Some(false) {
            self.overlay = None;
        }
        // The export card takes every press too: a choice, its buttons, or
        // one beside it, which closes it.
        let export_hit = self
            .export_card()
            .map(|_| crate::export::Card::hit(point, self.size));
        match export_hit {
            Some(crate::export::Hit::Scope(scope)) => {
                if let Some(Overlay::Export(card)) = self.overlay.as_mut() {
                    card.scope = scope;
                }
            }
            Some(crate::export::Hit::Export) => self.export_chosen(),
            Some(crate::export::Hit::Cancel | crate::export::Hit::Outside) => self.overlay = None,
            Some(crate::export::Hit::Card) | None => {}
        }
        let is_on_settings = self.settings_card().is_some();
        if is_on_settings {
            self.press_settings(point);
        }
        let is_taken = menu.is_some()
            || is_on_renaming
            || is_on_devices.is_some()
            || export_hit.is_some()
            || is_on_settings;
        let panel = self.quick_open().map(|panel| panel.hit(point, self.size));
        match panel {
            Some(quick_open::Hit::Row(n)) => self.choose_quick_open(n),
            Some(quick_open::Hit::Outside) => self.overlay = None,
            Some(quick_open::Hit::Panel) | None => {}
        }

        is_taken || panel.is_some() || self.press_beneath(point, extend, now)
    }

    /// A right press at `point`: on the file tree it opens the file menu
    /// for the row there, or for the vault on no row; on the note, a
    /// citation shows its works as the bibliography file writes them. True
    /// when what is drawn changed.
    pub fn press_secondary(&mut self, point: (f32, f32)) -> bool {
        let offers = match self.target_at(point) {
            Target::Library(spot) => Some(self.library_offers(spot)),
            _ => None,
        };
        let changed = if let Some(offers) = offers {
            let entries = offers
                .into_iter()
                .map(|(text, offer)| (text, offer.map(Offer::Library)))
                .collect::<Vec<_>>();
            self.overlay = (!entries.is_empty())
                .then(|| Overlay::ContextMenu(ContextMenu::new(entries, point, self.size)));
            self.context_menu().is_some()
        } else {
            self.press_secondary_beneath(point)
        };

        changed
    }

    /// A right press at `point` on what lies under the library: the file
    /// tree, or the note.
    fn press_secondary_beneath(&mut self, point: (f32, f32)) -> bool {
        let on_tree = self.target_at(point) == Target::Tree;
        let path = on_tree.then(|| {
            self.sidebar
                .row_at(&self.vault, point.1)
                .map_or_else(|| self.vault.root.clone(), |row| row.node.path.clone())
        });
        self.commit_rename();
        let misspelled = self.misspelled_at(point);
        match (path, misspelled) {
            (Some(path), _) => {
                self.overlay = Some(Overlay::ContextMenu(ContextMenu::of_file(
                    &path, point, self.size,
                )));
                true
            }
            (None, Some(word)) => {
                let spelled = self.note.as_ref().map_or_else(String::new, |pane| {
                    pane.editor.text()[word.clone()].to_owned()
                });
                let sources = self.spelling_sources();
                let suggestions = self.spelling.suggestions(&spelled, &sources);
                self.overlay = Some(Overlay::ContextMenu(ContextMenu::of_misspelling(
                    word,
                    &spelled,
                    suggestions,
                    &self.spelling.places(&sources),
                    point,
                    self.size,
                )));
                true
            }
            (None, None) => self.show_aside(point, true),
        }
    }

    /// Does what the chrome's button `control`, pressed at `point`, does.
    fn press_control(&mut self, control: Control, point: (f32, f32)) {
        match control {
            Control::Vault if self.draws_menus => self.toggle_menus(),
            Control::Vault => self.effects.push(Effect::ChooseVault),
            Control::Sidebar => self.toggle_sidebar(),
            Control::View if self.reading.is_some() => self.toggle_reading(),
            Control::View => self.toggle_pages(),
            Control::PreviousNote => self.step_note(false),
            Control::NextNote => self.step_note(true),
            Control::Profile => self.offer_profiles(point),
            Control::Sync => {}
            Control::Problems => self.toggle_panel(Panel::Problems),
            Control::Close => self.close(),
            Control::Appearance => self.toggle_appearance_card(),
        }
    }

    /// Opens the menu of the open note's project's profiles, upward from
    /// `point` in the status bar.
    fn offer_profiles(&mut self, point: (f32, f32)) {
        self.overlay = self.note.as_ref().map(|pane| {
            let mut menu =
                ContextMenu::of_profiles(&pane.profiles, &pane.profile, point, self.size);
            menu.origin.1 = (point.1 - STATUS - menu.size().1).max(0.0);
            Overlay::ContextMenu(menu)
        });
    }

    /// Does what an item of the context menu offers.
    pub fn take_offer(&mut self, offer: Offer) {
        match offer {
            Offer::File(action, path) => self.act(action, &path),
            Offer::Respell { word, to } => {
                let height = self.visible_height();
                if let Some(pane) = self.note.as_mut() {
                    pane.editor.replace(word.start, word.end, &to);
                    pane.relayout();
                    pane.reveal_cursor(height);
                }
            }
            Offer::Learn(word, place) => {
                let sources = self.spelling_sources();
                self.spelling.learn(&word, place, &sources);
            }
            Offer::Profile(name) => self.choose_profile(name),
            Offer::Ignore(word) => self.spelling.ignore(&word),
            Offer::Library(offer) => self.take_library_offer(&offer),
        }
    }

    /// The words of the open note marked as misspelled: none in a plain
    /// file, and none while the note is read or paged; the word the cursor
    /// is in is left unmarked while it is being written.
    pub fn misspellings(&mut self) -> Vec<Range<usize>> {
        let is_shown = self.reading.is_none() && self.paged.is_none();
        let sources = self.spelling_sources();
        let spelling = &mut self.spelling;
        self.note
            .as_ref()
            .filter(|pane| is_shown && pane.language.is_none())
            .map_or_else(Vec::new, |pane| {
                let head = pane.editor.selection().main().head;
                let has_cursor = pane.editor.has_cursor();
                spelling
                    .misspelled(&pane.editor, &sources)
                    .into_iter()
                    .filter(|word| !(has_cursor && word.start <= head && head <= word.end))
                    .collect()
            })
    }

    /// The files the open note is spelled against: its project's words,
    /// when it is in a project, and the references its profile names.
    fn spelling_sources(&self) -> Sources {
        let project = self.note.as_ref().and_then(|pane| pane.among.as_ref());
        let root = project
            .map(|among| &among.document.project.root)
            .filter(|root| root.join(PROJECT_DIRECTORY).is_dir());

        Sources {
            project_lexicon: root.map(|root| root.join(PROJECT_DIRECTORY).join(LEXICON_DIRECTORY)),
            references: project
                .and_then(|among| among.document.bibliography.as_ref())
                .map(|bibliography| bibliography.path.clone()),
        }
    }

    /// The misspelled word at `point` of the note, if one is there.
    fn misspelled_at(&mut self, point: (f32, f32)) -> Option<Range<usize>> {
        let on_note = self.region_at(point) == Region::Desk;
        let column = self.in_column(point);
        let offset = self
            .note
            .as_ref()
            .filter(|_| on_note)
            .and_then(|pane| pane.view.under(column.0, column.1));
        offset.and_then(|offset| {
            self.misspellings()
                .into_iter()
                .find(|word| word.start <= offset && offset <= word.end)
        })
    }

    /// Does `action` to `path`: a new note or folder goes in it, when it is
    /// a folder, or beside it. The vault itself is neither renamed nor
    /// trashed.
    pub fn act(&mut self, action: FileAction, path: &Path) {
        let is_root = path == self.vault.root;
        let folder = if path.is_dir() {
            path.to_owned()
        } else {
            path.parent()
                .map_or_else(|| self.vault.root.clone(), Path::to_owned)
        };
        match action {
            FileAction::NewNote => self.make_new(&folder, false),
            FileAction::NewFolder => self.make_new(&folder, true),
            FileAction::Rename if !is_root => self.start_rename(path),
            FileAction::Trash if !is_root => self.trash(path),
            FileAction::Reveal => self.effects.push(Effect::Reveal(path.to_owned())),
            FileAction::Export if !path.is_dir() => self.show_export(Some(path)),
            FileAction::Rename | FileAction::Trash | FileAction::Export => {}
        }
    }

    /// Makes a new note, or folder, beside the open note, or at the top of
    /// the vault, and starts naming it.
    pub fn make_new_here(&mut self, is_folder: bool) {
        let folder = self
            .note_path()
            .and_then(|path| path.parent().map(Path::to_owned))
            .unwrap_or_else(|| self.vault.root.clone());
        self.make_new(&folder, is_folder);
    }

    /// Takes in `source`, a file or folder let go on the window from
    /// another program: copied beside the open note, or to the top of the
    /// vault, unnumbered, and shown in the file tree, opened if the app
    /// shows its kind: a note, a PDF, an image. One
    /// already in the vault is only shown, or opened.
    pub fn let_in(&mut self, source: &Path) {
        let folder = self
            .note_path()
            .and_then(|path| path.parent().map(Path::to_owned))
            .unwrap_or_else(|| self.vault.root.clone());
        let taken = if source.starts_with(&self.vault.root) {
            Ok(source.to_owned())
        } else {
            files::copy_in(source, &folder)
        };
        match taken {
            Ok(path) => {
                self.reread_vault();
                if is_shown(&path) {
                    self.open(&path);
                }
                self.show_in_tree(&path);
            }
            Err(message) => self.say(message),
        }
    }

    /// Starts renaming the open note.
    pub fn rename_open(&mut self) {
        if let Some(path) = self.note_path() {
            self.start_rename(&path);
        }
    }

    /// Makes a new untitled note, or folder, in `folder`, a note opened,
    /// and starts naming it.
    fn make_new(&mut self, folder: &Path, is_folder: bool) {
        self.commit_rename();
        let path = files::untitled(folder, is_folder);
        match files::make(&path, is_folder) {
            Ok(()) => {
                self.reread_vault();
                if !is_folder {
                    self.open(&path);
                }
                self.start_rename(&path);
            }
            Err(message) => self.say(message),
        }
    }

    /// Starts writing a new name for `path` in its row, the file tree shown
    /// and the folders down to it opened.
    fn start_rename(&mut self, path: &Path) {
        self.leave_panel();
        self.reading = None;
        self.show_in_tree(path);
        self.sidebar.renaming = Some(Renaming::of(path));
    }

    /// Shows the file tree with the folders down to `path` opened.
    fn show_in_tree(&mut self, path: &Path) {
        self.sidebar.is_hidden = false;
        let folders = path.ancestors().skip(1).take_while(|folder| {
            folder.starts_with(&self.vault.root) && *folder != self.vault.root
        });
        self.sidebar.expanded.extend(folders.map(Path::to_owned));
        self.vault.read_opened(&self.sidebar.expanded);
    }

    /// Changes the name being written by `change`.
    pub fn edit_rename(&mut self, change: &FieldChange) {
        if let Some(renaming) = self.sidebar.renaming.as_mut() {
            change.apply(&mut renaming.field);
        }
    }

    /// Stops writing a name, the file keeping the one it has.
    pub fn cancel_rename(&mut self) {
        self.sidebar.renaming = None;
    }

    /// Gives the file being renamed the name written, unless another file
    /// has it; the open note follows its file, or the folder holding it.
    pub fn commit_rename(&mut self) {
        if let Some(renaming) = self.sidebar.renaming.take() {
            let from = renaming.path.clone();
            let renamed = renaming.target().and_then(|to| {
                if to == from {
                    Ok(None)
                } else {
                    self.save();
                    self.arrange_rename(&from, &to).map(|()| Some(to))
                }
            });
            match renamed {
                Ok(Some(to)) => self.follow_move(&from, &to),
                Ok(None) => {}
                Err(message) => self.say(message),
            }
        }
    }

    /// Renames `from` to `to` through the engine, which mends the links to
    /// it in its project's notes, or the vault's outside a project.
    fn arrange_rename(&self, from: &Path, to: &Path) -> Result<(), String> {
        use beresta::ops::arrange::{self, ArrangeError};
        let links_root =
            beresta::project::find_root(from).unwrap_or_else(|_| self.vault.root.clone());
        let name = to
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let renamed = arrange::rename(from, &name, &links_root).map_err(|error| match error {
            ArrangeError::Taken(_) => format!("Rename failed: “{name}” is already there"),
            other => format!("Rename failed: {other}"),
        });

        renamed.map(drop)
    }

    /// The vault after `from` moved to `to`: the folders open and the open
    /// note follow it, the note keeping its cursor and its place.
    fn follow_move(&mut self, from: &Path, to: &Path) {
        self.reread_vault();
        self.sidebar.expanded = self
            .sidebar
            .expanded
            .iter()
            .map(|folder| files::moved(folder, from, to).unwrap_or_else(|| folder.clone()))
            .collect();
        let moved = self
            .note_path()
            .and_then(|path| files::moved(&path, from, to));
        if let Some(path) = moved {
            let height = self.visible_height();
            let (head, scroll) = self.note.as_ref().map_or((0, 0.0), |pane| {
                (pane.editor.selection().main().head, pane.scroll)
            });
            self.open_note(&path);
            if let Some(pane) = self.note.as_mut() {
                pane.go_to(head, height);
                pane.scroll_to(scroll, height);
            }
        }
    }

    /// The vault after a sync moved projects, each from where it was to
    /// where it is now, following a move made on another device: the open
    /// note follows as it does a move made here. Its file is already at the
    /// new place, so the note is pointed there first, and saved there,
    /// never at the old.
    pub fn follow_moves(&mut self, moved: &[(PathBuf, PathBuf)]) {
        for (from, to) in moved {
            if let Some(pane) = self.note.as_mut()
                && let Some(path) = files::moved(&pane.path, from, to)
            {
                let old = std::mem::replace(&mut pane.path, path);
                self.save();
                if let Some(pane) = self.note.as_mut() {
                    pane.path = old;
                }
            }
            self.follow_move(from, to);
        }
    }

    /// Moves `path` to the Trash, closing the open note when it goes with
    /// it.
    fn trash(&mut self, path: &Path) {
        self.save();
        let links_root =
            beresta::project::find_root(path).unwrap_or_else(|_| self.vault.root.clone());
        match files::trash(path, &links_root) {
            Ok(change) => {
                if self.note_path().is_some_and(|open| open.starts_with(path)) {
                    self.note = None;
                    self.reading = None;
                    self.find = None;
                    self.sidebar.active = None;
                }
                if self
                    .shown_file()
                    .is_some_and(|shown| shown.starts_with(path))
                {
                    self.paged = None;
                }
                // The names after it are renumbered, the open note among them.
                self.follow_change(&change);
            }
            Err(message) => self.say(message),
        }
    }

    /// Reads the vault's files again, and gives the open note their names.
    fn reread_vault(&mut self) {
        self.vault = Vault::read_with(&self.vault.root, &self.sidebar.expanded);
        let names = self.note_names();
        if let Some(pane) = self.note.as_mut() {
            pane.notes = names;
        }
    }

    /// Follows the link, wikilink, or citation at `point` of the note: a
    /// wikilink opens its note; a reference to a figure or an equation
    /// goes to it, in its own note; a citation opens its work's PDF from
    /// the library, or else its address; a link opens its address, or the
    /// file it names beside the note. False when nothing there leads
    /// anywhere, and the press goes on as a press.
    pub fn follow(&mut self, point: (f32, f32)) -> bool {
        let column = self.in_column(point);
        // The note is hidden under the pages, so nothing of it is followed.
        let found = self
            .note
            .as_ref()
            .filter(|_| self.paged.is_none())
            .and_then(|pane| pane.destination_at(column));
        if let Some(destination) = &found {
            match destination {
                Destination::Note(name) => self.follow_wikilink(name),
                Destination::Key(key) => self.follow_key(key),
                Destination::Address(address) => self.follow_address(address),
            }
        }

        found.is_some()
    }

    fn follow_wikilink(&mut self, name: &str) {
        let notes: Vec<PathBuf> = self
            .vault
            .notes()
            .into_iter()
            .map(|note| note.path.clone())
            .collect();
        let from = self.note_path();
        // Paths in links start at the project's root, as beresta check reads
        // them, or the vault's outside a project.
        let root = from
            .as_deref()
            .and_then(|from| beresta::project::find_root(from).ok())
            .unwrap_or_else(|| self.vault.root.clone());
        let found = beresta::project::links::resolve(&root, &notes, name, from.as_deref());
        match found {
            Some(path) => self.open_note(&path),
            None => self.say(format!("No note {name} in the vault")),
        }
    }

    fn follow_key(&mut self, key: &str) {
        let height = self.visible_height();
        let place = self
            .note
            .as_ref()
            .and_then(|pane| pane.reference_place(key));
        let library = self.library_root();
        let work = self
            .note
            .as_ref()
            .and_then(|pane| pane.work(key, library.as_deref()));
        match (place, work) {
            (Some((path, offset)), _) => {
                if self.note_path().as_deref() != Some(path.as_path()) {
                    self.open_note(&path);
                }
                if let Some(pane) = self.note.as_mut() {
                    pane.go_to(offset, height);
                }
            }
            (None, Some(Opened::File(paper))) => self.open_pdf(&paper),
            (None, Some(Opened::Address(address))) => self.effects.push(Effect::Open(address)),
            (None, None) => {
                self.say(format!("Nothing to open for {key}"));
            }
        }
    }

    /// Follows the link on the pages under `point`: a reference goes to
    /// what it names on the pages, a citation opens its work, a wikilink
    /// its note, and a link its address. False when no link is there.
    fn follow_on_pages(&mut self, point: (f32, f32)) -> bool {
        let (left, top, _, _) = self.desk();
        let leads = self
            .paged
            .as_ref()
            .filter(|paged| matches!(paged.source, Source::Note))
            .and_then(|paged| {
                paged
                    .view
                    .link_at((f64::from(point.0 - left), f64::from(point.1 - top)))
            });
        if let Some(leads) = &leads {
            match leads.as_ref() {
                Leads::Address(address) => self.follow_address(address),
                Leads::Note(name) => self.follow_wikilink(name),
                Leads::Key(key) => self.follow_key_on_pages(key),
            }
        }

        leads.is_some()
    }

    /// Shows on the pages the equation, figure, or table `key` names, or,
    /// when it names a work, opens it as [`Workspace::follow`] does.
    fn follow_key_on_pages(&mut self, key: &str) {
        let place = self
            .note
            .as_ref()
            .and_then(|pane| pane.reference_place(key));
        match place {
            Some((path, offset)) => {
                let on_pages = |workspace: &Self| {
                    let root = workspace.note.as_ref().and_then(|pane| {
                        pane.among
                            .as_ref()
                            .map(|among| among.document.project.root.clone())
                    });
                    let relative =
                        root.and_then(|root| path.strip_prefix(&root).ok().map(Path::to_path_buf));
                    workspace
                        .paged
                        .as_ref()
                        .zip(relative)
                        .and_then(|(paged, relative)| paged.view.place_of(&relative, offset))
                };
                // A place in another document is shown on that one's pages.
                if on_pages(self).is_none() {
                    self.open_note(&path);
                }
                let found = on_pages(self);
                if let Some(((n, y), paged)) = found.zip(self.paged.as_mut()) {
                    paged.view.place(n, y);
                }
            }
            None => self.follow_key(key),
        }
    }

    fn follow_address(&mut self, address: &str) {
        let is_web = address.contains("://") || address.starts_with("mailto:");
        let beside = self
            .note_path()
            .and_then(|note| note.parent().map(|folder| folder.join(address)))
            .filter(|path| path.exists());
        match (is_web, beside) {
            (true, _) => self.effects.push(Effect::Open(address.to_owned())),
            (false, Some(path)) => self.open(&path),
            (false, None) => self.say(format!("No file {address} beside the note")),
        }
    }

    /// What a press at `point` lands on.
    fn target_at(&self, point: (f32, f32)) -> Target {
        let region = self.region_at(point);
        let (left, top, width, _) = self.desk();
        let on_find_bar = self.find.is_some()
            && self.note.is_some()
            && FindBar::contains(FindBar::origin(left + width, top), point);
        let search = self.search().filter(|_| region == Region::Sidebar);
        let in_results = search.is_some() && point.1 >= SearchPanel::results_top();
        let in_field = search.is_some() && point.1 >= HEADER && !in_results;
        let outline = self
            .outline()
            .filter(|_| region == Region::Sidebar && point.1 >= HEADER);
        let problems = self
            .problems_panel()
            .filter(|_| region == Region::Sidebar && point.1 >= HEADER);

        let in_library = self.is_library_shown()
            && (region == Region::Desk || (region == Region::Sidebar && point.1 >= HEADER));

        match (region, self.control_at(point)) {
            (_, Some(control)) => Target::Control(control),
            _ if in_library => Target::Library(
                self.library
                    .as_ref()
                    .and_then(|view| view.spot_at(point, self.desk())),
            ),
            _ if on_find_bar => Target::FindBar,
            _ if outline.is_some() => outline
                .and_then(|panel| panel.list.row_at(point.1, self.headings().len()))
                .map_or(Target::OutlineSpace, Target::OutlineRow),
            _ if problems.is_some() => problems
                .and_then(|panel| panel.list.row_at(point.1, self.problems.0.len()))
                .map_or(Target::ProblemSpace, Target::ProblemRow),
            _ if in_field => Target::SearchField,
            _ if in_results => search
                .and_then(|panel| panel.hit_at(point.1))
                .cloned()
                .map_or(Target::SearchSpace, Target::SearchHit),
            (Region::Sidebar, None) => Target::Tree,
            (Region::Desk, None) => Target::Note,
            (Region::Title | Region::Status, None) => Target::Nothing,
        }
    }

    fn press_beneath(&mut self, point: (f32, f32), extend: bool, now: Instant) -> bool {
        if let Some(pane) = self.note.as_mut() {
            pane.completing = None;
        }
        self.pressed = Some(self.region_at(point));
        self.is_dragging = false;
        self.is_pressing_note = false;
        let column = self.in_column(point);
        let in_margin = self
            .note
            .as_ref()
            .is_some_and(|pane| column.0 < 0.0 || column.0 > pane.measure());
        let follows = self.clicks.filter(|clicks| {
            now.saturating_duration_since(clicks.time) < crate::timing::CLICK_INTERVAL
                && (clicks.point.0 - point.0).hypot(clicks.point.1 - point.1) < CLICK_DISTANCE
        });

        match self.target_at(point) {
            Target::Control(control) => {
                self.press_control(control, point);
                true
            }
            Target::FindBar => {
                self.focus = Focus::Find;
                true
            }
            Target::SearchField | Target::SearchSpace => {
                self.focus = Focus::Search;
                true
            }
            Target::SearchHit(hit) => {
                self.open_hit(&hit);
                true
            }
            Target::OutlineRow(n) => {
                let heading = self.headings().get(n).map(|heading| heading.offset);
                if let Some(offset) = heading {
                    self.focus = Focus::Note;
                    self.place_heading(offset);
                }
                true
            }
            Target::OutlineSpace | Target::ProblemSpace => true,
            Target::ProblemRow(n) => {
                self.go_to_problem(n);
                true
            }
            Target::Library(spot) => {
                self.press_library(spot);
                true
            }
            Target::Tree => {
                self.press_tree(point, follows.is_some(), now);
                true
            }
            Target::Note if self.reading.is_some() => {
                self.press_reading(point, follows.is_some(), now);
                true
            }
            // The pages are for reading: a press there, or a touch, follows
            // a link under it and otherwise leaves them as they are.
            Target::Note if self.desk_shows() == Desk::Pages => self.follow_on_pages(point),
            Target::Note if in_margin => {
                self.focus = Focus::Note;
                self.clicks = None;
                self.pressed = None;
                self.paged.is_none()
                    && self.note.as_mut().is_some_and(|pane| {
                        pane.put_cursor_away();
                        true
                    })
            }
            Target::Note => {
                self.focus = Focus::Note;
                let count = follows.map_or(1, |clicks| (clicks.count % 3) + 1);
                let first = follows.filter(|_| count > 1).map(|clicks| clicks.offset);
                let pressed = self
                    .note
                    .as_mut()
                    .filter(|_| self.paged.is_none())
                    .map(|pane| pane.press(column.0, column.1, extend, count, first));
                self.clicks = pressed.map(|offset| Clicks {
                    time: now,
                    point,
                    count,
                    offset,
                });
                self.is_pressing_note = pressed.is_some();
                pressed.is_some()
            }
            Target::Nothing => false,
        }
    }

    /// Opens the find bar, or gives it the keyboard, its query the
    /// selection when that is a few words on one line.
    pub fn show_find(&mut self) {
        let selected = self.note.as_ref().map(|pane| {
            let range = pane.editor.selection().main();
            pane.editor.text()[range.from()..range.to()].to_owned()
        });
        let seed = selected.filter(|text| !text.is_empty() && !text.contains('\n'));
        let bar = self.find.get_or_insert_with(FindBar::default);
        if let Some(seed) = seed {
            bar.query = seed;
        }
        self.focus = Focus::Find;
    }

    /// Closes the find bar.
    pub fn close_find(&mut self) {
        self.find = None;
        self.focus = Focus::Note;
    }

    /// Changes the find bar's query by `change`, selecting the match it
    /// now begins.
    pub fn edit_find(&mut self, change: &FieldChange) {
        if let Some(bar) = self.find.as_mut() {
            change.apply(&mut bar.query);
        }
        self.select_match(true, true);
    }

    /// Selects the next match, or the one before when not `forward`.
    pub fn step_find(&mut self, forward: bool) {
        self.select_match(forward, false);
    }

    fn select_match(&mut self, forward: bool, is_typing: bool) {
        let height = self.visible_height();
        if let (Some(bar), Some(pane)) = (self.find.as_ref(), self.note.as_mut()) {
            let range = pane.editor.selection().main();
            let chosen = bar.next(
                pane.editor.text(),
                (range.from(), range.to()),
                forward,
                is_typing,
            );
            if let Some(found) = chosen {
                pane.select(found.start, found.end, height);
            }
        }
    }

    /// The matches of the find bar's query in the note.
    #[must_use]
    pub fn find_marks(&self) -> Vec<Range<usize>> {
        match (self.find.as_ref(), self.note.as_ref()) {
            (Some(bar), Some(pane)) => bar.matches(pane.editor.text()),
            _ => Vec::new(),
        }
    }

    /// The selected match's place among the matches, counted from one, and
    /// how many there are.
    fn find_tally(&self) -> (Option<usize>, usize) {
        let marks = self.find_marks();
        let selected = self.note.as_ref().map(|pane| {
            let range = pane.editor.selection().main();
            range.from()..range.to()
        });
        let place = marks
            .iter()
            .position(|mark| Some(mark) == selected.as_ref())
            .map(|n| n + 1);

        (place, marks.len())
    }

    /// The open note's headings; none for a plain file or with no note.
    #[must_use]
    pub fn headings(&self) -> Vec<Heading> {
        self.note
            .as_ref()
            .filter(|pane| pane.language.is_none())
            .map_or_else(Vec::new, |pane| {
                outline::headings(pane.editor.text(), pane.editor.tree())
            })
    }

    /// Shows the open note's project in the reader, starting where the
    /// note's window starts, or the note again where the reader's window
    /// starts.
    pub fn toggle_reading(&mut self) {
        if self.reading.is_some() {
            self.leave_reading(None);
        } else {
            self.save();
            self.paged = None;
            let reading = self.note.as_mut().map(|pane| {
                let mut reading = pane.reading();
                let top = reading.top_of(&pane.path).unwrap_or(0.0);
                reading.scroll = f64::from(top) + pane.scroll;
                reading
            });
            self.reading = reading;
        }
    }

    /// Reads the project again from its files into the reader, keeping its
    /// place.
    fn refresh_reading(&mut self) {
        let scroll = self.reading.as_ref().map_or(0.0, |reading| reading.scroll);
        let chosen = self.profile.clone();
        let reopened = self
            .note_path()
            .and_then(|path| NotePane::open_as(path, chosen.as_deref()).ok());
        if let Some(mut pane) = reopened {
            if self.citations.is_some() {
                pane.set_citations(self.citations);
            }
            pane.notes = self.note_names();
            if let Some(old) = &self.note {
                pane.set_width(old.width);
                pane.scroll = old.scroll;
            }
            let mut reading = pane.reading();
            reading.scroll = scroll;
            self.reading = Some(reading);
            self.note = Some(pane);
        }
    }

    /// A press at `point` of the reader at the time `now`: the second of a
    /// double click, `is_double`, edits what was clicked.
    fn press_reading(&mut self, point: (f32, f32), is_double: bool, now: Instant) {
        if is_double {
            self.clicks = None;
            self.leave_reading(Some(point));
        } else {
            self.clicks = Some(Clicks {
                time: now,
                point,
                count: 1,
                offset: 0,
            });
        }
    }

    /// Leaves the reader for the note it shows at `point` of the window,
    /// with the cursor there, or with no point for the note at the top of
    /// the reader's window, scrolled as the reader was.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a document scrolls some hundred thousand points"
    )]
    fn leave_reading(&mut self, point: Option<(f32, f32)>) {
        let height = self.visible_height();
        let at = point.map(|point| self.in_reading(point));
        if let Some(reading) = self.reading.take() {
            let pressed = at.and_then(|at| reading.point_at(at));
            let top = reading
                .note_at(reading.scroll as f32)
                .map(|note| (note.path.clone(), reading.scroll - f64::from(note.top)));
            let path = pressed
                .as_ref()
                .map(|(path, _)| path.clone())
                .or_else(|| top.as_ref().map(|(path, _)| path.clone()));
            if let Some(path) = path
                && self.note_path().as_deref() != Some(path.as_path())
            {
                self.open_note(&path);
            }
            if let Some(pane) = self.note.as_mut() {
                match (pressed, top) {
                    (Some((_, offset)), _) => pane.go_to(offset, height),
                    (None, Some((_, scroll))) => pane.scroll_to(scroll, height),
                    (None, None) => {}
                }
            }
        }
    }

    /// The point `(x, y)` of the window in the reader's column.
    #[must_use]
    pub fn in_reading(&self, (x, y): (f32, f32)) -> (f32, f32) {
        let (left, top) = self.reading_origin();
        let zoom = self.zoom();

        ((x - left) / zoom, (y - top) / zoom)
    }

    /// Where the reader's column begins in the window, as scrolled: the
    /// note's column, so a line breaks in the reader where it breaks in the
    /// editor.
    #[must_use]
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a document scrolls some hundred thousand points"
    )]
    pub fn reading_origin(&self) -> (f32, f32) {
        let (left, _) = self.column_origin();
        let (_, top, _, _) = self.desk();
        let margin = self.note.as_ref().map_or(0.0, NotePane::top);
        let scroll = self.reading.as_ref().map_or(0.0, |reading| reading.scroll);

        (left, top + (margin - scroll as f32) * self.zoom())
    }

    /// Reads again, beside the UI thread, the problems of the open note's
    /// document and its project from what is on disk; none for no note, or
    /// one in no project.
    pub fn refresh_problems(&mut self) {
        self.problems_asked += 1;
        let asked = self.problems_asked;
        let note = self.note.as_ref().map(|pane| pane.path.clone());
        self.work.start(move || {
            let found = note.and_then(|path| {
                let project = beresta::project::Document::open(&path, None).ok()?;
                let document = beresta::document::model::Text::read(&project).ok()?;
                let problems = beresta::problems::of(&project, &document);
                Some((problems, project.project.root))
            });
            crate::work::Done::Problems {
                asked,
                found: found.unwrap_or_default(),
            }
        });
    }

    /// Opens the file of the `n`th problem, at its line when it has one.
    fn go_to_problem(&mut self, n: usize) {
        let problem = self.problems.0.get(n).cloned();
        if let Some(problem) = problem {
            let path = PathBuf::from(&problem.origin);
            if self.note_path().as_deref() != Some(path.as_path()) {
                self.open(&path);
            }
            let height = self.visible_height();
            let is_open = self.note_path().as_deref() == Some(path.as_path());
            let pane = self.note.as_mut().filter(|_| is_open);
            if let (Some(line), Some(pane)) = (problem.line, pane) {
                let offset = line_start(pane.editor.text(), line);
                pane.place_at(offset, height);
                self.focus = Focus::Note;
            }
        }
    }

    /// Opens the vault search in the sidebar, or gives it the keyboard.
    pub fn show_search(&mut self) {
        self.show_panel(Panel::Search);
    }

    /// Whether the library is shown in place of the note.
    #[must_use]
    pub fn is_library_shown(&self) -> bool {
        self.library.as_ref().is_some_and(|view| view.is_shown)
    }

    /// The library browsed here: the vault, when it is one, or else the
    /// library among this device's projects.
    fn library_root(&self) -> Option<PathBuf> {
        // Tests keep out of the device's library, as they keep out of its log.
        let settings = || {
            beresta::history::Settings::load()
                .ok()
                .filter(|_| !cfg!(test))
        };
        if beresta::library::is_library(&self.vault.root) {
            Some(self.vault.root.clone())
        } else {
            self.projects
                .clone()
                .or_else(|| settings().and_then(|settings| settings.projects_folder()))
                .and_then(|folder| beresta::library::find_in(&folder))
        }
    }

    /// Shows the library, or hides it when it is shown.
    pub fn toggle_library(&mut self) {
        if self.is_library_shown() {
            self.hide_library();
        } else if let Some(view) = self.library.as_mut() {
            view.is_shown = true;
            self.focus = Focus::Library;
        } else if let Some(root) = self.library_root() {
            self.show_library_at(&root);
        } else {
            self.say("No library among this device's projects".to_owned());
        }
    }

    /// Opens the library at `root` and shows it; one that cannot be read
    /// leaves a message.
    pub fn show_library_at(&mut self, root: &Path) {
        match LibraryView::open(root) {
            Ok(view) => {
                self.library = Some(view);
                self.focus = Focus::Library;
                self.overlay = None;
            }
            Err(error) => self.say(format!("The library: {error}")),
        }
    }

    /// Hides the library, keeping it as it was for when it is shown again.
    fn hide_library(&mut self) {
        if let Some(view) = self.library.as_mut() {
            view.is_shown = false;
            if let Err(error) = view.commit_naming() {
                self.message = Some(error.to_string());
            }
        }
        if self.focus == Focus::Library {
            self.focus = Focus::Note;
        }
    }

    /// Whether a work can be cited: when a note lies under the library.
    fn can_cite(&self) -> bool {
        self.note.is_some() && self.paged.is_none() && self.reading.is_none()
    }

    /// A press on the library at `spot`: a work opens, a filter comes away,
    /// and a row of the sidebar is chosen.
    fn press_library(&mut self, spot: Option<Spot>) {
        let naming = self.library.as_ref().and_then(|view| view.naming.clone());
        let is_on_naming = naming.as_ref().is_some_and(|naming| {
            spot == Some(Spot::Side(crate::library::SideRow::Group(
                naming.group.clone(),
            )))
        });
        if !is_on_naming {
            self.commit_library_naming();
        }
        self.focus = Focus::Library;
        let handle = match &spot {
            Some(Spot::Work(n)) => self
                .library
                .as_ref()
                .and_then(|view| view.work_at(*n))
                .map(|work| work.handle.clone()),
            _ => None,
        };
        let made = self.library.as_mut().map(|view| match spot {
            Some(Spot::Filter(filter)) => {
                view.remove(&filter);
                Ok(())
            }
            Some(Spot::Side(crate::library::SideRow::Shelf(chosen))) => {
                view.choose_shelf(chosen);
                Ok(())
            }
            Some(Spot::Side(crate::library::SideRow::Group(name))) if !is_on_naming => {
                view.choose_group(&name);
                Ok(())
            }
            Some(Spot::Side(crate::library::SideRow::Tag(tag))) => {
                view.toggle_tag(&tag);
                Ok(())
            }
            Some(Spot::Side(crate::library::SideRow::NewGroup)) => view.new_group(&[]),
            _ => Ok(()),
        });
        if let Some(Err(error)) = made {
            self.say(error.to_string());
        }
        if let Some(handle) = handle {
            self.open_work(&handle);
        }
    }

    /// Gives the group being named the name written.
    pub fn commit_library_naming(&mut self) {
        let named = self.library.as_mut().map(LibraryView::commit_naming);
        if let Some(Err(error)) = named {
            self.say(error.to_string());
        }
    }

    /// What a right press on the library at `spot` offers: a work's
    /// actions, or a group's.
    fn library_offers(&self, spot: Option<Spot>) -> Vec<(String, Option<LibraryOffer>)> {
        let can_cite = self.can_cite();
        self.library
            .as_ref()
            .map_or_else(Vec::new, |view| match spot {
                Some(Spot::Work(n)) => view
                    .work_at(n)
                    .map_or_else(Vec::new, |work| view.work_offers(&work.handle, can_cite)),
                Some(Spot::Side(crate::library::SideRow::Group(name))) => {
                    LibraryView::group_offers(&name)
                }
                _ => Vec::new(),
            })
    }

    /// Does what a library item of the context menu offers.
    fn take_library_offer(&mut self, offer: &LibraryOffer) {
        match offer {
            LibraryOffer::Open(handle) => self.open_work(handle),
            LibraryOffer::Cite(handle) => self.cite_work(handle),
            LibraryOffer::CopyKey(handle) => {
                self.effects.push(Effect::Copy(format!("[@{handle}]")));
                self.say(format!("Copied [@{handle}]"));
            }
            _ => {
                let taken = self
                    .library
                    .as_mut()
                    .map(|view| view.take_group_offer(offer));
                if let Some(Err(error)) = taken {
                    self.say(error.to_string());
                }
                self.focus = Focus::Library;
            }
        }
    }

    /// Opens the file of the work `handle` to read; one not on this device
    /// leaves a message.
    pub fn open_work(&mut self, handle: &str) {
        let path = self.library.as_ref().and_then(|view| {
            view.library
                .work(handle)
                .and_then(|work| view.library.path_of(work))
        });
        match path {
            Some(path) => self.open(&path),
            None => self.say(format!("The file of {handle} is not on this device")),
        }
    }

    /// Cites the work `handle` at the note's cursor, its entry copied into
    /// the references of the note's project, and goes back to the note.
    pub fn cite_work(&mut self, handle: &str) {
        let project = self
            .note_path()
            .and_then(|path| beresta::project::find_document(&path).ok());
        let cited = match (self.library.as_ref(), project) {
            (Some(view), Some(project)) => view
                .library
                .cite(&project, handle)
                .map_err(|error| error.to_string()),
            _ => Err("Only a note in a project cites from the library".to_owned()),
        };
        match cited {
            Ok(is_new) => {
                self.hide_library();
                let height = self.visible_height();
                if let Some(pane) = self.note.as_mut() {
                    pane.paste(&format!("[@{handle}]"), Instant::now());
                    pane.reveal_cursor(height);
                }
                let said = if is_new {
                    format!("Cited {handle}, its entry added to the project's references")
                } else {
                    format!("Cited {handle}")
                };
                self.say(said);
            }
            Err(error) => self.say(error),
        }
    }

    /// Changes the library's query, or a group's name being written, by
    /// `change`.
    pub fn edit_library(&mut self, change: &FieldChange) {
        if let Some(view) = self.library.as_mut() {
            view.edit(change);
        }
    }

    /// Closes the vault search, the file tree shown again.
    pub fn close_search(&mut self) {
        if self.side.panel() == Panel::Search {
            self.leave_panel();
        }
    }

    /// Changes the vault search's query by `change`, and searches again.
    pub fn edit_search(&mut self, change: &FieldChange) {
        if let Side::Search(panel) = &mut self.side {
            change.apply(&mut panel.query);
            panel.run(&self.vault);
        }
    }

    /// Opens the note of `hit` with its match selected.
    pub fn open_hit(&mut self, hit: &Hit) {
        if self.note_path().as_deref() != Some(hit.path.as_path()) {
            self.open(&hit.path);
        }
        let height = self.visible_height();
        if let Some(pane) = self.note.as_mut() {
            pane.select(hit.range.start, hit.range.end, height);
        }
        self.focus = Focus::Note;
    }

    /// The pointer moved to `point` with the button held. True when
    /// anything changed.
    pub fn drag(&mut self, point: (f32, f32)) -> bool {
        if let Some(card) = self.appearance_card.filter(|_| self.appearance.is_sliding) {
            self.appearance.set_place(card.place_at(point.0));
            true
        } else if self.tree_pressed.is_some() {
            self.drag_tree(point)
        } else {
            self.drag_note(point)
        }
    }

    /// The pointer moved with the button held, from a row of the tree: past
    /// the drag distance the row is dragged, and a folder the press opened
    /// or closed is as it was; out of the window, the drag is handed to the
    /// system's, as [`Effect::DragOut`].
    fn drag_tree(&mut self, point: (f32, f32)) -> bool {
        if let Some((path, start, toggled)) = self.tree_pressed.clone() {
            let moved = (start.0 - point.0).hypot(start.1 - point.1) >= DRAG_DISTANCE;
            let starts = moved && self.sidebar.dragging.is_none();
            if starts && toggled && !self.sidebar.expanded.remove(&path) {
                self.sidebar.expanded.insert(path.clone());
            }
            let is_outside =
                point.0 < 0.0 || point.1 < 0.0 || point.0 >= self.size.0 || point.1 >= self.size.1;
            if is_outside && self.sidebar.dragging.is_some() {
                // Out of the window the system's drag takes over, and the
                // tree's own drag ends.
                self.sidebar.dragging = None;
                self.tree_pressed = None;
                self.effects.push(Effect::DragOut(path));
            } else if moved || self.sidebar.dragging.is_some() {
                let own = path.file_name().map_or_else(String::new, |name| {
                    let name = name.to_string_lossy();
                    name.strip_suffix(".md").unwrap_or(&name).to_owned()
                });
                // Dragging first, so the dividers it shows are among the
                // places it may land.
                self.sidebar.dragging = Some(crate::sidebar::Dragging {
                    path,
                    point,
                    shown: own,
                });
                let landed = self.sidebar.dragging.as_ref().and_then(|dragging| {
                    self.sidebar
                        .landing(&self.vault, &dragging.path, point)
                        .and_then(|landing| files::landing_place(&dragging.path, &landing))
                        .map(|(folder, place)| files::landed_name(&dragging.path, &folder, place))
                });
                if let (Some(dragging), Some(landed)) = (self.sidebar.dragging.as_mut(), landed) {
                    dragging.shown = landed;
                }
            }
        }

        self.sidebar.dragging.is_some()
    }

    /// Shows `path`'s row dragged to `point`, as a snapshot draws it.
    pub fn drag_row_to(&mut self, path: &Path, point: (f32, f32)) {
        self.tree_pressed = Some((path.to_path_buf(), (0.0, -1000.0), false));
        self.drag_tree(point);
        self.tree_pressed = None;
    }

    /// The row dragged was let go at `point`: it moves where it landed, the
    /// names around renumbered and the links to it mended, and the open
    /// note follows its file.
    fn land_row(&mut self, dragging: &crate::sidebar::Dragging, landing: Option<&Landing>) {
        let place = landing.and_then(|landing| files::landing_place(&dragging.path, landing));
        if let Some((folder, place)) = place {
            self.save();
            let moving = &dragging.path;
            let links_root =
                beresta::project::find_root(moving).unwrap_or_else(|_| self.vault.root.clone());
            match beresta::ops::arrange::move_to(moving, &folder, place, &links_root) {
                Ok(change) => {
                    self.follow_change(&change);
                    self.arranged = Some(Arranged {
                        change,
                        note: self.open_note_text(),
                    });
                }
                Err(error) => self.say(format!("Move failed: {error}")),
            }
        }
    }

    /// The open note and its text.
    fn open_note_text(&self) -> Option<(PathBuf, String)> {
        self.note
            .as_ref()
            .map(|pane| (pane.path.clone(), pane.editor.text().to_owned()))
    }

    /// Takes back the last arrangement of the tree, when nothing was typed
    /// since; true when it did.
    pub fn undo_arrangement(&mut self) -> bool {
        let is_last = self
            .arranged
            .as_ref()
            .is_some_and(|arranged| arranged.note == self.open_note_text());
        let arranged = self.arranged.take().filter(|_| is_last);
        if let Some(arranged) = &arranged {
            self.save();
            match beresta::ops::arrange::undo(&arranged.change) {
                Ok(undone) => self.follow_change(&undone),
                Err(error) => self.say(format!("Undo failed: {error}")),
            }
        }

        arranged.is_some()
    }

    /// The vault after an arrangement: the folders open and the open note
    /// follow every rename it made.
    pub fn follow_change(&mut self, change: &beresta::ops::arrange::Change) {
        self.reread_vault();
        self.sidebar.expanded = self
            .sidebar
            .expanded
            .iter()
            .map(|folder| change.new_place(folder))
            .collect();
        self.vault.read_opened(&self.sidebar.expanded);
        let moved = self
            .note_path()
            .map(|path| change.new_place(&path))
            .filter(|path| Some(path) != self.note_path().as_ref());
        if let Some(path) = moved {
            let height = self.visible_height();
            let (head, scroll) = self.note.as_ref().map_or((0, 0.0), |pane| {
                (pane.editor.selection().main().head, pane.scroll)
            });
            self.open_note(&path);
            if let Some(pane) = self.note.as_mut() {
                pane.go_to(head, height);
                pane.scroll_to(scroll, height);
            }
        }
        self.sidebar
            .set_active(&self.vault.root, self.note_path().as_deref());
    }

    /// The pointer moved with the button held, on the note.
    fn drag_note(&mut self, point: (f32, f32)) -> bool {
        let column = self.in_column(point);
        let on_desk = self.is_pressing_note;
        let is_single = self.clicks.is_some_and(|clicks| clicks.count == 1);
        let moved = self.clicks.is_some_and(|clicks| {
            (clicks.point.0 - point.0).hypot(clicks.point.1 - point.1) >= DRAG_DISTANCE
        });
        self.is_dragging = self.is_dragging || moved;

        on_desk
            && is_single
            && self.is_dragging
            && self.note.as_mut().is_some_and(|pane| {
                pane.drag(column.0, column.1);
                true
            })
    }

    /// The pointer moved to `point`; true when what is drawn changed.
    pub fn hover(&mut self, point: (f32, f32)) -> bool {
        // The menus drawn in the window take the pointer while they are open.
        let on_menus = self.menus_mut().map(|menus| menus.hover(point));

        on_menus.unwrap_or_else(|| self.hover_beneath_menus(point))
    }

    /// The pointer at `point`, the menus drawn in the window closed.
    fn hover_beneath_menus(&mut self, point: (f32, f32)) -> bool {
        let over_sidebar = self.region_at(point) == Region::Sidebar;
        let control = self.control_at(point);
        let control_changed = control != self.hovered;
        self.hovered = control;
        let row_changed = self
            .sidebar
            .hover(&self.vault, over_sidebar.then_some(point.1));
        let result_changed = self.search_mut().is_some_and(|panel| {
            let row = panel.row_at(point.1).filter(|_| over_sidebar);
            let changed = row != panel.hovered;
            panel.hovered = row;
            changed
        });
        let count = self.headings().len();
        let heading_changed = self.outline_mut().is_some_and(|panel| {
            let row = panel.list.row_at(point.1, count).filter(|_| over_sidebar);
            let changed = row != panel.list.hovered;
            panel.list.hovered = row;
            changed
        });
        let problem_count = self.problems.0.len();
        let problem_changed = self.problems_panel_mut().is_some_and(|panel| {
            let row = panel
                .list
                .row_at(point.1, problem_count)
                .filter(|_| over_sidebar);
            let changed = row != panel.list.hovered;
            panel.list.hovered = row;
            changed
        });
        let spot = match self.target_at(point) {
            Target::Library(spot) => spot,
            _ => None,
        };
        let spot_changed = self.library.as_mut().is_some_and(|view| {
            let changed = spot != view.hovered;
            view.hovered = spot;
            changed
        });
        let aside_changed = !self.is_pressing_note && self.show_aside(point, false);
        let menu_changed = self.context_menu_mut().is_some_and(|menu| {
            let item = menu.index_at(point);
            let changed = item != menu.hovered;
            menu.hovered = item;
            changed
        });

        control_changed
            || spot_changed
            || row_changed
            || result_changed
            || heading_changed
            || problem_changed
            || aside_changed
            || menu_changed
    }

    /// Shows what a mark at `point` of the note shows, with `raw` its
    /// bibliography entries as written; true when what is drawn changed.
    fn show_aside(&mut self, point: (f32, f32), raw: bool) -> bool {
        let on_note =
            self.region_at(point) == Region::Desk && self.paged.is_none() && self.reading.is_none();
        let column = self.in_column(point);
        let height = self.visible_height();

        self.note.as_mut().is_some_and(|pane| {
            if on_note {
                pane.show_aside(column, raw, height)
            } else {
                !pane.aside.as_ref().is_some_and(|shown| shown.raw) && pane.aside.take().is_some()
            }
        })
    }

    /// The button was let go.
    pub fn release(&mut self) {
        self.appearance.is_sliding = false;
        if let Some(pane) = self.note.as_mut().filter(|_| self.is_pressing_note) {
            pane.release();
        }
        // Where it lands is found while it is dragged, among the dividers
        // the drag shows.
        let landing = self.sidebar.dragging.as_ref().and_then(|dragging| {
            self.sidebar
                .landing(&self.vault, &dragging.path, dragging.point)
        });
        if let Some(dragging) = self.sidebar.dragging.take() {
            self.land_row(&dragging, landing.as_ref());
        }
        self.tree_pressed = None;
        self.pressed = None;
        self.is_dragging = false;
        self.is_pressing_note = false;
    }

    /// Scrolls what is under `point` by `amount`.
    pub fn wheel(&mut self, point: (f32, f32), amount: f32) {
        let (_, _, _, desk_height) = self.desk();
        let window_height = self.size.1;
        let region = self.region_at(point);
        let library = self.library.as_mut().filter(|view| view.is_shown);
        match (region, library) {
            (Region::Sidebar, Some(view)) => view.scroll_side_by(amount, window_height),
            (Region::Desk | Region::Title, Some(view)) => view.scroll_by(amount, desk_height),
            (region, _) => self.wheel_beneath(region, amount),
        }
    }

    /// Scrolls what is in `region` under the library by `amount`.
    fn wheel_beneath(&mut self, region: Region, amount: f32) {
        let height = self.visible_height();
        let zoom = self.zoom();
        match region {
            Region::Sidebar => {
                let count = self.headings().len();
                let problem_count = self.problems.0.len();
                match &mut self.side {
                    Side::Search(panel) => panel.scroll_by(amount, self.size.1),
                    Side::Outline(panel) => panel.list.scroll_by(amount, count, self.size.1),
                    Side::Problems(panel) => {
                        panel.list.scroll_by(amount, problem_count, self.size.1);
                    }
                    Side::Files => {
                        self.sidebar.scroll_by(&self.vault, amount, self.size.1);
                    }
                }
            }
            Region::Desk | Region::Title if self.reading.is_some() => {
                if let Some(reading) = self.reading.as_mut() {
                    reading.scroll_by(f64::from(amount / zoom), height);
                }
            }
            Region::Desk | Region::Title => match (self.paged.as_mut(), self.note.as_mut()) {
                (Some(paged), _) => paged.view.scroll_by(f64::from(amount) / paged.view.zoom),
                (None, Some(pane)) => pane.scroll_by(f64::from(amount / zoom), height),
                (None, None) => {}
            },
            Region::Status => {}
        }
    }

    /// The window was resized to `size`.
    pub fn resize(&mut self, size: (f32, f32)) {
        self.size = size;
        self.fit_note();
        self.fit_pages();
    }

    /// Gives the pages the desk's size.
    pub fn fit_pages(&mut self) {
        let (_, _, width, height) = self.desk();
        if let Some(paged) = self.paged.as_mut() {
            paged.view.resize((f64::from(width), f64::from(height)));
        }
    }

    /// Shows or hides the sidebar.
    pub fn toggle_sidebar(&mut self) {
        self.sidebar.is_hidden = !self.sidebar.is_hidden;
        self.fit_note();
        self.fit_pages();
    }

    /// Takes in files changed on disk: the tree is read again when a file
    /// appeared or went, the open note takes in an edit made elsewhere, a
    /// changed profile sets it again, and the library reads itself again.
    /// True when anything shown changed.
    pub fn take_in(&mut self, paths: &[PathBuf]) -> bool {
        // A document of one note keeps its two titles the same, the one
        // changed giving its title to the other, which is then taken in too.
        let settled: Vec<PathBuf> = paths
            .iter()
            .filter_map(|path| settled_title(path))
            .collect();
        let paths: Vec<PathBuf> = paths.iter().cloned().chain(settled).collect();
        let paths = paths.as_slice();
        let is_shown = |path: &Path| {
            !path
                .strip_prefix(&self.vault.root)
                .unwrap_or(path)
                .components()
                .any(|part| part.as_os_str().to_string_lossy().starts_with('.'))
        };
        // What a change shows in the tree is the file or folder of its path
        // that sits in a folder read, one level below what is known: a
        // change in a folder not yet read leaves the tree as it is, so a
        // build writing a thousand files in a folder of no interest is let
        // be, while a project a sync brings, folders and all, is shown.
        let shown_in_tree = |path: &Path| {
            path.ancestors()
                .take_while(|place| {
                    place.starts_with(&self.vault.root) && *place != self.vault.root
                })
                .find(|place| {
                    place
                        .parent()
                        .is_some_and(|folder| self.vault.shows_within(folder))
                })
                .map(Path::to_owned)
        };
        let tree_changed = paths.iter().any(|path| {
            is_shown(path)
                && shown_in_tree(path)
                    .is_some_and(|place| place.exists() != self.vault.find(&place).is_some())
        });
        let profile_changed = paths.iter().any(|path| is_profile(path));
        if paths.iter().any(|path| is_theme(path)) {
            self.appearance.reread();
        }
        if tree_changed {
            self.reread_vault();
        }
        let note_changed = self.take_in_note(paths, profile_changed);
        if profile_changed {
            self.fit_note();
        }
        let file_changed = self.shown_file().filter(|path| paths.contains(path));
        if let Some(path) = &file_changed {
            let scroll = self.paged.as_ref().map_or(0.0, |paged| paged.view.scroll);
            self.open(path);
            if let Some(paged) = self.paged.as_mut() {
                paged.view.scroll = scroll.clamp(0.0, paged.view.max_scroll());
            }
        }
        // The pages show the whole document, so any of its notes changing
        // lays them out again.
        let document_root = self.note.as_ref().map(|pane| {
            pane.among
                .as_ref()
                .map_or_else(|| pane.path.clone(), |among| among.document.target())
        });
        let pages_changed = self.paged.is_some()
            && document_root.is_some_and(|root| {
                profile_changed
                    || paths
                        .iter()
                        .any(|path| path.starts_with(&root) && crate::note::is_note(path))
            });
        if pages_changed {
            let scroll = self.paged.as_ref().map_or(0.0, |paged| paged.view.scroll);
            self.show_pages();
            if let Some(paged) = self.paged.as_mut() {
                paged.view.scroll = scroll.clamp(0.0, paged.view.max_scroll());
            }
        }

        // The reader reads every note of the project again when any note
        // or the profile changes, keeping its place.
        let reading_changed = self.reading.is_some()
            && (profile_changed || paths.iter().any(|path| crate::note::is_note(path)));
        if reading_changed {
            self.refresh_reading();
        }

        // The library reads its catalog again, and sees which files are
        // here, when any of its files changed: a work's file arriving by a
        // sync is drawn as here at once.
        let library_changed = self.library.as_mut().is_some_and(|view| {
            let root = &view.library.root;
            let real = std::fs::canonicalize(root).unwrap_or_else(|_| root.clone());
            let is_changed = paths
                .iter()
                .any(|path| path.starts_with(root) || path.starts_with(&real));
            is_changed && view.reload().is_ok()
        });
        // A library whose files a sync is still bringing opens as a folder;
        // it opens to its works once they show it to be one.
        let library_arrived =
            self.library.is_none() && beresta::library::is_library(&self.vault.root);
        if library_arrived {
            let root = self.vault.root.clone();
            self.show_library_at(&root);
        }

        let problems_changed = self.take_in_problems(paths);

        tree_changed
            || note_changed
            || pages_changed
            || file_changed.is_some()
            || reading_changed
            || library_changed
            || library_arrived
            || problems_changed
    }

    /// Reads the problems again when any of `paths` is in their project: a
    /// note, its configuration, or a file grown too large; true when it did.
    fn take_in_problems(&mut self, paths: &[PathBuf]) -> bool {
        let root = &self.problems.1;
        let is_changed = self.note.is_some()
            && !root.as_os_str().is_empty()
            && paths.iter().any(|path| path.starts_with(root));
        if is_changed {
            self.refresh_problems();
        }

        is_changed
    }

    /// The chrome: the sidebar, the title bar, the status bar, a word on
    /// an empty desk, and the quick open panel over them all.
    pub fn chrome_items(&mut self) -> Vec<Item> {
        let (left, _, width, desk_height) = self.desk();
        let mut items = Vec::new();
        let desk = self.desk();
        let is_library_focused = self.focus == Focus::Library;
        if let Some(view) = self.library.as_mut().filter(|view| view.is_shown) {
            items.extend(view.desk_items(&mut self.ui, desk, is_library_focused));
        } else if !self.is_showing() {
            items.extend(backdrop::items((left, TITLE), (width, desk_height)));
            let look = LabelLook {
                size: 13.0,
                ..LabelLook::PLAIN.in_color(HINT)
            };
            let open = crate::menus::Press::of("o", crate::menus::COMMAND);
            let key = crate::drawn_menus::key_text(&open);
            let hint = format!("Open a note from the sidebar, or press {key}.");
            let corner = (left + HINT_MARGIN, TITLE + desk_height - HINT_MARGIN);
            items.extend(self.ui.label(&hint, look, corner, width));
        }
        if !self.sidebar.is_hidden {
            let is_hovered = self.hovered == Some(Control::Vault);
            items.extend(
                self.sidebar
                    .items(&mut self.ui, &self.vault, self.size.1, is_hovered),
            );
        }
        if !self.sidebar.is_hidden {
            items.extend(self.panel_items());
        }
        let library = self
            .library
            .as_ref()
            .filter(|view| view.is_shown && !self.sidebar.is_hidden);
        if let Some(view) = library {
            items.extend(view.side_items(&mut self.ui, self.size.1, is_library_focused));
        }
        items.extend(self.title_bar());
        let has_find = self.note.is_some() && !self.is_library_shown();
        if let Some(bar) = self.find.as_ref().filter(|_| has_find) {
            let origin = FindBar::origin(left + width, TITLE);
            let tally = self.find_tally();
            let is_focused = self.focus == Focus::Find;
            items.extend(bar.items(&mut self.ui, origin, tally, is_focused));
        }
        items.extend(self.status_bar());
        items.extend(self.completion_items());
        items.extend(self.composing_items());
        if let Some(overlay) = &self.overlay {
            items.extend(overlay.items(&mut self.ui, self.size));
        }
        if let Some(card) = self.appearance_card {
            items.extend(card.items(&mut self.ui, &self.appearance).0);
        }

        items
    }

    /// What is drawn over the chrome as it is, not toned: the appearance
    /// card's swatches and slider, which show the schemes themselves.
    pub fn as_is_items(&mut self) -> Vec<Item> {
        self.appearance_card.map_or_else(Vec::new, |card| {
            card.items(&mut self.ui, &self.appearance).1
        })
    }

    /// The scheme the window is shown in.
    #[must_use]
    pub fn scheme(&self) -> beresta::theme::Scheme {
        self.appearance.scheme()
    }

    /// The names offered at the cursor, in a list under its line.
    fn completion_items(&mut self) -> Vec<Item> {
        let (x, y) = self.column_origin();
        let zoom = self.zoom();
        let placed = self
            .note
            .as_ref()
            .filter(|_| self.paged.is_none())
            .and_then(|pane| {
                let completing = pane.completing.as_ref()?;
                let caret = pane.view.caret(pane.editor.selection().main().head)?;
                let left = x + zoom * caret.x;
                let line = (y + zoom * caret.top, y + zoom * (caret.top + caret.height));
                Some((completing.clone(), left, line))
            });

        placed.map_or_else(Vec::new, |(completing, left, line)| {
            completing.items(&mut self.ui, left, line, self.size)
        })
    }

    /// The color of the title and status bars and of their rules: the
    /// paper's over a note, and the desk's, unruled, over an empty desk, so
    /// that it runs from the top of the window to the bottom.
    fn bar_colors(&self) -> (Color, Color) {
        if self.is_showing() {
            (PAPER, FAINT)
        } else {
            (DESK, DESK)
        }
    }

    /// The title bar: the sidebar's button, the note's name centered over
    /// the main column, and the button that closes it.
    fn title_bar(&mut self) -> Vec<Item> {
        let (left, _, width, _) = self.desk();
        let look = LabelLook::PLAIN.in_color(MUTED);
        let (ground, rule) = self.bar_colors();
        let mut items = vec![
            ui::fill((left, 0.0), (width, TITLE), ground),
            ui::fill((left, TITLE - 1.0), (width, 1.0), rule),
        ];
        let is_hovered = self.hovered == Some(Control::Sidebar);
        items.extend(self.sidebar_button().items(&mut self.ui, is_hovered));
        if self.shows_note_steps() {
            for (button, forward, control) in [
                (self.previous_button(), false, Control::PreviousNote),
                (self.next_button(), true, Control::NextNote),
            ] {
                let has_note = self
                    .note
                    .as_ref()
                    .is_some_and(|pane| pane.neighbor(forward).is_some());
                let color = if has_note { STEP } else { STEP_NONE };
                let is_hovered = has_note && self.hovered == Some(control);
                items.extend(button.in_color(color).items(&mut self.ui, is_hovered));
            }
        }
        if self.is_showing() {
            let is_hovered = self.hovered == Some(Control::Close);
            items.extend(self.close_button().items(&mut self.ui, is_hovered));
        }
        let is_hovered =
            self.hovered == Some(Control::Appearance) || self.appearance_card.is_some();
        items.extend(self.appearance_button().items(&mut self.ui, is_hovered));
        let pdf_name = self.shown_file().and_then(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
        });
        let reading = self.reading.as_ref().map(|reading| reading.title.clone());
        let name = reading
            .or_else(|| self.note_read())
            .or_else(|| self.note.as_ref().map(NotePane::name))
            .or(pdf_name)
            .unwrap_or_default();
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
        let (ground, rule) = self.bar_colors();
        let mut items = vec![
            ui::fill((left, top), (width, STATUS), ground),
            ui::fill((left, top), (width, 1.0), rule),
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
        let lit = self.light.shown(Instant::now());
        let (light, x) = self.light_items(lit, left + width - 12.0, baseline);
        items.extend(light);
        let count = self.problems.0.len();
        // The dot stands in a slot of its own, beside the light's, so that
        // the pointer finds it where it is drawn.
        let slot_right = left + width - if lit.is_some() { LIGHT_SLOT } else { 0.0 };
        let (dot, dot_x) = self.problems_dot(count, slot_right, baseline);
        items.extend(dot);
        let mut x = if count > 0 { dot_x } else { x };
        let right = self.told_on_right(lit, count, right);
        for text in right.iter().rev() {
            let text_width = self.ui.width(text, look);
            x -= text_width;
            items.extend(self.ui.label(text, look, (x, baseline), text_width + 1.0));
            x -= 16.0;
        }
        let mut from = left + 12.0;
        if let Some(pane) = &self.note {
            let view = self.view_button();
            let profile = self.profile_button();
            let is_on_view = self.hovered == Some(Control::View);
            let is_on_profile = self.hovered == Some(Control::Profile);
            // A button's name shows in words beside the buttons while the
            // pointer is on it.
            let named = if is_on_view && self.reading.is_some() {
                Some("reader".to_owned())
            } else if is_on_view && self.paged.is_some() {
                Some("pages".to_owned())
            } else if is_on_view {
                Some("editor".to_owned())
            } else if is_on_profile {
                Some(format!("profile: {}", pane.profile))
            } else {
                None
            };
            let has_profiles = !pane.profiles.is_empty();
            from = profile.origin.0 + Button::SIZE.0 + 8.0;
            items.extend(view.items(&mut self.ui, is_on_view));
            items.extend(
                profile
                    .in_color(if has_profiles { MUTED } else { STEP_NONE })
                    .items(&mut self.ui, is_on_profile && has_profiles),
            );
            if let Some(named) = named {
                let room = (x - from).max(0.0);
                let named_width = self.ui.width(&named, look).min(room);
                items.extend(self.ui.label(&named, look, (from, baseline), room));
                from += named_width + 16.0;
            }
        }
        if let Some(message) = self.message.clone() {
            let room = (x - from).max(0.0);
            items.extend(self.ui.label(&message, look, (from, baseline), room));
        }

        items
    }

    /// The sync light's dot, as `lit` says, its right edge at `right` on
    /// the status bar's `baseline`, and where what is left of it may end.
    fn light_items(
        &mut self,
        lit: Option<(crate::light::Lamp, f32)>,
        right: f32,
        baseline: f32,
    ) -> (Vec<Item>, f32) {
        let mut items = Vec::new();
        let mut x = right;
        if let Some((lamp, strength)) = lit {
            let look = LabelLook {
                size: LIGHT_SIZE,
                ..LabelLook::PLAIN.in_color(crate::light::faded(lamp.color(), PAPER, strength))
            };
            let width = self.ui.width(LIGHT, look);
            x -= width;
            items.extend(self.ui.label(LIGHT, look, (x, baseline), width + 1.0));
            x -= 7.0;
        }

        (items, x)
    }

    /// What the right of the status bar says: the note's `counts` and the
    /// light's word, as `lit` is; or, on the light, what the last sync did,
    /// and on the dot, how many of the `count` problems there are.
    fn told_on_right(
        &self,
        lit: Option<(crate::light::Lamp, f32)>,
        count: usize,
        counts: Vec<String>,
    ) -> Vec<String> {
        let is_on_light = lit.is_some() && self.hovered == Some(Control::Sync);
        let is_on_dot = count > 0 && self.hovered == Some(Control::Problems);
        let word = lit.and_then(|(lamp, _)| lamp.word());
        let told = if is_on_light {
            self.light
                .summary()
                .map(str::to_owned)
                .into_iter()
                .collect()
        } else if is_on_dot && count == 1 {
            vec!["1 problem".to_owned()]
        } else if is_on_dot {
            vec![format!("{count} problems")]
        } else {
            counts.into_iter().chain(word).collect()
        };

        told
    }

    /// The problems dot, when there are any of `count`, centered in the
    /// slot that ends at `right`, on the status bar's `baseline`; and where
    /// what is left of it may end.
    fn problems_dot(&mut self, count: usize, right: f32, baseline: f32) -> (Vec<Item>, f32) {
        let look = LabelLook {
            size: LIGHT_SIZE,
            ..LabelLook::PLAIN.in_color(if self.hovered == Some(Control::Problems) {
                ui::TEXT
            } else {
                MUTED
            })
        };
        let width = self.ui.width(LIGHT, look);
        let x = right - f32::midpoint(LIGHT_SLOT, width);
        let items = if count > 0 {
            self.ui.label(LIGHT, look, (x, baseline), width + 1.0)
        } else {
            Vec::new()
        };

        (items, right - LIGHT_SLOT)
    }

    /// Saves when the writer has paused long enough by `now`; true when
    /// it did.
    pub fn save_if_due(&mut self, now: Instant) -> bool {
        let saved = self.note.as_mut().is_some_and(|pane| pane.save_if_due(now));
        if saved {
            self.refresh_problems();
        }
        self.tell_kept_outside();

        saved
    }

    /// The open note's path.
    #[must_use]
    pub fn note_path(&self) -> Option<PathBuf> {
        self.note.as_ref().map(|pane| pane.path.clone())
    }
}

/// Where line `line` of `text` begins, counted from 1; the end of the text
/// for a line past its last.
fn line_start(text: &str, line: usize) -> usize {
    let start = text
        .match_indices('\n')
        .nth(line.saturating_sub(2))
        .map_or(text.len(), |(at, _)| at + 1);

    if line <= 1 { 0 } else { start }
}

/// The file rewritten to keep the titles of the document `path` belongs
/// to the same, when `path` changed is its `+document.toml`, or a note
/// beside one.
fn settled_title(path: &Path) -> Option<PathBuf> {
    let is_document = path.file_name().is_some_and(|name| name == DOCUMENT_FILE);
    let is_titled_note = path
        .extension()
        .is_some_and(|extension| extension == beresta::project::paths::NOTE_EXTENSION)
        && path
            .parent()
            .is_some_and(|folder| folder.join(DOCUMENT_FILE).is_file());
    let side = if is_document {
        Some(titles::Side::Document)
    } else if is_titled_note {
        Some(titles::Side::Note)
    } else {
        None
    };

    side.and_then(|side| titles::settle(path, Some(side)).ok().flatten())
}

/// Whether `path` is a file the app shows: a note, a PDF, or an image.
fn is_shown(path: &Path) -> bool {
    let is_pdf = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("pdf"));

    !path.is_dir() && (is_pdf || is_image(path) || crate::note::is_editable(path))
}

/// Whether `path` is an image the app shows: an SVG, a PNG, or a JPEG.
fn is_image(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        ["svg", "png", "jpg", "jpeg"]
            .iter()
            .any(|kind| extension.eq_ignore_ascii_case(kind))
    })
}

/// Whether `path` is a file the note's style comes from: a profile in a
/// `.beresta/profiles` folder, or a document's `+document.toml`.
/// Whether `path` is a project's theme, in its `.beresta/themes`.
fn is_theme(path: &Path) -> bool {
    let is_toml = path
        .extension()
        .is_some_and(|extension| extension == "toml");
    let folder = path.parent();
    let is_in_themes = folder
        .and_then(Path::file_name)
        .is_some_and(|name| name == beresta::files::THEMES_FOLDER)
        && folder
            .and_then(Path::parent)
            .and_then(Path::file_name)
            .is_some_and(|name| name == PROJECT_DIRECTORY);

    is_toml && is_in_themes
}

fn is_profile(path: &Path) -> bool {
    let is_toml = path
        .extension()
        .is_some_and(|extension| extension == "toml");
    // Profiles may sit in folders of their own inside `.beresta/profiles`.
    let in_anchor = path.ancestors().skip(1).any(|folder| {
        folder
            .file_name()
            .is_some_and(|name| name == PROFILES_DIRECTORY)
            && folder
                .parent()
                .and_then(Path::file_name)
                .is_some_and(|name| name == PROJECT_DIRECTORY)
    });
    let is_document = path
        .file_name()
        .is_some_and(|name| name == beresta::files::DOCUMENT_FILE);

    (is_toml && in_anchor) || is_document
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::Scope;
    use crate::keys::{Key, NamedKey};
    use crate::library::SideRow;
    use crate::menus::Press;
    use crate::sidebar::{HEADER, ROW, WIDTH};
    use crate::spelling::Place;
    use crate::vault::tests::vault_of;
    use beresta::document::layout::pages::Item;
    use beresta::library::Shelf;
    use std::time::Duration;

    fn workspace(files: &[&str]) -> (tempfile::TempDir, Workspace) {
        let root = vault_of(files);
        let workspace = Workspace::new(root.path(), (1200.0, 800.0));

        (root, workspace)
    }

    /// A point in the middle of sidebar row `n`.
    fn row(n: u16) -> (f32, f32) {
        (40.0, HEADER + 6.0 + (f32::from(n) + 0.5) * ROW)
    }

    /// A point in the middle of the sidebar's row named `name`.
    fn row_named(workspace: &Workspace, name: &str) -> (f32, f32) {
        let n = workspace
            .sidebar
            .rows(&workspace.vault)
            .iter()
            .position(|row| row.node.shown_name() == name)
            .expect("a row by that name");

        (
            40.0,
            workspace.sidebar.row_top(&workspace.vault, n) + 0.5 * ROW,
        )
    }

    /// A point in the middle of the row named `name` as a drag lays the rows
    /// out, the dividers it shows among them.
    fn row_dragged(workspace: &Workspace, name: &str) -> (f32, f32) {
        let mut sidebar = workspace.sidebar.clone();
        sidebar.dragging = Some(crate::sidebar::Dragging {
            path: PathBuf::new(),
            point: (0.0, 0.0),
            shown: String::new(),
        });
        let n = sidebar
            .rows(&workspace.vault)
            .iter()
            .position(|row| row.node.shown_name() == name)
            .expect("a row by that name");

        (40.0, sidebar.row_top(&workspace.vault, n) + 0.5 * ROW)
    }

    /// The names in `folder`, sorted.
    fn names_in(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(folder)
            .expect("read")
            .filter_map(Result::ok)
            .map(|item| item.file_name().to_string_lossy().into_owned())
            .filter(|name| !name.starts_with('.'))
            .collect();
        names.sort();

        names
    }

    /// Drags the row named `name` from its middle to `to`, and lets go.
    fn drag_row(workspace: &mut Workspace, name: &str, to: (f32, f32)) {
        let from = row_named(workspace, name);
        workspace.press(from, false);
        workspace.drag((from.0, from.1 + 1.0));
        assert!(workspace.sidebar.dragging.is_none(), "a shake is no drag");
        workspace.drag(to);
        assert!(workspace.sidebar.dragging.is_some(), "it is dragged");
        workspace.release();
        assert!(workspace.sidebar.dragging.is_none());
    }

    #[test]
    fn the_page_dragged_shows_the_name_it_would_take() {
        let (root, mut workspace) =
            workspace(&["1. One.md", "2. Two.md", "a. Notes.md", "+figures/x.svg"]);
        let shown = |workspace: &mut Workspace, name: &str, toward: &str, below: bool| {
            let path = root.path().join(name);
            let (x, y) = row_dragged(workspace, toward);
            let y = y + if below { 0.4 } else { -0.4 } * ROW;
            workspace.drag_row_to(&path, (x, y));
            workspace
                .sidebar
                .dragging
                .take()
                .map(|dragging| dragging.shown)
        };
        assert_eq!(
            shown(&mut workspace, "1. One.md", "2. Two", true).as_deref(),
            Some("2. One")
        );
        assert_eq!(
            shown(&mut workspace, "1. One.md", "a. Notes", false).as_deref(),
            Some("a. One")
        );
        assert_eq!(
            shown(&mut workspace, "1. One.md", "a. Notes", true).as_deref(),
            Some("b. One")
        );
        assert_eq!(
            shown(&mut workspace, "+figures", "2. Two", true).as_deref(),
            Some("+figures")
        );
    }

    #[test]
    fn typing_after_a_drag_is_undone_before_the_drag() {
        let (root, mut workspace) = workspace(&["1. One.md", "2. Two.md"]);
        let (x, y) = row_dragged(&workspace, "1. One");
        drag_row(&mut workspace, "2. Two", (x, y - 0.4 * ROW));
        assert_eq!(names_in(root.path()), ["1. Two.md", "2. One.md"]);
        let mut clipboard = crate::input::tests::Held::default();
        workspace.focus = Focus::Note;
        assert!(workspace.key(&Press::typed("x"), &mut clipboard));
        let undo = Press::of("z", crate::menus::COMMAND);
        assert!(workspace.key(&undo, &mut clipboard));
        assert_eq!(
            names_in(root.path()),
            ["1. Two.md", "2. One.md"],
            "the typing went first"
        );
        assert!(workspace.arranged.is_none());
    }

    #[test]
    fn a_folder_dragged_stays_open_or_closed_as_it_was() {
        let (root, mut workspace) = workspace(&["Part/One.md", "Two.md", "Three.md"]);
        let (x, y) = row_named(&workspace, "Three");
        drag_row(&mut workspace, "Part", (x, y + 0.4 * ROW));
        assert!(root.path().join("Part/One.md").is_file());
        assert!(
            workspace.sidebar.expanded.is_empty(),
            "{:?}",
            workspace.sidebar.expanded
        );
        // Let go nowhere, below the rows, nothing moves.
        let bottom = workspace.size.1 - 2.0;
        drag_row(&mut workspace, "Two", (x, bottom));
        assert!(root.path().join("Two.md").is_file());
    }

    #[test]
    fn a_row_dragged_out_of_the_window_goes_on_as_the_systems_drag() {
        let (root, mut workspace) = workspace(&["1. One.md", "2. Two.md"]);
        let from = row_named(&workspace, "2. Two");
        workspace.press(from, false);
        workspace.drag((from.0 + 30.0, from.1));
        assert!(workspace.sidebar.dragging.is_some(), "it is dragged");
        assert_eq!(workspace.take_effects(), []);
        workspace.drag((-5.0, from.1));
        assert!(workspace.sidebar.dragging.is_none(), "the tree's drag ends");
        assert_eq!(
            workspace.take_effects(),
            [Effect::DragOut(root.path().join("2. Two.md"))]
        );
        workspace.release();
        assert_eq!(
            names_in(root.path()),
            ["1. One.md", "2. Two.md"],
            "nothing moved here"
        );
    }

    #[test]
    fn a_projects_themes_are_offered_while_its_note_is_open_and_one_chosen_returns_with_it() {
        let (root, mut workspace) = workspace(&["Field/Field.md", "Loose.md"]);
        let themes = root.path().join("Field/.beresta/themes");
        std::fs::create_dir_all(&themes).expect("made");
        let dusk = |stop: &str| {
            format!(
                "name = \"Dusk\"\n[[stops]]\nname = \"{stop}\"\npaper = \"#202030\"\nink = \"#e0e0f0\"\n"
            )
        };
        std::fs::write(themes.join("dusk.toml"), dusk("Night")).expect("written");
        let names = |workspace: &Workspace| -> Vec<String> {
            workspace
                .appearance
                .themes
                .iter()
                .map(|theme| theme.name.clone())
                .collect()
        };
        assert!(!names(&workspace).contains(&"Dusk".to_owned()));

        workspace.open(&root.path().join("Field/Field.md"));
        let n = names(&workspace)
            .iter()
            .position(|name| name == "Dusk")
            .expect("the project's theme is offered");
        let mut board = crate::input::tests::Held::default();
        let _ = workspace.choose(crate::menus::Choice::Theme(n), &mut board);
        assert_eq!(workspace.appearance.theme().name, "Dusk");
        assert_eq!(workspace.shown().theme, n, "the menu marks it");

        // Its file changed on disk is read again.
        std::fs::write(themes.join("dusk.toml"), dusk("Deep")).expect("written");
        workspace.take_in(&[themes.join("dusk.toml")]);
        assert_eq!(workspace.appearance.theme().stops[0].name, "Deep");

        // Beyond the project it is not offered, beresta's own stands in, and
        // the choice is kept for the project's return.
        workspace.open(&root.path().join("Loose.md"));
        assert!(!names(&workspace).contains(&"Dusk".to_owned()));
        assert_eq!(workspace.appearance.theme().name, "Beresta");
        assert_eq!(workspace.appearance.chosen(), "Dusk");
        workspace.open(&root.path().join("Field/Field.md"));
        assert_eq!(workspace.appearance.theme().name, "Dusk");
    }

    #[test]
    fn a_row_let_go_in_the_divider_follows_the_last_chapter_or_leads_the_appendices() {
        let (root, mut workspace) =
            workspace(&["1. One.md", "2. Two.md", "a. Notes.md", "Loose.md"]);
        let divider = |workspace: &Workspace| {
            let (x, y) = row_dragged(workspace, "a. Notes");
            (x, y - 0.5 * ROW - 0.5 * crate::sidebar::DIVIDER)
        };

        // The upper half: after the last chapter.
        let (x, y) = divider(&workspace);
        drag_row(&mut workspace, "Loose", (x, y - 3.0));
        assert_eq!(
            names_in(root.path()),
            ["1. One.md", "2. Two.md", "3. Loose.md", "a. Notes.md"]
        );

        // The lower half: before the first appendix.
        let (x, y) = divider(&workspace);
        drag_row(&mut workspace, "1. One", (x, y + 3.0));
        assert_eq!(
            names_in(root.path()),
            ["1. Two.md", "2. Loose.md", "a. One.md", "b. Notes.md"]
        );
    }

    #[test]
    fn where_the_system_gives_no_menu_bar_the_menus_open_from_the_sidebar_and_choose() {
        let (_root, mut workspace) = workspace(&["One.md"]);
        let button = crate::sidebar::Sidebar::vault_button();
        let on_button = (button.origin.0 + 4.0, button.origin.1 + 4.0);

        // With a menu bar, the ⋯ asks for a vault, as it always has.
        workspace.press(on_button, false);
        workspace.release();
        assert_eq!(workspace.take_effects(), [Effect::ChooseVault]);
        assert!(workspace.menus_mut().is_none());

        // Without one, it opens the menus; resting on File opens it, and an
        // item pressed closes them and goes to the shell to be made.
        workspace.draws_menus = true;
        workspace.press(on_button, false);
        workspace.release();
        let menus = workspace.menus_mut().expect("the menus are open");
        let first = &menus.columns[0];
        let on_file = (first.origin.0 + 20.0, first.origin.1 + 17.0);
        workspace.hover(on_file);
        let menus = workspace.menus_mut().expect("still open");
        let file = &menus.columns[1];
        let crate::drawn_menus::Row::Choose { choice, .. } = file.rows[0].clone() else {
            unreachable!("File opens on an item")
        };
        let on_item = (file.origin.0 + 20.0, file.origin.1 + 17.0);
        workspace.press(on_item, false);
        workspace.release();
        assert!(workspace.menus_mut().is_none());
        assert_eq!(workspace.take_effects(), [Effect::Choose(choice)]);

        // F10 opens them as well, and Escape closes them.
        let mut board = crate::input::tests::Held::default();
        let key = |name| Press {
            key: crate::keys::Key::Named(name),
            text: None,
            modifiers: crate::keys::Modifiers::NONE,
        };
        workspace.key(&key(crate::keys::NamedKey::F10), &mut board);
        assert!(workspace.menus_mut().is_some());
        workspace.key(&key(crate::keys::NamedKey::Escape), &mut board);
        assert!(workspace.menus_mut().is_none());
    }

    #[test]
    fn the_title_names_the_note_the_pages_are_read_at() {
        let root = tempfile::tempdir().expect("a folder");
        std::fs::create_dir(root.path().join(".beresta")).expect("a project");
        let long = "Words that run on and on across the page. ".repeat(400);
        std::fs::write(root.path().join("1. One.md"), format!("# One\n\n{long}\n"))
            .expect("written");
        std::fs::write(root.path().join("2. Two.md"), format!("# Two\n\n{long}\n"))
            .expect("written");
        let one = root.path().join("1. One.md");
        let mut workspace = Workspace::reopened(
            root.path(),
            (800.0, 600.0),
            &crate::state::Remembered::default(),
            None,
            Some(&one),
        );
        workspace.show_desk(Desk::Pages);
        assert!(
            workspace.title().starts_with("1. One"),
            "{}",
            workspace.title()
        );

        // Scrolled to the end, the second note's pages are read, and the
        // title follows them, though the first note is the one open.
        let paged = workspace.paged.as_mut().expect("pages");
        paged.view.scroll = paged.view.max_scroll();
        assert!(
            workspace.title().starts_with("2. Two"),
            "{}",
            workspace.title()
        );
        assert_eq!(workspace.note_path(), Some(one));
    }

    #[test]
    fn a_note_no_document_holds_is_shown_set_and_in_pages_of_its_own() {
        let folder = tempfile::tempdir().expect("a folder");
        let project = folder.path().join("project");
        std::fs::create_dir_all(project.join(".beresta")).expect("a project");
        std::fs::create_dir(project.join("_moved")).expect("a scratch folder");
        std::fs::write(project.join("1. One.md"), "One.\n").expect("written");
        let plain = folder.path().join("plain");
        std::fs::create_dir(&plain).expect("a folder of no project");
        let source = "# Draft\n\n| a | b |\n| - | - |\n| 1 | 2 |\n";
        // A scratch note in a project, and a note in a folder of no project.
        for (root, note) in [(&project, "_moved/Draft.md"), (&plain, "Draft.md")] {
            let draft = root.join(note);
            std::fs::write(&draft, source).expect("written");
            let mut workspace = Workspace::reopened(
                root,
                (800.0, 600.0),
                &crate::state::Remembered::default(),
                None,
                Some(&draft),
            );
            let pane = workspace.note.as_ref().expect("the note is open");
            assert!(pane.among.is_some(), "{note}: set as it prints");
            workspace.show_desk(Desk::Pages);

            assert_eq!(workspace.desk_shows(), Desk::Pages, "{note}");
            let pages = workspace.paged.as_ref().expect("pages").view.pages.len();
            assert_eq!(pages, 1, "{note}: the note alone");
        }
    }

    #[test]
    fn a_note_opens_in_its_pages_until_the_editor_is_set_as_the_default() {
        let root = tempfile::tempdir().expect("a folder");
        std::fs::create_dir(root.path().join(".beresta")).expect("a project");
        std::fs::write(root.path().join("One.md"), "One.\n").expect("written");
        std::fs::write(root.path().join("Two.md"), "Two.\n").expect("written");
        let config = tempfile::tempdir().expect("a folder");
        let file = config.path().join("app.toml");
        let remembered = crate::state::Remembered::default();
        let one = root.path().join("One.md");

        // At launch, the note opens in its pages, where a key types nothing.
        let mut workspace = Workspace::reopened(
            root.path(),
            (800.0, 600.0),
            &remembered,
            Some(&file),
            Some(&one),
        );
        assert_eq!(workspace.desk_shows(), Desk::Pages);
        let mut board = crate::input::tests::Held::default();

        // The editor, set as the default, is kept, and the next note chosen
        // in the tree opens in it.
        workspace.show_desk(Desk::Editor);
        let _ = workspace.choose(crate::menus::Choice::SetDefaultView, &mut board);
        assert_eq!(
            std::fs::read_to_string(&file).expect("kept"),
            "opening_view = \"editor\"\n"
        );
        workspace.press(row_named(&workspace, "Two"), false);
        workspace.release();
        assert_eq!(workspace.note_path(), Some(root.path().join("Two.md")));
        assert_eq!(workspace.desk_shows(), Desk::Editor);

        // Set back to the pages, a note chosen opens in them again, and the
        // next launch reads it so.
        workspace.show_desk(Desk::Pages);
        let _ = workspace.choose(crate::menus::Choice::SetDefaultView, &mut board);
        workspace.show_desk(Desk::Editor);
        workspace.press(row_named(&workspace, "One"), false);
        workspace.release();
        assert_eq!(workspace.desk_shows(), Desk::Pages);
        let again = Workspace::reopened(
            root.path(),
            (800.0, 600.0),
            &remembered,
            Some(&file),
            Some(&one),
        );
        assert_eq!(again.desk_shows(), Desk::Pages);

        // The reader is no view a note opens in, and the default stands.
        workspace.show_desk(Desk::Reader);
        let _ = workspace.choose(crate::menus::Choice::SetDefaultView, &mut board);
        assert_eq!(
            workspace.preferences.opening_view,
            crate::preferences::OpeningView::Pages
        );
    }

    #[test]
    fn chapters_alone_still_have_dividers_to_begin_the_front_matter_and_the_appendices() {
        let (root, mut workspace) = workspace(&["1. One.md", "2. Two.md", "Loose.md", "Other.md"]);
        let gap = 0.5 * ROW + 0.5 * crate::sidebar::DIVIDER;

        // The lower half of the divider after the last chapter: the first
        // appendix.
        let (x, y) = row_dragged(&workspace, "2. Two");
        drag_row(&mut workspace, "Loose", (x, y + gap + 3.0));
        assert_eq!(
            names_in(root.path()),
            ["1. One.md", "2. Two.md", "Other.md", "a. Loose.md"]
        );

        // The upper half of the divider before the first chapter: the first
        // front matter.
        let (x, y) = row_dragged(&workspace, "1. One");
        drag_row(&mut workspace, "Other", (x, y - gap - 3.0));
        assert_eq!(
            names_in(root.path()),
            ["1. One.md", "2. Two.md", "a. Loose.md", "i. Other.md"]
        );
    }

    #[test]
    fn the_divider_falls_between_the_roman_numerals_and_the_chapters_from_zero() {
        let (root, mut workspace) =
            workspace(&["i. Preface.md", "0. Abstract.md", "1. One.md", "Loose.md"]);
        let gap = 0.5 * ROW + 0.5 * crate::sidebar::DIVIDER;

        // Below the divider, above the abstract: the chapter at zero.
        let (x, y) = row_dragged(&workspace, "0. Abstract");
        drag_row(&mut workspace, "Loose", (x, y - gap + 3.0));
        assert_eq!(
            names_in(root.path()),
            [
                "0. Loose.md",
                "1. Abstract.md",
                "2. One.md",
                "i. Preface.md"
            ]
        );

        // Above it: the last front matter.
        let (x, y) = row_dragged(&workspace, "0. Loose");
        drag_row(&mut workspace, "2. One", (x, y - gap - 3.0));
        assert_eq!(
            names_in(root.path()),
            [
                "0. Loose.md",
                "1. Abstract.md",
                "i. Preface.md",
                "ii. One.md"
            ]
        );
    }

    #[test]
    fn a_row_dragged_in_the_tree_moves_its_file_and_renumbers_around_it() {
        let (root, mut workspace) = workspace(&[
            "1. One.md",
            "2. Two.md",
            "3. Three.md",
            "a. Notes.md",
            "Part/1. Inner.md",
        ]);
        std::fs::write(root.path().join("1. One.md"), "See [[3. Three]].\n").expect("written");
        workspace.open(&root.path().join("3. Three.md"));

        // Let go on the upper edge of the first row: the first chapter.
        let (x, y) = row_dragged(&workspace, "1. One");
        drag_row(&mut workspace, "3. Three", (x, y - 0.4 * ROW));
        assert_eq!(
            names_in(root.path()),
            [
                "1. Three.md",
                "2. One.md",
                "3. Two.md",
                "Part",
                "a. Notes.md"
            ]
        );
        assert_eq!(
            workspace.note_path(),
            Some(root.path().join("1. Three.md")),
            "the note follows"
        );
        assert_eq!(
            std::fs::read_to_string(root.path().join("2. One.md")).expect("read"),
            "See [[1. Three]].\n"
        );

        // Just above the first appendix: the first appendix.
        let (x, y) = row_dragged(&workspace, "a. Notes");
        drag_row(&mut workspace, "2. One", (x, y - 0.4 * ROW));
        assert_eq!(
            names_in(root.path()),
            [
                "1. Three.md",
                "2. Two.md",
                "Part",
                "a. One.md",
                "b. Notes.md"
            ]
        );

        // Over the middle of a folder: into it, after what it holds.
        let part = row_dragged(&workspace, "Part");
        drag_row(&mut workspace, "2. Two", part);
        assert_eq!(
            names_in(&root.path().join("Part")),
            ["1. Inner.md", "2. Two.md"]
        );
        assert_eq!(
            workspace.note_path(),
            Some(root.path().join("Part/2. Two.md")),
            "pressed, it opened"
        );
        assert!(
            workspace
                .sidebar
                .expanded
                .contains(&root.path().join("Part")),
            "open to the note"
        );

        // A folder dragged is left open as it was, and beside a chapter is one.
        let (x, y) = row_dragged(&workspace, "1. Three");
        drag_row(&mut workspace, "Part", (x, y + 0.4 * ROW));
        assert_eq!(
            names_in(root.path()),
            ["1. Three.md", "2. Part", "a. One.md", "b. Notes.md"]
        );
        assert!(
            workspace
                .sidebar
                .expanded
                .contains(&root.path().join("2. Part"))
        );
        assert_eq!(
            workspace.note_path(),
            Some(root.path().join("2. Part/2. Two.md"))
        );

        // Undone, the tree is as it was before the last move.
        let mut clipboard = crate::input::tests::Held::default();
        assert!(workspace.key(&Press::of("z", crate::menus::COMMAND), &mut clipboard));
        assert_eq!(
            workspace.note_path(),
            Some(root.path().join("Part/2. Two.md")),
            "the note follows back"
        );
        assert_eq!(
            names_in(root.path()),
            ["1. Three.md", "Part", "a. One.md", "b. Notes.md"]
        );
    }

    #[test]
    fn one_overlay_stands_at_a_time_and_opening_another_closes_it() {
        let (_root, mut workspace) = workspace(&["Note.md"]);
        assert!(workspace.press_secondary(row_named(&workspace, "Note")));
        assert!(workspace.context_menu().is_some(), "the file menu");
        let mut clipboard = crate::input::tests::Held::default();
        assert!(workspace.key(&Press::of("p", crate::menus::COMMAND), &mut clipboard));
        assert!(workspace.quick_open().is_some(), "quick open");
        assert!(
            workspace.context_menu().is_none(),
            "the menu closed under it"
        );
        workspace.show_devices();
        assert!(workspace.quick_open().is_none(), "it closes at once");
        assert!(workspace.wait_for_work());
        assert!(
            workspace.devices().is_some(),
            "the card opens when gathered"
        );
        workspace.show_devices();
        workspace.show_quick_open();
        assert!(!workspace.wait_for_work(), "what opened meanwhile stays");
        assert!(workspace.quick_open().is_some() && workspace.devices().is_none());
    }

    /// Chooses `action` from the file menu of the row named `name`.
    fn choose_from_menu(workspace: &mut Workspace, name: &str, action: FileAction) {
        assert!(workspace.press_secondary(row_named(workspace, name)));
        let menu = workspace.context_menu().expect("the file menu");
        let (_, Some(Offer::File(_, path))) = &menu.entries[0] else {
            panic!("a file's menu");
        };
        let offer = Offer::File(action, path.clone());
        let point = menu.point_of(&offer).expect("offered");
        assert_eq!(menu.offer_at(point), Some(&offer));
        workspace.press(point, false);
        assert!(
            workspace.context_menu().is_none(),
            "a choice closes the menu"
        );
    }

    fn type_name(workspace: &mut Workspace, name: &str) {
        let field = workspace
            .sidebar
            .renaming
            .as_ref()
            .expect("renaming")
            .field
            .clone();
        for _ in field.chars() {
            workspace.edit_rename(&FieldChange::Backspace);
        }
        workspace.edit_rename(&FieldChange::Type(name.to_owned()));
    }

    #[test]
    fn a_new_note_is_made_beside_the_open_one_opened_and_named() {
        let (root, mut workspace) = workspace(&["Part/Start.md", "Loose.md"]);
        workspace.open(&root.path().join("Part/Start.md"));
        workspace.make_new_here(false);
        let untitled = root.path().join("Part/Untitled.md");
        assert!(untitled.exists());
        assert_eq!(workspace.note_path(), Some(untitled.clone()));
        let renaming = workspace.sidebar.renaming.as_ref().expect("renaming");
        assert_eq!(renaming.field, "Untitled");
        type_name(&mut workspace, "Fresh Idea");
        workspace.commit_rename();
        let fresh = root.path().join("Part/Fresh Idea.md");
        assert!(fresh.exists() && !untitled.exists());
        assert_eq!(workspace.note_path(), Some(fresh.clone()));
        assert_eq!(
            workspace.note.as_ref().map(NotePane::name).as_deref(),
            Some("Fresh Idea")
        );
        assert!(workspace.vault.find(&fresh).is_some(), "the tree shows it");

        // A folder made from the menu of a folder goes inside it.
        choose_from_menu(&mut workspace, "Part", FileAction::NewFolder);
        assert!(root.path().join("Part/Untitled").is_dir());
        workspace.cancel_rename();
        assert!(
            root.path().join("Part/Untitled").is_dir(),
            "it keeps its name"
        );
    }

    #[test]
    fn a_rename_from_the_menu_keeps_the_note_open_where_it_was() {
        let (root, mut workspace) = workspace(&["Start.md", "Other.md"]);
        let start = root.path().join("Start.md");
        std::fs::write(&start, "# Start\n\nA note with $x$.\n").expect("written");
        workspace.open(&start);
        let height = workspace.visible_height();
        workspace.note.as_mut().expect("a note").go_to(12, height);
        choose_from_menu(&mut workspace, "Start", FileAction::Rename);
        type_name(&mut workspace, "Renamed");

        // A press on the row being renamed keeps the name being written; a
        // press anywhere else gives it.
        workspace.press(row_named(&workspace, "Start"), false);
        assert!(workspace.sidebar.renaming.is_some());
        workspace.press((40.0, 700.0), false);
        assert!(workspace.sidebar.renaming.is_none());
        let renamed = root.path().join("Renamed.md");
        assert!(renamed.exists() && !start.exists());
        assert_eq!(workspace.note_path(), Some(renamed));
        assert_eq!(workspace.sidebar.active, workspace.note_path());
        let head = workspace
            .note
            .as_ref()
            .expect("a note")
            .editor
            .selection()
            .main()
            .head;
        assert_eq!(head, 12);

        // Another note's name is refused, and both files are kept.
        choose_from_menu(&mut workspace, "Renamed", FileAction::Rename);
        type_name(&mut workspace, "Other");
        workspace.commit_rename();
        let message = workspace.message.clone().unwrap_or_default();
        assert!(message.contains("Rename failed"), "{message}");
        assert!(root.path().join("Renamed.md").exists());
        assert_eq!(
            std::fs::read_to_string(root.path().join("Other.md")).expect("read"),
            "Other.md",
            "the other note is as it was"
        );
    }

    #[test]
    fn a_renamed_folder_takes_the_open_note_and_its_cursor_with_it() {
        let (root, mut workspace) = workspace(&["Part/One.md", "Two.md"]);
        let one = root.path().join("Part/One.md");
        std::fs::write(&one, "# One\n\nSome text to keep a cursor in.\n").expect("written");
        workspace.open(&one);
        let height = workspace.visible_height();
        workspace.note.as_mut().expect("a note").go_to(14, height);
        choose_from_menu(&mut workspace, "Part", FileAction::Rename);
        type_name(&mut workspace, "Book");
        workspace.commit_rename();
        let moved = root.path().join("Book/One.md");
        assert_eq!(workspace.note_path(), Some(moved));
        let pane = workspace.note.as_ref().expect("a note");
        assert_eq!(pane.editor.selection().main().head, 14);
        assert!(
            workspace
                .sidebar
                .expanded
                .contains(&root.path().join("Book"))
        );
        assert!(
            !workspace
                .sidebar
                .expanded
                .contains(&root.path().join("Part"))
        );
    }

    #[test]
    fn a_note_moved_to_the_trash_leaves_the_tree_and_closes_if_open() {
        let (root, mut workspace) = workspace(&["Start.md", "Doomed.md"]);
        workspace.open(&root.path().join("Start.md"));
        choose_from_menu(&mut workspace, "Doomed", FileAction::Trash);
        assert!(!root.path().join("Doomed.md").exists());
        assert!(
            workspace
                .vault
                .find(&root.path().join("Doomed.md"))
                .is_none()
        );
        assert!(workspace.note.is_some(), "another note stays open");
        choose_from_menu(&mut workspace, "Start", FileAction::Trash);
        assert!(workspace.note.is_none());
        assert_eq!(workspace.sidebar.active, None);

        // The vault itself, on no row, is neither renamed nor trashed.
        workspace.act(FileAction::Trash, root.path());
        workspace.act(FileAction::Rename, root.path());
        assert!(root.path().is_dir());
        assert!(workspace.sidebar.renaming.is_none());
    }

    #[test]
    fn a_chapter_trashed_closes_up_its_run_and_the_open_note_follows() {
        let (root, mut workspace) = workspace(&["1. One.md", "2. Two.md", "3. Three.md"]);
        workspace.open(&root.path().join("3. Three.md"));
        choose_from_menu(&mut workspace, "2. Two", FileAction::Trash);

        assert!(!root.path().join("3. Three.md").exists());
        assert_eq!(workspace.note_path(), Some(root.path().join("2. Three.md")));
    }

    #[test]
    fn text_being_composed_is_shown_at_the_caret_while_the_note_has_the_keyboard() {
        let (root, mut workspace) = workspace(&["One.md"]);
        let one = root.path().join("One.md");
        std::fs::write(&one, "First line.\n\nSecond paragraph, longer.\n").expect("written");
        workspace.open(&one);
        let height = workspace.visible_height();
        let (start, _) = workspace.caret_area().expect("the caret");
        workspace.note.as_mut().expect("a note").go_to(20, height);
        let ((x, y), (_, tall)) = workspace.caret_area().expect("the caret");
        assert!(y > start.1 + 0.5 * tall, "it is on the second paragraph");
        let (left, _) = workspace.column_origin();
        assert!(x > left, "{x} beyond {left}");

        assert_eq!(workspace.composing_items().len(), 0);
        workspace.composing = "´".to_owned();
        assert_ne!(workspace.composing_items().len(), 0);

        // In the reader, or while a name is written, the note does not
        // have the keyboard.
        workspace.toggle_reading();
        assert_eq!(workspace.caret_area(), None);
        assert_eq!(workspace.composing_items().len(), 0);
        workspace.toggle_reading();
        workspace.act(FileAction::Rename, &one);
        assert_eq!(workspace.caret_area(), None);
    }

    #[test]
    fn a_note_left_and_opened_again_keeps_its_undo_history_unless_changed_elsewhere() {
        use crate::note::Action;
        use beresta::editor::Command;

        let (root, mut workspace) = workspace(&["One.md", "Two.md"]);
        let one = root.path().join("One.md");
        let type_in = |workspace: &mut Workspace, text: &str| {
            let pane = workspace.note.as_mut().expect("a note");
            pane.editor.set_has_cursor(true);
            pane.key(Action::Type(text.to_owned()), Instant::now());
        };
        workspace.open(&one);
        type_in(&mut workspace, "Typed. ");
        let typed = workspace
            .note
            .as_ref()
            .expect("a note")
            .editor
            .text()
            .to_owned();
        workspace.open(&root.path().join("Two.md"));
        workspace.open(&one);
        let pane = workspace.note.as_mut().expect("a note");
        assert_eq!(pane.editor.text(), typed);
        pane.key(Action::Run(Command::Undo), Instant::now());
        assert_eq!(pane.editor.text(), "One.md", "the typing is undone");

        // Changed elsewhere while it was left, the note starts afresh.
        workspace.open(&root.path().join("Two.md"));
        std::fs::write(&one, "Rewritten elsewhere.\n").expect("written");
        workspace.open(&one);
        let pane = workspace.note.as_mut().expect("a note");
        pane.key(Action::Run(Command::Undo), Instant::now());
        assert_eq!(pane.editor.text(), "Rewritten elsewhere.");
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
    fn quick_presses_count_and_a_press_in_the_margin_takes_the_cursor_away() {
        let (root, mut workspace) = workspace(&["One.md"]);
        std::fs::write(root.path().join("One.md"), "Some words here.").expect("written");
        workspace.open(&root.path().join("One.md"));
        let (x, y) = workspace.column_origin();
        let on_text = (
            x + 40.0,
            y + 2.0 + workspace.note.as_ref().expect("a note").top(),
        );
        let start = Instant::now();
        workspace.press_at(on_text, false, start);
        workspace.release();
        let pane = workspace.note.as_ref().expect("a note");
        assert!(pane.editor.has_cursor() && pane.editor.selection().main().is_empty());
        workspace.press_at(on_text, false, start + Duration::from_millis(150));
        workspace.release();
        let range = workspace
            .note
            .as_ref()
            .expect("a note")
            .editor
            .selection()
            .main();
        assert!(!range.is_empty(), "a double click selects a word");
        workspace.press_at(on_text, false, start + Duration::from_secs(2));
        workspace.drag((on_text.0 + 1.0, on_text.1));
        assert!(!workspace.is_dragging, "a shake is no drag");
        workspace.drag((on_text.0 + 30.0, on_text.1));
        assert!(workspace.is_dragging);
        workspace.drag((on_text.0 + 1.0, on_text.1));
        let range = workspace
            .note
            .as_ref()
            .expect("a note")
            .editor
            .selection()
            .main();
        assert!(range.is_empty(), "a slower press is a click");
        workspace.press_at((x - 10.0, on_text.1), false, start + Duration::from_secs(4));
        workspace.release();
        assert!(!workspace.note.as_ref().expect("a note").editor.has_cursor());
    }

    #[test]
    fn an_empty_desk_shows_the_bark_and_runs_under_the_bars() {
        let (root, mut workspace) = workspace(&["One.md"]);
        let has_bark = |workspace: &mut Workspace| {
            workspace.chrome_items().iter().any(
                |item| matches!(item, Item::Image { path, .. } if path.as_os_str() == backdrop::NAME),
            )
        };
        assert!(has_bark(&mut workspace));
        assert_eq!(workspace.bar_colors(), (DESK, DESK));
        workspace.open(&root.path().join("One.md"));
        assert!(!has_bark(&mut workspace));
        assert_eq!(workspace.bar_colors(), (PAPER, FAINT));
    }

    #[test]
    fn a_message_shown_is_kept_in_the_log() {
        let (root, mut workspace) = workspace(&["One.md"]);
        let log = root.path().join("state").join("log.txt");
        workspace.log = Some(log.clone());
        workspace.say("Something went wrong".to_owned());
        assert_eq!(workspace.message.as_deref(), Some("Something went wrong"));
        let kept = std::fs::read_to_string(&log).expect("the log");
        assert!(kept.ends_with("  Something went wrong\n"), "{kept}");
    }

    #[test]
    fn opening_another_note_saves_the_one_before() {
        let (root, mut workspace) = workspace(&["One.md", "Two.md"]);
        workspace.open(&root.path().join("One.md"));
        let pane = workspace.note.as_mut().expect("a note");
        pane.editor.set_has_cursor(true);
        pane.key(crate::note::Action::Type("!".to_owned()), Instant::now());
        workspace.open(&root.path().join("Two.md"));
        let written = std::fs::read_to_string(root.path().join("One.md")).expect("it reads");
        assert!(written.contains('!'));
    }

    #[test]
    fn a_clash_with_another_editor_is_told_and_its_version_kept() {
        let (root, mut workspace) = workspace(&["One.md"]);
        let note = root.path().join("One.md");
        workspace.open(&note);
        let pane = workspace.note.as_mut().expect("a note");
        pane.editor.set_has_cursor(true);
        pane.key(crate::note::Action::Type("!".to_owned()), Instant::now());
        std::fs::write(&note, "Written in Helix.\n").expect("written");
        workspace.take_in(std::slice::from_ref(&note));
        // The message names the path as the system writes it, `\` on Windows.
        let message = workspace
            .message
            .clone()
            .unwrap_or_default()
            .replace('\\', "/");
        assert!(message.contains("_outside/One.md"), "{message}");
        workspace.save();
        let saved = std::fs::read_to_string(&note).expect("read");
        assert!(saved.contains('!'), "this side is saved");
        let kept = std::fs::read_to_string(root.path().join("_outside/One.md")).expect("kept");
        assert_eq!(kept, "Written in Helix.");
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

    /// A point on the library's spot `wanted`, sought down the middle of the
    /// list and then of the sidebar.
    fn point_on_spot(workspace: &Workspace, wanted: &Spot) -> (f32, f32) {
        let view = workspace.library.as_ref().expect("the library");
        let desk = workspace.desk();
        let middle = desk.0 + 0.5 * desk.2;
        let points = (0..800_u16).map(|y| (middle, f32::from(y)));
        let side = (0..800_u16).map(|y| (40.0, f32::from(y)));
        points
            .chain(side)
            .find(|point| view.spot_at(*point, desk).as_ref() == Some(wanted))
            .expect("the spot is drawn")
    }

    // A link is made the Unix way; Windows's links need rights a test lacks.
    #[cfg(unix)]
    #[test]
    fn the_library_is_found_among_the_projects_the_platform_names() {
        let library = crate::library::tests::library_of_three();
        let projects = tempfile::tempdir().expect("a folder");
        std::os::unix::fs::symlink(library.path(), projects.path().join("Library"))
            .expect("linked");
        let project = projects.path().join("Notes");
        std::fs::create_dir_all(project.join(".beresta")).expect("made");
        std::fs::write(project.join("One.md"), "# One\n").expect("written");
        let mut workspace = Workspace::new(&project, (1200.0, 800.0));

        // Without the folder named, a test's workspace has no library.
        workspace.toggle_library();
        assert!(!workspace.is_library_shown());
        workspace.projects = Some(projects.path().to_owned());
        workspace.toggle_library();
        assert!(workspace.is_library_shown());
        let view = workspace.library.as_ref().expect("the library");
        assert_eq!(view.library.root, projects.path().join("Library"));
    }

    // A link is made the Unix way; Windows's links need rights a test lacks.
    #[cfg(unix)]
    #[test]
    fn a_cited_work_without_its_file_in_the_project_opens_from_the_library() {
        let library = crate::library::tests::library_of_three();
        let projects = tempfile::tempdir().expect("a folder");
        std::os::unix::fs::symlink(library.path(), projects.path().join("Library"))
            .expect("linked");
        let project = projects.path().join("Notes");
        std::fs::create_dir_all(project.join(".beresta/profiles")).expect("made");
        std::fs::write(project.join("Two.md"), "# Two\n").expect("written");
        let pdf = beresta::build::build(&project.join("Two.md"), None)
            .expect("the note builds")
            .output;
        std::fs::copy(&pdf, library.path().join("page.pdf")).expect("copied");
        std::fs::write(
            project.join("+references.toml"),
            "[[papers]]\nhandle = \"page-1993\"\nyear = 1993\n",
        )
        .expect("written");
        std::fs::write(
            project.join("+document.toml"),
            "[document]\nreferences = \"+references.toml\"\n",
        )
        .expect("written");
        let one = project.join("One.md");
        std::fs::write(&one, "See [@page-1993].\n").expect("written");
        let mut workspace = Workspace::new(&project, (1200.0, 800.0));
        workspace.projects = Some(projects.path().to_owned());
        workspace.open(&one);

        let point = point_on(&workspace, "[@page");
        assert!(workspace.follow(point), "the citation leads somewhere");
        let shown = workspace.shown_file().expect("a file is shown");
        assert_eq!(
            std::fs::canonicalize(shown).expect("there"),
            std::fs::canonicalize(library.path().join("page.pdf")).expect("there")
        );
    }

    #[test]
    fn a_work_whose_file_arrives_is_drawn_as_here() {
        let folder = crate::library::tests::library_of_three();
        let file = folder.path().join("page.pdf");
        std::fs::remove_file(&file).expect("not yet here");
        let mut workspace = Workspace::new(folder.path(), (1200.0, 800.0));
        let is_here = |workspace: &Workspace| {
            let view = workspace.library.as_ref().expect("the library");
            let work = view.library.work("page-1993").expect("page");
            view.is_here(work)
        };
        assert!(!is_here(&workspace));

        std::fs::write(&file, "%PDF-1.7\n").expect("arrived");
        // Told by its real path, as a sync and the watcher tell it.
        let real = std::fs::canonicalize(&file).expect("there");
        assert!(workspace.take_in(&[real]));
        assert!(is_here(&workspace));
    }

    #[test]
    fn a_library_opened_before_it_arrived_opens_to_its_works_when_it_does() {
        let folder = crate::library::tests::library_of_three();
        let marker = folder.path().join(".beresta/library.toml");
        let kept = std::fs::read(&marker).expect("read");
        std::fs::remove_file(&marker).expect("not yet here");
        let mut workspace = Workspace::new(folder.path(), (1200.0, 800.0));
        assert!(!workspace.is_library_shown());

        std::fs::write(&marker, kept).expect("arrived");
        let real = std::fs::canonicalize(&marker).expect("there");
        assert!(workspace.take_in(&[real]));
        assert!(workspace.is_library_shown());
    }

    #[test]
    fn a_press_on_a_work_opens_it_and_a_right_press_groups_it() {
        let folder = crate::library::tests::library_of_three();
        let project = tempfile::tempdir().expect("a folder");
        std::fs::create_dir_all(project.path().join(".beresta/profiles")).expect("made");
        std::fs::write(project.path().join("Two.md"), "# Two\n").expect("written");
        let pdf = beresta::build::build(&project.path().join("Two.md"), None)
            .expect("the note builds")
            .output;
        std::fs::copy(&pdf, folder.path().join("page.pdf")).expect("copied");
        let mut workspace = Workspace::new(folder.path(), (1200.0, 800.0));
        let _ = workspace.chrome_items();

        // The articles shelf, then the one article on it.
        let articles = point_on_spot(&workspace, &Spot::Side(SideRow::Shelf(Shelf::Articles)));
        workspace.press(articles, false);
        let view = workspace.library.as_ref().expect("the library");
        assert_eq!(view.found.len(), 1);
        let work = point_on_spot(&workspace, &Spot::Work(0));
        assert!(workspace.press_secondary(work));
        let menu = workspace.context_menu().expect("the work's menu");
        let offer = Offer::Library(LibraryOffer::NewGroupWith("page-1993".to_owned()));
        let at = menu.point_of(&offer).expect("offered");
        workspace.press(at, false);
        let mut clipboard = crate::input::tests::Held::default();
        for _ in 0.."New Group".len() {
            workspace.key(
                &Press {
                    key: Key::Named(NamedKey::Backspace),
                    text: None,
                    modifiers: crate::keys::Modifiers::NONE,
                },
                &mut clipboard,
            );
        }
        workspace.key(&Press::typed("Holography"), &mut clipboard);
        let group = point_on_spot(
            &workspace,
            &Spot::Side(SideRow::Group("New Group".to_owned())),
        );
        // A press elsewhere gives the group its name.
        workspace.press(articles, false);
        let groups = std::fs::read_to_string(folder.path().join("+groups.toml")).expect("written");
        assert!(
            groups.contains("Holography") && groups.contains("page-1993"),
            "{groups}"
        );
        assert!(group.1 > 0.0);

        workspace.press(work, false);
        assert!(!workspace.is_library_shown());
        assert_eq!(
            workspace
                .shown_file()
                .and_then(|path| std::fs::canonicalize(path).ok()),
            std::fs::canonicalize(folder.path().join("page.pdf")).ok()
        );
        assert_ne!(workspace.desk_shows(), Desk::Library);
        workspace.show_desk(Desk::Library);
        assert!(workspace.is_library_shown());
    }

    #[test]
    fn a_pdf_opens_in_pages_in_place_of_the_note_and_a_note_opens_after_it() {
        let (root, mut workspace) = workspace(&["One.md", "Two.md"]);
        std::fs::create_dir_all(root.path().join(".beresta/profiles")).expect("the anchor is made");
        let pdf = beresta::build::build(&root.path().join("Two.md"), None)
            .expect("the note builds")
            .output;
        workspace.open(&root.path().join("One.md"));
        workspace.open(&pdf);
        assert!(workspace.note.is_none());
        assert_eq!(workspace.shown_file(), Some(pdf.clone()));
        assert!(
            workspace.title().starts_with("Two.pdf"),
            "{}",
            workspace.title()
        );
        workspace.toggle_pages();
        assert!(
            workspace.paged.is_some(),
            "a PDF has no note to turn back to"
        );
        workspace.open(&root.path().join("One.md"));
        assert!(
            workspace.paged.is_none(),
            "a note after a PDF opens as a note"
        );
        assert_eq!(workspace.note_path(), Some(root.path().join("One.md")));
    }

    #[test]
    fn a_window_fitted_to_the_document_is_the_page_and_a_little_more() {
        let (root, mut workspace) = workspace(&["One.md"]);
        workspace.open(&root.path().join("One.md"));
        let page = workspace.note.as_ref().expect("a note").style.page.size.0;
        let alone = workspace.fitting_width(false);
        assert!(workspace.sidebar.is_hidden);
        assert!(
            (alone - page - 2.0 * PAGE_CUSHION).abs() < 0.01,
            "{alone} {page}"
        );
        let with_files = workspace.fitting_width(true);
        assert!(!workspace.sidebar.is_hidden);
        assert!((with_files - alone - WIDTH).abs() < 0.01);
        workspace.zoom_to(workspace.zoom_step + 1);
        let zoomed = workspace.fitting_width(false);
        assert!((zoomed - workspace.zoom() * page - 2.0 * PAGE_CUSHION).abs() < 0.01);
    }

    /// The window point amid what is drawn of the first `mark` in the
    /// open note's text.
    fn point_on(workspace: &Workspace, mark: &str) -> (f32, f32) {
        let pane = workspace.note.as_ref().expect("a note");
        let start = pane.editor.text().find(mark).expect("the mark");
        let carets: Vec<_> = (start..=start + mark.len())
            .filter_map(|offset| pane.view.caret(offset))
            .collect();
        let (first, last) = (
            carets.first().expect("drawn"),
            carets.last().expect("drawn"),
        );
        let (x, y) = workspace.column_origin();
        let zoom = workspace.zoom();

        (
            x + zoom * f32::midpoint(first.x, last.x),
            y + zoom * (first.top + 0.5 * first.height),
        )
    }

    #[test]
    fn the_sync_light_ends_the_status_bar_and_tells_what_the_sync_did_on_hover() {
        let (root, mut workspace) =
            workspace(&["Book/.beresta/profiles/article.toml", "Book/1. One.md"]);
        workspace.open(&root.path().join("Book/1. One.md"));
        let status =
            |workspace: &mut Workspace| -> Vec<(String, beresta::document::layout::units::Color)> {
                workspace
                    .status_bar()
                    .iter()
                    .filter_map(|item| match item {
                        Item::Text { run, .. } => Some((run.text.to_string(), run.color)),
                        _ => None,
                    })
                    .collect()
            };
        let has_light = |texts: &[(String, beresta::document::layout::units::Color)]| {
            texts.iter().any(|(text, _)| text == LIGHT)
        };
        assert!(!has_light(&status(&mut workspace)), "dark before any sync");
        let (left, _, width, _) = workspace.desk();
        let on_light = (left + width - 10.0, workspace.size.1 - 0.5 * STATUS);
        assert_eq!(
            workspace.control_at(on_light),
            None,
            "and nothing to point at"
        );

        // Conflicts: a red light, and the count beside it.
        let now = Instant::now();
        workspace.light.begin(now, false);
        workspace.light.end(
            now,
            &crate::sync::Outcome {
                synced: 1,
                sent: 1,
                written: vec![PathBuf::from("Book/1. One.md")],
                received: vec!["iPad".to_owned()],
                conflicts: vec![PathBuf::from("Book/1. One.md")],
                ..crate::sync::Outcome::default()
            },
        );
        let texts = status(&mut workspace);
        // The right side is laid from the window's edge inward, so the
        // rightmost text comes first.
        assert_eq!(texts[0], (LIGHT.to_owned(), crate::light::RED), "{texts:?}");
        assert_eq!(texts[1].0, "1 conflict");

        // On the light, what the sync did takes the place of the counts.
        assert_eq!(workspace.control_at(on_light), Some(Control::Sync));
        workspace.hover(on_light);
        let texts = status(&mut workspace);
        assert_eq!(texts[1].0, "1 conflict to settle", "{texts:?}");
        assert!(!texts.iter().any(|(text, _)| text.ends_with("words")));
        // Pressing it does nothing; the light only tells.
        workspace.press(on_light, false);
        assert_eq!(
            workspace.note_path(),
            Some(root.path().join("Book/1. One.md"))
        );
        assert!(workspace.context_menu().is_none());
    }

    #[test]
    fn a_profile_chosen_from_the_status_bar_sets_every_note_its_project_has_it_for() {
        let (root, mut workspace) = workspace(&[
            "Book/.beresta/profiles/article.toml",
            "Book/.beresta/profiles/book.toml",
            "Book/1. One.md",
            "Book/2. Two.md",
            "Loose/.beresta/profiles/article.toml",
            "Loose/Other.md",
        ]);
        let book = root.path().join("Book");
        std::fs::write(book.join(".beresta/profiles/article.toml"), "").expect("written");
        std::fs::write(
            book.join(".beresta/profiles/book.toml"),
            "[typography]\nbase_size = \"14pt\"\n\n[layout]\npaper_size = \"a5\"\n",
        )
        .expect("written");
        std::fs::write(root.path().join("Loose/.beresta/profiles/article.toml"), "")
            .expect("written");
        workspace.open(&book.join("1. One.md"));
        let pane = workspace.note.as_ref().expect("a note");
        let names: Vec<&str> = pane
            .profiles
            .iter()
            .map(|listed| listed.name.as_str())
            .collect();
        assert_eq!(
            names[..4],
            [
                "beresta:article",
                "beresta:book",
                "user:article",
                "user:book"
            ],
            "beresta's own, then the project's"
        );
        assert_eq!(
            (pane.profile.as_str(), workspace.shown().profile),
            ("user:article", Some(2))
        );
        let size = |workspace: &Workspace| workspace.note.as_ref().expect("a note").style.text.size;
        let default_size = size(&workspace);

        let (left, top) = workspace.profile_button().origin;
        let status = top + 10.0;
        let left = left + 10.0;
        assert_eq!(workspace.control_at((left, status)), Some(Control::Profile));
        workspace.press((left, status), false);
        let menu = workspace.context_menu().expect("the profiles");
        let texts: Vec<&str> = menu.entries.iter().map(|(text, _)| text.trim()).collect();
        assert_eq!(
            texts[..7],
            [
                "Beresta",
                "Article",
                "Book",
                "User",
                "✓ article",
                "book",
                "External"
            ]
        );
        assert!(texts.contains(&"Physical Review"));
        let point = menu
            .point_of(&Offer::Profile("user:book".to_owned()))
            .expect("offered");
        workspace.press(point, false);
        let pane = workspace.note.as_ref().expect("a note");
        assert_eq!(pane.profile, "user:book");
        assert_eq!(pane.profile_in_force(), Some("user:book"));
        assert!(size(&workspace) > default_size);
        assert_eq!(workspace.shown().profile, Some(3));

        workspace.show(View::Desk(Desk::Pages));
        assert_eq!(
            workspace.shown().desk,
            Desk::Pages,
            "{:?}",
            workspace.message
        );
        let paper = workspace.paged.as_ref().expect("the pages").page_size;
        assert!(
            paper.0 < 500.0,
            "the pages are laid out through the profile: {paper:?}"
        );
        workspace.show(View::Desk(Desk::Editor));
        workspace.open(&book.join("2. Two.md"));
        assert_eq!(
            workspace.note.as_ref().expect("a note").profile,
            "user:book"
        );
        workspace.open(&root.path().join("Loose/Other.md"));
        let pane = workspace.note.as_ref().expect("a note");
        assert_eq!(
            pane.profile, "user:article",
            "a project without it keeps its own"
        );
        assert_eq!(pane.profile_in_force(), None);
    }

    /// A workspace open on `text` in a project whose references name
    /// Gerard 't Quillfeather, with the writer's words kept in the vault's
    /// `config/`; the vault, and the project's root.
    fn spelled_among_references(text: &str) -> (tempfile::TempDir, Workspace, PathBuf) {
        let (root, mut workspace) =
            workspace(&["Book/.beresta/profiles/article.toml", "Book/One.md"]);
        let book = root.path().join("Book");
        std::fs::write(book.join(".beresta/profiles/article.toml"), "").expect("written");
        std::fs::write(
            book.join("+document.toml"),
            "[document]\nreferences = \"works.toml\"\n",
        )
        .expect("written");
        std::fs::write(
            book.join("works.toml"),
            "[[papers]]\nhandle = \"thooft-1974\"\nauthors = \"Gerard 't Quillfeather\"\ntitle = \"GR\"\n",
        )
        .expect("written");
        std::fs::write(book.join("One.md"), text).expect("written");
        workspace.spelling = Spelling::new(Some(root.path().join("config/lexicon")));
        workspace.open(&book.join("One.md"));

        (root, workspace, book)
    }

    #[test]
    fn a_misspelled_word_is_marked_and_a_right_click_corrects_learns_or_ignores_it() {
        let text = "The fiber is recieved, as Quillfeather says, the quindles wrnog.\n";
        let (_root, mut workspace, book) = spelled_among_references(text);
        let marked = |workspace: &mut Workspace| -> Vec<String> {
            let text = workspace
                .note
                .as_ref()
                .expect("a note")
                .editor
                .text()
                .to_owned();
            workspace
                .misspellings()
                .into_iter()
                .map(|word| text[word].to_owned())
                .collect()
        };
        assert_eq!(marked(&mut workspace), ["recieved", "quindles", "wrnog"]);

        let choose = |workspace: &mut Workspace, word: &str, offer: &dyn Fn(&Offer) -> bool| {
            assert!(workspace.press_secondary(point_on(workspace, word)));
            let menu = workspace.context_menu().expect("the spelling menu");
            let chosen = menu
                .entries
                .iter()
                .find_map(|(_, each)| each.as_ref().filter(|each| offer(each)))
                .cloned()
                .expect("offered");
            let point = menu.point_of(&chosen).expect("drawn");
            workspace.press(point, false);
            assert!(workspace.context_menu().is_none());
        };
        choose(
            &mut workspace,
            "recieved",
            &|offer| matches!(offer, Offer::Respell { to, .. } if to == "received"),
        );
        let pane = workspace.note.as_ref().expect("a note");
        assert_eq!(
            pane.editor.text(),
            text.replace("recieved", "received").trim_end()
        );
        let menu_of = |workspace: &mut Workspace, word: &str| -> Vec<String> {
            assert!(workspace.press_secondary(point_on(workspace, word)));
            let texts = workspace
                .take_context_menu()
                .expect("the spelling menu")
                .entries
                .into_iter()
                .map(|(text, _)| text)
                .collect();
            texts
        };
        let texts = menu_of(&mut workspace, "quindles");
        assert!(
            texts.ends_with(&[
                "Learn for This Project".to_owned(),
                "Learn for Every Project".to_owned(),
                "Ignore Spelling".to_owned()
            ]),
            "{texts:?}"
        );
        choose(&mut workspace, "quindles", &|offer| {
            matches!(offer, Offer::Learn(_, Place::Project))
        });
        assert_eq!(
            std::fs::read_to_string(book.join(".beresta/lexicon/learned.txt"))
                .ok()
                .as_deref(),
            Some("quindles\n")
        );
        choose(&mut workspace, "wrnog", &|offer| {
            matches!(offer, Offer::Ignore(_))
        });
        assert_eq!(marked(&mut workspace), Vec::<String>::new());

        let pane = workspace.note.as_mut().expect("a note");
        let at = pane.editor.text().len();
        pane.editor.replace(at, at, " anothr");
        pane.editor.set_has_cursor(true);
        pane.relayout();
        assert_eq!(
            marked(&mut workspace),
            Vec::<String>::new(),
            "not while it is written"
        );
        let pane = workspace.note.as_mut().expect("a note");
        pane.editor.select(0, 0);
        assert_eq!(marked(&mut workspace), ["anothr"]);
        workspace.spelling.is_on = false;
        assert_eq!(marked(&mut workspace), Vec::<String>::new());
        assert!(!workspace.shown().is_spelling);
    }

    #[test]
    fn a_followed_link_opens_its_note_its_figure_its_work_or_its_address() {
        let root = tempfile::tempdir().expect("a temporary directory");
        let write = |name: &str, text: &str| {
            let path = root.path().join(name);
            std::fs::create_dir_all(path.parent().expect("a folder")).expect("it is made");
            std::fs::write(path, text).expect("it is written");
        };
        write(".beresta/profiles/book.toml", "");
        write(
            "+document.toml",
            "[document]\nreferences = \"library.toml\"\n",
        );
        write(
            "library.toml",
            "[[papers]]\nhandle = \"page-1993\"\nfile_name = \"Two.pdf\"\n\n\
             [[papers]]\nhandle = \"kogut-susskind-1975\"\narxiv = \"hep-lat/0001\"\n",
        );
        write(
            "One.md",
            "See [[Two]], [[Three]], [@fig:ray], [@page-1993], [@kogut-susskind-1975], \
             [the site](https://example.org), and [the other](Two.md).\n",
        );
        write("Notes/Three.md", "Three.\n");
        let two = "# Two\n\nWords.\n\n::: figure ray.svg\n\nA ray.\n\n:::\n";
        write("Two.md", two);
        let pdf = beresta::build::build(&root.path().join("Two.md"), None)
            .expect("the note builds")
            .output;
        let mut workspace = Workspace::new(root.path(), (1200.0, 800.0));
        let one = root.path().join("One.md");
        let follow = |workspace: &mut Workspace, mark: &str| {
            workspace.open(&one);
            let point = point_on(workspace, mark);
            assert!(workspace.follow(point), "{mark} leads somewhere");
        };

        follow(&mut workspace, "[[Two");
        assert_eq!(workspace.note_path(), Some(root.path().join("Two.md")));
        follow(&mut workspace, "[[Three");
        assert_eq!(
            workspace.note_path(),
            Some(root.path().join("Notes/Three.md"))
        );
        follow(&mut workspace, "[@fig:ray");
        assert_eq!(workspace.note_path(), Some(root.path().join("Two.md")));
        let pane = workspace.note.as_ref().expect("a note");
        assert_eq!(
            pane.editor.selection().main().head,
            two.find(":::").expect("the figure")
        );
        follow(&mut workspace, "[@page");
        assert_eq!(
            workspace.shown_file(),
            Some(std::fs::canonicalize(&pdf).expect("it is there"))
        );
        follow(&mut workspace, "[@kogut");
        assert_eq!(
            workspace.take_effects(),
            [Effect::Open(
                "https://arxiv.org/abs/hep-lat/0001".to_owned()
            )]
        );
        follow(&mut workspace, "the site");
        assert_eq!(
            workspace.take_effects(),
            [Effect::Open("https://example.org".to_owned())]
        );
        follow(&mut workspace, "the other");
        assert_eq!(workspace.note_path(), Some(root.path().join("Two.md")));
        workspace.open(&one);
        assert!(
            !workspace.follow(point_on(&workspace, "See")),
            "plain words lead nowhere"
        );
    }

    #[test]
    fn the_outline_takes_the_sidebar_and_a_click_on_a_heading_goes_to_it() {
        let (root, mut workspace) = workspace(&["One.md"]);
        let text = "# One\n\nWords.\n\n## Two\n\nMore.\n\n## Three\n\nLast.\n";
        std::fs::write(root.path().join("One.md"), text).expect("the note is written");
        workspace.open(&root.path().join("One.md"));
        workspace.show_search();
        workspace.sidebar.is_hidden = true;
        workspace.toggle_panel(Panel::Outline);
        assert!(workspace.outline().is_some() && workspace.search().is_none());
        assert!(
            !workspace.sidebar.is_hidden,
            "the outline shows the sidebar"
        );
        assert_eq!(workspace.headings().len(), 3);
        let row = |n: f32| (40.0, crate::list::List::rows_top() + 6.0 + (n + 0.5) * ROW);
        workspace.press(row(2.0), false);
        let head = workspace
            .note
            .as_ref()
            .expect("a note")
            .editor
            .selection()
            .main()
            .head;
        assert_eq!(head, text.find("## Three").expect("the heading"));
        workspace.show_search();
        assert!(
            workspace.outline().is_none(),
            "the search takes the sidebar back"
        );
        workspace.toggle_panel(Panel::Outline);
        workspace.toggle_panel(Panel::Outline);
        assert!(workspace.outline().is_none());
    }

    #[test]
    fn work_overtaken_or_no_longer_wanted_is_not_taken_in() {
        use crate::work::Done;
        let (_root, mut workspace) = workspace(&["One.md"]);
        workspace.refresh_problems();
        workspace.refresh_problems();
        workspace.wait_for_work();
        let overtaken = Done::Problems {
            asked: 1,
            found: (
                vec![beresta::issues::Issue::new("/x.md", "overtaken")],
                PathBuf::from("/"),
            ),
        };
        assert!(!workspace.take_in_done(vec![overtaken]));
        assert!(workspace.problems.0.is_empty(), "the latest asking stands");
        let elsewhere = Done::Devices {
            vault: PathBuf::from("/elsewhere"),
            card: crate::devices::Devices::of(&[], 0),
        };
        assert!(!workspace.take_in_done(vec![elsewhere]));
        assert!(workspace.devices().is_none(), "a vault since left");
    }

    #[test]
    fn the_problems_gather_behind_a_dot_and_a_click_goes_to_each() {
        let (root, mut workspace) = workspace(&["One.md", ".beresta/"]);
        let text = "# One\n\nWords.\n\nSee [@eq:missing] here.\n";
        std::fs::write(root.path().join("One.md"), text).expect("the note is written");
        workspace.open(&root.path().join("One.md"));
        assert!(workspace.wait_for_work(), "the problems come in");
        let missing = workspace
            .problems
            .0
            .iter()
            .position(|problem| problem.message.contains("eq:missing"))
            .expect("the reference that names nothing is a problem");
        assert_eq!(workspace.problems.0[missing].line, Some(5));

        // The dot ends the status bar, and opens the list.
        let (left, _, width, _) = workspace.desk();
        let dot = (left + width - 10.0, workspace.size.1 - 10.0);
        assert_eq!(workspace.control_at(dot), Some(Control::Problems));
        workspace.press(dot, false);
        assert_eq!(workspace.panel_shows(), Panel::Problems);

        // A row leads to its line.
        let row = (
            40.0,
            crate::list::List::rows_top()
                + 6.0
                + (f32::from(u16::try_from(missing).expect("few problems")) + 0.5)
                    * crate::problems::ROW,
        );
        workspace.press(row, false);
        let head = workspace
            .note
            .as_ref()
            .expect("a note")
            .editor
            .selection()
            .main()
            .head;
        assert_eq!(head, text.find("See").expect("the line"));

        // Mended on disk, the problem goes.
        std::fs::write(root.path().join("One.md"), "# One\n\nWords.\n").expect("mended");
        workspace.take_in(&[root.path().join("One.md")]);
        workspace.wait_for_work();
        assert!(
            workspace
                .problems
                .0
                .iter()
                .all(|problem| !problem.message.contains("eq:missing")),
            "{:?}",
            workspace.problems.0
        );
    }

    /// A long note, with headings far apart, open in a workspace showing
    /// the outline.
    fn long_note() -> (tempfile::TempDir, Workspace, String) {
        let (root, mut workspace) = workspace(&["One.md", ".beresta/"]);
        let filler = "Words enough to fill a line of the page and then some more. ".repeat(30);
        let text = format!(
            "# One\n\n{filler}\n\n{filler}\n\n## Two\n\n{filler}\n\n{filler}\n\n## Three\n\n{filler}\n\nEnd.\n"
        );
        std::fs::write(root.path().join("One.md"), &text).expect("the note is written");
        workspace.open(&root.path().join("One.md"));
        workspace.toggle_panel(Panel::Outline);

        (root, workspace, text)
    }

    /// A project of two notes, each a page or more, the second open.
    fn two_notes() -> (tempfile::TempDir, Workspace, String) {
        let (root, mut workspace) = workspace(&["1. One.md", "2. Two.md", ".beresta/"]);
        let filler = "Words enough to fill a line of the page and then some more. ".repeat(30);
        let one = format!("# One\n\n{filler}\n\n{filler}\n\n{filler}\n");
        let two = format!("# Two\n\n{filler}\n\nThe second note's last words.\n");
        std::fs::write(root.path().join("1. One.md"), one).expect("the first note");
        std::fs::write(root.path().join("2. Two.md"), &two).expect("the second note");
        workspace.open(&root.path().join("2. Two.md"));

        (root, workspace, two)
    }

    #[test]
    fn a_project_moved_by_a_sync_takes_the_open_note_and_its_unsaved_words_with_it() {
        let (root, mut workspace) = workspace(&["Old/Book/.beresta/", "Old/Book/1. One.md"]);
        let from = root.path().join("Old/Book");
        let to = root.path().join("New/Book");
        workspace.open(&from.join("1. One.md"));
        if let Some(pane) = workspace.note.as_mut() {
            pane.go_to(0, 600.0);
            pane.paste("Unsaved. ", Instant::now());
            assert!(pane.is_dirty(), "the words are not yet saved");
        }
        // The sync moved the folder while the note had words not yet saved.
        std::fs::create_dir_all(root.path().join("New")).expect("made");
        std::fs::rename(&from, &to).expect("moved");
        std::fs::remove_dir(root.path().join("Old")).expect("left empty");

        workspace.follow_moves(&[(from.clone(), to.clone())]);

        assert_eq!(workspace.note_path(), Some(to.join("1. One.md")));
        let saved = std::fs::read_to_string(to.join("1. One.md")).expect("saved");
        assert!(saved.contains("Unsaved. "), "{saved}");
        assert!(
            !root.path().join("Old").exists(),
            "nothing is written at the old place"
        );
    }

    #[test]
    fn the_pages_show_the_whole_document_at_the_open_note() {
        let (_root, mut workspace, two) = two_notes();
        workspace.show_pages();
        let paged = workspace.paged.as_ref().expect("the pages");
        let notes: std::collections::BTreeSet<_> = paged
            .view
            .pages
            .iter()
            .flat_map(|page| page.marks.iter().map(|mark| mark.written.note.clone()))
            .collect();
        assert_eq!(notes.len(), 2, "both notes are laid out: {notes:?}");
        let (n, _) = paged
            .view
            .place_of(Path::new("2. Two.md"), two.find("# Two").expect("written"))
            .expect("the open note is on the pages");
        assert!(n > 0, "the second note begins on a later page");
        let shown = paged.view.visible();
        assert!(
            shown.contains(&n),
            "the pages open at it: {shown:?}, page {n}"
        );
    }

    #[test]
    fn a_papers_pages_hold_that_paper_alone() {
        let (root, mut workspace) = workspace(&[
            "1. Notes.md",
            "Paper/+document.toml",
            "Paper/1. Start.md",
            ".beresta/",
        ]);
        std::fs::write(root.path().join("Paper/1. Start.md"), "# Start\n\nText.\n")
            .expect("the paper's note");
        std::fs::write(root.path().join("Paper/+document.toml"), "[document]\n")
            .expect("the paper's document file");
        workspace.open(&root.path().join("Paper/1. Start.md"));
        workspace.show_pages();
        let paged = workspace.paged.as_ref().expect("the pages");
        let notes: std::collections::BTreeSet<_> = paged
            .view
            .pages
            .iter()
            .flat_map(|page| page.marks.iter().map(|mark| mark.written.note.clone()))
            .collect();
        assert_eq!(
            notes.into_iter().collect::<Vec<_>>(),
            [PathBuf::from("Paper/1. Start.md")],
            "the paper's own note, not the project's others"
        );
    }

    #[test]
    fn a_papers_heading_and_its_document_title_follow_whichever_was_edited_last() {
        let (root, mut workspace) =
            workspace(&["Paper/+document.toml", "Paper/1. Start.md", ".beresta/"]);
        let note = root.path().join("Paper/1. Start.md");
        let document = root.path().join("Paper/+document.toml");
        std::fs::write(&note, "# Start\n\nText.\n").expect("the paper's note");
        std::fs::write(&document, "[document]\ntitle = \"Start\"\n").expect("its document file");
        workspace.open(&note);
        let pane = workspace.note.as_mut().expect("the note");
        pane.editor.set_text("# Links That Emerge\n\nText.\n");
        workspace.save();
        assert_eq!(
            std::fs::read_to_string(&document).expect("read"),
            "[document]\ntitle = \"Links That Emerge\"\n",
            "the heading saved gives the document its title"
        );

        std::fs::write(&document, "[document]\ntitle = \"Emergent Links\"\n").expect("written");
        workspace.take_in(std::slice::from_ref(&document));
        assert!(
            std::fs::read_to_string(&note)
                .expect("read")
                .starts_with("# Emergent Links\n\nText.\n")
        );
        assert!(
            workspace
                .note
                .as_ref()
                .expect("the note")
                .editor
                .text()
                .starts_with("# Emergent Links"),
            "the open note shows the title the document was given"
        );
    }

    #[test]
    fn a_reference_a_link_and_a_wikilink_on_the_pages_are_followed_there() {
        let filler = "A paragraph of words that fills the page, line after line. ".repeat(12);
        let one = format!(
            "See [@eq:gauss], [the site](https://example.org), and [[2. Two]].\n\n{}\
             $$\na = b\n$$ {{#gauss numbered = true}}\n",
            format!("{filler}\n\n").repeat(12)
        );
        let (root, mut workspace) = workspace(&["1. One.md", "2. Two.md", ".beresta/"]);
        std::fs::write(root.path().join("1. One.md"), one).expect("the first note");
        std::fs::write(root.path().join("2. Two.md"), "# Two\n\nWords.\n").expect("the second");
        workspace.open(&root.path().join("1. One.md"));
        workspace.show_pages();
        let press_on = |workspace: &mut Workspace, wanted: &Leads| {
            let paged = workspace.paged.as_mut().expect("the pages");
            paged.view.scroll = 0.0;
            let zoom = paged.view.zoom;
            let (left, top) = paged.view.page_origin(0);
            let (x, y) = paged.view.pages[0]
                .items
                .iter()
                .find_map(|item| match item {
                    Item::Link {
                        origin,
                        size,
                        leads,
                    } if leads.as_ref() == wanted => Some((
                        f64::from(origin.0 + 0.5 * size.0),
                        f64::from(origin.1 + 0.5 * size.1),
                    )),
                    _ => None,
                })
                .expect("the link is on the first page");
            let (desk_left, desk_top, _, _) = workspace.desk();
            #[allow(clippy::cast_possible_truncation, reason = "a point in the window")]
            let point = (
                desk_left + (left + x * zoom) as f32,
                desk_top + (top + y * zoom) as f32,
            );
            assert!(workspace.press(point, false), "{wanted:?} leads somewhere");
        };

        press_on(&mut workspace, &Leads::Key("eq:gauss".to_owned()));
        let paged = workspace.paged.as_ref().expect("the pages stay");
        assert!(paged.view.scroll > 0.0, "the pages are at the equation");
        press_on(
            &mut workspace,
            &Leads::Address("https://example.org".to_owned()),
        );
        assert_eq!(
            workspace.take_effects(),
            [Effect::Open("https://example.org".to_owned())]
        );
        press_on(&mut workspace, &Leads::Note("2. Two".to_owned()));
        assert_eq!(workspace.note_path(), Some(root.path().join("2. Two.md")));
        assert!(
            workspace.paged.is_some(),
            "the pages stay, now of the note followed"
        );
    }

    #[test]
    fn a_press_on_the_pages_leaves_them_shown_and_the_note_as_it_was() {
        let (_root, mut workspace, _two) = two_notes();
        workspace.show_pages();
        let paged = workspace.paged.as_mut().expect("the pages");
        paged.view.scroll = 0.0;
        let (left, top) = paged.view.page_origin(0);
        let (desk_left, desk_top, _, _) = workspace.desk();
        let zoom = workspace.paged.as_ref().expect("the pages").view.zoom;
        #[allow(clippy::cast_possible_truncation, reason = "a point in the window")]
        let point = (
            desk_left + (left + 100.0 * zoom) as f32,
            desk_top + (top + 200.0 * zoom) as f32,
        );
        let opened = workspace.note_path();
        workspace.press(point, false);
        workspace.press(point, false);

        assert!(workspace.paged.is_some(), "the pages stay");
        assert!(!workspace.follow(point), "the hidden note is not followed");
        assert_eq!(workspace.note_path(), opened);
    }

    /// How far down the window the cursor's line is, as a share of it.
    fn cursor_down(workspace: &Workspace) -> f64 {
        let pane = workspace.note.as_ref().expect("a note");
        let head = pane.editor.selection().main().head;
        let caret = pane.view.caret(head).expect("a caret");
        let top = f64::from(pane.top() + caret.top);

        (top - pane.scroll) / workspace.visible_height()
    }

    #[test]
    fn a_heading_chosen_in_the_outline_sits_a_fifth_of_the_way_down_the_note() {
        let (_root, mut workspace, text) = long_note();
        let row = |n: f32| (40.0, crate::list::List::rows_top() + 6.0 + (n + 0.5) * ROW);
        workspace.press(row(1.0), false);
        let pane = workspace.note.as_ref().expect("a note");
        assert_eq!(
            pane.editor.selection().main().head,
            text.find("## Two").expect("written")
        );
        assert!(
            (cursor_down(&workspace) - 0.2).abs() < 0.01,
            "{}",
            cursor_down(&workspace)
        );
        // Chosen again while in sight, it is set in the same place.
        if let Some(pane) = workspace.note.as_mut() {
            pane.scroll_by(-100.0, 800.0);
        }
        workspace.press(row(1.0), false);
        assert!((cursor_down(&workspace) - 0.2).abs() < 0.01);
        // The first, at the top of the note, cannot go lower than the top.
        workspace.press(row(0.0), false);
        assert_eq!(workspace.note.as_ref().expect("a note").scroll, 0.0);
    }

    #[test]
    fn a_heading_chosen_in_the_outline_is_found_on_the_pages() {
        let (_root, mut workspace, text) = long_note();
        workspace.show_pages();
        let row = |n: f32| (40.0, crate::list::List::rows_top() + 6.0 + (n + 0.5) * ROW);
        workspace.press(row(2.0), false);
        let paged = workspace.paged.as_ref().expect("the pages");
        let three = text.find("## Three").expect("written");
        let (n, y) = paged
            .view
            .pages
            .iter()
            .enumerate()
            .find_map(|(n, page)| {
                page.marks
                    .iter()
                    .find(|mark| mark.written.offset == three)
                    .map(|mark| (n, mark.y))
            })
            .expect("the heading is marked");
        assert!(n > 0, "on a later page");
        let shown = paged.view.page_origin(n).1 + f64::from(y) * paged.view.zoom;
        let window = paged.view.window.1;
        assert!(
            (shown / window - 0.2).abs() < 0.01,
            "page {n} at {y}: {shown} of {window}"
        );
        assert!(workspace.paged.is_some(), "the pages stay shown");
    }

    #[test]
    fn an_image_opens_on_the_desk_no_wider_than_it_and_a_note_opens_after_it() {
        let (root, mut workspace) = workspace(&["One.md", ".beresta/"]);
        let image = root.path().join("wide.svg");
        std::fs::write(
            &image,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="4000" height="1000"></svg>"#,
        )
        .expect("the image is written");
        workspace.open(&root.path().join("One.md"));
        workspace.open(&image);
        assert!(workspace.note.is_none());
        assert_eq!(workspace.shown_file(), Some(image.clone()));
        let paged = workspace.paged.as_ref().expect("a page");
        let (width, height) = paged.page_size;
        let desk_width = workspace.desk().2 / workspace.zoom();
        assert!(
            width < desk_width && (width / height - 4.0).abs() < 0.01,
            "{width} {height}"
        );
        assert!(matches!(
            paged.view.pages[0].items.as_slice(),
            [Item::Image { path, .. }] if *path == image
        ));
        workspace.open(&root.path().join("One.md"));
        assert!(
            workspace.paged.is_none(),
            "a note after an image opens as a note"
        );
        std::fs::write(root.path().join("bad.png"), "no image").expect("written");
        workspace.open(&root.path().join("bad.png"));
        assert_eq!(workspace.note_path(), Some(root.path().join("One.md")));
    }

    #[test]
    fn the_reader_shows_the_project_from_the_note_and_returns_where_it_was_read() {
        let root = crate::vault::tests::vault_of(&[".beresta/"]);
        std::fs::write(
            root.path().join("+document.toml"),
            "[document]\ntitle = \"The Book\"\n",
        )
        .expect("written");
        let paragraph = "A paragraph long enough to read. ".repeat(8);
        let notes = ["1. One.md", "2. Two.md", "3. Three.md"];
        for (n, name) in notes.iter().enumerate() {
            let body = [paragraph.as_str(); 12].join("\n\n");
            let text = format!("# Part {n}\n\n{body}\n");
            std::fs::write(root.path().join(name), text).expect("written");
        }
        let mut workspace = Workspace::new(root.path(), (1200.0, 800.0));
        workspace.open(&root.path().join("2. Two.md"));
        workspace.toggle_reading();
        let reading = workspace.reading.as_ref().expect("reading");
        assert_eq!(reading.title, "The Book");
        let paths: Vec<_> = reading.notes.iter().map(|note| note.path.clone()).collect();
        assert_eq!(paths, notes.map(|name| root.path().join(name)));
        assert_eq!(
            reading.scroll,
            f64::from(reading.notes[1].top),
            "it opens at the note being edited"
        );

        // Leaving goes to the note at the top of the reader's window, as
        // scrolled.
        workspace.reading.as_mut().expect("reading").scroll =
            f64::from(workspace.reading.as_ref().expect("reading").notes[2].top) + 10.0;
        workspace.toggle_reading();
        assert!(workspace.reading.is_none());
        assert_eq!(workspace.note_path(), Some(root.path().join("3. Three.md")));
        let pane = workspace.note.as_ref().expect("a note");
        assert!((pane.scroll - 10.0).abs() < 0.01, "{}", pane.scroll);

        // A note changed on disk is read again, the reader keeping its place.
        workspace.toggle_reading();
        let before = workspace.reading.as_ref().expect("reading");
        let (scroll, height) = (before.scroll, before.notes[0].view.height);
        let one = root.path().join("1. One.md");
        std::fs::write(&one, "# Short\n\nOnly this.\n").expect("written");
        assert!(workspace.take_in(std::slice::from_ref(&one)));
        let after = workspace.reading.as_ref().expect("still reading");
        assert!(after.notes[0].view.height < 0.5 * height);
        assert!((after.scroll - scroll).abs() < 0.01);
        std::fs::write(
            &one,
            format!("# Part 0\n\n{}\n", [paragraph.as_str(); 12].join("\n\n")),
        )
        .expect("written");
        workspace.take_in(std::slice::from_ref(&one));

        // A double click edits where it was made.
        workspace.reading.as_mut().expect("reading").scroll = 0.0;
        let (left, top) = workspace.reading_origin();
        let zoom = workspace.zoom();
        let reading = workspace.reading.as_ref().expect("reading");
        let first = &reading.notes[0];
        let line = first
            .view
            .lines
            .iter()
            .filter(|line| !line.is_block)
            .nth(3)
            .expect("a line in the first paragraph");
        let y = first.top + line.top + 0.5 * line.height;
        let point = (left + 5.0 * zoom, top + y * zoom);
        let now = Instant::now();
        workspace.press_at(point, false, now);
        assert!(workspace.reading.is_some(), "one click only reads on");
        workspace.press_at(point, false, now + Duration::from_millis(100));
        assert!(workspace.reading.is_none());
        assert_eq!(workspace.note_path(), Some(root.path().join("1. One.md")));
        let head = workspace
            .note
            .as_ref()
            .expect("a note")
            .editor
            .selection()
            .main()
            .head;
        let paragraph_start = "# Part 0\n\n".len();
        assert!(
            head > paragraph_start && head < paragraph_start + paragraph.len(),
            "{head}"
        );
    }

    #[test]
    fn a_file_that_does_not_open_leaves_the_note_open() {
        let (root, mut workspace) = workspace(&["One.md", "drawing.gif"]);
        workspace.open(&root.path().join("One.md"));
        workspace.open(&root.path().join("drawing.gif"));
        assert_eq!(workspace.note_path(), Some(root.path().join("One.md")));
        assert!(
            workspace
                .message
                .as_deref()
                .is_some_and(|text| text.starts_with("drawing.gif"))
        );
    }

    #[test]
    fn the_devices_card_takes_a_press_on_it_and_closes_at_one_beside_it() {
        let (root, mut workspace) = workspace(&["Book/Fibers.md", "Book/Field.md"]);
        workspace.open(&root.path().join("Book/Fibers.md"));
        workspace.show_devices();
        workspace.wait_for_work();
        let card = workspace.devices().expect("the card");
        assert!(card.seen.is_empty(), "no project here keeps a history");
        let (left, top, width, _) = card.frame(workspace.size);
        assert!(workspace.press((left + 0.5 * width, top + 20.0), false));
        assert!(workspace.devices().is_some());
        // A press on a note's row beside the card closes it, and does not
        // open the note.
        let beside = row_named(&workspace, "Field");
        assert!(workspace.press(beside, false));
        assert!(workspace.devices().is_none());
        assert_eq!(
            workspace.note_path(),
            Some(root.path().join("Book/Fibers.md")),
            "the press that closed it did nothing else"
        );
    }

    #[test]
    fn quick_open_opens_the_note_chosen_and_a_press_beside_it_closes_it() {
        let (root, mut workspace) = workspace(&["Book/Fibers.md", "Book/Field.md"]);
        workspace.show_quick_open();
        let panel = workspace.quick_open_mut().expect("the panel");
        panel.type_text("fie");
        let (left, top, _) = QuickOpen::frame(workspace.size);
        let first_row = (left + 20.0, top + crate::quick_open::FIELD + 6.0 + 10.0);
        workspace.press(first_row, false);
        assert!(workspace.quick_open().is_none());
        assert_eq!(
            workspace.note_path(),
            Some(root.path().join("Book/Field.md"))
        );
        workspace.show_quick_open();
        workspace.press((2.0, 2.0), false);
        assert!(workspace.quick_open().is_none());
        assert_eq!(
            workspace.note_path(),
            Some(root.path().join("Book/Field.md"))
        );
    }

    #[test]
    fn a_file_let_go_on_the_window_is_copied_beside_the_open_note_and_opened() {
        let (root, mut workspace) = workspace(&["Book/1. One.md", "Elsewhere/Loose.md"]);
        workspace.open(&root.path().join("Book/1. One.md"));
        let outside = tempfile::tempdir().expect("a folder");
        let source = outside.path().join("Draft.md");
        std::fs::write(&source, "draft").expect("written");
        workspace.let_in(&source);
        let copied = root.path().join("Book/Draft.md");
        assert_eq!(
            std::fs::read_to_string(&copied).ok().as_deref(),
            Some("draft")
        );
        assert!(source.exists());
        assert!(workspace.vault.find(&copied).is_some());
        assert_eq!(workspace.note_path(), Some(copied));
        workspace.let_in(&source);
        assert_eq!(
            workspace.note_path(),
            Some(root.path().join("Book/Draft 2.md"))
        );
        let inside = root.path().join("Elsewhere/Loose.md");
        workspace.let_in(&inside);
        assert_eq!(workspace.note_path(), Some(inside));
        assert!(!root.path().join("Elsewhere/Loose 2.md").exists());
        assert!(
            workspace
                .sidebar
                .expanded
                .contains(&root.path().join("Elsewhere"))
        );
    }

    #[test]
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "points are scanned across a card a few hundred points wide"
    )]
    fn settings_shows_the_folders_and_sets_one_typed_or_chosen() {
        use crate::settings::Hit;
        use beresta::history::Setting;
        let (_root, mut workspace) = workspace(&["1. One.md"]);
        let folder = tempfile::tempdir().expect("a folder");
        let held = &mut crate::input::tests::Held::default();
        let none = crate::keys::Modifiers::NONE;
        let key = |key: Key, text: Option<&str>, modifiers| Press {
            key,
            text: text.map(Into::into),
            modifiers,
        };

        workspace.key(
            &key(Key::Character(",".into()), None, crate::menus::COMMAND),
            held,
        );
        assert!(workspace.settings_card().is_some());
        let size = workspace.size;
        let (left, top, width, height) = crate::settings::Card::frame(size);
        let find = |workspace: &Workspace, wanted: Hit| {
            let card = workspace.settings_card().expect("the card");
            (0..height as usize)
                .flat_map(|y| (0..width as usize).step_by(8).map(move |x| (x, y)))
                .map(|(x, y)| (left + x as f32, top + y as f32))
                .find(|point| card.hit(*point, size) == wanted)
                .expect("on the card")
        };

        let choose = find(&workspace, Hit::Choose(Setting::ProjectsFolder));
        workspace.press(choose, false);
        assert!(matches!(
            workspace.take_effects().as_slice(),
            [Effect::ChooseFolder(Setting::ProjectsFolder, _)]
        ));
        let field = find(&workspace, Hit::Field(Setting::ProjectsFolder));
        workspace.press(field, false);
        let whole = folder.path().display().to_string();
        let (most, last) = whole.split_at(whole.len() - 1);
        if let Some(typing) = workspace
            .settings_card_mut()
            .and_then(|card| card.typing.as_mut())
        {
            typing.field = most.to_owned();
        }
        workspace.key(&key(Key::Character(last.into()), Some(last), none), held);
        workspace.key(&key(Key::Named(NamedKey::Enter), None, none), held);
        let card = workspace.settings_card().expect("still open");
        assert_eq!(
            card.settings.set_to(Setting::ProjectsFolder),
            Some(folder.path())
        );
        assert_eq!(card.typing, None);
        workspace.key(&key(Key::Named(NamedKey::Escape), None, none), held);
        assert!(workspace.settings_card().is_none());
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
    fn a_figure_changed_on_disk_is_drawn_anew_at_the_next_keystroke() {
        let (root, mut workspace) = workspace(&[".beresta/profiles/article.toml"]);
        let svg = |height: u32| {
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="{height}"></svg>"#
            )
        };
        let figure = root.path().join("+figures/shape.svg");
        std::fs::create_dir_all(figure.parent().expect("a folder")).expect("made");
        std::fs::write(&figure, svg(100)).expect("written");
        let note = root.path().join("Note.md");
        std::fs::write(&note, "Text.\n\n![](shape.svg)\n\nMore text.\n").expect("written");
        workspace.open(&note);
        let height = |workspace: &mut Workspace| {
            let pane = workspace.note.as_mut().expect("a note");
            pane.relayout();
            pane.view.height
        };
        let short = height(&mut workspace);
        std::fs::write(&figure, svg(400)).expect("written");
        workspace.take_in(std::slice::from_ref(&figure));
        let tall = height(&mut workspace);
        assert!(tall > short + 100.0, "{short} then {tall}");
    }

    #[test]
    fn the_open_note_takes_in_an_edit_and_a_profile_restyles_it() {
        let (root, mut workspace) = workspace(&[".beresta/profiles/book.toml", "One.md"]);
        let one = root.path().join("One.md");
        workspace.open(&one);
        std::fs::write(&one, "changed").expect("written");
        assert!(workspace.take_in(std::slice::from_ref(&one)));
        assert_eq!(
            workspace.note.as_ref().expect("a note").editor.text(),
            "changed"
        );
        let profile = root.path().join(".beresta/profiles/book.toml");
        assert!(workspace.take_in(&[profile]));
        assert!(is_profile(&root.path().join("+document.toml")));
        assert!(is_profile(
            &root.path().join(".beresta/profiles/journals/prl.toml")
        ));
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
    fn the_appearance_is_set_from_its_card_its_keys_and_its_menu() {
        use crate::appearance::Hit;
        let (_root, mut workspace) = workspace(&["One.md"]);
        assert_eq!(
            workspace.appearance.stop(),
            Some(3),
            "light, the last of four"
        );
        assert!(workspace.scheme().is_print(), "light shows print as it is");
        let button = workspace.appearance_button().origin;
        workspace.press((button.0 + 2.0, button.1 + 2.0), false);
        let card = workspace
            .appearance_card
            .expect("the button opens the card");
        let (left, top, width, height) = card.frame();
        let mut dark = None;
        for y in (0..20u16).map(|n| top + height * f32::from(n) / 20.0) {
            for x in (0..20u16).map(|n| left + width * f32::from(n) / 20.0) {
                if card.hit((x, y)) == Hit::Stop(0) {
                    dark = dark.or(Some((x, y)));
                }
            }
        }
        workspace.press(dark.expect("a dark swatch"), false);
        workspace.release();
        assert_eq!(workspace.appearance.stop(), Some(0));
        assert!(workspace.scheme().is_dark());
        assert!(
            workspace.as_is_items().len() > 100,
            "the swatches and the track"
        );
        // The track slides while the press is held.
        let on_track = (0..200u16)
            .map(|n| (left + width * f32::from(n) / 200.0, top + 90.0))
            .find(|point| matches!(card.hit(*point), Hit::Slide(_)))
            .expect("the track");
        workspace.press(on_track, false);
        assert!(workspace.appearance.is_sliding);
        assert!(workspace.drag((left + width - 14.0, top + 90.0)));
        assert!(workspace.appearance.place > 0.9);
        workspace.release();
        assert!(!workspace.appearance.is_sliding);
        // Escape closes the card; a press beside it closes it too.
        let escape = Press {
            key: Key::Named(NamedKey::Escape),
            text: None,
            modifiers: crate::keys::Modifiers::NONE,
        };
        workspace.key(&escape, &mut crate::input::tests::Held::default());
        assert!(workspace.appearance_card.is_none());
        workspace.toggle_appearance_card();
        workspace.press((left - 40.0, top + 200.0), false);
        assert!(workspace.appearance_card.is_none());
        // The keys step it, and the menu rests it on a stop.
        workspace.appearance.set_place(1.0 / 3.0);
        workspace.key(
            &Press::of("]", crate::menus::COMMAND),
            &mut crate::input::tests::Held::default(),
        );
        assert!((workspace.appearance.place - 5.0 / 12.0).abs() < 1e-9);
        workspace.choose(
            crate::menus::Choice::Darker,
            &mut crate::input::tests::Held::default(),
        );
        assert_eq!(workspace.appearance.stop(), Some(1));
        workspace.choose(
            crate::menus::Choice::Appearance(2),
            &mut crate::input::tests::Held::default(),
        );
        assert_eq!(workspace.shown().appearance, Some(2));
        assert!(!workspace.scheme().is_dark(), "dawn is light paper");
    }

    #[test]
    fn the_close_button_empties_the_desk_and_shows_only_while_something_is_open() {
        let (root, mut workspace) = workspace(&["One.md"]);
        let note = root.path().join("One.md");
        workspace.open(&note);
        let pane = workspace.note.as_mut().expect("open");
        pane.editor.set_has_cursor(true);
        pane.key(
            crate::note::Action::Type("Edited ".to_owned()),
            Instant::now(),
        );
        assert!(workspace.is_showing());
        let (x, y) = workspace.close_button().origin;
        assert!(
            x > workspace.sidebar_button().origin.0,
            "at the bar's right"
        );
        assert!(workspace.hover((x + 2.0, y + 2.0)));
        workspace.press((x + 2.0, y + 2.0), false);
        assert!(!workspace.is_showing(), "the desk is empty");
        assert_eq!(workspace.sidebar.active, None);
        assert!(
            std::fs::read_to_string(&note)
                .expect("read")
                .contains("Edited "),
            "the note is saved as it closes"
        );
        assert_eq!(
            workspace.control_at((x + 2.0, y + 2.0)),
            Some(Control::Appearance),
            "over nothing, the appearance button takes the corner"
        );
        assert_eq!(
            workspace.kept.len(),
            1,
            "its editor, with its history, is kept"
        );

        // Opened again, it takes back the editor it closed with.
        workspace.open(&note);
        assert_eq!(workspace.kept.len(), 0);
    }

    #[test]
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "points are scanned across a card a few hundred points wide"
    )]
    fn export_asks_what_of_the_note_and_hands_the_choice_to_the_shell() {
        let (root, mut workspace) = workspace(&["1. One.md", "2. Two.md"]);
        let one = root.path().join("1. One.md");
        let key = |key: Key, modifiers| Press {
            key,
            text: None,
            modifiers,
        };
        let held = &mut crate::input::tests::Held::default();

        // With no note open there is nothing to export.
        workspace.key(
            &key(Key::Character("e".into()), crate::menus::COMMAND),
            held,
        );
        assert!(workspace.export_card().is_none());
        workspace.open(&one);
        workspace.key(
            &key(Key::Character("e".into()), crate::menus::COMMAND),
            held,
        );
        let card = workspace.export_card().expect("the card");
        assert_eq!(
            (card.note.as_path(), card.scope),
            (one.as_path(), Scope::Document)
        );

        // The arrows choose, Escape closes, and a press on Export exports.
        let none = crate::keys::Modifiers::NONE;
        workspace.key(&key(Key::Named(NamedKey::ArrowDown), none), held);
        assert_eq!(
            workspace.export_card().map(|card| card.scope),
            Some(Scope::Note)
        );
        workspace.key(&key(Key::Named(NamedKey::Escape), none), held);
        assert!(workspace.export_card().is_none());
        assert_eq!(workspace.take_effects(), []);
        workspace.show_export(Some(&root.path().join("2. Two.md")));
        let size = workspace.size;
        let (left, top, width, height) = crate::export::Card::frame(size);
        let (width, height) = (width as usize, height as usize);
        let third = (0..height)
            .map(|y| (left + 0.5 * width as f32, top + y as f32))
            .find(|point| {
                crate::export::Card::hit(*point, size)
                    == crate::export::Hit::Scope(Scope::NoteAlone)
            })
            .expect("the third choice");
        workspace.press(third, false);
        let button = (0..width)
            .flat_map(|x| (0..height).map(move |y| (left + x as f32, top + y as f32)))
            .find(|point| crate::export::Card::hit(*point, size) == crate::export::Hit::Export)
            .expect("the button");
        workspace.press(button, false);
        assert!(workspace.export_card().is_none());
        assert_eq!(
            workspace.take_effects(),
            [Effect::Export {
                note: root.path().join("2. Two.md"),
                scope: Scope::NoteAlone,
                profile: None,
            }]
        );
        // Return exports too.
        workspace.show_export(None);
        workspace.key(&key(Key::Named(NamedKey::Enter), none), held);
        assert!(matches!(
            workspace.take_effects().as_slice(),
            [Effect::Export {
                scope: Scope::Document,
                ..
            }]
        ));
    }

    #[test]
    fn the_buttons_open_a_vault_and_hide_the_sidebar() {
        let (_root, mut workspace) = workspace(&["One.md"]);
        let (x, y) = Sidebar::vault_button().origin;
        assert!(workspace.press((x + 2.0, y + 2.0), false));
        assert_eq!(workspace.take_effects(), [Effect::ChooseVault]);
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
    fn a_pinch_or_a_wide_desk_finds_the_zoom_step_to_take() {
        assert_eq!(Workspace::nearest_zoom_step(1.0), DEFAULT_ZOOM);
        assert_eq!(Workspace::nearest_zoom_step(1.16), 6);
        assert_eq!(Workspace::nearest_zoom_step(9.0), ZOOM_STEPS.len() - 1);
        assert_eq!(Workspace::nearest_zoom_step(0.0), 0);

        let (root, mut workspace) = workspace(&["One.md"]);
        assert_eq!(workspace.filling_zoom_step(), DEFAULT_ZOOM, "no note");
        workspace.open(&root.path().join("One.md"));
        let measure = workspace.note.as_ref().expect("a note").measure();
        // A desk exactly as wide as the note at the step 1.35 fills.
        let wide = 1.35 * (measure + 2.0 * GUTTER) + workspace.sidebar.width();
        workspace.resize((wide, 800.0));
        assert_eq!(ZOOM_STEPS[workspace.filling_zoom_step()], 1.35);
        workspace.resize((wide - 1.0, 800.0));
        assert_eq!(ZOOM_STEPS[workspace.filling_zoom_step()], 1.2);
        workspace.resize((10.0, 800.0));
        assert_eq!(workspace.filling_zoom_step(), 0);
    }

    // A link is made the Unix way; Windows's links need rights a test lacks.
    #[cfg(unix)]
    #[test]
    fn a_change_in_a_folder_not_read_leaves_the_tree_and_a_new_folder_is_shown() {
        let (root, mut workspace) = workspace(&["One.md", "Elsewhere/x.md"]);
        let link = root.path().join("Linked");
        std::os::unix::fs::symlink(root.path().join("Elsewhere"), &link).expect("linked");
        workspace.reread_vault();
        let unread = link.join("y.md");
        std::fs::write(&unread, "y").expect("written");
        assert!(
            !workspace.take_in(std::slice::from_ref(&unread)),
            "the link is not read"
        );
        let y = row_named(&workspace, "Linked").1;
        workspace.press((40.0, y), false);
        workspace.release();
        assert!(
            workspace.vault.find(&unread).is_some(),
            "until it is opened"
        );

        let arrived = root.path().join("Writing/Book/Fibers.md");
        std::fs::create_dir_all(arrived.parent().expect("a folder")).expect("made");
        std::fs::write(&arrived, "Fibers.").expect("written");
        assert!(workspace.take_in(std::slice::from_ref(&arrived)));
        assert!(workspace.vault.find(&arrived).is_some());
    }

    #[test]
    fn a_vault_reopens_as_the_writer_left_it() {
        let (root, _) = workspace(&["One.md", "Two.md"]);
        let mut remembered = crate::state::Remembered::default();
        let reopened = Workspace::reopened(root.path(), (800.0, 600.0), &remembered, None, None);
        assert_eq!(reopened.zoom_step, DEFAULT_ZOOM);
        assert!(reopened.spelling.is_on);
        assert!(reopened.note.is_none());

        remembered.zoom_step = Some(2);
        remembered.spelling = Some(false);
        remembered
            .notes
            .insert(root.path().to_owned(), root.path().join("Two.md"));
        let reopened = Workspace::reopened(root.path(), (800.0, 600.0), &remembered, None, None);
        assert_eq!(reopened.zoom_step, 2);
        assert!(!reopened.spelling.is_on);
        assert_eq!(reopened.note_path(), Some(root.path().join("Two.md")));
        let one = root.path().join("One.md");
        let reopened =
            Workspace::reopened(root.path(), (800.0, 600.0), &remembered, None, Some(&one));
        assert_eq!(reopened.note_path(), Some(one));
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
        // A drag from a row of the tree drags the row, and selects nothing.
        workspace.press(row(0), false);
        workspace.drag((start + 90.0, top));
        assert!(workspace.sidebar.dragging.is_some());
        let after = workspace
            .note
            .as_ref()
            .expect("a note")
            .editor
            .selection()
            .main();
        assert_eq!(after, range);
        workspace.release();
        assert!(
            root.path().join("One.md").is_file(),
            "let go off the tree, nothing moves"
        );
    }

    #[test]
    fn find_selects_matches_as_typed_and_steps_through_them() {
        let (root, mut workspace) = workspace(&["One.md"]);
        std::fs::write(root.path().join("One.md"), "gauge and Gauge and gauge").expect("written");
        workspace.open(&root.path().join("One.md"));
        workspace.show_find();
        assert_eq!(workspace.focus, Focus::Find);
        workspace.edit_find(&FieldChange::Type("gau".to_owned()));
        let selected = |workspace: &Workspace| {
            let range = workspace
                .note
                .as_ref()
                .expect("a note")
                .editor
                .selection()
                .main();
            (range.from(), range.to())
        };
        assert_eq!(selected(&workspace), (0, 3));
        workspace.edit_find(&FieldChange::Type("ge".to_owned()));
        assert_eq!(selected(&workspace), (0, 5));
        assert_eq!(workspace.find_tally(), (Some(1), 3));
        workspace.step_find(true);
        assert_eq!(selected(&workspace), (10, 15));
        workspace.step_find(false);
        workspace.step_find(false);
        assert_eq!(selected(&workspace), (20, 25));
        workspace.edit_find(&FieldChange::Backspace);
        assert_eq!(workspace.find.as_ref().expect("the bar").query, "gaug");
        workspace.close_find();
        assert_eq!(workspace.find_marks(), []);
        assert_eq!(workspace.focus, Focus::Note);
    }

    #[test]
    fn find_starts_from_a_selected_word() {
        let (root, mut workspace) = workspace(&["One.md"]);
        std::fs::write(root.path().join("One.md"), "one two\nthree").expect("written");
        workspace.open(&root.path().join("One.md"));
        workspace.note.as_mut().expect("a note").editor.select(4, 7);
        workspace.show_find();
        assert_eq!(workspace.find.as_ref().expect("the bar").query, "two");
        workspace.close_find();
        workspace
            .note
            .as_mut()
            .expect("a note")
            .editor
            .select(4, 10);
        workspace.show_find();
        assert_eq!(workspace.find.as_ref().expect("the bar").query, "");
    }

    #[test]
    fn a_search_hit_opens_its_note_with_the_match_selected() {
        let (root, mut workspace) = workspace(&["One.md", "Two.md"]);
        std::fs::write(root.path().join("Two.md"), "nothing\nthe holonomy").expect("written");
        workspace.toggle_sidebar();
        workspace.show_search();
        assert!(!workspace.sidebar.is_hidden);
        workspace.edit_search(&FieldChange::Type("HOLONOMY".to_owned()));
        let top = SearchPanel::results_top();
        workspace.press((20.0, top + 30.0), false);
        assert_eq!(workspace.note_path(), Some(root.path().join("Two.md")));
        let range = workspace
            .note
            .as_ref()
            .expect("a note")
            .editor
            .selection()
            .main();
        assert_eq!((range.from(), range.to()), (12, 20));
        assert_eq!(workspace.focus, Focus::Note);
        workspace.press((20.0, HEADER + 10.0), false);
        assert_eq!(workspace.focus, Focus::Search);
        workspace.close_search();
        assert!(workspace.search().is_none());
    }

    #[test]
    fn the_title_bars_steps_open_the_notes_on_either_side_in_document_order() {
        let (root, mut workspace) = workspace(&[
            ".beresta/profiles/book.toml",
            "2. Two.md",
            "10. Ten.md",
            "1. One.md",
        ]);
        for name in ["1. One.md", "2. Two.md", "10. Ten.md"] {
            std::fs::write(root.path().join(name), "# Heading\n\nText.").expect("written");
        }
        workspace.open(&root.path().join("2. Two.md"));
        let press = |workspace: &mut Workspace, button: Button| {
            let point = (button.origin.0 + 10.0, button.origin.1 + 10.0);
            let control = workspace.control_at(point);
            workspace.press(point, false);
            control
        };
        let name = |workspace: &Workspace| workspace.note.as_ref().map(NotePane::name);

        let next = workspace.next_button();
        assert_eq!(press(&mut workspace, next), Some(Control::NextNote));
        assert_eq!(name(&workspace).as_deref(), Some("10. Ten"));
        workspace.step_note(true);
        assert_eq!(
            name(&workspace).as_deref(),
            Some("10. Ten"),
            "none after the last"
        );
        let previous = workspace.previous_button();
        press(&mut workspace, previous);
        press(&mut workspace, previous);
        assert_eq!(name(&workspace).as_deref(), Some("1. One"));
        workspace.choose(
            crate::menus::Choice::StepNote(true),
            &mut crate::input::tests::Held::default(),
        );
        assert_eq!(
            name(&workspace).as_deref(),
            Some("2. Two"),
            "and from the Go menu"
        );
    }

    #[test]
    fn a_double_click_on_a_documents_folder_shows_its_pages() {
        let (root, mut workspace) = workspace(&[
            "Loose/One.md",
            "Pendulum/.beresta/profiles/book.toml",
            "Pendulum/2. Two.md",
            "Pendulum/1. One.md",
        ]);
        for name in ["Loose/One.md", "Pendulum/1. One.md", "Pendulum/2. Two.md"] {
            std::fs::write(root.path().join(name), "# Heading\n\nText.").expect("written");
        }
        let row_of = |workspace: &Workspace, name: &str| {
            let n = workspace
                .sidebar
                .rows(&workspace.vault)
                .iter()
                .position(|row| row.node.name == name)
                .expect("a row");
            (
                20.0,
                workspace.sidebar.row_top(&workspace.vault, n) + 0.5 * crate::sidebar::ROW,
            )
        };
        let start = Instant::now();
        let double_click = |workspace: &mut Workspace, point, at: u64| {
            workspace.press_at(point, false, start + Duration::from_secs(at));
            workspace.release();
            workspace.press_at(
                point,
                false,
                start + Duration::from_secs(at) + Duration::from_millis(150),
            );
            workspace.release();
        };

        let loose = row_of(&workspace, "Loose");
        double_click(&mut workspace, loose, 0);
        assert!(workspace.note.is_none(), "a folder that is no document");
        let pendulum = row_of(&workspace, "Pendulum");
        workspace.press_at(pendulum, false, start + Duration::from_secs(2));
        workspace.release();
        assert!(workspace.note.is_none(), "one click only opens the folder");
        assert!(
            workspace
                .sidebar
                .expanded
                .contains(&root.path().join("Pendulum"))
        );
        double_click(&mut workspace, pendulum, 4);
        let name = workspace.note.as_ref().map(NotePane::name);
        assert_eq!(name.as_deref(), Some("1. One"));
        assert_eq!(
            workspace.desk_shows(),
            Desk::Pages,
            "{:?}",
            workspace.message
        );
        assert!(
            workspace
                .sidebar
                .expanded
                .contains(&root.path().join("Pendulum"))
        );
    }

    #[test]
    fn the_view_switch_shows_the_notes_pages_and_the_note_again() {
        let (root, mut workspace) = workspace(&[".beresta/profiles/book.toml", "One.md", "Two.md"]);
        std::fs::write(root.path().join("One.md"), "# One\n\nText.").expect("written");
        std::fs::write(root.path().join(".beresta/profiles/book.toml"), "").expect("written");
        workspace.open(&root.path().join("One.md"));
        let (left, top) = workspace.view_button().origin;
        let (left, status) = (left + 10.0, top + 10.0);
        assert_eq!(workspace.control_at((left, status)), Some(Control::View));
        workspace.press((left, status), false);
        let pages = workspace.paged.as_ref().map(|paged| paged.view.pages.len());
        assert_eq!(pages, Some(1), "{:?}", workspace.message);
        workspace.open(&root.path().join("Two.md"));
        assert!(workspace.paged.is_some(), "another note opens in pages too");
        workspace.toggle_pages();
        assert!(workspace.paged.is_none());
    }

    #[test]
    fn a_view_chosen_outright_is_shown_whatever_was_shown_before() {
        let (root, mut workspace) = workspace(&[".beresta/profiles/book.toml", "One.md"]);
        std::fs::write(root.path().join("One.md"), "# One\n\nText.").expect("written");
        std::fs::write(root.path().join(".beresta/profiles/book.toml"), "").expect("written");
        workspace.open(&root.path().join("One.md"));
        assert_eq!(workspace.shown().desk, Desk::Editor);
        for desk in [
            Desk::Pages,
            Desk::Pages,
            Desk::Reader,
            Desk::Pages,
            Desk::Editor,
        ] {
            workspace.show(View::Desk(desk));
            assert_eq!(workspace.shown().desk, desk, "{:?}", workspace.message);
            assert!(workspace.note.is_some(), "the note stays open");
        }
        workspace.toggle_reading();
        workspace.toggle_pages();
        assert_eq!(
            workspace.shown().desk,
            Desk::Pages,
            "a key leaves the reader for pages"
        );
        workspace.toggle_pages();
        assert_eq!(
            workspace.shown().desk,
            Desk::Editor,
            "and the key again for the note"
        );

        workspace.toggle_sidebar();
        workspace.show(View::Panel(Panel::Outline));
        let shown = workspace.shown();
        assert_eq!(
            (shown.is_sidebar_shown, shown.panel),
            (true, Panel::Outline)
        );
        workspace.show(View::Panel(Panel::Outline));
        assert_eq!(
            workspace.shown().panel,
            Panel::Outline,
            "chosen again, it stays"
        );
        workspace.toggle_sidebar();
        workspace.toggle_panel(Panel::Outline);
        let shown = workspace.shown();
        assert_eq!(
            (shown.is_sidebar_shown, shown.panel),
            (true, Panel::Outline),
            "the key shows a hidden outline rather than closing it"
        );
        workspace.toggle_panel(Panel::Outline);
        assert_eq!(workspace.shown().panel, Panel::Files);
        workspace.show(View::Panel(Panel::Search));
        assert_eq!(workspace.focus, Focus::Search);
        workspace.show(View::Panel(Panel::Files));
        assert_eq!(
            (workspace.shown().panel, workspace.focus),
            (Panel::Files, Focus::Note)
        );
        workspace.show_find();
        workspace.show(View::Panel(Panel::Outline));
        assert_eq!(
            workspace.focus,
            Focus::Find,
            "the find bar keeps the keyboard"
        );

        workspace.show(View::Citations(CitationStyle::Numbered));
        workspace.show(View::Citations(CitationStyle::Numbered));
        assert_eq!(workspace.shown().citations, CitationStyle::Numbered);
        workspace.show(View::Citations(CitationStyle::Key));
        assert_eq!(workspace.shown().citations, CitationStyle::Key);
    }

    #[test]
    fn the_citation_switch_prints_works_by_number_or_by_key_in_every_note() {
        let (root, mut workspace) = workspace(&[
            ".beresta/profiles/article.toml",
            "1. One.md",
            "2. Two.md",
            "works.toml",
        ]);
        std::fs::write(
            root.path().join("works.toml"),
            "[[papers]]\nhandle = \"page-1993\"\n\n[[papers]]\nhandle = \"wald-1984\"\n",
        )
        .expect("written");
        std::fs::write(root.path().join(".beresta/profiles/article.toml"), "").expect("written");
        std::fs::write(
            root.path().join("+document.toml"),
            "[document]\nreferences = \"works.toml\"\n",
        )
        .expect("written");
        std::fs::write(root.path().join("1. One.md"), "First [@wald-1984].\n").expect("written");
        std::fs::write(root.path().join("2. Two.md"), "Then [@page-1993].\n").expect("written");
        let drawn = |workspace: &Workspace| -> String {
            let pane = workspace.note.as_ref().expect("a note is open");
            pane.view
                .items
                .iter()
                .filter_map(|item| match item {
                    Item::Text { run, .. } => Some(run.text.to_string()),
                    _ => None,
                })
                .collect()
        };
        workspace.open(&root.path().join("2. Two.md"));
        assert!(
            drawn(&workspace).contains("[page-1993]"),
            "{}",
            drawn(&workspace)
        );
        workspace.toggle_citations();
        assert!(drawn(&workspace).contains("[2]"), "{}", drawn(&workspace));
        workspace.open(&root.path().join("1. One.md"));
        assert!(
            drawn(&workspace).contains("[1]"),
            "another note keeps the choice"
        );
        workspace.toggle_citations();
        assert!(
            drawn(&workspace).contains("[wald-1984]"),
            "{}",
            drawn(&workspace)
        );
    }
}
