//! The pinax workspace for the iPad's Swift shell, through UniFFI. The shell
//! hands the workspace what the writer does, a tap, a scroll, typed text, and
//! takes back each frame as pixels to show. The workspace, its drawing, and
//! everything it reads are the Mac's own, from the `pinax_app` library.

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use pinax::document::render::screen::Painter;
use pinax_app::frame::{Offscreen, draw_workspace};
use pinax_app::note::Action;
use pinax_app::view::DESK;
use pinax_app::workspace::Workspace;
use vello::Scene;

uniffi::setup_scaffolding!();

/// Why the shell could not do what it was asked.
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum ShellError {
    /// A frame could not be drawn.
    #[error("cannot draw: {reason}")]
    Frame {
        /// Why.
        reason: String,
    },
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

/// The workspace over one vault, as the shell drives it.
#[derive(uniffi::Object)]
pub struct Shell {
    inner: Mutex<Inner>,
}

struct Inner {
    workspace: Workspace,
    scene: Scene,
    painter: Painter,
    /// Made at the first frame, and kept.
    offscreen: Option<Offscreen>,
    /// Pixels to the point.
    scale: f64,
}

#[uniffi::export]
impl Shell {
    /// The workspace over the vault at `vault`, in a view `width` by
    /// `height` points, at `scale` pixels to the point.
    #[uniffi::constructor]
    #[must_use]
    pub fn new(vault: &str, width: f32, height: f32, scale: f64) -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(Inner {
                workspace: Workspace::new(Path::new(vault), (width, height)),
                scene: Scene::new(),
                painter: Painter::new(),
                offscreen: None,
                scale,
            }),
        })
    }

    /// The view is now `width` by `height` points, at `scale` pixels to the
    /// point.
    pub fn resize(&self, width: f32, height: f32, scale: f64) {
        let mut inner = self.lock();
        inner.workspace.resize((width, height));
        inner.scale = scale;
    }

    /// Opens the note at `path`.
    pub fn open(&self, path: &str) {
        self.lock().workspace.open(Path::new(path));
    }

    /// A tap at (`x`, `y`), in points: a press, and its release.
    pub fn tap(&self, x: f32, y: f32) {
        let mut inner = self.lock();
        inner.workspace.press((x, y), false);
        inner.workspace.release();
    }

    /// A scroll by `amount` points, downward when positive, over the point
    /// (`x`, `y`).
    pub fn scroll(&self, x: f32, y: f32, amount: f32) {
        self.lock().workspace.wheel((x, y), amount);
    }

    /// Text typed at the cursor of the open note.
    pub fn type_text(&self, text: String) {
        if let Some(pane) = self.lock().workspace.note.as_mut() {
            pane.key(Action::Type(text), Instant::now());
        }
    }

    /// Saves the open note.
    pub fn save(&self) {
        self.lock().workspace.save();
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

    /// Draws what the workspace shows, as pixels.
    ///
    /// # Errors
    ///
    /// There is no GPU, or the frame cannot be rendered.
    pub fn frame(&self) -> Result<Frame, ShellError> {
        let mut guard = self.lock();
        let inner = &mut *guard;
        let scale = inner.scale;
        inner.scene.reset();
        draw_workspace(
            &mut inner.scene,
            &mut inner.painter,
            &mut inner.workspace,
            scale,
        );
        let (width, height) = pixels(inner.workspace.size, scale);
        let failed = |error: pinax_app::frame::FrameError| ShellError::Frame {
            reason: error.to_string(),
        };
        if inner.offscreen.is_none() {
            inner.offscreen = Some(Offscreen::new().map_err(failed)?);
        }
        let rendered = inner
            .offscreen
            .as_mut()
            .map(|offscreen| offscreen.render(&inner.scene, DESK, width, height))
            .transpose()
            .map_err(failed)?
            .unwrap_or_default();

        Ok(Frame {
            width,
            height,
            pixels: rendered,
        })
    }
}

impl Shell {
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

/// The version of pinax the shell is built from.
#[uniffi::export]
#[must_use]
pub fn version() -> String {
    pinax::VERSION.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shell_opens_a_note_takes_typing_and_saves_it() {
        let vault = tempfile::tempdir().expect("a folder");
        let note = vault.path().join("Note.md");
        std::fs::write(&note, "Text.\n").expect("written");
        let shell = Shell::new(&vault.path().to_string_lossy(), 600.0, 400.0, 2.0);
        assert_eq!(shell.note(), None);

        shell.open(&note.to_string_lossy());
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
        assert_eq!(version(), pinax::VERSION);
    }

    #[test]
    fn a_drag_scrolls_the_note_under_it() {
        let vault = tempfile::tempdir().expect("a folder");
        let note = vault.path().join("Long.md");
        std::fs::write(&note, "A paragraph of the note.\n\n".repeat(200)).expect("written");
        let shell = Shell::new(&vault.path().to_string_lossy(), 600.0, 400.0, 2.0);
        shell.open(&note.to_string_lossy());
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
        let shell = Shell::new(&vault.path().to_string_lossy(), 300.0, 200.0, 2.0);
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
