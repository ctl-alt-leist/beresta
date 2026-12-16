//! The pinax app. Given a note it opens it for editing, drawn as the page
//! prints with the source of whatever the cursor touches revealed; given a
//! project or a folder it shows the pages as they print, in a column that
//! scrolls and zooms. The file tree and the reader come next.

mod gpu;
mod note;
mod view;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;

use pinax::build::{LaidOut, lay_out};
use pinax::document::layout::fonts::FontBook;
use pinax::document::layout::pages::Item;
use pinax::document::render::screen::{PAPER, Painter};
use vello::Scene;
use vello::kurbo::Affine;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{Window, WindowId};

use gpu::Gpu;
use note::{Action, MARGIN, NotePane};
use view::{DESK, LINE, PageView};

/// What the window shows.
enum Mode {
    /// A document's pages.
    Pages {
        /// The fonts the pages use.
        book: Box<FontBook>,
        /// The page's size in points, as layout gives it.
        page_size: (f32, f32),
        /// The pages and where the window looks at them.
        view: PageView,
    },
    /// A note being edited.
    Note(Box<NotePane>),
}

/// The app before and after its window opens.
struct App {
    title: String,
    mode: Mode,
    /// The window's size in logical pixels.
    window_size: (f64, f64),
    painter: Painter,
    scene: Scene,
    modifiers: ModifiersState,
    /// Where the pointer is, in logical pixels.
    pointer: (f64, f64),
    pointer_down: bool,
    /// The system clipboard, opened on first use; none where the system
    /// has none to give.
    clipboard: Option<arboard::Clipboard>,
    window: Option<(Arc<Window>, Gpu)>,
    failure: Option<String>,
}

