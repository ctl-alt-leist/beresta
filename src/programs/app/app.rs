//! The app in its window: what it shows, the events it takes, and what it
//! remembers for the next launch.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use pinax::build::LaidOut;
use pinax::document::layout::fonts::FontBook;
use pinax::document::layout::pages::Item;
use pinax::document::render::screen::{PAPER, Painter};
use vello::Scene;
use vello::kurbo::Affine;
use vello::peniko::ImageBrush;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{Window, WindowId};

use crate::gpu::Gpu;
use crate::menu::{Choice, Deed, Fit, Press};
use crate::watch::{self, Watcher};
use pinax_app::export::{self, Scope};
use pinax_app::files::FileAction;
use pinax_app::keys;
use pinax_app::note::{self, Action};
use pinax_app::spelling::Spelling;
use pinax_app::state::{self, Remembered};
use pinax_app::sync;
use pinax_app::ui::{self, LabelLook, MUTED, Ui};
use pinax_app::view::{self, DESK, LINE, PageView};
use pinax_app::workspace::{DEFAULT_ZOOM, FieldChange, Focus, Workspace};

/// What wakes the event loop besides the window: files changed on disk, as
/// the watcher hands them over, or an item chosen from the menu bar.
#[derive(Debug)]
pub enum Wake {
    /// Files changed on disk.
    Changed(Vec<PathBuf>),
    /// A menu item was chosen.
    Chose(Choice),
    /// An export finished, with what to say of it.
    Exported(Result<String, String>),
    /// A sync of the vault's projects finished: the vault, and what came
    /// of it.
    Synced(PathBuf, sync::Outcome),
}

/// The window's size on first opening, in points.
pub const WINDOW: (f64, f64) = (1280.0, 860.0);

/// The open-folder button on the welcome screen: its size.
const BUTTON: (f32, f32) = (180.0, 32.0);

/// What the window shows.
pub enum Mode {
    /// No vault yet: a way to open one.
    Welcome(Box<Ui>),
    /// A vault, its files, and a note.
    Workspace(Box<Workspace>),
    /// A document's pages.
    Pages {
        /// The fonts the pages use.
        book: Box<FontBook>,
        /// The page's size in points, as layout gives it.
        page_size: (f32, f32),
        /// The pages and where the window looks at them.
        view: PageView,
    },
}

/// The app before and after its window opens.
pub struct App {
    title: String,
    /// What it shows.
    pub mode: Mode,
    /// The window's size in logical pixels.
    pub window_size: (f64, f64),
    painter: Painter,
    /// The scene drawn, kept to be drawn into again.
    pub scene: Scene,
    modifiers: ModifiersState,
    /// Where the pointer is, in logical pixels.
    pointer: (f64, f64),
    pointer_down: bool,
    /// The system clipboard, opened on first use; none where the system
    /// has none to give.
    clipboard: Option<arboard::Clipboard>,
    /// What is remembered, and where; none where there is nowhere to keep
    /// it.
    remembered: Remembered,
    state_folder: Option<PathBuf>,
    window: Option<(Arc<Window>, Gpu)>,
    /// The way into the event loop for the watcher, once it runs.
    proxy: Option<EventLoopProxy<Wake>>,
    /// Whether an export is being built.
    is_exporting: bool,
    /// Whether a sync is running.
    is_syncing: bool,
    /// When the next sync is due; none for as soon as the loop is free.
    next_sync: Option<Instant>,
    /// The menu bar, once the app is running.
    #[cfg(target_os = "macos")]
    menus: Option<crate::menu::Menus>,
    /// The vault being watched.
    watcher: Option<Watcher>,
    /// What stopped the app, if anything did.
    pub failure: Option<String>,
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "a window is a few thousand points across"
)]
fn points((x, y): (f64, f64)) -> (f32, f32) {
    (x as f32, y as f32)
}

impl App {
    /// The app showing `mode` in a window `window_size` big, remembering
    /// what it opens in `state_folder`, if it is given one.
    #[must_use]
    pub fn with_mode(
        title: String,
        mode: Mode,
        window_size: (f64, f64),
        state_folder: Option<PathBuf>,
    ) -> Self {
        let remembered = state_folder
            .as_deref()
            .map_or_else(Remembered::default, Remembered::load);

        Self {
            title,
            mode,
            window_size,
            painter: Painter::new(),
            scene: Scene::new(),
            modifiers: ModifiersState::default(),
            pointer: (0.0, 0.0),
            pointer_down: false,
            clipboard: None,
            remembered,
            state_folder,
            window: None,
            proxy: None,
            is_exporting: false,
            is_syncing: false,
            next_sync: None,
            #[cfg(target_os = "macos")]
            menus: None,
            watcher: None,
            failure: None,
        }
    }

    /// Gives the app its way into the event loop, and starts watching the
    /// vault open.
    pub fn set_proxy(&mut self, proxy: EventLoopProxy<Wake>) {
        self.proxy = Some(proxy);
        self.watch();
    }

    /// Watches the open vault, in place of any watched before. A vault
    /// that cannot be watched is still edited; changes made elsewhere then
    /// show only when a file is opened again.
    fn watch(&mut self) {
        self.watcher = None;
        if let (Mode::Workspace(workspace), Some(proxy)) = (&self.mode, &self.proxy) {
            let proxy = proxy.clone();
            self.watcher = watch::watch(&workspace.vault.root, move |paths| {
                // The loop is gone only when the app is closing.
                drop(proxy.send_event(Wake::Changed(paths)));
            })
            .ok();
        }
    }

