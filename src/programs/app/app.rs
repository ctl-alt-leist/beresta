//! The app in its window: what it shows, the events it takes, and what it
//! remembers for the next launch.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use beresta::build::LaidOut;
use beresta::document::layout::fonts::FontBook;
use beresta::document::render::screen::Painter;
use vello::Scene;
use vello::kurbo::Affine;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{Window, WindowId};

use crate::watch::{self, Watcher};
use beresta_app::export::{self, Scope};
use beresta_app::frame::Onscreen;
use beresta_app::input::{self, Chosen, Clipboard};
use beresta_app::keys;
use beresta_app::menus::{Choice, Deed, Fit, Press};
use beresta_app::state::{self, Remembered};
use beresta_app::sync;
use beresta_app::ui::Ui;
use beresta_app::view::{self, DESK, LINE, PageView};
use beresta_app::workspace::{self, Effect, Workspace};

/// What wakes the event loop besides the window: files changed on disk, as
/// the watcher hands them over, or an item chosen from the menu bar.
#[derive(Debug)]
pub enum Wake {
    /// Files changed on disk.
    Changed(Vec<PathBuf>),
    /// A menu item was chosen, from the Mac's menu bar or the menus drawn
    /// in the window.
    Chose(Choice),
    /// An export finished, with what to say of it.
    Exported(Result<String, String>),
    /// Work the workspace started beside the UI thread is done.
    Worked,
    /// A sync of the vault's projects finished: the vault, and what came
    /// of it.
    Synced(PathBuf, sync::Outcome),
}

