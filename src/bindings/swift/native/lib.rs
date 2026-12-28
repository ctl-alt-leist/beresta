//! The beresta workspace for the iPad's Swift shell, through UniFFI. The shell
//! hands the workspace what the writer does, a tap, a scroll, a key, a menu
//! item chosen, and takes back each frame as pixels to show. The workspace,
//! its drawing, its keys, its menus, and everything it reads are the Mac's
//! own, from the `beresta_app` library.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use beresta::document::render::screen::Painter;
use beresta::history::identity::Device;
use beresta::history::{Settings, projects};
use beresta_app::export::{self, Scope};
use beresta_app::files::FileAction;
use beresta_app::frame::{Offscreen, Onscreen, draw_workspace};
use beresta_app::input::{Chosen, Clipboard};
use beresta_app::keys::{self, Modifiers, NamedKey};
use beresta_app::menus::{Choice, Deed, Entry, Press, layout};
use beresta_app::note::Action;
use beresta_app::preferences::Preferences;
use beresta_app::sidebar::Sidebar;
use beresta_app::state::{self, Remembered};
use beresta_app::sync::{Outcome, When};
use beresta_app::ui::Button;
use beresta_app::view::DESK;
use beresta_app::workspace::{self, Desk, Effect, Workspace};
use vello::Scene;

uniffi::setup_scaffolding!();

/// Why the shell could not do what it was asked.
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum ShellError {
    /// The vault could not sync.
    #[error("cannot sync: {reason}")]
    Sync {
        /// Why.
        reason: String,
    },
    /// A frame could not be drawn.
    #[error("cannot draw: {reason}")]
    Frame {
        /// Why.
        reason: String,
    },
    /// A PDF could not be exported.
    #[error("{reason}")]
    Export {
        /// Why.
        reason: String,
    },
    /// A project could not be made.
    #[error("{reason}")]
    Project {
        /// Why.
        reason: String,
    },
}

/// The iPad's pasteboard, which the shell reaches for copy, cut, and paste.
#[uniffi::export(with_foreign)]
pub trait Pasteboard: Send + Sync {
    /// The text on the pasteboard, if it holds text.
    fn text(&self) -> Option<String>;

    /// Puts `text` on the pasteboard.
    fn set_text(&self, text: String);
}

/// What the iPad does when work the workspace runs beside the UI thread is
/// done: called from that work's thread, it asks the main thread to take the
/// work in, with [`Shell::take_in_work`], and to draw again if anything
/// changed.
#[uniffi::export(with_foreign)]
pub trait Waker: Send + Sync {
    /// Work is done.
    fn wake(&self);
}

/// The pasteboard as the workspace reaches a clipboard.
struct Board<'a>(&'a dyn Pasteboard);

impl Clipboard for Board<'_> {
    fn text(&mut self) -> Option<String> {
        self.0.text()
    }

    fn set_text(&mut self, text: String) -> bool {
        self.0.set_text(text);
        true
    }
}

/// A key pressed, or the key a menu item shows.
#[allow(
    clippy::struct_excessive_bools,
    reason = "each modifier is held or not apart from the others"
)]
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct KeyPress {
    /// The key: its character without modifiers, as `a` or `=`, or its
    /// name, as `Enter`, `Escape`, `Backspace`, `Delete`, `Tab`, `Space`,
    /// `ArrowLeft`, `ArrowRight`, `ArrowUp`, `ArrowDown`, `Home`, `End`,
    /// `PageUp`, or `PageDown`.
    pub key: String,
    /// The text it types, if any.
    pub text: Option<String>,
    /// Whether ⇧ is held.
    pub shift: bool,
    /// Whether ⌃ is held.
    pub control: bool,
    /// Whether ⌥ is held.
    pub alt: bool,
    /// Whether ⌘ is held.
    pub command: bool,
}

/// The named keys, by the names the shell gives them.
const NAMED: [(&str, NamedKey); 14] = [
    ("Enter", NamedKey::Enter),
    ("Escape", NamedKey::Escape),
    ("Backspace", NamedKey::Backspace),
    ("Delete", NamedKey::Delete),
    ("Tab", NamedKey::Tab),
    ("Space", NamedKey::Space),
    ("ArrowLeft", NamedKey::ArrowLeft),
    ("ArrowRight", NamedKey::ArrowRight),
    ("ArrowUp", NamedKey::ArrowUp),
    ("ArrowDown", NamedKey::ArrowDown),
    ("Home", NamedKey::Home),
    ("End", NamedKey::End),
    ("PageUp", NamedKey::PageUp),
    ("PageDown", NamedKey::PageDown),
];

impl KeyPress {
    /// The press as the workspace reads it.
    fn press(&self) -> Press {
        let named = NAMED
            .iter()
            .find(|(name, _)| *name == self.key)
            .map(|(_, named)| keys::Key::Named(*named));
        let mut characters = self.key.chars();
        let is_one = characters.next().is_some() && characters.next().is_none();
        let key = match named {
            Some(key) => key,
            None if is_one => keys::Key::Character(self.key.clone()),
            None => keys::Key::Other,
        };

        Press {
            key,
            text: self.text.clone(),
            modifiers: Modifiers {
                shift: self.shift,
                control: self.control,
                alt: self.alt,
                command: self.command,
            },
        }
    }

    /// The key a menu item shows, as the shell draws it.
    fn shown(press: &Press) -> Option<Self> {
        let key = match &press.key {
            keys::Key::Character(text) => Some(text.clone()),
            keys::Key::Named(named) => NAMED
                .iter()
                .find(|(_, known)| known == named)
                .map(|(name, _)| (*name).to_owned()),
            keys::Key::Other => None,
        };

        key.map(|key| Self {
            key,
            text: None,
            shift: press.modifiers.shift,
            control: press.modifiers.control,
            alt: press.modifiers.alt,
            command: press.modifiers.command,
        })
    }
}

/// What a line of a menu is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum MenuKind {
    /// An item that does something when chosen.
    Item,
    /// An item marked while what it chooses is shown.
    Mark,
    /// A line between groups of items.
    Separator,
    /// The place of the open note's project's profiles, which
    /// [`Shell::profiles`] lists.
    Profiles,
    /// The place of the theme's stops, which [`Shell::stops`] lists.
    Stops,
    /// The place of the themes offered, which [`Shell::themes`] lists.
    Themes,
}

/// One line of the menus, which the shell gathers into menus by their
/// paths, in order.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MenuLine {
    /// The titles of the menus it is in, from the menu bar's down.
    pub path: Vec<String>,
    /// What it says; empty for a separator or the profiles.
    pub title: String,
    /// What it is.
    pub kind: MenuKind,
    /// The choice it makes, for [`Shell::choose`] and [`Shell::is_marked`].
    pub choice: u32,
    /// The key it shows, if any.
    pub shortcut: Option<KeyPress>,
}

/// One of the open note's project's profiles, as its menu lists it.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ProfileLine {
    /// What it is called.
    pub title: String,
    /// Where it is kept, the heading it is listed under.
    pub heading: String,
    /// Whether it is the profile in force.
    pub is_marked: bool,
}

/// One of the theme's stops, as the Appearance menu lists it.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct StopLine {
    /// What it is called.
    pub title: String,
    /// Whether the slider rests on it.
    pub is_marked: bool,
}

/// One of the themes offered, as the Theme menu lists it.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ThemeLine {
    /// Its name.
    pub title: String,
    /// The heading of where it is kept, empty for beresta's own.
    pub heading: String,
    /// Whether it is in force.
    pub is_marked: bool,
}

/// What a quick action on the app's icon starts with, once the vault is
/// open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum Start {
    /// A new note beside the last one open, its name being written.
    NewNote,
    /// The quick open panel, to find a note by its name.
    OpenNote,
}