    /// The app as a launch with nothing named opens it: on the vault last
    /// open, with its last note, or else on the welcome screen. Unless
    /// `is_remembering`, as for a snapshot, it neither reads nor writes
    /// what it remembers, so it opens nothing the writer last had open and
    /// changes nothing the next launch opens.
    #[must_use]
    pub fn launch(is_remembering: bool) -> Self {
        let state_folder = if is_remembering {
            state::folder()
        } else {
            None
        };
        let mut app = Self::with_mode(
            "pinax".to_owned(),
            Mode::Welcome(Box::new(Ui::new())),
            WINDOW,
            state_folder,
        );
        let vault = app.remembered.vault.clone().filter(|vault| vault.is_dir());
        if let Some(vault) = vault {
            app.open_vault(&vault, None);
        }

        app
    }

    /// The vault the next launch would open.
    #[must_use]
    pub fn remembered_vault(&self) -> Option<PathBuf> {
        self.remembered.vault.clone()
    }

    /// The app showing a document's pages.
    #[must_use]
    pub fn pages(laid_out: LaidOut) -> Self {
        let size = laid_out.style.page.size;
        let page_size = (f64::from(size.0), f64::from(size.1));
        let window = (page_size.0 + 2.0 * view::GAP, 900.0);
        let mode = Mode::Pages {
            book: Box::new(laid_out.book),
            page_size: size,
            view: PageView::new(laid_out.pages, page_size, window),
        };

        Self::with_mode(laid_out.title, mode, window, None)
    }

    /// Opens the vault at `root`, and in it `note` or else the note last
    /// open there.
    pub fn open_vault(&mut self, root: &Path, note: Option<&Path>) {
        if let Mode::Workspace(workspace) = &mut self.mode {
            workspace.save();
        }
        let mut workspace = Workspace::new(root, points(self.window_size));
        // A vault opened syncs at once.
        self.next_sync = None;
        workspace.zoom_to(self.remembered.zoom_step.unwrap_or(DEFAULT_ZOOM));
        let global = pinax::config::lexicon();
        // Words learned before the lexicon was a folder move into it.
        let olds = [self.state_folder.clone(), pinax::config::folder()];
        let config_lexicon = pinax::config::folder().map(|folder| state::old_lexicon(&folder));
        let old_files = olds
            .iter()
            .flatten()
            .map(|folder| state::old_words(folder))
            .chain(config_lexicon);
        for old in old_files {
            if let Some(global) = global.as_ref().filter(|_| old.is_file()) {
                pinax_app::spelling::move_learned(&old, global);
            }
        }
        // pinax's defaults are written out where the writer can read them;
        // one that cannot be written is still read from the app itself.
        if let Some(profiles) = pinax::config::profiles() {
            drop(pinax::defaults::write_profiles(&profiles));
        }
        if let Some(lexicon) = &global {
            drop(pinax::defaults::write_lexicon(lexicon));
        }
        if let Some(fonts) = pinax::config::fonts() {
            drop(pinax::defaults::write_fonts(&fonts));
        }
        workspace.spelling = Spelling::new(global);
        workspace.spelling.is_on = self.remembered.spelling.unwrap_or(true);
        let note = note
            .map(Path::to_owned)
            .or_else(|| self.remembered.note_in(root));
        if let Some(note) = note {
            workspace.open(&note);
        }
        self.mode = Mode::Workspace(Box::new(workspace));
        self.remember();
        self.update_title();
        self.watch();
    }

    /// Asks for a folder and opens it as the vault.
    fn choose_vault(&mut self) {
        let start = match &self.mode {
            Mode::Workspace(workspace) => Some(workspace.vault.root.clone()),
            _ => std::env::var_os("HOME").map(PathBuf::from),
        };
        let mut dialog = rfd::FileDialog::new().set_title("Open a Vault");
        if let Some(start) = start {
            dialog = dialog.set_directory(start);
        }
        if let Some(folder) = dialog.pick_folder() {
            self.open_vault(&folder, None);
        }
    }

    /// Saves the open note and syncs the vault's projects on a thread of
    /// its own, the outcome coming back as a wake; one sync at a time.
    fn sync(&mut self) {
        if let (Mode::Workspace(workspace), Some(proxy), false) =
            (&mut self.mode, &self.proxy, self.is_syncing)
        {
            workspace.save();
            let vault = workspace.vault.root.clone();
            let proxy = proxy.clone();
            self.is_syncing = true;
            std::thread::spawn(move || {
                let outcome = sync::run(&vault);
                // The vault is sent back with what came of it, so a sync of a
                // vault left meanwhile is not taken for the new one's.
                drop(proxy.send_event(Wake::Synced(vault, outcome)));
            });
        }
        // Until the sync comes back, none is due.
        self.next_sync = Some(Instant::now() + sync::INTERVAL);
    }

    /// Has the open vault's projects sync, or stop: they sync through the
    /// device's sync folder, iCloud Drive's unless set, wherever they are
    /// later moved.
    fn toggle_vault_sync(&mut self) {
        if let Mode::Workspace(workspace) = &mut self.mode {
            let vault = workspace.vault.root.clone();
            let is_synced = !workspace.syncs.is_vault_synced;
            workspace.message = Some(match sync::set_vault_synced(&vault, is_synced) {
                Ok(0) => format!("{} holds no project to sync", name_of(&vault)),
                Ok(_) if is_synced => {
                    self.next_sync = None;
                    format!("{} syncs", name_of(&vault))
                }
                Ok(_) => format!("{} no longer syncs", name_of(&vault)),
                Err(error) => format!("Cannot sync: {error}"),
            });
            workspace.syncs = sync::Syncs::of(&vault);
        }
    }

    /// Has this device sync in the background, as soon as anything
    /// changes, whether or not the app is open; or stop.
    fn toggle_background_sync(&mut self) {
        if let Mode::Workspace(workspace) = &mut self.mode {
            let is_on = !workspace.syncs.is_in_background;
            workspace.message = Some(match sync::set_in_background(is_on) {
                Ok(()) if is_on => "Syncing in the background".to_owned(),
                Ok(()) => "No longer syncing in the background".to_owned(),
                Err(error) => format!("Cannot change the background sync: {error}"),
            });
            workspace.syncs = sync::Syncs::of(&workspace.vault.root);
        }
    }