/// The window's size on first opening, in points.
pub const WINDOW: (f64, f64) = (1280.0, 860.0);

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
    /// The system clipboard.
    clipboard: Desktop,
    /// What is remembered, and where; none where there is nowhere to keep
    /// it.
    remembered: Remembered,
    state_folder: Option<PathBuf>,
    window: Option<(Arc<Window>, Onscreen)>,
    /// The way into the event loop for the watcher, once it runs.
    proxy: Option<EventLoopProxy<Wake>>,
    /// Whether an export is being built.
    is_exporting: bool,
    /// Whether a sync is running.
    is_syncing: bool,
    /// When the next sync is due; none for as soon as the loop is free.
    next_sync: Option<Instant>,
    /// When the sync light next changes, to draw it then.
    light_due: Option<Instant>,
    /// The menu bar, once the app is running.
    #[cfg(target_os = "macos")]
    menus: Option<crate::menu::Menus>,
    /// The vault being watched.
    watcher: Option<Watcher>,
    /// What stopped the app, if anything did.
    pub failure: Option<String>,
    /// The scheme the welcome screen is shown in: the appearance last
    /// chosen.
    welcome_scheme: beresta::theme::Scheme,
    /// The window's colors the theme dresses on the welcome screen.
    welcome_dress: Vec<(
        beresta::document::layout::units::Color,
        beresta::document::layout::units::Color,
    )>,
    /// The recent project under the pointer on the welcome screen.
    welcome_hover: Option<usize>,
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

        let appearance = beresta_app::appearance::Appearance::of_writer(
            remembered.theme.as_deref(),
            remembered.appearance,
        );
        Self {
            title,
            mode,
            window_size,
            painter: beresta_app::backdrop::painter(),
            scene: Scene::new(),
            modifiers: ModifiersState::default(),
            pointer: (0.0, 0.0),
            pointer_down: false,
            clipboard: Desktop::default(),
            remembered,
            state_folder,
            window: None,
            proxy: None,
            is_exporting: false,
            is_syncing: false,
            next_sync: None,
            light_due: None,
            #[cfg(target_os = "macos")]
            menus: None,
            watcher: None,
            failure: None,
            welcome_scheme: appearance.scheme(),
            welcome_dress: appearance.dress(),
            welcome_hover: None,
        }
    }

    /// Gives the app its way into the event loop, and starts watching the
    /// vault open.
    pub fn set_proxy(&mut self, proxy: EventLoopProxy<Wake>) {
        self.proxy = Some(proxy);
        self.watch();
        self.wake_on_work();
    }

    /// Has the workspace's work, done beside the UI thread, wake the loop
    /// to be taken in.
    fn wake_on_work(&mut self) {
        if let (Mode::Workspace(workspace), Some(proxy)) = (&mut self.mode, &self.proxy) {
            let proxy = proxy.clone();
            workspace.set_waker(std::sync::Arc::new(move || {
                // The loop is gone only when the app is closing.
                drop(proxy.send_event(Wake::Worked));
            }));
        }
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
            beresta_app::TITLE.to_owned(),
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

    /// Lists the recent projects the device remembers on the welcome
    /// screen, for a snapshot, which otherwise remembers nothing.
    pub fn show_remembered_recent(&mut self) {
        if let Some(folder) = state::folder() {
            self.remembered.recent = Remembered::load(&folder).recent;
        }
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
        // A vault opened syncs at once.
        self.next_sync = None;
        let global = beresta::config::lexicon();
        // Words learned before the lexicon was a folder move into it.
        let olds = [self.state_folder.clone(), beresta::config::folder()];
        let config_lexicon = beresta::config::folder().map(|folder| state::old_lexicon(&folder));
        let old_files = olds
            .iter()
            .flatten()
            .map(|folder| state::old_words(folder))
            .chain(config_lexicon);
        for old in old_files {
            if let Some(global) = global.as_ref().filter(|_| old.is_file()) {
                beresta_app::spelling::move_learned(&old, global);
            }
        }
        workspace::write_defaults();
        let mut workspace = Workspace::reopened(
            root,
            points(self.window_size),
            &self.remembered,
            beresta_app::preferences::Preferences::file().as_deref(),
            note,
        );
        // Only the Mac gives the app a menu bar of its own.
        workspace.draws_menus = !cfg!(target_os = "macos");
        self.mode = Mode::Workspace(Box::new(workspace));
        self.remember();
        self.update_title();
        self.watch();
        self.wake_on_work();
    }

    /// Asks for a folder and opens it as the vault.
    fn choose_vault(&mut self) {
        let start = match &self.mode {
            Mode::Workspace(workspace) => Some(workspace.vault.root.clone()),
            _ => beresta::platform::home(),
        };
        let mut dialog = rfd::FileDialog::new().set_title("Open a Vault");
        if let Some(start) = start {
            dialog = dialog.set_directory(start);
        }
        if let Some(folder) = dialog.pick_folder() {
            self.open_vault(&folder, None);
        }
    }

    /// Goes on with the drag of `path` out of the window as the system's
    /// own: a copy, or a move with ⌘ held (Shift elsewhere) as it leaves.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    fn drag_out(&mut self, path: &Path) {
        let moves = if cfg!(target_os = "macos") {
            self.modifiers.super_key()
        } else {
            self.modifiers.shift_key()
        };
        let options = drag::Options {
            mode: if moves {
                drag::DragMode::Move
            } else {
                drag::DragMode::Copy
            },
            ..drag::Options::default()
        };
        self.pointer_down = false;
        if let Some((window, _)) = &self.window {
            let started = drag::start_drag(
                window.as_ref(),
                drag::DragItem::Files(vec![path.to_path_buf()]),
                drag::Image::Raw(drag_image()),
                |_, _| {},
                options,
            );
            if let (Err(error), Mode::Workspace(workspace)) = (started, &mut self.mode) {
                workspace.say(format!("Could not drag {} out: {error}", path.display()));
            }
        }
        self.request_redraw();
    }

    /// Linux waits for a drag out of a winit window.
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    fn drag_out(&mut self, _: &Path) {
        self.request_redraw();
    }

    /// Asks where to make a new vault and what to call it, makes the
    /// folder, and opens it.
    fn new_vault(&mut self) {
        let start = beresta::platform::home().map(|home| home.join("Beresta"));
        let mut dialog = rfd::FileDialog::new()
            .set_title("New Vault")
            .set_file_name("Notes");
        if let Some(start) = start.filter(|start| start.is_dir()) {
            dialog = dialog.set_directory(start);
        }
        if let Some(folder) = dialog.save_file() {
            match std::fs::create_dir_all(&folder) {
                Ok(()) => self.open_vault(&folder, None),
                Err(error) => {
                    let message = format!("Could not make {}: {error}", folder.display());
                    if let Mode::Workspace(workspace) = &mut self.mode {
                        workspace.say(message);
                    }
                }
            }
        }
    }

    /// Marks the recent project under `pointer` on the welcome screen.
    fn hover_welcome(&mut self, pointer: (f32, f32)) {
        let hit = beresta_app::welcome::hit(
            pointer,
            points(self.window_size),
            self.remembered.recent.len(),
        );
        let hovered = match hit {
            beresta_app::welcome::Hit::Recent(n) => Some(n),
            _ => None,
        };
        if hovered != self.welcome_hover {
            self.welcome_hover = hovered;
            self.request_redraw();
        }
    }

    /// Opens the `n`th recent project where it was, at its last note.
    fn open_recent(&mut self, n: usize) {
        let reopened = self
            .remembered
            .recent
            .get(n)
            .and_then(state::Recent::reopened);
        if let Some((vault, note)) = reopened {
            self.open_vault(&vault, note.as_deref());
        }
    }

    /// Asks for the folder of `setting`, starting at `start`, and sets it on
    /// the settings card.
    fn choose_folder(&mut self, setting: beresta::history::Setting, start: Option<PathBuf>) {
        let mut dialog = rfd::FileDialog::new().set_title(setting.label());
        if let Some(start) = start {
            dialog = dialog.set_directory(start);
        }
        if let (Some(folder), Mode::Workspace(workspace)) = (dialog.pick_folder(), &mut self.mode) {
            workspace.set_folder(setting, Some(&folder));
        }
        self.request_redraw();
    }

    /// Saves the open note and syncs the vault's projects on a thread of
    /// its own, the outcome coming back as a wake; one sync at a time.
    fn sync(&mut self) {
        if let (Mode::Workspace(workspace), Some(proxy), false) =
            (&mut self.mode, &self.proxy, self.is_syncing)
        {
            workspace.save();
            // A sync not on the minute's schedule was asked for: by opening
            // the vault, Sync Now, or a change of when it syncs.
            workspace
                .light
                .begin(Instant::now(), self.next_sync.is_none());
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
        self.next_sync = Some(Instant::now() + beresta::timing::SYNC_INTERVAL);
    }

    /// Has the open vault's projects sync `when` says: through the device's
    /// sync folder, iCloud Drive's unless set, wherever they are later moved.
    fn set_sync(&mut self, when: sync::When) {
        if let Mode::Workspace(workspace) = &mut self.mode {
            let vault = workspace.vault.root.clone();
            let name = name_of(&vault);
            workspace.say(match sync::set_when(&vault, when, workspace.syncs) {
                Ok(0) if when != sync::When::Off => format!("{name} holds no project to sync"),
                Ok(_) => {
                    self.next_sync = None;
                    match when {
                        sync::When::Off => format!("{name} no longer syncs"),
                        sync::When::WhileOpen => format!("{name} syncs while beresta is open"),
                        sync::When::InBackground => format!("{name} syncs in the background"),
                    }
                }
                Err(error) => format!("Cannot change how {name} syncs: {error}"),
            });
            workspace.syncs = sync::Syncs::of(&workspace.vault);
        }
    }

    /// Keeps the vault and its note for the next launch.
    fn remember(&mut self) {
        if let Mode::Workspace(workspace) = &self.mode {
            let root = workspace.vault.root.clone();
            // A vault left with nothing open opens with nothing open.
            match workspace.note_path() {
                Some(note) => {
                    self.remembered.worked_in(&root, &note);
                    self.remembered.notes.insert(root.clone(), note)
                }
                None => self.remembered.notes.remove(&root),
            };
            self.remembered.vault = Some(root);
            if let Some(folder) = &self.state_folder {
                self.remembered.save(folder);
            }
        }
    }

    fn update_title(&mut self) {
        self.title = match &self.mode {
            Mode::Workspace(workspace) => workspace.title(),
            Mode::Welcome(_) => beresta_app::TITLE.to_owned(),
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
    #[cfg_attr(
        not(target_os = "macos"),
        expect(
            clippy::unused_self,
            reason = "only the Mac's menu bar is marked until the drawn bar is built"
        )
    )]
    fn mark_menus(&mut self) {
        #[cfg(target_os = "macos")]
        if let (Mode::Workspace(workspace), Some(menus)) = (&self.mode, &mut self.menus) {
            let no_profiles = Vec::new();
            let profiles = workspace
                .note
                .as_ref()
                .map_or(&no_profiles, |pane| &pane.profiles);
            menus.show_profiles(profiles);
            let stops: Vec<String> = workspace
                .appearance
                .theme()
                .stops
                .iter()
                .map(|stop| stop.name.clone())
                .collect();
            menus.show_stops(&stops);
            let themes: Vec<(String, beresta::theme::Source)> = workspace
                .appearance
                .themes
                .iter()
                .map(|theme| (theme.name.clone(), theme.source))
                .collect();
            menus.show_themes(&themes);
            menus.show(workspace.shown());
        }
    }

    /// Builds the scene of what is in view, in physical pixels.
    pub fn compose(&mut self, scale: f64) {
        self.scene.reset();
        let window = Affine::scale(scale);
        match &mut self.mode {
            Mode::Welcome(ui) => {
                self.painter.set_scheme(self.welcome_scheme, true);
                self.painter.set_dress(self.welcome_dress.clone());
                let recent = self.remembered.recent.clone();
                let items = beresta_app::welcome::items(
                    ui,
                    points(self.window_size),
                    &recent,
                    self.welcome_hover,
                );
                for item in &items {
                    self.painter
                        .draw_item(&mut self.scene, item, &ui.book, window);
                }
            }
            Mode::Workspace(workspace) => {
                beresta_app::frame::draw_workspace(
                    &mut self.scene,
                    &mut self.painter,
                    workspace,
                    scale,
                );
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
            && let Err(error) = gpu.draw(&self.scene, self.painter.scheme().tone(DESK))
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

    /// Lets `path`, let go on the window, into the vault.
    fn let_in(&mut self, path: &Path) {
        if let Mode::Workspace(workspace) = &mut self.mode {
            workspace.let_in(path);
        }
        self.request_redraw();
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

    /// Builds `scope` of `note` through `profile` to a PDF on a thread of
    /// its own, its result coming back as a wake; one export at a time.
    fn export(&mut self, note: &Path, scope: Scope, profile: Option<String>) {
        if let Mode::Workspace(workspace) = &mut self.mode {
            let started = match &self.proxy {
                _ if self.is_exporting => Err("An export is already being built".to_owned()),
                Some(proxy) => {
                    let target = export::target(note, scope);
                    let proxy = proxy.clone();
                    std::thread::spawn(move || {
                        let said = export::run(&target, profile.as_deref(), scope.standing());
                        drop(proxy.send_event(Wake::Exported(said)));
                    });
                    Ok(())
                }
                None => Err("Export is not available here".to_owned()),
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

    /// Lays the window out at `size`, in points.
    pub fn resize(&mut self, size: (f64, f64)) {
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
        self.answer();
        if self.open_note().as_deref() != before {
            self.remember();
        }
        self.update_title();
    }

    fn key_beneath(&mut self, event: &Press) -> bool {
        let handled = match &mut self.mode {
            Mode::Pages { view, .. } => input::page_key(view, event),
            Mode::Welcome(_) => {
                let command = event.modifiers.command || event.modifiers.control;
                let is_open_key = command
                    && matches!(&event.key, keys::Key::Character(text) if text.eq_ignore_ascii_case("o"));
                let is_enter = event.key == keys::Key::Named(keys::NamedKey::Enter);
                if is_open_key || is_enter {
                    self.choose_vault();
                }
                is_open_key || is_enter
            }
            Mode::Workspace(workspace) => workspace.key(event, &mut self.clipboard),
        };
        self.after_workspace();
        self.update_title();

        handled
    }

    /// After the workspace has taken a key or a choice: a folder it asked
    /// for is asked of the writer, and a zoom or a choice of marking
    /// misspelled words it made is remembered.
    fn after_workspace(&mut self) {
        self.answer();
        let mut is_changed = false;
        if let Mode::Workspace(workspace) = &mut self.mode {
            let zoom_step = Some(workspace.zoom_step);
            let spelling = Some(workspace.spelling.is_on);
            // The appearance is kept once the slider rests.
            let appearance = &workspace.appearance;
            let place = (!appearance.is_sliding).then_some(appearance.place);
            let theme = Some(appearance.chosen());
            let is_appearance_changed = place.is_some()
                && (self.remembered.appearance != place || self.remembered.theme != theme);
            is_changed = self.remembered.zoom_step != zoom_step
                || self.remembered.spelling != spelling
                || is_appearance_changed;
            if is_changed {
                self.remembered.zoom_step = zoom_step;
                self.remembered.spelling = spelling;
            }
            if is_appearance_changed {
                self.remembered.appearance = place;
                self.remembered.theme = theme;
            }
        }
        if is_changed {
            self.remember();
        }
    }

    /// Does what the workspace has asked of the shell, in the order asked: the one place the
    /// Mac answers it, after every key, press, and choice.
    fn answer(&mut self) {
        let effects = match &mut self.mode {
            Mode::Workspace(workspace) => workspace.take_effects(),
            _ => Vec::new(),
        };
        for effect in effects {
            match effect {
                Effect::ChooseVault => self.choose_vault(),
                Effect::Choose(choice) => {
                    // Made on the loop's next turn, as a menu bar's choice is.
                    if let Some(proxy) = &self.proxy {
                        drop(proxy.send_event(Wake::Chose(choice)));
                    }
                }
                Effect::ChooseFolder(setting, start) => self.choose_folder(setting, start),
                Effect::DragOut(path) => self.drag_out(&path),
                Effect::Open(address) => beresta::platform::open(&address),
                Effect::Reveal(path) => beresta::platform::reveal(&path),
                Effect::Copy(text) => {
                    self.clipboard.set_text(text);
                }
                Effect::Export {
                    note,
                    scope,
                    profile,
                } => self.export(&note, scope, profile),
            }
        }
    }

    /// Does what a menu item asks; false when nothing changed.
    fn choose(&mut self, choice: Choice, event_loop: &ActiveEventLoop) -> bool {
        let before = self.open_note();
        let chosen = match &mut self.mode {
            Mode::Workspace(workspace) => workspace.choose(choice, &mut self.clipboard),
            _ => Chosen::Shell(choice.deed()),
        };
        self.after_workspace();
        let changed = match chosen {
            Chosen::Done(changed) => changed,
            Chosen::Shell(Deed::Fit { fit, .. }) => {
                self.fit_window(fit);
                true
            }
            Chosen::Shell(Deed::SyncNow) => {
                self.next_sync = None;
                true
            }
            Chosen::Shell(Deed::Sync(when)) => {
                self.set_sync(when);
                true
            }
            Chosen::Shell(Deed::NewVault) => {
                self.new_vault();
                true
            }
            Chosen::Shell(Deed::Quit) => {
                if let Mode::Workspace(workspace) = &mut self.mode {
                    workspace.save();
                }
                event_loop.exit();
                false
            }
            // Outside the workspace, only a key does anything.
            Chosen::Shell(Deed::Press(press)) => self.key(&press),
            Chosen::Shell(_) => false,
        };
        self.after(before.as_deref());

        changed
    }

    fn press(&mut self) {
        let extend = self.modifiers.shift_key();
        let pointer = points(self.pointer);
        let welcome_hit = beresta_app::welcome::hit(
            pointer,
            points(self.window_size),
            self.remembered.recent.len(),
        );
        match &mut self.mode {
            Mode::Workspace(workspace) => {
                let before = workspace.note_path();
                let follows = self.modifiers.super_key() && workspace.follow(pointer);
                if !follows {
                    workspace.press(pointer, extend);
                }
                if workspace.note_path() != before || follows {
                    self.remember();
                    self.update_title();
                }
            }
            Mode::Welcome(_) => match welcome_hit {
                beresta_app::welcome::Hit::NewVault => self.new_vault(),
                beresta_app::welcome::Hit::OpenVault => self.choose_vault(),
                beresta_app::welcome::Hit::Recent(n) => self.open_recent(n),
                beresta_app::welcome::Hit::Nothing => {}
            },
            Mode::Pages { .. } => {}
        }
    }
}

/// The picture a file dragged out of the window carries: the app's icon,
/// small, as PNG bytes.
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn drag_image() -> Vec<u8> {
    let icon = include_bytes!("icon/icon.png");
    let mut small = Vec::new();
    let encoded = image::load_from_memory(icon).ok().map(|picture| {
        picture
            .resize(48, 48, image::imageops::FilterType::Triangle)
            .write_to(
                &mut std::io::Cursor::new(&mut small),
                image::ImageFormat::Png,
            )
    });

    match encoded {
        Some(Ok(())) => small,
        _ => icon.to_vec(),
    }
}

/// The desktop's clipboard, opened on first use; none where the system
/// has none to give.
#[derive(Default)]
struct Desktop(Option<arboard::Clipboard>);

impl Desktop {
    fn opened(&mut self) -> Option<&mut arboard::Clipboard> {
        if self.0.is_none() {
            self.0 = arboard::Clipboard::new().ok();
        }

        self.0.as_mut()
    }
}

impl Clipboard for Desktop {
    fn text(&mut self) -> Option<String> {
        self.opened()
            .and_then(|clipboard| clipboard.get_text().ok())
    }

    fn set_text(&mut self, text: String) -> bool {
        self.opened()
            .is_some_and(|clipboard| clipboard.set_text(text).is_ok())
    }
}

/// winit's key as the workspace reads keys.
pub fn beresta_key(key: &Key) -> keys::Key {
    use keys::NamedKey as Beresta;

    let named = |named: &NamedKey| match named {
        NamedKey::ArrowLeft => Some(Beresta::ArrowLeft),
        NamedKey::ArrowRight => Some(Beresta::ArrowRight),
        NamedKey::ArrowUp => Some(Beresta::ArrowUp),
        NamedKey::ArrowDown => Some(Beresta::ArrowDown),
        NamedKey::Home => Some(Beresta::Home),
        NamedKey::End => Some(Beresta::End),
        NamedKey::PageUp => Some(Beresta::PageUp),
        NamedKey::PageDown => Some(Beresta::PageDown),
        NamedKey::Backspace => Some(Beresta::Backspace),
        NamedKey::Delete => Some(Beresta::Delete),
        NamedKey::Enter => Some(Beresta::Enter),
        NamedKey::Tab => Some(Beresta::Tab),
        NamedKey::Escape => Some(Beresta::Escape),
        NamedKey::Space => Some(Beresta::Space),
        NamedKey::F10 => Some(Beresta::F10),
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
pub fn beresta_modifiers(modifiers: ModifiersState) -> keys::Modifiers {
    keys::Modifiers {
        shift: modifiers.shift_key(),
        control: modifiers.control_key(),
        alt: modifiers.alt_key(),
        command: modifiers.super_key(),
    }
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
                    crate::gpu::onscreen(Arc::clone(&window))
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
                self.next_sync = Some(Instant::now() + beresta::timing::SYNC_INTERVAL);
                if let Mode::Workspace(workspace) = &mut self.mode
                    && workspace.vault.root == vault
                {
                    workspace.follow_moves(&outcome.moved);
                    let written: Vec<PathBuf> = outcome
                        .written
                        .iter()
                        .map(|path| workspace.vault.root.join(path))
                        .collect();
                    let is_taken = !written.is_empty() && workspace.take_in(&written);
                    if is_taken || !outcome.moved.is_empty() {
                        self.update_title();
                    }
                }
                if let Mode::Workspace(workspace) = &mut self.mode
                    && workspace.vault.root == vault
                {
                    workspace.light.end(Instant::now(), &outcome);
                    self.request_redraw();
                }
            }
            Wake::Worked => {
                if let Mode::Workspace(workspace) = &mut self.mode
                    && workspace.take_in_work()
                {
                    self.request_redraw();
                }
            }
            Wake::Exported(said) => {
                self.is_exporting = false;
                if let Mode::Workspace(workspace) = &mut self.mode {
                    workspace.say(said.unwrap_or_else(|failure| failure));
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
                // The light changes on its own: amber, then the green's fade.
                if self.light_due.is_some_and(|due| now >= due) {
                    self.request_redraw();
                }
                self.light_due = workspace.light.next_change(now);
                let due = save_due
                    .into_iter()
                    .chain(sync_due)
                    .chain(self.light_due)
                    .min();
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
            // A file or folder let go on the window from another program;
            // each comes as its own event.
            WindowEvent::DroppedFile(path) => self.let_in(&path),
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
                } else if matches!(self.mode, Mode::Welcome(_)) {
                    self.hover_welcome(pointer);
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
                self.after_workspace();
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
                    key: beresta_key(&event.logical_key),
                    text: event.text.as_deref().map(str::to_owned),
                    modifiers: beresta_modifiers(self.modifiers),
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