/// A project worked in lately, as the app's icon offers it.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct RecentProject {
    /// The name it goes by.
    pub name: String,
    /// Its folder.
    pub project: String,
    /// The vault to open it in.
    pub vault: String,
    /// The note last open in it, when it is still there.
    pub note: Option<String>,
}

/// What a menu choice leaves to the shell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum Errand {
    /// Nothing.
    Nothing,
    /// Sync now.
    SyncNow,
}

/// What of a note the writer chose to export, from the export card.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ExportWanted {
    /// The note.
    pub note: String,
    /// What of it.
    pub scope: ExportScope,
    /// The profile it is built through, when not its project's own.
    pub profile: Option<String>,
}

/// How much of the open note's document an export builds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum ExportScope {
    /// The whole document.
    Document,
    /// The note as it falls in the document.
    Note,
    /// The note as a document of its own.
    NoteAlone,
}

/// What the workspace has asked of the shell since it was last asked.
#[derive(Clone, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct Wants {
    /// A folder to open as the vault, which the writer is to choose.
    pub vault: bool,
    /// An address to open, a web page or a mail.
    pub address: Option<String>,
    /// A file to show where Files keeps it.
    pub reveal: Option<String>,
    /// Text to put on the pasteboard.
    pub copy: Option<String>,
    /// A PDF to build and offer to share or save.
    pub export: Option<ExportWanted>,
}

/// A rectangle in the view, in points from its top-left corner.
#[derive(Debug, PartialEq, uniffi::Record)]
pub struct Place {
    /// Its left edge.
    pub x: f32,
    /// Its top edge.
    pub y: f32,
    /// Its width.
    pub width: f32,
    /// Its height.
    pub height: f32,
}

/// One frame: its size in pixels, and its pixels, rows of RGBA bytes from
/// the top.
#[derive(Debug, uniffi::Record)]
pub struct Frame {
    /// Its width, in pixels.
    pub width: u32,
    /// Its height, in pixels.
    pub height: u32,
    /// Its pixels.
    pub pixels: Vec<u8>,
}

/// What a sync came to.
#[derive(Debug, uniffi::Record)]
pub struct Synced {
    /// How many projects came to this device for the first time.
    pub joined: u32,
    /// What the sync did, in words, as the light tells it.
    pub summary: String,
}

/// The workspace over one vault, as the shell drives it.
#[derive(uniffi::Object)]
pub struct Shell {
    inner: Mutex<Inner>,
    /// The projects folder a sync fills, whatever folder is open as the
    /// vault.
    projects: PathBuf,
    /// The menu items' choices, by the numbers their lines carry.
    choices: Vec<Choice>,
    pasteboard: Arc<dyn Pasteboard>,
    /// Where what is remembered is kept; none where there is nowhere.
    state_folder: Option<PathBuf>,
    /// What turns a frame's scene into pixels, apart from the workspace, so
    /// a tap or a scroll waits only for the scene to be drawn, never for
    /// the GPU.
    render: Mutex<Render>,
}

struct Render {
    scene: Scene,
    /// Made at the first frame, and kept.
    offscreen: Option<Offscreen>,
    /// The view's own layer, drawn into straight, once it is given.
    onscreen: Option<Onscreen>,
}

struct Inner {
    workspace: Workspace,
    painter: Painter,
    /// Pixels to the point.
    scale: f64,
    /// What is remembered for the next launch.
    remembered: Remembered,
    /// What work done beside the UI thread wakes, given to each workspace
    /// the shell opens.
    waker: Option<beresta_app::work::Waker>,
}

#[uniffi::export]
impl Shell {
    /// The workspace over the vault at `vault`, in a view `width` by
    /// `height` points, at `scale` pixels to the point, opened as the
    /// writer left it; the first time, zoomed so the note fills the view.
    /// A sync fills `projects`, which holds the vault or is it. Folders are
    /// known by their real paths, as a sync names what it wrote: the iPad's
    /// own folders are under `/var`, which is `/private/var`.
    #[uniffi::constructor]
    #[must_use]
    pub fn new(
        projects: &str,
        vault: &str,
        width: f32,
        height: f32,
        scale: f64,
        pasteboard: Arc<dyn Pasteboard>,
    ) -> Arc<Self> {
        workspace::write_defaults();

        Arc::new(Self::with_state(
            projects,
            vault,
            (width, height),
            scale,
            pasteboard,
            state::folder(),
            Preferences::file().as_deref(),
        ))
    }

    /// The view is now `width` by `height` points, at `scale` pixels to the
    /// point.
    pub fn resize(&self, width: f32, height: f32, scale: f64) {
        let mut inner = self.lock();
        inner.workspace.resize((width, height));
        inner.scale = scale;
    }

    /// Opens the folder at `vault` as the vault, as the writer last left
    /// it there, the note open now saved first.
    pub fn open_vault(&self, vault: &str) {
        let mut inner = self.lock();
        inner.workspace.save();
        let size = inner.workspace.size;
        let zoom_step = Some(inner.workspace.zoom_step);
        let remembered = Remembered {
            zoom_step,
            ..inner.remembered.clone()
        };
        let preferences_file = inner.workspace.preferences_file.clone();
        inner.workspace = Workspace::reopened(
            &real(vault),
            size,
            &remembered,
            preferences_file.as_deref(),
            None,
        );
        inner.workspace.projects = Some(self.projects.clone());
        if let Some(waker) = inner.waker.clone() {
            inner.workspace.set_waker(waker);
        }
        drop(inner);
        self.remember();
    }

    /// Has `waker` woken each time work the workspace runs beside the UI
    /// thread is done, in this vault and any opened later.
    pub fn set_waker(&self, waker: Arc<dyn Waker>) {
        let waker: beresta_app::work::Waker = Arc::new(move || waker.wake());
        let mut inner = self.lock();
        inner.workspace.set_waker(Arc::clone(&waker));
        inner.waker = Some(waker);
    }

    /// Takes in the work done beside the UI thread; true when what is drawn
    /// changed, and the view should be drawn again.
    #[must_use]
    pub fn take_in_work(&self) -> bool {
        self.lock().workspace.take_in_work()
    }

    /// The folder open as the vault.
    #[must_use]
    pub fn vault(&self) -> String {
        self.lock()
            .workspace
            .vault
            .root
            .to_string_lossy()
            .into_owned()
    }

    /// Opens the note at `path`, in the view notes open in.
    pub fn open(&self, path: &str) {
        self.lock().workspace.open_to_read(Path::new(path));
        self.remember();
    }

    /// A tap at (`x`, `y`), in points: a press, and its release.
    pub fn tap(&self, x: f32, y: f32) {
        let mut inner = self.lock();
        inner.workspace.press((x, y), false);
        inner.workspace.release();
        drop(inner);
        self.remember();
    }