    /// Keeps the vault and its note for the next launch.
    fn remember(&mut self) {
        if let Mode::Workspace(workspace) = &self.mode {
            let root = workspace.vault.root.clone();
            if let Some(note) = workspace.note_path() {
                self.remembered.notes.insert(root.clone(), note);
            }
            self.remembered.vault = Some(root);
            if let Some(folder) = &self.state_folder {
                self.remembered.save(folder);
            }
        }
    }

    fn update_title(&mut self) {
        self.title = match &self.mode {
            Mode::Workspace(workspace) => workspace.title(),
            Mode::Welcome(_) => "pinax".to_owned(),
            Mode::Pages { .. } => self.title.clone(),
        };
        if let Some((window, _)) = &self.window {
            window.set_title(&self.title);
        }
        self.mark_menus();
    }

    /// Marks in the menus what the workspace shows, and fills the menu of
    /// profiles with the open note's project's; the menus change only when
    /// what they mark has.
    fn mark_menus(&mut self) {
        #[cfg(target_os = "macos")]
        if let (Mode::Workspace(workspace), Some(menus)) = (&self.mode, &mut self.menus) {
            let no_profiles = Vec::new();
            let profiles = workspace
                .note
                .as_ref()
                .map_or(&no_profiles, |pane| &pane.profiles);
            menus.show_profiles(profiles);
            menus.show(workspace.shown());
        }
    }

    /// Builds the scene of what is in view, in physical pixels.
    pub fn compose(&mut self, scale: f64) {
        self.scene.reset();
        let window = Affine::scale(scale);
        match &mut self.mode {
            Mode::Welcome(ui) => {
                for item in &welcome_items(self.window_size, ui) {
                    self.painter
                        .draw_item(&mut self.scene, item, &ui.book, window);
                }
            }
            Mode::Workspace(workspace) => {
                let (left, top, width, _) = workspace.desk();
                let color = if workspace.paged.is_some() {
                    view::DESK
                } else {
                    PAPER
                };
                let ground = ui::fill((left, 0.0), (width, workspace.size.1), color);
                self.painter
                    .draw_item(&mut self.scene, &ground, &workspace.ui.book, window);
                if let Some(paged) = workspace.paged.as_mut() {
                    let desk = window * Affine::translate((f64::from(left), f64::from(top)));
                    let book = paged.book.as_ref().unwrap_or(&workspace.ui.book);
                    let visible = paged.view.visible();
                    for n in visible.clone() {
                        let origin = paged.view.page_origin(n);
                        let transform =
                            desk * Affine::translate(origin) * Affine::scale(paged.view.zoom);
                        self.painter.draw_page(
                            &mut self.scene,
                            &paged.view.pages[n],
                            paged.page_size,
                            book,
                            transform,
                        );
                        let seen_at = paged.view.zoom * scale;
                        if let Some(image) =
                            paged.source.pdf_mut().and_then(|pdf| pdf.image(n, seen_at))
                        {
                            // Each page fills the slot of the first, whatever its own size.
                            let fitted = Affine::scale_non_uniform(
                                f64::from(paged.page_size.0) / f64::from(image.width),
                                f64::from(paged.page_size.1) / f64::from(image.height),
                            );
                            self.scene
                                .draw_image(&ImageBrush::new(image.clone()), transform * fitted);
                        }
                    }
                    if let Some(pdf) = paged.source.pdf_mut() {
                        // A page just above or below stays drawn for a short scroll.
                        pdf.keep(&(visible.start.saturating_sub(1)..visible.end + 1));
                    }
                } else if let (Some(reading), Some(pane)) = (&workspace.reading, &workspace.note) {
                    let (x, y) = workspace.reading_origin();
                    let zoom = workspace.zoom();
                    let column = window
                        * Affine::translate((f64::from(x), f64::from(y)))
                        * Affine::scale(f64::from(zoom));
                    // Only the notes that reach into the window are drawn.
                    let from = (top - y) / zoom;
                    let to = from + workspace.size.1 / zoom;
                    for item in reading.items(from, to) {
                        self.painter
                            .draw_item(&mut self.scene, &item, &pane.book, column);
                    }
                } else if workspace.note.is_some() {
                    let misspelled = workspace.misspellings();
                    let marks = workspace.find_marks();
                    let (x, y) = workspace.column_origin();
                    let column = window
                        * Affine::translate((f64::from(x), f64::from(y)))
                        * Affine::scale(f64::from(workspace.zoom()));
                    if let Some(pane) = &workspace.note {
                        // Only what the window shows of the column is drawn.
                        let zoom = workspace.zoom();
                        let shown = (-y / zoom)..((workspace.size.1 - y) / zoom);
                        for item in pane.items_within(&marks, &misspelled, shown) {
                            self.painter
                                .draw_item(&mut self.scene, &item, &pane.book, column);
                        }
                    }
                }
                // The chrome is drawn over the page, which may run under it
                // in a narrow window.
                for item in &workspace.chrome_items() {
                    self.painter
                        .draw_item(&mut self.scene, item, &workspace.ui.book, window);
                }
            }
            Mode::Pages {
                book,
                page_size,
                view,
            } => {
                for n in view.visible() {
                    let origin = view.page_origin(n);
                    let transform = window * Affine::translate(origin) * Affine::scale(view.zoom);
                    self.painter.draw_page(
                        &mut self.scene,
                        &view.pages[n],
                        *page_size,
                        book,
                        transform,
                    );
                }
            }
        }
    }