impl App {
    fn with_mode(title: String, mode: Mode, window_size: (f64, f64)) -> Self {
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
            window: None,
            failure: None,
        }
    }

    fn pages(laid_out: LaidOut) -> Self {
        let size = laid_out.style.page.size;
        let page_size = (f64::from(size.0), f64::from(size.1));
        let window = (page_size.0 + 2.0 * view::GAP, 900.0);
        let mode = Mode::Pages {
            book: Box::new(laid_out.book),
            page_size: size,
            view: PageView::new(laid_out.pages, page_size, window),
        };

        Self::with_mode(laid_out.title, mode, window)
    }

    fn note(pane: NotePane) -> Self {
        let width = f64::from(pane.view.width) + 4.0 * MARGIN;
        let title = pane.title();

        Self::with_mode(title, Mode::Note(Box::new(pane)), (width, 900.0))
    }

    /// Where the note's column starts across the window, in logical pixels.
    fn column_left(&self, column_width: f64) -> f64 {
        (0.5 * (self.window_size.0 - column_width)).max(MARGIN)
    }

    /// Builds the scene of what is in view, in physical pixels.
    fn compose(&mut self, scale: f64) {
        self.scene.reset();
        match &self.mode {
            Mode::Pages {
                book,
                page_size,
                view,
            } => {
                for n in view.visible() {
                    let origin = view.page_origin(n);
                    let transform =
                        Affine::scale(scale) * Affine::translate(origin) * Affine::scale(view.zoom);
                    self.painter.draw_page(
                        &mut self.scene,
                        &view.pages[n],
                        *page_size,
                        book,
                        transform,
                    );
                }
            }
            Mode::Note(pane) => {
                let column = f64::from(pane.view.width);
                let left = self.column_left(column);
                #[allow(
                    clippy::cast_possible_truncation,
                    reason = "a column is a few thousand points tall"
                )]
                let paper = Item::Fill {
                    origin: (0.0, 0.0),
                    size: (
                        (column + 2.0 * MARGIN) as f32,
                        pane.column_height().max(self.window_size.1) as f32,
                    ),
                    color: PAPER,
                };
                let sheet = Affine::scale(scale) * Affine::translate((left - MARGIN, -pane.scroll));
                self.painter
                    .draw_item(&mut self.scene, &paper, &pane.book, sheet);
                let text = sheet * Affine::translate((MARGIN, MARGIN));
                for item in pane.items() {
                    self.painter
                        .draw_item(&mut self.scene, &item, &pane.book, text);
                }
            }
        }
    }

    fn redraw(&mut self) {
        let scale = self
            .window
            .as_ref()
            .map_or(1.0, |(window, _)| window.scale_factor());
        self.compose(scale);
        if let Some((_, gpu)) = self.window.as_mut()
            && let Err(error) = gpu.draw(&self.scene, DESK)
        {
            self.failure = Some(error.to_string());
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
            Mode::Note(pane) => pane.reveal_cursor(size.1),
        }
    }

    fn scroll_by(&mut self, points: f64) {
        let height = self.window_size.1;
        match &mut self.mode {
            Mode::Pages { view, .. } => view.scroll_by(points),
            Mode::Note(pane) => {
                let most = (pane.column_height() - height).max(0.0);
                pane.scroll = (pane.scroll + points).clamp(0.0, most);
            }
        }
    }

    /// The pointer's place in the note's column, in points.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a window is a few thousand points across"
    )]
    fn in_column(&self, pane: &NotePane) -> (f32, f32) {
        let left = self.column_left(f64::from(pane.view.width));
        let x = self.pointer.0 - left;
        let y = self.pointer.1 + pane.scroll - MARGIN;

        (x as f32, y as f32)
    }

    /// What a key does; false when it does nothing.
    fn key(&mut self, event: &KeyEvent) -> bool {
        let modifiers = self.modifiers;
        let height = self.window_size.1;
        let now = Instant::now();
        let handled = match &mut self.mode {
            Mode::Pages { view, .. } => page_key(view, &event.logical_key, modifiers),
            Mode::Note(pane) => {
                let action = note::action(&event.logical_key, event.text.as_deref(), modifiers);
                if self.clipboard.is_none() {
                    self.clipboard = arboard::Clipboard::new().ok();
                }
                let handled = match (action, self.clipboard.as_mut()) {
                    (Action::Copy, Some(clipboard)) => {
                        clipboard.set_text(pane.editor.copy()).is_ok()
                    }
                    (Action::Cut, Some(clipboard)) => clipboard.set_text(pane.cut(now)).is_ok(),
                    (Action::Paste, Some(clipboard)) => {
                        let pasted = clipboard.get_text().ok();
                        if let Some(text) = &pasted {
                            pane.paste(text, now);
                        }
                        pasted.is_some()
                    }
                    (action, _) => pane.key(action, now),
                };
                pane.reveal_cursor(height);
                handled
            }
        };
        if let (Mode::Note(pane), Some((window, _))) = (&self.mode, &self.window) {
            window.set_title(&pane.title());
        }

        handled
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

/// The app's icon: the partial-derivative sign written on graph paper.
const ICON: &[u8] = include_bytes!("icon/icon.png");

/// The edge of the window icon in pixels: as large as a title bar or task
/// bar shows it, so the full-size picture is not carried in every window.
const WINDOW_ICON_SIZE: u32 = 256;

/// The window's icon, where the system shows one; on macOS the Dock shows
/// the bundle's instead.
fn window_icon() -> Option<winit::window::Icon> {
    let picture = image::load_from_memory_with_format(ICON, image::ImageFormat::Png).ok()?;
    let small = picture
        .resize(
            WINDOW_ICON_SIZE,
            WINDOW_ICON_SIZE,
            image::imageops::FilterType::Lanczos3,
        )
        .into_rgba8();
    let (width, height) = small.dimensions();

    winit::window::Icon::from_rgba(small.into_raw(), width, height).ok()
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() {
            let attributes = Window::default_attributes()
                .with_title(&self.title)
                .with_window_icon(window_icon())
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
            match opened {
                Ok((window, gpu)) => {
                    let size = window.inner_size().to_logical(window.scale_factor());
                    self.resize((size.width, size.height));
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

    /// Between batches of events: a note is saved once the writer has
    /// paused, and the loop sleeps until the next save is due.
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let mut flow = ControlFlow::Wait;
        if let Mode::Note(pane) = &mut self.mode {
            if pane.save_if_due(Instant::now())
                && let Some((window, _)) = &self.window
            {
                window.set_title(&pane.title());
            }
            if let Some(due) = pane.save_due {
                flow = ControlFlow::WaitUntil(due);
            }
        }
        event_loop.set_control_flow(flow);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                if let Mode::Note(pane) = &mut self.mode
                    && pane.is_dirty()
                {
                    pane.save();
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
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::MouseWheel { delta, .. } => {
                let points = match delta {
                    MouseScrollDelta::LineDelta(_, lines) => -f64::from(lines) * LINE,
                    MouseScrollDelta::PixelDelta(position) => -position.y,
                };
                self.scroll_by(points);
                self.request_redraw();
            }
            WindowEvent::CursorMoved { position, .. } => {
                let scale = self
                    .window
                    .as_ref()
                    .map_or(1.0, |(window, _)| window.scale_factor());
                self.pointer = (position.x / scale, position.y / scale);
                if self.pointer_down
                    && let Mode::Note(pane) = &self.mode
                {
                    let (x, y) = self.in_column(pane);
                    if let Mode::Note(pane) = &mut self.mode {
                        pane.click(x, y, true);
                    }
                    self.request_redraw();
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                self.pointer_down = state == ElementState::Pressed;
                if let Mode::Note(pane) = &self.mode {
                    let (x, y) = self.in_column(pane);
                    let extend = self.modifiers.shift_key();
                    if let Mode::Note(pane) = &mut self.mode {
                        if self.pointer_down {
                            pane.click(x, y, extend);
                        }
                        // While the button is held the preview stays as it
                        // was, so nothing moves under the pointer.
                        pane.editor.set_pointer_down(self.pointer_down);
                        pane.relayout();
                    }
                }
                self.request_redraw();
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state == ElementState::Pressed && self.key(&event) {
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

/// The pixel density of a snapshot, as of a Retina display.
const SNAPSHOT_SCALE: f64 = 2.0;

/// Renders the window's first screen into a PNG at `path`, without a
/// window: for reviewing what the app draws.
fn snapshot(app: &mut App, path: &std::path::Path) -> Result<(), String> {
    app.compose(SNAPSHOT_SCALE);
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a window is a few thousand pixels across"
    )]
    let size = (
        (app.window_size.0 * SNAPSHOT_SCALE).round() as u32,
        (app.window_size.1 * SNAPSHOT_SCALE).round() as u32,
    );
    let pixels = gpu::render_to_pixels(&app.scene, DESK, size.0, size.1)
        .map_err(|error| error.to_string())?;
    image::save_buffer(path, &pixels, size.0, size.1, image::ColorType::Rgba8)
        .map_err(|error| error.to_string())
}

/// The app for `target`: a note to edit, or a project's pages.
fn open(target: &Path) -> Result<App, String> {
    let is_note = target
        .extension()
        .is_some_and(|extension| extension == "md")
        && target.is_file();

    if is_note {
        NotePane::open(target.to_owned()).map(App::note)
    } else {
        lay_out(target, None)
            .map(App::pages)
            .map_err(|error| error.to_string())
    }
}

fn main() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    let mut target = PathBuf::from(".");
    let mut snapshot_path = None;
    let mut cursor = None;
    while let Some(argument) = arguments.next() {
        if argument == "--snapshot" {
            snapshot_path = arguments.next().map(PathBuf::from);
        } else if argument == "--cursor" {
            cursor = arguments
                .next()
                .and_then(|value| value.to_str().and_then(|value| value.parse::<usize>().ok()));
        } else {
            target = PathBuf::from(argument);
        }
    }
    let result = open(&target).and_then(|mut app| {
        // A cursor placed from the command line, for a snapshot of what
        // it reveals.
        if let (Some(offset), Mode::Note(pane)) = (cursor, &mut app.mode) {
            pane.editor.select(offset, offset);
            pane.editor.set_has_cursor(true);
            pane.relayout();
            let height = app.window_size.1;
            pane.reveal_cursor(height);
        }
        if let Some(path) = &snapshot_path {
            snapshot(&mut app, path)
        } else {
            let event_loop = EventLoop::new().map_err(|error| error.to_string())?;
            event_loop
                .run_app(&mut app)
                .map_err(|error| error.to_string())?;
            app.failure.map_or(Ok(()), Err)
        }
    });

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("pinax-app: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pinax::document::layout::pages::{Item, Page};
    use pinax::document::layout::style::RuleStyle;
    use pinax::document::layout::units::Color;

    #[test]
    fn the_icon_decodes_for_the_window() {
        assert!(window_icon().is_some());
    }

    #[test]
    fn a_page_is_drawn_on_the_desk_where_the_view_puts_it() {
        let black = Color {
            red: 0,
            green: 0,
            blue: 0,
        };
        let page = Page {
            items: vec![Item::Rule {
                from: (10.0, 50.0),
                to: (90.0, 50.0),
                style: RuleStyle {
                    width: 4.0,
                    color: black,
                },
            }],
        };
        let view = PageView::new(vec![page], (100.0, 100.0), (148.0, 148.0));
        let mode = Mode::Pages {
            book: Box::new(FontBook::new()),
            page_size: (100.0, 100.0),
            view,
        };
        let mut app = App::with_mode(String::new(), mode, (148.0, 148.0));
        app.compose(1.0);
        match gpu::render_to_pixels(&app.scene, DESK, 148, 148) {
            Ok(pixels) => {
                let at = |x: usize, y: usize| {
                    let start = 4 * (y * 148 + x);
                    (pixels[start], pixels[start + 1], pixels[start + 2])
                };
                // The page stands at (24, 24): the desk outside it, paper
                // inside, and the rule across its middle.
                assert_eq!(at(5, 5), (DESK.red, DESK.green, DESK.blue));
                assert_eq!(at(30, 30), (255, 255, 255));
                assert_eq!(at(74, 74), (0, 0, 0));
            }
            // A machine without a GPU cannot draw; the geometry is tested on
            // its own in the view.
            Err(error) => eprintln!("skipped: {error}"),
        }
    }
}