    /// A key pressed on a keyboard; false when it does nothing.
    #[allow(
        clippy::needless_pass_by_value,
        reason = "UniFFI hands records to Rust by value"
    )]
    pub fn key(&self, press: KeyPress) -> bool {
        let handled = self
            .lock()
            .workspace
            .key(&press.press(), &mut Board(self.pasteboard.as_ref()));
        self.remember();

        handled
    }

    /// Whether the menu item that makes choice `choice` is marked: none
    /// for an item that does something instead.
    #[must_use]
    pub fn is_marked(&self, choice: u32) -> Option<bool> {
        let shown = self.lock().workspace.shown();

        self.choice(choice)
            .and_then(|choice| choice.is_marked(shown))
    }

    /// Starts as a quick action on the app's icon asked: a new note, or the
    /// quick open panel.
    pub fn begin(&self, start: Start) {
        {
            let workspace = &mut self.lock().workspace;
            match start {
                Start::NewNote => workspace.make_new_here(false),
                Start::OpenNote => workspace.show_quick_open(),
            }
        }
        self.remember();
    }

    /// Does what the menu item that makes choice `choice` asks, and says
    /// what is left to the shell.
    pub fn choose(&self, choice: u32) -> Errand {
        let chosen = self.choice(choice).map(|choice| {
            self.lock()
                .workspace
                .choose(choice, &mut Board(self.pasteboard.as_ref()))
        });
        self.remember();

        match chosen {
            Some(Chosen::Shell(Deed::SyncNow)) => Errand::SyncNow,
            _ => Errand::Nothing,
        }
    }

    /// The open note's project's profiles, as their menu lists them.
    #[must_use]
    pub fn profiles(&self) -> Vec<ProfileLine> {
        let inner = self.lock();
        let shown = inner.workspace.shown();

        inner.workspace.note.as_ref().map_or_else(Vec::new, |pane| {
            pane.profiles
                .iter()
                .enumerate()
                .map(|(n, listed)| ProfileLine {
                    title: listed.title.clone(),
                    heading: listed.collection.title().to_owned(),
                    is_marked: shown.profile == Some(n),
                })
                .collect()
        })
    }

    /// The theme's stops, as the Appearance menu lists them.
    #[must_use]
    pub fn stops(&self) -> Vec<StopLine> {
        let inner = self.lock();
        let resting = inner.workspace.appearance.stop();

        inner
            .workspace
            .appearance
            .theme()
            .stops
            .iter()
            .enumerate()
            .map(|(n, stop)| StopLine {
                title: stop.name.clone(),
                is_marked: resting == Some(n),
            })
            .collect()
    }

    /// The themes offered, as the Theme menu lists them.
    #[must_use]
    pub fn themes(&self) -> Vec<ThemeLine> {
        let inner = self.lock();
        let appearance = &inner.workspace.appearance;

        appearance
            .themes
            .iter()
            .enumerate()
            .map(|(n, theme)| ThemeLine {
                title: theme.name.clone(),
                heading: theme.source.heading().to_owned(),
                is_marked: appearance.theme == n,
            })
            .collect()
    }

    /// Puts the theme in place `n` of [`Shell::themes`] in force.
    pub fn choose_theme(&self, n: u32) {
        let n = usize::try_from(n).unwrap_or(usize::MAX);
        let _ = self
            .lock()
            .workspace
            .choose(Choice::Theme(n), &mut Board(self.pasteboard.as_ref()));
        self.remember();
    }

    /// Rests the appearance slider on the stop in place `n` of
    /// [`Shell::stops`].
    pub fn choose_stop(&self, n: u32) {
        let n = usize::try_from(n).unwrap_or(usize::MAX);
        let _ = self
            .lock()
            .workspace
            .choose(Choice::Appearance(n), &mut Board(self.pasteboard.as_ref()));
    }

    /// Sets the notes through the profile in place `n` of
    /// [`Shell::profiles`].
    pub fn choose_profile(&self, n: u32) {
        let n = usize::try_from(n).unwrap_or(usize::MAX);
        let _ = self
            .lock()
            .workspace
            .choose(Choice::Profile(n), &mut Board(self.pasteboard.as_ref()));
    }

    /// Where the sidebar's ⋯ is, while the sidebar shows it, for the iPad to
    /// lay its menu there: touch reaches the menus only through it, as the
    /// menu bar needs a keyboard or a pointer.
    #[must_use]
    pub fn menu_place(&self) -> Option<Place> {
        let is_shown = !self.lock().workspace.sidebar.is_hidden;
        let button = Sidebar::vault_button();

        is_shown.then_some(Place {
            x: button.origin.0,
            y: button.origin.1,
            width: Button::SIZE.0,
            height: Button::SIZE.1,
        })
    }

    /// What the workspace has asked of the shell since it was last asked,
    /// each asked once.
    #[must_use]
    pub fn wants(&self) -> Wants {
        let effects = self.lock().workspace.take_effects();

        effects
            .into_iter()
            .fold(Wants::default(), |mut wants, effect| {
                match effect {
                    Effect::ChooseVault => wants.vault = true,
                    Effect::Open(address) => wants.address = Some(address),
                    Effect::Reveal(path) => {
                        wants.reveal = Some(path.to_string_lossy().into_owned());
                    }
                    Effect::Copy(text) => wants.copy = Some(text),
                    // The iPad's folders are its sandbox's, which no dialog
                    // chooses, and a row dragged out of the view is the
                    // iPad's own drag, still to come.
                    Effect::ChooseFolder(..) | Effect::DragOut(_) | Effect::Choose(_) => {}
                    Effect::Export {
                        note,
                        scope,
                        profile,
                    } => {
                        let scope = match scope {
                            Scope::Document => ExportScope::Document,
                            Scope::Note => ExportScope::Note,
                            Scope::NoteAlone => ExportScope::NoteAlone,
                        };
                        wants.export = Some(ExportWanted {
                            note: note.to_string_lossy().into_owned(),
                            scope,
                            profile,
                        });
                    }
                }
                wants
            })
    }

    /// The zoom step, a place in the steps there are.
    #[must_use]
    pub fn zoom_step(&self) -> u32 {
        u32::try_from(self.lock().workspace.zoom_step).unwrap_or(0)
    }

    /// A pinch begun at zoom step `start`, now `scale` times as large as
    /// it began: the zoom moves to the step nearest.
    pub fn pinch(&self, start: u32, scale: f32) {
        let start = usize::try_from(start).unwrap_or(0);
        let zoom = beresta_app::workspace::ZOOM_STEPS
            .get(start)
            .copied()
            .unwrap_or(1.0);
        let step = Workspace::nearest_zoom_step(zoom * scale);
        let mut inner = self.lock();
        if step != inner.workspace.zoom_step {
            inner.workspace.zoom_to(step);
        }
        drop(inner);
        self.remember();
    }

    /// Builds what the export card chose of a note, its whole document or
    /// the note in place or alone, to a PDF beside it, and gives the PDF's
    /// path. The workspace is not held while it builds.
    ///
    /// # Errors
    ///
    /// The note is in no project, or the build fails.
    #[allow(
        clippy::needless_pass_by_value,
        reason = "the shell's bindings hand a record over whole"
    )]
    pub fn export(&self, wanted: ExportWanted) -> Result<String, ShellError> {
        let scope = match wanted.scope {
            ExportScope::Document => Scope::Document,
            ExportScope::Note => Scope::Note,
            ExportScope::NoteAlone => Scope::NoteAlone,
        };
        let failed = |reason: String| ShellError::Export { reason };
        let target = export::target(Path::new(&wanted.note), scope);
        let built = beresta::build::build_as(&target, wanted.profile.as_deref(), scope.standing())
            .map_err(|error| failed(format!("Export failed: {error}")))?;

        Ok(built.output.to_string_lossy().into_owned())
    }

    /// A drag beginning at (`x`, `y`) on what a drag moves rather than
    /// scrolls, the appearance card's slider; true when it took the drag,
    /// which then goes to [`Shell::slide`] and ends at [`Shell::let_go`].
    pub fn grab(&self, x: f32, y: f32) -> bool {
        let mut inner = self.lock();
        let is_on_slider = inner
            .workspace
            .appearance_card
            .is_some_and(|card| matches!(card.hit((x, y)), beresta_app::appearance::Hit::Slide(_)));
        if is_on_slider {
            inner.workspace.press((x, y), false);
        }

        is_on_slider
    }

    /// Whether the window is shown light on dark, so the system's own
    /// parts, its status bar and its menus, are drawn to match.
    #[must_use]
    pub fn is_dark(&self) -> bool {
        self.lock().workspace.scheme().is_dark()
    }

    /// A grabbed drag moved to (`x`, `y`).
    pub fn slide(&self, x: f32, y: f32) {
        self.lock().workspace.drag((x, y));
    }

    /// A grabbed drag ended.
    pub fn let_go(&self) {
        self.lock().workspace.release();
        self.remember();
    }

    /// A scroll by `amount` points, downward when positive, over the point
    /// (`x`, `y`).
    pub fn scroll(&self, x: f32, y: f32, amount: f32) {
        self.lock().workspace.wheel((x, y), amount);
    }

    /// Whether a note is open with the cursor in it, so the iPad offers its
    /// keyboard; reading leaves it away.
    #[must_use]
    pub fn is_editing(&self) -> bool {
        let inner = self.lock();
        let workspace = &inner.workspace;

        workspace.desk_shows() == Desk::Editor
            && workspace
                .note
                .as_ref()
                .is_some_and(|pane| pane.editor.has_cursor())
    }

    /// Text typed at the cursor of the open note.
    pub fn type_text(&self, text: String) {
        if let Some(pane) = self.lock().workspace.note.as_mut() {
            pane.key(Action::Type(text), Instant::now());
        }
    }

    /// Syncs the vault through the sync folder at `folder`: every project
    /// there that this device has never had is brought into the vault, at
    /// the place the device that synced it last keeps it, and every project
    /// the vault syncs is synced. What it wrote is shown at once. The
    /// workspace is not held while it syncs, so a frame may be drawn
    /// meanwhile.
    ///
    /// # Errors
    ///
    /// The settings, the record, or the sync folder cannot be read.
    pub fn sync(&self, folder: &str, is_asked: bool) -> Result<Synced, ShellError> {
        let settings = Settings::load().map_err(|error| ShellError::Sync {
            reason: error.to_string(),
        })?;

        Ok(self.sync_with(folder, is_asked, settings))
    }

    /// How many seconds until the sync light changes, so the view is drawn
    /// again then; none while it holds.
    #[must_use]
    pub fn next_redraw_in(&self) -> Option<f64> {
        let now = Instant::now();

        self.lock()
            .workspace
            .light
            .next_change(now)
            .map(|at| at.saturating_duration_since(now).as_secs_f64())
    }

    /// Saves the open note.
    pub fn save(&self) {
        self.lock().workspace.save();
        self.remember();
    }

    /// What the view's title shows: the open note, or the vault.
    #[must_use]
    pub fn title(&self) -> String {
        self.lock().workspace.title()
    }

    /// The path of the open note, if one is open.
    #[must_use]
    pub fn note(&self) -> Option<String> {
        self.lock()
            .workspace
            .note_path()
            .map(|path| path.to_string_lossy().into_owned())
    }

    /// Draws what the workspace shows, as pixels. It may be called from a
    /// thread of its own: the workspace is held only while the scene is
    /// drawn, a tenth of a millisecond, and not while the GPU renders it and
    /// its pixels are read back.
    ///
    /// # Errors
    ///
    /// There is no GPU, or the frame cannot be rendered.
    pub fn frame(&self) -> Result<Frame, ShellError> {
        let mut render = self.render.lock().unwrap_or_else(PoisonError::into_inner);
        let render = &mut *render;
        render.scene.reset();
        let mut guard = self.lock();
        let inner = &mut *guard;
        let scale = inner.scale;
        draw_workspace(
            &mut render.scene,
            &mut inner.painter,
            &mut inner.workspace,
            scale,
        );
        let (width, height) = pixels(inner.workspace.size, scale);
        let ground = inner.painter.scheme().tone(DESK);
        drop(guard);
        let failed = |error: beresta_app::frame::FrameError| ShellError::Frame {
            reason: error.to_string(),
        };
        if render.offscreen.is_none() {
            render.offscreen = Some(Offscreen::new().map_err(failed)?);
        }
        let rendered = render
            .offscreen
            .as_mut()
            .map(|offscreen| offscreen.render(&render.scene, ground, width, height))
            .transpose()
            .map_err(failed)?
            .unwrap_or_default();

        Ok(Frame {
            width,
            height,
            pixels: rendered,
        })
    }

    /// Draws from now on straight into the view's layer, a `CAMetalLayer`
    /// at the address `layer`, so a frame never leaves the GPU. It is called
    /// on the main thread, while the view holds its layer; the surface keeps
    /// the layer alive from then on.
    ///
    /// # Errors
    ///
    /// The layer cannot be drawn into, and the view goes on with
    /// [`Shell::frame`].
    pub fn attach_layer(&self, layer: u64) -> Result<(), ShellError> {
        let (width, height) = {
            let inner = self.lock();
            pixels(inner.workspace.size, inner.scale)
        };
        let failed = |reason: String| ShellError::Frame { reason };
        let context = vello::util::RenderContext::new();
        let surface = layer_surface(&context, layer).map_err(failed)?;
        let onscreen = Onscreen::new(context, surface, width, height)
            .map_err(|error| failed(error.to_string()))?;
        let mut render = self.render.lock().unwrap_or_else(PoisonError::into_inner);
        render.onscreen = Some(onscreen);

        Ok(())
    }

    /// Draws what the workspace shows into the view's layer, as
    /// [`Shell::frame`] draws it into pixels. It may be called from a thread
    /// of its own.
    ///
    /// # Errors
    ///
    /// No layer was attached, or the frame cannot be rendered.
    pub fn present(&self) -> Result<(), ShellError> {
        let mut render = self.render.lock().unwrap_or_else(PoisonError::into_inner);
        let render = &mut *render;
        render.scene.reset();
        let mut guard = self.lock();
        let inner = &mut *guard;
        let scale = inner.scale;
        draw_workspace(
            &mut render.scene,
            &mut inner.painter,
            &mut inner.workspace,
            scale,
        );
        let (width, height) = pixels(inner.workspace.size, scale);
        let ground = inner.painter.scheme().tone(DESK);
        drop(guard);
        let drawn = match render.onscreen.as_mut() {
            Some(onscreen) => {
                onscreen.resize(width, height);
                onscreen
                    .draw(&render.scene, ground)
                    .map_err(|error| ShellError::Frame {
                        reason: error.to_string(),
                    })
            }
            None => Err(ShellError::Frame {
                reason: "no layer to draw into".to_owned(),
            }),
        };

        drawn
    }
}