    fn redraw(&mut self) {
        self.place_input_method();
        let scale = self.scale();
        self.compose(scale);
        if let Some((_, gpu)) = self.window.as_mut()
            && let Err(error) = gpu.draw(&self.scene, DESK)
        {
            self.failure = Some(error.to_string());
        }
    }

    fn scale(&self) -> f64 {
        self.window
            .as_ref()
            .map_or(1.0, |(window, _)| window.scale_factor())
    }

    /// Sizes the window to `fit`: to the page, with or without the
    /// sidebar, keeping its height, or to the whole screen windows may take.
    fn fit_window(&mut self, fit: Fit) {
        let width = match &mut self.mode {
            Mode::Workspace(workspace) => {
                let width = workspace.fitting_width(fit == Fit::DocumentAndFiles);
                workspace.fit_note();
                workspace.fit_pages();
                Some(width)
            }
            _ => None,
        };
        if let Some((window, _)) = &self.window {
            if fit == Fit::Screen {
                window.set_maximized(true);
            } else if let Some(width) = width {
                window.set_maximized(false);
                let height = window
                    .inner_size()
                    .to_logical::<f64>(window.scale_factor())
                    .height;
                // The window reports its new size as a resize, which refits the desk.
                let _ = window.request_inner_size(LogicalSize::new(f64::from(width), height));
            }
        }
    }

    /// What an input method sends: the text it is composing, shown at the
    /// caret, and then the text it gives, typed as a key that types it would
    /// be. True when what is drawn changed.
    fn take_input_method(&mut self, ime: Ime) -> bool {
        let given = match (&mut self.mode, ime) {
            (Mode::Workspace(workspace), Ime::Preedit(text, _)) => {
                workspace.composing = text;
                None
            }
            (Mode::Workspace(workspace), Ime::Commit(text)) => {
                workspace.composing.clear();
                Some(text)
            }
            (Mode::Workspace(workspace), Ime::Disabled) => {
                workspace.composing.clear();
                None
            }
            _ => None,
        };

        given.is_none_or(|text| {
            self.key(&Press::typed(&text));
            true
        })
    }

    /// Saves the open note and builds `scope` of it to a PDF on a thread of
    /// its own, its result coming back as a wake; one export at a time.
    fn export(&mut self, scope: Scope) {
        if let Mode::Workspace(workspace) = &mut self.mode {
            workspace.save();
            let note = workspace.note_path();
            let profile = workspace
                .note
                .as_ref()
                .and_then(|pane| pane.profile_in_force().map(str::to_owned));
            let started = match (note, &self.proxy) {
                _ if self.is_exporting => Err("An export is already being built".to_owned()),
                (None, _) => Err("Open a note to export it, or its document".to_owned()),
                (Some(path), Some(proxy)) => export::target(&path, scope).map(|target| {
                    let proxy = proxy.clone();
                    std::thread::spawn(move || {
                        let said = export::run(&target, profile.as_deref());
                        drop(proxy.send_event(Wake::Exported(said)));
                    });
                }),
                (Some(_), None) => Err("Export is not available here".to_owned()),
            };
            self.is_exporting = started.is_ok();
            workspace.message =
                Some(started.map_or_else(|failure| failure, |()| "Exporting…".to_owned()));
        }
    }

    /// Tells the input method where the caret is, so what it offers opens
    /// beside it.
    fn place_input_method(&self) {
        let area = match &self.mode {
            Mode::Workspace(workspace) => workspace.caret_area(),
            _ => None,
        };
        if let (Some((window, _)), Some(((x, y), (width, height)))) = (&self.window, area) {
            window.set_ime_cursor_area(
                LogicalPosition::new(f64::from(x), f64::from(y)),
                LogicalSize::new(f64::from(width), f64::from(height)),
            );
        }
    }

    /// The wheel turned by `delta`: what is under the pointer scrolls.
    fn wheel(&mut self, delta: MouseScrollDelta) {
        let amount = match delta {
            MouseScrollDelta::LineDelta(_, lines) => -f64::from(lines) * LINE,
            MouseScrollDelta::PixelDelta(position) => -position.y / self.scale(),
        };
        match &mut self.mode {
            Mode::Pages { view, .. } => view.scroll_by(amount / view.zoom),
            Mode::Workspace(workspace) => {
                workspace.wheel(points(self.pointer), points((amount, 0.0)).0);
            }
            Mode::Welcome(_) => {}
        }
    }

    fn request_redraw(&self) {
        if let Some((window, _)) = &self.window {
            window.request_redraw();
        }
    }

    fn resize(&mut self, size: (f64, f64)) {
        self.window_size = size;
        match &mut self.mode {
            Mode::Pages { view, .. } => view.resize(size),
            Mode::Workspace(workspace) => workspace.resize(points(size)),
            Mode::Welcome(_) => {}
        }
    }

    /// What a key does; false when it does nothing.
    fn key(&mut self, event: &Press) -> bool {
        let before = self.open_note();
        let handled = self.key_beneath(event);
        self.after(before.as_deref());

        handled
    }

    /// The open note's file, in the workspace.
    fn open_note(&self) -> Option<PathBuf> {
        match &self.mode {
            Mode::Workspace(workspace) => workspace.note_path(),
            _ => None,
        }
    }

    /// After a key, a press, or a choice, with `before` the note open
    /// before it: a file asked to be shown is shown in the Finder, and a
    /// note opened in place of another is remembered.
    fn after(&mut self, before: Option<&Path>) {
        let reveal = match &mut self.mode {
            Mode::Workspace(workspace) => workspace.wants_reveal.take(),
            _ => None,
        };
        if let Some(path) = reveal {
            reveal_in_finder(&path);
        }
        if self.open_note().as_deref() != before {
            self.remember();
        }
        self.update_title();
    }

