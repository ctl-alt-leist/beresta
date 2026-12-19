//! The pinax workspace for the iPad's Swift shell, through UniFFI. The shell
//! hands the workspace what the writer does, a tap, a scroll, typed text, and
//! takes back each frame as pixels to show. The workspace, its drawing, and
//! everything it reads are the Mac's own, from the `pinax_app` library.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use pinax::document::render::screen::Painter;
use pinax::history::identity::Device;
use pinax::history::{HistoryError, Settings, projects};
use pinax_app::frame::{Offscreen, draw_workspace};
use pinax_app::note::Action;
use pinax_app::sync::Outcome;
use pinax_app::view::DESK;
use pinax_app::workspace::Workspace;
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
    /// What turns a frame's scene into pixels, apart from the workspace, so
    /// a tap or a scroll waits only for the scene to be drawn, never for
    /// the GPU.
    render: Mutex<Render>,
}

struct Render {
    scene: Scene,
    /// Made at the first frame, and kept.
    offscreen: Option<Offscreen>,
}

struct Inner {
    workspace: Workspace,
    painter: Painter,
    /// Pixels to the point.
    scale: f64,
}

#[uniffi::export]
impl Shell {
    /// The workspace over the vault at `vault`, in a view `width` by
    /// `height` points, at `scale` pixels to the point. The vault is known
    /// by its real path, as a sync names what it wrote: the iPad's own
    /// folders are under `/var`, which is `/private/var`.
    #[uniffi::constructor]
    #[must_use]
    pub fn new(vault: &str, width: f32, height: f32, scale: f64) -> Arc<Self> {
        let vault = Path::new(vault);
        let real = vault.canonicalize().unwrap_or_else(|_| vault.to_path_buf());

        Arc::new(Self {
            inner: Mutex::new(Inner {
                workspace: Workspace::new(&real, (width, height)),
                painter: Painter::new(),
                scale,
            }),
            render: Mutex::new(Render {
                scene: Scene::new(),
                offscreen: None,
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

        self.sync_with(folder, is_asked, settings)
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
        drop(guard);
        let failed = |error: pinax_app::frame::FrameError| ShellError::Frame {
            reason: error.to_string(),
        };
        if render.offscreen.is_none() {
            render.offscreen = Some(Offscreen::new().map_err(failed)?);
        }
        let rendered = render
            .offscreen
            .as_mut()
            .map(|offscreen| offscreen.render(&render.scene, DESK, width, height))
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
    /// Syncs as [`Shell::sync`] does, with `settings` for all but the sync
    /// folder and the projects folder, which are `folder` and the vault.
    fn sync_with(
        &self,
        folder: &str,
        is_asked: bool,
        settings: Settings,
    ) -> Result<Synced, ShellError> {
        let mut inner = self.lock();
        let vault = inner.workspace.vault.root.clone();
        inner.workspace.save();
        inner.workspace.light.begin(Instant::now(), is_asked);
        drop(inner);
        let failed = |error: HistoryError| ShellError::Sync {
            reason: error.to_string(),
        };
        let settings = Settings {
            folder: Some(PathBuf::from(folder)),
            projects: Some(vault.clone()),
            ..settings
        };
        let device = Device::this();
        let joined = projects::join(&settings, &device).map_err(failed)?;
        let outcome = Outcome::of(&vault, &projects::sync_all(&settings, &device));
        // What a sync wrote is told from the vault's root; a project that
        // came is among it, by its files.
        let changed: Vec<PathBuf> = outcome
            .written
            .iter()
            .map(|path| vault.join(path))
            .collect();
        let mut inner = self.lock();
        inner.workspace.take_in(&changed);
        inner.workspace.light.end(Instant::now(), &outcome);
        drop(inner);

        Ok(Synced {
            joined: u32::try_from(joined.len()).unwrap_or(u32::MAX),
            summary: outcome.summary(),
        })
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

/// The version of pinax the shell is built from.
#[uniffi::export]
#[must_use]
pub fn version() -> String {
    pinax::VERSION.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use pinax_app::light::Lamp;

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
    fn a_sync_brings_the_macs_projects_and_its_edits_to_the_vault() {
        let place = tempfile::tempdir().expect("a folder");
        let cloud = place.path().join("Pinax");
        let mac_home = place.path().join("Mac");
        let ipad_vault = place.path().join("iPad");
        let book = mac_home.join("Writing/Book");
        std::fs::create_dir_all(book.join(".pinax")).expect("made");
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
        let shell = Shell::new(&ipad_vault.to_string_lossy(), 600.0, 400.0, 2.0);
        let synced = shell
            .sync_with(&cloud.to_string_lossy(), false, ipad_settings())
            .expect("synced");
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
        let synced = shell
            .sync_with(&cloud.to_string_lossy(), false, ipad_settings())
            .expect("synced");
        assert_eq!(synced.joined, 0);
        let text = shell
            .lock()
            .workspace
            .note
            .as_ref()
            .map(|pane| pane.editor.text().to_owned());
        assert_eq!(text.as_deref(), Some("Fibers, edited."));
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