/// A surface over the `CAMetalLayer` at the address `layer`.
///
/// This is the one place beresta reaches past safe code: wgpu can draw into
/// a layer it was not given by a window only through
/// `create_surface_unsafe`. Its whole contract is that the address is a live
/// `CAMetalLayer` for the call, which the view guarantees by passing its own
/// layer while it holds it; wgpu retains the layer, so it lives as long as
/// the surface does.
#[cfg(target_vendor = "apple")]
#[allow(unsafe_code, reason = "the one call wgpu offers for a layer")]
fn layer_surface(
    context: &vello::util::RenderContext,
    layer: u64,
) -> Result<vello::wgpu::Surface<'static>, String> {
    let address = usize::try_from(layer).map_err(|error| error.to_string())?;
    let pointer = std::ptr::with_exposed_provenance_mut::<std::ffi::c_void>(address);
    let target = vello::wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(pointer);
    // SAFETY: `pointer` is the view's own `CAMetalLayer`, held by the view
    // through the call, and wgpu retains it for the surface's life.
    let surface = unsafe { context.instance.create_surface_unsafe(target) };

    surface.map_err(|error| error.to_string())
}

/// Elsewhere there is no layer to draw into.
#[cfg(not(target_vendor = "apple"))]
fn layer_surface(
    _context: &vello::util::RenderContext,
    _layer: u64,
) -> Result<vello::wgpu::Surface<'static>, String> {
    Err("a layer is drawn into only on Apple's systems".to_owned())
}