    fn key_beneath(&mut self, event: &Press) -> bool {
        let modifiers = event.modifiers;
        let command = modifiers.super_key() || modifiers.control_key();
        let is_open_key =
            command && matches!(&event.key, Key::Character(text) if text.eq_ignore_ascii_case("o"));
        let handled = match &mut self.mode {
            Mode::Pages { view, .. } => page_key(view, &event.key, modifiers),
            Mode::Welcome(_) => {
                let is_enter = event.key == Key::Named(NamedKey::Enter);
                if is_open_key || is_enter {
                    self.choose_vault();
                }
                is_open_key || is_enter
            }
            Mode::Workspace(workspace) => {
                let is_sidebar_key =
                    command && matches!(&event.key, Key::Character(text) if text == "\\");
                let is_quick_open_key = command
                    && !modifiers.shift_key()
                    && matches!(&event.key, Key::Character(text) if text == "o" || text == "p");
                let letter = match &event.key {
                    Key::Character(text) if command => text.to_lowercase(),
                    _ => String::new(),
                };
                if workspace.quick_open.is_some() {
                    quick_open_key(workspace, event);
                    true
                } else if workspace.context_menu.is_some() && !command {
                    // A key closes the context menu and does nothing more.
                    workspace.context_menu = None;
                    true
                } else if workspace.sidebar.renaming.is_some() && !command {
                    rename_key(workspace, event);
                    true
                } else if letter == "n" {
                    workspace.make_new_here(modifiers.shift_key());
                    true
                } else if letter == "f" {
                    if modifiers.shift_key() {
                        workspace.show_search();
                    } else {
                        workspace.show_find();
                    }
                    true
                } else if letter == "p" && modifiers.shift_key() {
                    workspace.toggle_pages();
                    true
                } else if letter == "h" && modifiers.shift_key() {
                    workspace.toggle_outline();
                    true
                } else if letter == "g" && workspace.find.is_some() {
                    workspace.step_find(!modifiers.shift_key());
                    true
                } else if workspace.focus == Focus::Find && !command {
                    find_key(workspace, event, modifiers.shift_key());
                    true
                } else if workspace.focus == Focus::Search && !command {
                    search_key(workspace, event);
                    true
                } else if is_open_key && modifiers.shift_key() {
                    self.choose_vault();
                    true
                } else if is_quick_open_key {
                    workspace.show_quick_open();
                    true
                } else if is_sidebar_key {
                    workspace.toggle_sidebar();
                    true
                } else if let Some(step) = zoom_key(workspace.zoom_step, &event.key, command) {
                    workspace.zoom_to(step);
                    self.remembered.zoom_step = Some(workspace.zoom_step);
                    self.remember();
                    true
                } else if letter == "r" && !modifiers.shift_key() {
                    workspace.toggle_reading();
                    true
                } else if workspace.reading.is_some() {
                    reading_key(workspace, &event.key, command)
                } else if let Some(paged) = workspace.paged.as_mut() {
                    page_key(&mut paged.view, &event.key, modifiers)
                } else {
                    let height = workspace.visible_height();
                    let clipboard = &mut self.clipboard;
                    workspace.note.as_mut().is_some_and(|pane| {
                        let handled = note_key(pane, event, modifiers, clipboard);
                        pane.reveal_cursor(height);
                        handled
                    })
                }
            }
        };
        self.update_title();

        handled
    }

    /// Does what a menu item asks; false when nothing changed.
    fn choose(&mut self, choice: Choice, event_loop: &ActiveEventLoop) -> bool {
        let before = self.open_note();
        let changed = match choice.deed() {
            Deed::Press(press) => self.key(&press),
            Deed::Run(command) => match &mut self.mode {
                Mode::Workspace(workspace) => {
                    let height = workspace.visible_height();
                    workspace.note.as_mut().is_some_and(|pane| {
                        let handled = pane.key(Action::Run(command), Instant::now());
                        pane.reveal_cursor(height);
                        handled
                    })
                }
                _ => false,
            },
            Deed::Profile(n) => match &mut self.mode {
                Mode::Workspace(workspace) => {
                    let name = workspace
                        .note
                        .as_ref()
                        .and_then(|pane| pane.profiles.get(n).cloned());
                    if let Some(name) = name {
                        workspace.choose_profile(name);
                    }
                    true
                }
                _ => false,
            },
            Deed::ToggleSpelling => match &mut self.mode {
                Mode::Workspace(workspace) => {
                    workspace.spelling.is_on = !workspace.spelling.is_on;
                    self.remembered.spelling = Some(workspace.spelling.is_on);
                    self.remember();
                    true
                }
                _ => false,
            },
            Deed::Show(view) => match &mut self.mode {
                Mode::Workspace(workspace) => {
                    workspace.show(view);
                    true
                }
                _ => false,
            },
            Deed::Fit { fit, .. } => {
                self.fit_window(fit);
                true
            }
            Deed::Export(scope) => {
                self.export(scope);
                true
            }
            Deed::SyncNow => {
                self.next_sync = None;
                true
            }
            Deed::SyncVault => {
                self.toggle_vault_sync();
                true
            }
            Deed::SyncInBackground => {
                self.toggle_background_sync();
                true
            }
            Deed::File(action) => match &mut self.mode {
                Mode::Workspace(workspace) => {
                    if action == FileAction::Rename {
                        workspace.rename_open();
                    } else if let Some(path) = workspace.note_path() {
                        workspace.act(action, &path);
                    }
                    true
                }
                _ => false,
            },
            Deed::Quit => {
                if let Mode::Workspace(workspace) = &mut self.mode {
                    workspace.save();
                }
                event_loop.exit();
                false
            }
        };
        self.after(before.as_deref());

        changed
    }

