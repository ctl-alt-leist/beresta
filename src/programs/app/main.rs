//! The pinax app. It now shows a project's pages as they print, in a column
//! that scrolls and zooms; the editor and the reader come next.

mod gpu;
mod view;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use pinax::build::{LaidOut, lay_out};
use pinax::document::layout::fonts::FontBook;
use pinax::document::render::screen::Painter;
use vello::Scene;
use vello::kurbo::Affine;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, KeyEvent, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{Window, WindowId};

use gpu::Gpu;
use view::{DESK, LINE, PageView};

/// The app before and after its window opens.
struct App {
    title: String,
    /// The page's size in points, as layout gives it.
    page_size: (f32, f32),
    book: FontBook,
    view: PageView,
    painter: Painter,
    scene: Scene,
    modifiers: ModifiersState,
    window: Option<(Arc<Window>, Gpu)>,
    failure: Option<String>,
}

impl App {
    fn new(laid_out: LaidOut) -> Self {
        let size = laid_out.style.page.size;
        let page_size = (f64::from(size.0), f64::from(size.1));
        let window = (page_size.0 + 2.0 * view::GAP, 900.0);

        Self {
            title: laid_out.title,
            page_size: size,
            book: laid_out.book,
            view: PageView::new(laid_out.pages, page_size, window),
            painter: Painter::new(),
            scene: Scene::new(),
            modifiers: ModifiersState::default(),
            window: None,
            failure: None,
        }
    }

    /// Builds the scene of the pages in view, in physical pixels.
    fn compose(&mut self, scale: f64) {
        self.scene.reset();
        let page_size = self.page_size;
        for n in self.view.visible() {
            let origin = self.view.page_origin(n);
            let transform =
                Affine::scale(scale) * Affine::translate(origin) * Affine::scale(self.view.zoom);
            self.painter.draw_page(
                &mut self.scene,
                &self.view.pages[n],
                page_size,
                &self.book,
                transform,
            );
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

    /// What a key does in the paged view; false when it does nothing.
    fn key(&mut self, event: &KeyEvent) -> bool {
        let command = self.modifiers.super_key() || self.modifiers.control_key();
        let page = self.view.window.1 / self.view.zoom - 2.0 * LINE;
        let mut handled = true;
        match (&event.logical_key, command) {
            (Key::Character(text), true) if text == "=" || text == "+" => {
                self.view.zoom_step(true);
            }
            (Key::Character(text), true) if text == "-" => self.view.zoom_step(false),
            (Key::Named(NamedKey::ArrowDown), false) => self.view.scroll_by(LINE),
            (Key::Named(NamedKey::ArrowUp), false) => self.view.scroll_by(-LINE),
            (Key::Named(NamedKey::PageDown | NamedKey::Space), false) => {
                self.view.scroll_by(page);
            }
            (Key::Named(NamedKey::PageUp), false) => self.view.scroll_by(-page),
            (Key::Named(NamedKey::Home), _) => self.view.scroll = 0.0,
            (Key::Named(NamedKey::End), _) => self.view.scroll = self.view.max_scroll(),
            _ => handled = false,
        }

        handled
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() {
            let attributes = Window::default_attributes()
                .with_title(&self.title)
                .with_inner_size(LogicalSize::new(self.view.window.0, self.view.window.1));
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
                    self.view.resize((size.width, size.height));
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

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some((window, gpu)) = self.window.as_mut() {
                    gpu.resize(size.width, size.height);
                    let logical = size.to_logical(window.scale_factor());
                    self.view.resize((logical.width, logical.height));
                }
                self.request_redraw();
            }
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::MouseWheel { delta, .. } => {
                let points = match delta {
                    MouseScrollDelta::LineDelta(_, lines) => -f64::from(lines) * LINE,
                    MouseScrollDelta::PixelDelta(position) => -position.y / self.view.zoom,
                };
                self.view.scroll_by(points);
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
        (app.view.window.0 * SNAPSHOT_SCALE).round() as u32,
        (app.view.window.1 * SNAPSHOT_SCALE).round() as u32,
    );
    let pixels = gpu::render_to_pixels(&app.scene, DESK, size.0, size.1)
        .map_err(|error| error.to_string())?;
    image::save_buffer(path, &pixels, size.0, size.1, image::ColorType::Rgba8)
        .map_err(|error| error.to_string())
}

fn main() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    let mut target = PathBuf::from(".");
    let mut snapshot_path = None;
    while let Some(argument) = arguments.next() {
        if argument == "--snapshot" {
            snapshot_path = arguments.next().map(PathBuf::from);
        } else {
            target = PathBuf::from(argument);
        }
    }
    let result = lay_out(&target, None)
        .map_err(|error| error.to_string())
        .and_then(|laid_out| {
            let mut app = App::new(laid_out);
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
        let mut view = PageView::new(vec![page], (100.0, 100.0), (148.0, 148.0));
        view.scroll = 0.0;
        let mut app = App {
            title: String::new(),
            page_size: (100.0, 100.0),
            book: FontBook::new(),
            view,
            painter: Painter::new(),
            scene: Scene::new(),
            modifiers: ModifiersState::default(),
            window: None,
            failure: None,
        };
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