impl Shell {
    /// The shell as [`Shell::new`] makes it, keeping what it remembers in
    /// `state_folder`.
    fn with_state(
        projects: &str,
        vault: &str,
        size: (f32, f32),
        scale: f64,
        pasteboard: Arc<dyn Pasteboard>,
        state_folder: Option<PathBuf>,
        preferences_file: Option<&Path>,
    ) -> Self {
        let remembered = state_folder
            .as_deref()
            .map_or_else(Remembered::default, Remembered::load);
        let mut workspace =
            Workspace::reopened(&real(vault), size, &remembered, preferences_file, None);
        // The app's library is built for its own tests alone, so these
        // tests keep out of the writer's log here.
        if cfg!(test) {
            workspace.log = None;
        }
        workspace.projects = Some(real(projects));
        if remembered.zoom_step.is_none() {
            workspace.zoom_to(workspace.filling_zoom_step());
        }
        let shell = Self {
            inner: Mutex::new(Inner {
                workspace,
                painter: beresta_app::backdrop::painter(),
                scale,
                remembered,
                waker: None,
            }),
            projects: real(projects),
            choices: offered(),
            pasteboard,
            state_folder,
            render: Mutex::new(Render {
                scene: Scene::new(),
                offscreen: None,
                onscreen: None,
            }),
        };
        shell.remember();

        shell
    }

    /// The choice numbered `choice`, if there is one.
    fn choice(&self, choice: u32) -> Option<Choice> {
        usize::try_from(choice)
            .ok()
            .and_then(|n| self.choices.get(n).copied())
    }

    /// Keeps the vault's note, the zoom, and whether misspelled words are
    /// marked, for the next launch, when they have changed.
    fn remember(&self) {
        let mut inner = self.lock();
        let workspace = &inner.workspace;
        let root = workspace.vault.root.clone();
        let mut remembered = inner.remembered.clone();
        // A vault left with nothing open opens with nothing open.
        match workspace.note_path() {
            Some(note) => {
                remembered.worked_in(&root, &note);
                remembered.notes.insert(root.clone(), note)
            }
            None => remembered.notes.remove(&root),
        };
        remembered.vault = Some(root);
        remembered.zoom_step = Some(workspace.zoom_step);
        remembered.spelling = Some(workspace.spelling.is_on);
        // The appearance is kept once the slider rests.
        if !workspace.appearance.is_sliding {
            remembered.appearance = Some(workspace.appearance.place);
            remembered.theme = Some(workspace.appearance.chosen());
        }
        if remembered != inner.remembered {
            if let Some(folder) = &self.state_folder {
                remembered.save(folder);
            }
            inner.remembered = remembered;
        }
    }

    /// Syncs as [`Shell::sync`] does, with `settings` for all but the sync
    /// folder and the projects folder, which are `folder` and the vault.
    fn sync_with(&self, folder: &str, is_asked: bool, settings: Settings) -> Synced {
        let mut inner = self.lock();
        let vault = self.projects.clone();
        inner.workspace.save();
        inner.workspace.light.begin(Instant::now(), is_asked);
        drop(inner);
        let settings = Settings {
            folder: Some(PathBuf::from(folder)),
            projects: Some(vault.clone()),
            ..settings
        };
        let device = Device::this();
        let projects::Pass { joined, synced } = projects::pass(&settings, &device);
        let joined = joined.unwrap_or_else(|error| {
            beresta::log::write(&format!("sync: cannot bring projects in: {error}"));
            Vec::new()
        });
        // What keeps another device's changes from arriving, or a project
        // from syncing, is written to the log, as the iPad shows no other
        // trace of a sync's waiting.
        for one in &synced {
            let is_trouble = match &one.outcome {
                projects::Outcome::Synced(report, _) => !report.unfound.is_empty(),
                projects::Outcome::Failed(_) | projects::Outcome::Missing => true,
                projects::Outcome::Busy | projects::Outcome::Off => false,
            };
            if is_trouble {
                let told = beresta::ops::sync::tell(one, &settings);
                beresta::log::write(&format!("sync: {}", told.line));
            }
        }
        let outcome = Outcome::of(&vault, &synced);
        // What a sync wrote is told from the projects folder; a project
        // that came is among it, by its files. The vault takes in only what
        // is within it.
        let mut inner = self.lock();
        let changed: Vec<PathBuf> = outcome
            .written
            .iter()
            .map(|path| vault.join(path))
            .collect();
        inner.workspace.follow_moves(&outcome.moved);
        inner.workspace.take_in(&changed);
        inner.workspace.light.end(Instant::now(), &outcome);
        drop(inner);

        Synced {
            joined: u32::try_from(joined.len()).unwrap_or(u32::MAX),
            summary: outcome.summary(),
        }
    }

    /// The shell's state; a panic while it was held, which the workspace
    /// never raises on purpose, leaves it as it was.
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The size in pixels of a view `size` points big, at `scale` pixels to the
/// point; never less than one by one.
fn pixels(size: (f32, f32), scale: f64) -> (u32, u32) {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a view is a few thousand pixels across, and not negative"
    )]
    let across = |points: f32| (f64::from(points) * scale).round().max(1.0) as u32;

    (across(size.0), across(size.1))
}