    fn press(&mut self) {
        let extend = self.modifiers.shift_key();
        let pointer = points(self.pointer);
        let on_button = is_on_button(self.window_size, pointer);
        match &mut self.mode {
            Mode::Workspace(workspace) => {
                let before = workspace.note_path();
                let follows = self.modifiers.super_key() && workspace.follow(pointer);
                if !follows {
                    workspace.press(pointer, extend);
                }
                let wants_vault = std::mem::take(&mut workspace.wants_vault);
                if let Some(address) = workspace.wants_address.take() {
                    open_address(&address);
                }
                if let Some(path) = workspace.wants_reveal.take() {
                    reveal_in_finder(&path);
                }
                if workspace.note_path() != before || follows {
                    self.remember();
                    self.update_title();
                }
                if wants_vault {
                    self.choose_vault();
                }
            }
            Mode::Welcome(_) if on_button => self.choose_vault(),
            _ => {}
        }
    }
}

/// Shows `path` selected in the Finder.
fn reveal_in_finder(path: &Path) {
    // Nothing more is done when it cannot be shown.
    let _ = std::process::Command::new("open")
        .arg("-R")
        .arg(path)
        .spawn();
}

/// Opens `address` in the system's own handler for it: a web page in the
/// browser, a mail address in the mail program.
fn open_address(address: &str) {
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    // The browser reports its own failures; the app has nothing to add.
    drop(std::process::Command::new(opener).arg(address).spawn());
}

/// The zoom step a key moves to from `step`: ⌘= or ⌘+ a step in, ⌘- a
/// step out, ⌘0 back to the note's own size. None for any other key.
fn zoom_key(step: usize, key: &Key, command: bool) -> Option<usize> {
    let text = match key {
        Key::Character(text) if command => text.as_str(),
        _ => "",
    };

    match text {
        "=" | "+" => Some(step + 1),
        "-" => Some(step.saturating_sub(1)),
        "0" => Some(DEFAULT_ZOOM),
        _ => None,
    }
}

/// The welcome screen's button, in a window `window_size` big: its
/// top-left corner.
fn button_origin(window_size: (f64, f64)) -> (f32, f32) {
    let (width, height) = points(window_size);

    (0.5 * (width - BUTTON.0), 0.5 * height)
}

/// Whether `point` is on the welcome screen's button.
fn is_on_button(window_size: (f64, f64), point: (f32, f32)) -> bool {
    let (left, top) = button_origin(window_size);

    point.0 >= left && point.0 <= left + BUTTON.0 && point.1 >= top && point.1 <= top + BUTTON.1
}

/// The welcome screen: the name, a button to open a folder, and a hint.
fn welcome_items(window_size: (f64, f64), ui: &mut Ui) -> Vec<Item> {
    let (width, height) = points(window_size);
    let title = LabelLook {
        size: 28.0,
        ..LabelLook::PLAIN.at_weight(600)
    };
    let title_width = ui.width("pinax", title);
    let (left, top) = button_origin(window_size);
    let button = LabelLook::PLAIN.at_weight(500);
    let label = "Open a Folder…";
    let label_width = ui.width(label, button);
    let hint = LabelLook::PLAIN.in_color(MUTED);
    let hint_text = "Choose the folder that holds your notes. ⌘O";
    let hint_width = ui.width(hint_text, hint);
    let mut items = ui.label(
        "pinax",
        title,
        (0.5 * (width - title_width), 0.5 * height - 28.0),
        width,
    );
    items.push(ui::fill((left, top), BUTTON, ui::BORDER));
    items.push(ui::fill(
        (left + 1.0, top + 1.0),
        (BUTTON.0 - 2.0, BUTTON.1 - 2.0),
        PAPER,
    ));
    items.extend(ui.label(
        label,
        button,
        (
            0.5 * (width - label_width),
            ui::baseline_in(top, BUTTON.1, button),
        ),
        BUTTON.0,
    ));
    items.extend(ui.label(
        hint_text,
        hint,
        (0.5 * (width - hint_width), top + BUTTON.1 + 28.0),
        width,
    ));

    items
}

/// What a key does with the quick open panel up: it types into its field,
/// moves the choice, opens the note chosen, or closes the panel.
fn quick_open_key(workspace: &mut Workspace, event: &Press) {
    let printable = event
        .text
        .as_deref()
        .filter(|text| !text.is_empty() && !text.chars().any(char::is_control));
    match (&event.key, workspace.quick_open.as_mut()) {
        (Key::Named(NamedKey::Escape), _) => workspace.quick_open = None,
        (Key::Named(NamedKey::Enter), Some(panel)) => {
            let selected = panel.selected;
            workspace.choose_quick_open(selected);
        }
        (Key::Named(NamedKey::ArrowDown), Some(panel)) => panel.step(1),
        (Key::Named(NamedKey::ArrowUp), Some(panel)) => panel.step(-1),
        (Key::Named(NamedKey::Backspace), Some(panel)) => panel.backspace(),
        (_, Some(panel)) => {
            if let Some(text) = printable {
                panel.type_text(text);
            }
        }
        (_, None) => {}
    }
}

/// The change a key makes to a field: printable text typed, or
/// Backspace; none for any other key.
fn field_change(event: &Press) -> Option<FieldChange> {
    let printable = event
        .text
        .as_deref()
        .filter(|text| !text.is_empty() && !text.chars().any(char::is_control));

    match (&event.key, printable) {
        (Key::Named(NamedKey::Backspace), _) => Some(FieldChange::Backspace),
        (_, Some(text)) => Some(FieldChange::Type(text.to_owned())),
        _ => None,
    }
}

/// A key while the find bar has the keyboard: Enter steps to the next
/// match, or the one before with Shift; Escape closes the bar.
fn find_key(workspace: &mut Workspace, event: &Press, shift: bool) {
    match &event.key {
        Key::Named(NamedKey::Escape) => workspace.close_find(),
        Key::Named(NamedKey::Enter) => workspace.step_find(!shift),
        _ => {
            if let Some(change) = field_change(event) {
                workspace.edit_find(&change);
            }
        }
    }
}

/// A key while the vault search has the keyboard: the arrows choose a
/// hit, Enter opens it, Escape closes the search.
/// What a key does while a file's new name is written: Enter gives it the
/// name, Escape leaves it its own, and the rest write.
fn rename_key(workspace: &mut Workspace, event: &Press) {
    match &event.key {
        Key::Named(NamedKey::Enter) => workspace.commit_rename(),
        Key::Named(NamedKey::Escape) => workspace.cancel_rename(),
        _ => {
            if let Some(change) = field_change(event) {
                workspace.edit_rename(&change);
            }
        }
    }
}

fn search_key(workspace: &mut Workspace, event: &Press) {
    match &event.key {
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
            if let Some(change) = field_change(event) {
                workspace.edit_search(&change);
            }
        }
    }
}

/// winit's key as the workspace reads keys.
pub fn pinax_key(key: &Key) -> keys::Key {
    use keys::NamedKey as Pinax;

    let named = |named: &NamedKey| match named {
        NamedKey::ArrowLeft => Some(Pinax::ArrowLeft),
        NamedKey::ArrowRight => Some(Pinax::ArrowRight),
        NamedKey::ArrowUp => Some(Pinax::ArrowUp),
        NamedKey::ArrowDown => Some(Pinax::ArrowDown),
        NamedKey::Home => Some(Pinax::Home),
        NamedKey::End => Some(Pinax::End),
        NamedKey::PageUp => Some(Pinax::PageUp),
        NamedKey::PageDown => Some(Pinax::PageDown),
        NamedKey::Backspace => Some(Pinax::Backspace),
        NamedKey::Delete => Some(Pinax::Delete),
        NamedKey::Enter => Some(Pinax::Enter),
        NamedKey::Tab => Some(Pinax::Tab),
        NamedKey::Escape => Some(Pinax::Escape),
        NamedKey::Space => Some(Pinax::Space),
        _ => None,
    };
    let key = match key {
        Key::Named(found) => named(found).map_or(keys::Key::Other, keys::Key::Named),
        Key::Character(text) => keys::Key::Character(text.to_string()),
        _ => keys::Key::Other,
    };

    key
}

/// winit's modifiers as the workspace reads them.
pub fn pinax_modifiers(modifiers: ModifiersState) -> keys::Modifiers {
    keys::Modifiers {
        shift: modifiers.shift_key(),
        control: modifiers.control_key(),
        alt: modifiers.alt_key(),
        command: modifiers.super_key(),
    }
}

/// What a key does to a note, reaching the clipboard for copy, cut, and
/// paste; false when it does nothing.
fn note_key(
    pane: &mut note::NotePane,
    event: &Press,
    modifiers: ModifiersState,
    clipboard: &mut Option<arboard::Clipboard>,
) -> bool {
    let now = Instant::now();
    let action = note::action(
        &pinax_key(&event.key),
        event.text.as_deref(),
        pinax_modifiers(modifiers),
    );
    if clipboard.is_none() {
        *clipboard = arboard::Clipboard::new().ok();
    }

    match (action, clipboard.as_mut()) {
        (Action::Copy, Some(clipboard)) => clipboard.set_text(pane.editor.copy()).is_ok(),
        (Action::Cut, Some(clipboard)) => clipboard.set_text(pane.cut(now)).is_ok(),
        (Action::Paste, Some(clipboard)) => {
            let pasted = clipboard.get_text().ok();
            if let Some(text) = &pasted {
                pane.paste(text, now);
            }
            pasted.is_some()
        }
        (action, _) => pane.key(action, now),
    }
}