/// `path` by its real path, or as it is when it cannot be found.
fn real(path: &str) -> PathBuf {
    let path = Path::new(path);

    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// Whether the iPad offers `choice`: not what sizes a window or chooses
/// when to sync, which the iPad decides itself, nor the Trash, which
/// iPadOS does not offer here.
fn is_offered(choice: Choice) -> bool {
    !matches!(
        choice,
        Choice::Size(_)
            | Choice::Quit
            | Choice::Sync(When::Off | When::WhileOpen | When::InBackground)
            | Choice::File(FileAction::Trash)
    )
}

/// The choices the iPad's menus offer, numbered in the order the menus
/// list them.
fn offered() -> Vec<Choice> {
    fn gather(entries: &[Entry], choices: &mut Vec<Choice>) {
        for entry in entries {
            match entry {
                Entry::Item(_, choice) | Entry::Mark(_, choice) if is_offered(*choice) => {
                    choices.push(*choice);
                }
                Entry::Menu(_, inner) => gather(inner, choices),
                _ => {}
            }
        }
    }
    let mut choices = Vec::new();
    for (_, entries) in layout() {
        gather(&entries, &mut choices);
    }

    choices
}

/// The lines of `entries`, in the menus `path` names, the choices numbered
/// by their places in `choices`, added to `lines`. A menu with nothing
/// the iPad offers is left out, and so is a separator with nothing on one
/// side of it.
fn lines_of(path: &[String], entries: &[Entry], choices: &[Choice], lines: &mut Vec<MenuLine>) {
    let start = lines.len();
    let line = |title: &str, kind, choice: u32, shortcut| MenuLine {
        path: path.to_vec(),
        title: title.to_owned(),
        kind,
        choice,
        shortcut,
    };
    for entry in entries {
        match entry {
            Entry::Item(title, choice) | Entry::Mark(title, choice) => {
                let number = choices.iter().position(|known| known == choice);
                if let Some(number) = number.and_then(|n| u32::try_from(n).ok()) {
                    let kind = if matches!(entry, Entry::Mark(..)) {
                        MenuKind::Mark
                    } else {
                        MenuKind::Item
                    };
                    let title = if *choice == Choice::File(FileAction::Reveal) {
                        "Show Note in Files"
                    } else {
                        title
                    };
                    let shortcut = choice.deed().shown_key().and_then(KeyPress::shown);
                    lines.push(line(title, kind, number, shortcut));
                }
            }
            Entry::Menu(title, inner) => {
                let mut within = path.to_vec();
                within.push((*title).to_owned());
                lines_of(&within, inner, choices, lines);
            }
            Entry::Separator => {
                let follows_item = lines.len() > start
                    && lines
                        .last()
                        .is_some_and(|last| last.kind != MenuKind::Separator);
                if follows_item {
                    lines.push(line("", MenuKind::Separator, 0, None));
                }
            }
            Entry::Profiles => lines.push(line("", MenuKind::Profiles, 0, None)),
            Entry::Stops => lines.push(line("", MenuKind::Stops, 0, None)),
            Entry::Themes => lines.push(line("", MenuKind::Themes, 0, None)),
        }
    }
    if lines
        .last()
        .is_some_and(|last| last.kind == MenuKind::Separator && last.path == path)
    {
        lines.pop();
    }
}

/// The menus, line by line, as the iPad offers them: the Mac's, less what
/// sizes a window or chooses when to sync, which the iPad decides itself,
/// and the Trash, which iPadOS does not offer here. Their choices are
/// numbered for [`Shell::choose`].
#[uniffi::export]
#[must_use]
pub fn menus() -> Vec<MenuLine> {
    let choices = offered();
    let mut lines = Vec::new();
    for (title, entries) in layout() {
        lines_of(&[title.to_owned()], &entries, &choices, &mut lines);
    }

    lines
}

/// Makes a project named `name` in the folder `projects`, as a one-note
/// article: its `.beresta/`, a `+document.toml` titled with its name, and a
/// note of the same name, whose path is returned. With `sync_folder`, the
/// project syncs through it from the start.
///
/// # Errors
///
/// The name is empty, is a path, or is hidden, scratch, or auxiliary; a
/// file of that name is there already; or the project cannot be written.
#[uniffi::export]
pub fn make_project(
    projects: &str,
    name: &str,
    sync_folder: Option<String>,
) -> Result<String, ShellError> {
    let refused = |reason: String| ShellError::Project { reason };
    let made = beresta::project::make(Path::new(projects), name)
        .map_err(|error| refused(error.to_string()));
    let root = Path::new(projects).join(name.trim());
    let synced = match (made, sync_folder) {
        (Ok(note), Some(folder)) => {
            let settings = Settings {
                folder: Some(PathBuf::from(folder)),
                projects: Some(PathBuf::from(projects)),
                ..Settings::load().map_err(|error| refused(error.to_string()))?
            };
            projects::start(&settings, &Device::this(), &root)
                .map(|_| note)
                .map_err(|error| refused(error.to_string()))
        }
        (made, _) => made,
    };

    synced.map(|note| note.to_string_lossy().into_owned())
}

/// The projects worked in lately, the latest first, each with the vault to
/// open it in; those no longer there are left out.
#[uniffi::export]
#[must_use]
pub fn recent_projects() -> Vec<RecentProject> {
    let remembered =
        state::folder().map_or_else(Remembered::default, |folder| Remembered::load(&folder));

    remembered
        .recent
        .iter()
        .filter_map(|recent| {
            recent.reopened().map(|(vault, note)| RecentProject {
                name: recent.name(),
                project: recent.project.to_string_lossy().into_owned(),
                vault: vault.to_string_lossy().into_owned(),
                note: note.map(|note| note.to_string_lossy().into_owned()),
            })
        })
        .collect()
}

/// Writes `line` to the device's log, `log.txt` in its state folder, for
/// what the iPad's own code met that the workspace did not.
#[uniffi::export]
pub fn write_log(line: &str) {
    beresta::log::write(line);
}

/// How the iPad keeps time with the other surfaces, in seconds, from the engine's and the
/// app's hubs, so its syncs and its light keep the same time as the Mac's.
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct Timing {
    /// How long apart syncs run while the app is in front.
    pub sync_interval: f64,
    /// When to draw the light again after a sync begins: a moment after it turns amber, so a
    /// sync still running then is drawn amber.
    pub amber_check: f64,
    /// How long a sync waits for iCloud to bring files down.
    pub icloud_patience: f64,
}

/// How the iPad keeps time.
#[uniffi::export]
#[must_use]
pub fn timing() -> Timing {
    Timing {
        sync_interval: beresta::timing::SYNC_INTERVAL.as_secs_f64(),
        amber_check: (beresta_app::timing::AMBER_AFTER + beresta_app::timing::DRAW_MARGIN)
            .as_secs_f64(),
        icloud_patience: beresta::timing::ICLOUD_PATIENCE.as_secs_f64(),
    }
}

/// The version of beresta the shell is built from.
#[uniffi::export]
#[must_use]
pub fn version() -> String {
    beresta::VERSION.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use beresta_app::light::Lamp;

    /// A pasteboard of its own, for a test.
    #[derive(Default)]
    struct Held(Mutex<Option<String>>);

    impl Pasteboard for Held {
        fn text(&self) -> Option<String> {
            self.0.lock().ok().and_then(|held| held.clone())
        }

        fn set_text(&self, text: String) {
            if let Ok(mut held) = self.0.lock() {
                *held = Some(text);
            }
        }
    }

    /// A shell over `vault`, which a sync also fills, remembering nothing.
    fn shell(vault: &Path, size: (f32, f32)) -> Shell {
        let vault = vault.to_string_lossy();

        Shell::with_state(
            &vault,
            &vault,
            size,
            2.0,
            Arc::new(Held::default()),
            None,
            None,
        )
    }

    #[test]
    fn the_shell_opens_a_note_takes_typing_and_saves_it() {
        let vault = tempfile::tempdir().expect("a folder");
        let note = vault.path().join("Note.md");
        std::fs::write(&note, "Text.\n").expect("written");
        let shell = shell(vault.path(), (600.0, 400.0));
        assert_eq!(shell.note(), None);

        shell.open(&note.to_string_lossy());
        // A note opens in its pages; these keys are the editor's.
        shell.lock().workspace.show_desk(Desk::Editor);
        assert_eq!(shell.note().as_deref(), Some(&*note.to_string_lossy()));
        // Typing waits for a cursor, as on the Mac: a tap at the start of the
        // text puts it there.
        shell.type_text("Not yet. ".to_owned());
        let (x, y) = shell.lock().workspace.column_origin();
        shell.tap(x + 1.0, y + 12.0);
        shell.type_text("More. ".to_owned());
        shell.save();
        assert_eq!(
            std::fs::read_to_string(&note).expect("read"),
            "More. Text.\n"
        );
        assert!(shell.title().contains("Note"));
        assert_eq!(version(), beresta::VERSION);
    }

    #[test]
    fn the_workspace_knows_the_projects_folder_whichever_vault_is_open() {
        let projects = tempfile::tempdir().expect("a folder");
        let project = projects.path().join("Notes");
        std::fs::create_dir_all(&project).expect("made");
        let shell = Shell::with_state(
            &projects.path().to_string_lossy(),
            &project.to_string_lossy(),
            (600.0, 400.0),
            2.0,
            Arc::new(Held::default()),
            None,
            None,
        );
        let real = std::fs::canonicalize(projects.path()).expect("there");
        assert_eq!(shell.lock().workspace.projects.as_deref(), Some(&*real));

        shell.open_vault(&projects.path().to_string_lossy());
        assert_eq!(shell.lock().workspace.projects.as_deref(), Some(&*real));
    }

    #[test]
    fn a_sync_brings_the_macs_projects_and_its_edits_to_the_vault() {
        let place = tempfile::tempdir().expect("a folder");
        let cloud = place.path().join("Beresta");
        let mac_home = place.path().join("Mac");
        let ipad_vault = place.path().join("iPad");
        let book = mac_home.join("Writing/Book");
        std::fs::create_dir_all(book.join(".beresta")).expect("made");
        std::fs::create_dir_all(&ipad_vault).expect("made");
        std::fs::write(book.join("Fibers.md"), "Fibers.\n").expect("written");
        let mac = Device {
            id: "mac-id".to_owned(),
            name: "Mac".to_owned(),
        };
        let mac_settings = Settings {
            folder: Some(cloud.clone()),
            projects: Some(mac_home.clone()),
            record: Some(place.path().join("mac-projects.toml")),
            ..Settings::default()
        };
        projects::start(&mac_settings, &mac, &book).expect("started");
        let _ = projects::sync_all(&mac_settings, &mac);

        let ipad_settings = || Settings {
            record: Some(place.path().join("ipad-projects.toml")),
            ..Settings::default()
        };
        let shell = shell(&ipad_vault, (600.0, 400.0));
        let synced = shell.sync_with(&cloud.to_string_lossy(), false, ipad_settings());
        assert_eq!(synced.joined, 1);
        assert_eq!(synced.summary, "synced: 1 file from Mac");
        let lit = shell.lock().workspace.light.shown(Instant::now());
        assert_eq!(lit, Some((Lamp::Done, 1.0)), "the light is green");
        let redraw = shell.next_redraw_in().expect("the green fades");
        assert!(redraw > 4.0 && redraw <= 5.0, "{redraw}");
        // The shell was given the vault as the temporary folder names it,
        // which on a Mac, as on an iPad, is under /var; it knows it by its
        // real path.
        let real = ipad_vault.canonicalize().expect("real");
        let note = real.join("Writing/Book/Fibers.md");
        assert_eq!(std::fs::read_to_string(&note).expect("read"), "Fibers.\n");
        assert!(
            shell.lock().workspace.vault.find(&note).is_some(),
            "the sidebar shows the project"
        );

        // An edit on the Mac reaches the note open on the iPad.
        shell.open(&note.to_string_lossy());
        std::fs::write(book.join("Fibers.md"), "Fibers, edited.\n").expect("written");
        let _ = projects::sync_all(&mac_settings, &mac);
        let synced = shell.sync_with(&cloud.to_string_lossy(), false, ipad_settings());
        assert_eq!(synced.joined, 0);
        let text = shell
            .lock()
            .workspace
            .note
            .as_ref()
            .map(|pane| pane.editor.text().to_owned());
        assert_eq!(text.as_deref(), Some("Fibers, edited."));
    }

    // The iPad's keyboard holds ⌘, which is the command key only where
    // the shell is built for Apple's systems.
    #[test]
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    fn the_ipad_offers_the_macs_menus_less_what_it_decides_itself() {
        let vault = tempfile::tempdir().expect("a folder");
        let note = vault.path().join("Note.md");
        std::fs::write(&note, "Text.\n").expect("written");
        let shell = shell(vault.path(), (600.0, 400.0));
        shell.open(&note.to_string_lossy());
        let lines = menus();
        let titles: Vec<&str> = lines.iter().map(|line| line.title.as_str()).collect();
        for kept in [
            "Open Vault…",
            "Reader",
            "Zoom In",
            "Sync Now",
            "Show Note in Files",
        ] {
            assert!(titles.contains(&kept), "{kept}");
        }
        for left in [
            "Fit the Document",
            "While Open",
            "Move Note to Trash",
            "Show Note in Finder",
        ] {
            assert!(!titles.contains(&left), "{left}");
        }
        assert!(lines.iter().all(|line| line.path[0] != "Window"));
        let reader = lines
            .iter()
            .find(|line| line.title == "Reader")
            .expect("Reader");
        assert_eq!(reader.path, ["View", "Document"]);
        assert_eq!(reader.kind, MenuKind::Mark);
        let shortcut = reader.shortcut.as_ref().expect("a key");
        assert_eq!((shortcut.key.as_str(), shortcut.command), ("r", true));
        // No menu opens or closes on a separator, nor has two in a row.
        for pair in lines.windows(2) {
            let both = pair.iter().all(|line| line.kind == MenuKind::Separator);
            assert!(!(both && pair[0].path == pair[1].path), "{pair:?}");
        }
        let sync = lines.iter().filter(|line| line.path == ["File", "Sync"]);
        assert_eq!(
            sync.clone().next().map(|line| line.kind),
            Some(MenuKind::Item)
        );

        assert_eq!(shell.is_marked(reader.choice), Some(false));
        assert_eq!(shell.choose(reader.choice), Errand::Nothing);
        assert_eq!(shell.is_marked(reader.choice), Some(true));
        let sync_now = lines
            .iter()
            .find(|line| line.title == "Sync Now")
            .expect("Sync Now");
        assert_eq!(shell.choose(sync_now.choice), Errand::SyncNow);
        let vault_line = lines
            .iter()
            .find(|line| line.title == "Open Vault…")
            .expect("it");
        assert_eq!(shell.wants(), Wants::default());
        shell.choose(vault_line.choice);
        assert!(shell.wants().vault, "the shell is asked for a folder");
        // A citation copied from the library reaches the pasteboard.
        shell
            .lock()
            .workspace
            .ask(Effect::Copy("[@page-1993]".to_owned()));
        assert_eq!(shell.wants().copy.as_deref(), Some("[@page-1993]"));
        assert_eq!(shell.wants(), Wants::default(), "and asked once");
    }

    #[test]
    fn a_menu_neither_opens_nor_closes_on_a_separator_when_items_are_left_out() {
        let entries = [
            Entry::Separator,
            Entry::Item("Save", Choice::Save),
            Entry::Separator,
            Entry::Item(
                "Fill the Screen",
                Choice::Size(beresta_app::menus::Fit::Screen),
            ),
        ];
        let mut lines = Vec::new();
        lines_of(&["File".to_owned()], &entries, &offered(), &mut lines);
        let kinds: Vec<MenuKind> = lines.iter().map(|line| line.kind).collect();
        assert_eq!(kinds, [MenuKind::Item]);
    }

    // The iPad's keyboard holds ⌘, which is the command key only where
    // the shell is built for Apple's systems.
    #[test]
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    fn keys_from_the_ipads_keyboard_edit_and_copy_to_its_pasteboard() {
        let vault = tempfile::tempdir().expect("a folder");
        let note = vault.path().join("Note.md");
        std::fs::write(&note, "Text.\n").expect("written");
        let shell = shell(vault.path(), (600.0, 400.0));
        shell.open(&note.to_string_lossy());
        // A note opens in its pages; these keys are the editor's.
        shell.lock().workspace.show_desk(Desk::Editor);
        let press = |key: &str, text: Option<&str>, command: bool| KeyPress {
            key: key.to_owned(),
            text: text.map(str::to_owned),
            shift: false,
            control: false,
            alt: false,
            command,
        };
        assert!(shell.key(press("a", None, true)));
        assert!(shell.key(press("c", None, true)));
        assert_eq!(shell.pasteboard.text().as_deref(), Some("Text."));
        assert!(shell.key(press("End", None, false)));
        assert!(shell.key(press("!", Some("!"), false)));
        assert!(shell.key(press("Backspace", None, false)));
        assert!(shell.key(press("?", Some("?"), false)));
        shell.save();
        assert_eq!(std::fs::read_to_string(&note).expect("read"), "Text.?\n");
    }

    #[test]
    fn the_zoom_follows_a_pinch_and_is_remembered_with_the_note() {
        let vault = tempfile::tempdir().expect("a folder");
        let state = tempfile::tempdir().expect("a folder");
        std::fs::write(vault.path().join("Note.md"), "Text.\n").expect("written");
        let note = vault.path().canonicalize().expect("real").join("Note.md");
        let open = || {
            let path = vault.path().to_string_lossy();
            let held = Arc::new(Held::default());
            let size = (1200.0, 800.0);
            Shell::with_state(
                &path,
                &path,
                size,
                2.0,
                held,
                Some(state.path().to_owned()),
                None,
            )
        };
        let shell = open();
        shell.open(&note.to_string_lossy());
        shell.pinch(4, 1.2);
        assert_eq!(shell.zoom_step(), 6);
        shell.pinch(4, 0.1);
        assert_eq!(shell.zoom_step(), 0);
        shell.pinch(6, 1.0);
        drop(shell);

        let again = open();
        assert_eq!(again.zoom_step(), 6);
        assert_eq!(again.note().as_deref(), Some(&*note.to_string_lossy()));
    }

    #[test]
    fn a_project_is_made_as_a_one_note_article_and_refuses_a_bad_name() {
        let folder = tempfile::tempdir().expect("a folder");
        let projects = folder.path().to_string_lossy();
        let note = make_project(&projects, " Field Notes ", None).expect("made");
        let root = folder.path().join("Field Notes");
        assert_eq!(PathBuf::from(&note), root.join("Field Notes.md"));
        assert!(
            root.join(beresta::files::PROJECT_DIRECTORY).is_dir(),
            "a project"
        );
        let information =
            std::fs::read_to_string(root.join(beresta::files::DOCUMENT_FILE)).expect("read");
        assert!(
            information.contains("title = \"Field Notes\""),
            "{information}"
        );
        assert_eq!(
            std::fs::read_to_string(&note).expect("read"),
            "# Field Notes\n\n"
        );

        for bad in [
            "",
            "  ",
            "a/b",
            ".hidden",
            "+aux",
            "_scratch",
            "Field Notes",
        ] {
            assert!(
                make_project(&projects, bad, None).is_err(),
                "“{bad}” refused"
            );
        }
    }

    #[test]
    fn the_menu_lies_over_the_sidebars_button_while_the_sidebar_shows() {
        let vault = tempfile::tempdir().expect("a folder");
        let shell = shell(vault.path(), (1200.0, 800.0));
        let place = shell.menu_place().expect("the sidebar shows");
        let middle = (place.x + 0.5 * place.width, place.y + 0.5 * place.height);
        assert!(Sidebar::vault_button().contains(middle));
        shell.lock().workspace.sidebar.is_hidden = true;
        assert_eq!(shell.menu_place(), None);
    }

    #[test]
    fn the_keyboard_is_wanted_only_with_the_cursor_in_a_note() {
        let vault = tempfile::tempdir().expect("a folder");
        std::fs::create_dir(vault.path().join(".beresta")).expect("a project");
        std::fs::write(vault.path().join("Note.md"), "Text.\n").expect("written");
        let note = vault.path().canonicalize().expect("real").join("Note.md");
        let shell = shell(vault.path(), (1200.0, 800.0));
        assert!(!shell.is_editing(), "nothing open");
        shell.open(&note.to_string_lossy());
        assert!(!shell.is_editing(), "the note opens in its pages");
        shell.lock().workspace.show_desk(Desk::Editor);
        shell
            .lock()
            .workspace
            .note
            .as_mut()
            .expect("open")
            .editor
            .set_has_cursor(false);
        assert!(!shell.is_editing(), "reading the note");
        shell
            .lock()
            .workspace
            .note
            .as_mut()
            .expect("open")
            .editor
            .set_has_cursor(true);
        assert!(shell.is_editing(), "the cursor in it");
        shell.type_text("More. ".to_owned());
        let text = shell
            .lock()
            .workspace
            .note
            .as_ref()
            .expect("open")
            .editor
            .text()
            .to_owned();
        assert!(text.contains("More. "), "{text}");
        shell.lock().workspace.show_pages();
        assert!(!shell.is_editing(), "the pages shown");
    }

    #[test]
    fn a_vault_left_with_nothing_open_opens_with_nothing_open() {
        let vault = tempfile::tempdir().expect("a folder");
        let state = tempfile::tempdir().expect("a folder");
        std::fs::write(vault.path().join("Note.md"), "Text.\n").expect("written");
        let note = vault.path().canonicalize().expect("real").join("Note.md");
        let open = || {
            let path = vault.path().to_string_lossy();
            let held = Arc::new(Held::default());
            Shell::with_state(
                &path,
                &path,
                (1200.0, 800.0),
                2.0,
                held,
                Some(state.path().to_owned()),
                None,
            )
        };
        let shell = open();
        shell.open(&note.to_string_lossy());
        drop(shell);
        assert!(open().note().is_some(), "the open note is remembered");

        let shell = open();
        let close = KeyPress {
            key: "w".to_owned(),
            text: None,
            shift: false,
            control: false,
            alt: false,
            command: true,
        };
        assert!(shell.key(close));
        drop(shell);
        assert_eq!(open().note(), None, "and a closed one forgotten");
    }

    #[test]
    fn a_quick_action_starts_a_new_note_or_the_quick_open_and_the_project_is_recent() {
        let vault = tempfile::tempdir().expect("a folder");
        let state = tempfile::tempdir().expect("a folder");
        let root = vault.path().canonicalize().expect("real");
        std::fs::create_dir_all(root.join("Book/.beresta")).expect("made");
        let note = root.join("Book/1. One.md");
        std::fs::write(&note, "Text.\n").expect("written");
        let path = root.to_string_lossy();
        let shell = Shell::with_state(
            &path,
            &path,
            (1200.0, 800.0),
            2.0,
            Arc::new(Held::default()),
            Some(state.path().to_owned()),
            None,
        );
        shell.open(&note.to_string_lossy());
        shell.begin(Start::NewNote);
        assert_eq!(
            shell.note(),
            Some(root.join("Book/Untitled.md").to_string_lossy().into_owned())
        );
        shell.begin(Start::OpenNote);
        assert!(shell.lock().workspace.quick_open().is_some());
        let remembered = Remembered::load(state.path());
        let projects: Vec<&Path> = remembered
            .recent
            .iter()
            .map(|recent| recent.project.as_path())
            .collect();
        assert_eq!(projects, [root.join("Book").as_path()]);
    }

    #[test]
    fn a_first_launch_zooms_the_note_to_fill_the_view() {
        let vault = tempfile::tempdir().expect("a folder");
        let state = tempfile::tempdir().expect("a folder");
        let note = vault.path().join("Note.md");
        std::fs::write(&note, "Text.\n").expect("written");
        let mut remembered = Remembered::default();
        let real_vault = vault.path().canonicalize().expect("real");
        remembered
            .notes
            .insert(real_vault.clone(), real_vault.join("Note.md"));
        remembered.save(state.path());
        let path = vault.path().to_string_lossy();
        let shell = Shell::with_state(
            &path,
            &path,
            (2400.0, 800.0),
            2.0,
            Arc::new(Held::default()),
            Some(state.path().to_owned()),
            None,
        );
        let step = usize::try_from(shell.zoom_step()).expect("a step");
        assert_eq!(step, shell.lock().workspace.filling_zoom_step());
        assert!(step > beresta_app::workspace::DEFAULT_ZOOM, "{step}");
    }

    #[test]
    fn another_vault_opens_while_a_sync_still_fills_the_projects() {
        let projects = tempfile::tempdir().expect("a folder");
        let book = projects.path().join("Book");
        std::fs::create_dir_all(&book).expect("made");
        std::fs::write(book.join("One.md"), "One.\n").expect("written");
        let shell = shell(projects.path(), (600.0, 400.0));
        shell.open_vault(&book.to_string_lossy());
        assert_eq!(
            shell.vault(),
            book.canonicalize().expect("real").to_string_lossy()
        );
        assert_eq!(
            shell.projects,
            projects.path().canonicalize().expect("real")
        );
    }

    #[test]
    fn a_drag_scrolls_the_note_under_it() {
        let vault = tempfile::tempdir().expect("a folder");
        let note = vault.path().join("Long.md");
        std::fs::write(&note, "A paragraph of the note.\n\n".repeat(200)).expect("written");
        let shell = shell(vault.path(), (600.0, 400.0));
        shell.open(&note.to_string_lossy());
        // A note opens in its pages; these keys are the editor's.
        shell.lock().workspace.show_desk(Desk::Editor);
        let (x, before) = shell.lock().workspace.column_origin();
        shell.scroll(x + 10.0, 200.0, 120.0);
        let (_, after) = shell.lock().workspace.column_origin();
        assert!(after < before, "the column moved up: {before} to {after}");
    }

    #[test]
    fn a_frame_is_as_many_pixels_as_the_view_at_its_scale() {
        assert_eq!(pixels((600.0, 400.0), 2.0), (1200, 800));
        assert_eq!(pixels((0.0, 10.4), 1.0), (1, 10));

        let vault = tempfile::tempdir().expect("a folder");
        let shell = shell(vault.path(), (300.0, 200.0));
        shell.resize(150.0, 100.0, 2.0);
        match shell.frame() {
            Ok(frame) => {
                assert_eq!((frame.width, frame.height), (300, 200));
                assert_eq!(frame.pixels.len(), 4 * 300 * 200);
            }
            // A machine without a GPU cannot draw.
            Err(error) => eprintln!("skipped: {error}"),
        }
    }
}