/// What a key does in the paged view; false when it does nothing.
fn page_key(view: &mut PageView, key: &Key, modifiers: ModifiersState) -> bool {
    let command = modifiers.super_key() || modifiers.control_key();
    let page = view.window.1 / view.zoom - 2.0 * LINE;
    let mut handled = true;
    match (key, command) {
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

impl ApplicationHandler<Wake> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() {
            let attributes = Window::default_attributes()
                .with_title(&self.title)
                .with_window_icon(crate::window_icon())
                .with_min_inner_size(LogicalSize::new(640.0, 480.0))
                .with_inner_size(LogicalSize::new(self.window_size.0, self.window_size.1));
            let opened = event_loop
                .create_window(attributes)
                .map_err(|error| error.to_string())
                .and_then(|window| {
                    let window = Arc::new(window);
                    Gpu::new(Arc::clone(&window))
                        .map(|gpu| (window, gpu))
                        .map_err(|error| error.to_string())
                });
            // One window, never tabs, so the View menu offers none.
            #[cfg(target_os = "macos")]
            winit::platform::macos::ActiveEventLoopExtMacOS::set_allows_automatic_window_tabbing(
                event_loop, false,
            );
            #[cfg(target_os = "macos")]
            if let Some(proxy) = self.proxy.clone() {
                self.menus = Some(crate::menu::Menus::install(move |choice| {
                    // The loop is gone only when the app is closing.
                    drop(proxy.send_event(Wake::Chose(choice)));
                }));
                self.update_title();
            }
            match opened {
                Ok((window, gpu)) => {
                    let size = window.inner_size().to_logical(window.scale_factor());
                    self.resize((size.width, size.height));
                    // Accents from dead keys, and the input methods of
                    // other scripts, compose their text through the app.
                    window.set_ime_allowed(true);
                    window.request_redraw();
                    self.window = Some((window, gpu));
                }
                Err(error) => {
                    self.failure = Some(error);
                    event_loop.exit();
                }
            }
        }
    }

    /// Files changed on disk, or a menu item chosen.
    fn user_event(&mut self, event_loop: &ActiveEventLoop, wake: Wake) {
        match wake {
            Wake::Changed(paths) => {
                // An image changed on disk is decoded again where it is next drawn.
                self.painter.forget(&paths);
                if let Mode::Workspace(workspace) = &mut self.mode
                    && workspace.take_in(&paths)
                {
                    self.update_title();
                    self.request_redraw();
                }
            }
            Wake::Chose(choice) => {
                if self.choose(choice, event_loop) {
                    self.request_redraw();
                }
            }
            Wake::Synced(vault, outcome) => {
                self.is_syncing = false;
                self.next_sync = Some(Instant::now() + sync::INTERVAL);
                if let Mode::Workspace(workspace) = &mut self.mode
                    && workspace.vault.root == vault
                {
                    let written: Vec<PathBuf> = outcome
                        .written
                        .iter()
                        .map(|path| workspace.vault.root.join(path))
                        .collect();
                    if !written.is_empty() && workspace.take_in(&written) {
                        self.update_title();
                    }
                }
                if let Mode::Workspace(workspace) = &mut self.mode
                    && workspace.vault.root == vault
                {
                    workspace.sync_word = outcome.word();
                    self.request_redraw();
                }
            }
            Wake::Exported(said) => {
                self.is_exporting = false;
                if let Mode::Workspace(workspace) = &mut self.mode {
                    workspace.message = Some(said.unwrap_or_else(|failure| failure));
                    self.request_redraw();
                }
            }
        }
    }

    /// Between batches of events: a note is saved once the writer has
    /// paused, and the loop sleeps until the next save is due.
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let mut flow = ControlFlow::Wait;
        // A press, a key, or a menu may each change what is shown.
        self.mark_menus();
        let now = Instant::now();
        if let Mode::Workspace(workspace) = &mut self.mode {
            if workspace.save_if_due(now) {
                self.update_title();
            }
            if self.next_sync.is_none_or(|due| now >= due) {
                self.sync();
            }
            if let Mode::Workspace(workspace) = &self.mode {
                let save_due = workspace.note.as_ref().and_then(|pane| pane.save_due);
                let sync_due = self.next_sync.filter(|_| !self.is_syncing);
                let due = save_due.into_iter().chain(sync_due).min();
                flow = due.map_or(ControlFlow::Wait, ControlFlow::WaitUntil);
            }
        }
        event_loop.set_control_flow(flow);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                if let Mode::Workspace(workspace) = &mut self.mode {
                    workspace.save();
                }
                event_loop.exit();
            }
            WindowEvent::Resized(size) => {
                if let Some((window, gpu)) = self.window.as_mut() {
                    gpu.resize(size.width, size.height);
                    let logical = size.to_logical(window.scale_factor());
                    self.resize((logical.width, logical.height));
                }
                self.request_redraw();
            }
            // macOS may drop what a hidden or covered window showed, and a
            // window can open covered, its first frames drawn unseen; it is
            // drawn again whenever it comes back into view or to the front.
            WindowEvent::Occluded(false)
            | WindowEvent::Focused(true)
            | WindowEvent::ScaleFactorChanged { .. } => self.request_redraw(),
            // Leaving for another program leaves the note saved.
            WindowEvent::Focused(false) => {
                if let Mode::Workspace(workspace) = &mut self.mode {
                    workspace.save();
                }
            }
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::CursorLeft { .. } => {
                if let Mode::Workspace(workspace) = &mut self.mode
                    && workspace.sidebar.hover(&workspace.vault, None)
                {
                    self.request_redraw();
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                self.wheel(delta);
                self.request_redraw();
            }
            WindowEvent::CursorMoved { position, .. } => {
                let scale = self.scale();
                self.pointer = (position.x / scale, position.y / scale);
                let pointer = points(self.pointer);
                let pointer_down = self.pointer_down;
                if let Mode::Workspace(workspace) = &mut self.mode {
                    let dragged = pointer_down && workspace.drag(pointer);
                    if workspace.hover(pointer) || dragged {
                        self.request_redraw();
                    }
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                self.pointer_down = state == ElementState::Pressed;
                if self.pointer_down {
                    self.press();
                } else if let Mode::Workspace(workspace) = &mut self.mode {
                    workspace.release();
                }
                self.request_redraw();
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Right,
                ..
            } => {
                let pointer = points(self.pointer);
                if let Mode::Workspace(workspace) = &mut self.mode
                    && workspace.press_secondary(pointer)
                {
                    self.request_redraw();
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let press = Press {
                    key: event.logical_key.clone(),
                    text: event.text.as_deref().map(str::to_owned),
                    modifiers: self.modifiers,
                };
                if event.state == ElementState::Pressed && self.key(&press) {
                    self.request_redraw();
                }
            }
            WindowEvent::Ime(ime) => {
                if self.take_input_method(ime) {
                    self.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => {
                self.redraw();
                if self.failure.is_some() {
                    event_loop.exit();
                }
            }
            _ => {}
        }
    }
}

/// The last name of `path`, for a message.
fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_zoom_keys_step_in_out_and_back() {
        let key = |text: &str| Key::Character(text.into());
        assert_eq!(zoom_key(4, &key("="), true), Some(5));
        assert_eq!(zoom_key(4, &key("+"), true), Some(5));
        assert_eq!(zoom_key(4, &key("-"), true), Some(3));
        assert_eq!(zoom_key(0, &key("-"), true), Some(0));
        assert_eq!(zoom_key(7, &key("0"), true), Some(DEFAULT_ZOOM));
        assert_eq!(zoom_key(4, &key("="), false), None);
        assert_eq!(zoom_key(4, &key("a"), true), None);
    }
}
