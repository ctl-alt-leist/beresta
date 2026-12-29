//! The beresta app: the editor and the reader of a vault of notes, in a
//! window. With nothing named it opens the vault last open; given a folder
//! it opens that as the vault, and given a note, the note in its vault.
//! `--pages <project>` shows a document's pages as they print.

// A released build on Windows is a windowed program, so no console opens
// beside it; a debug build keeps one, for what the app says while it is
// worked on.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod gpu;
mod menu;
mod watch;

use beresta::platform::background::BACKGROUND_ARGUMENT;
use beresta_app::workspace::FieldChange;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use beresta::build::lay_out;
use beresta::project::Document;
use winit::event_loop::EventLoop;

use app::{App, Mode};
use beresta_app::view::DESK;

/// The app's icon: the partial-derivative sign written on graph paper.
const ICON: &[u8] = include_bytes!("icon/icon.png");

/// The edge of the window icon in pixels: as large as a title bar or task
/// bar shows it, so the full-size picture is not carried in every window.
const WINDOW_ICON_SIZE: u32 = 256;

/// The window's icon, where the system shows one; on macOS the Dock shows
/// the bundle's instead.
#[must_use]
pub fn window_icon() -> Option<winit::window::Icon> {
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

/// Opens the menus drawn in the window, as Linux shows them, with File
/// open within them: for a snapshot of them on any system.
fn open_drawn_menus(workspace: &mut beresta_app::workspace::Workspace) {
    workspace.draws_menus = true;
    workspace.toggle_menus();
    let file = workspace.menus_mut().map(|menus| {
        let column = &menus.columns[0];
        (column.origin.0 + 20.0, column.origin.1 + 17.0)
    });
    if let Some(point) = file {
        workspace.hover(point);
    }
}

/// The pixel density of a snapshot, as of a Retina display.
const SNAPSHOT_SCALE: f64 = 2.0;

/// Renders the window's first screen into a PNG at `path`, without a
/// window: for reviewing what the app draws.
fn snapshot(app: &mut App, path: &std::path::Path) -> Result<(), String> {
    // A snapshot shows what the work it asked for came to, the devices card
    // gathered and the problems checked, as the window would a moment later.
    if let Mode::Workspace(workspace) = &mut app.mode {
        workspace.wait_for_work();
    }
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

/// What the command line asks for.
#[derive(Debug, Default, PartialEq, Eq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each is a command-line flag of its own"
)]
struct Request {
    /// A folder to open as the vault, or a note to open in its vault.
    target: Option<PathBuf>,
    /// A project to show as pages.
    pages: Option<PathBuf>,
    /// A file to render the first screen into, without a window.
    snapshot: Option<PathBuf>,
    /// The window's size in points first, such as an iPad's screen, given
    /// as `1194x810`.
    size: Option<(u32, u32)>,
    /// Where to place the cursor in the note first.
    cursor: Option<usize>,
    /// What to type at the cursor first, key by key.
    typed: Option<String>,
    /// What to find in the note first, with the find bar open.
    find: Option<String>,
    /// What to search the vault for first, with the search open.
    search: Option<String>,
    /// Whether the note's pages are shown first, in place of the note.
    is_paged: bool,
    /// Whether the outline is shown first, in place of the file tree.
    has_outline: bool,
    /// Whether the project is read first, in place of the note.
    is_reading: bool,
    /// Whether the devices card is shown first.
    has_devices: bool,
    /// Whether the menu of profiles is open first.
    has_profiles: bool,
    /// Whether the export card is open first, on the open note.
    has_export: bool,
    /// Whether the settings card is open first.
    has_settings: bool,
    /// Whether the menus drawn in the window are open first, File within
    /// them, as Linux shows them.
    has_menus: bool,
    /// Whether the welcome screen lists the recent projects remembered.
    has_recent: bool,
    /// Text in the note the pointer rests on first, and whether it was
    /// pressed with the right button, showing what a mark there shows.
    hover: Option<(String, bool)>,
    /// The sidebar row, by its name, shown dragged to just below the next.
    drag: Option<String>,
}

impl Request {
    fn parse(mut arguments: impl Iterator<Item = std::ffi::OsString>) -> Self {
        let mut request = Self::default();
        while let Some(argument) = arguments.next() {
            if argument == "--snapshot" {
                request.snapshot = arguments.next().map(PathBuf::from);
            } else if argument == "--size" {
                request.size = arguments.next().and_then(|value| {
                    let value = value.to_string_lossy().into_owned();
                    let (width, height) = value.split_once('x')?;
                    Some((width.parse().ok()?, height.parse().ok()?))
                });
            } else if argument == "--pages" {
                request.pages = arguments.next().map(PathBuf::from);
            } else if argument == "--paged" {
                request.is_paged = true;
            } else if argument == "--outline" {
                request.has_outline = true;
            } else if argument == "--read" {
                request.is_reading = true;
            } else if argument == "--devices" {
                request.has_devices = true;
            } else if argument == "--profiles" {
                request.has_profiles = true;
            } else if argument == "--export" {
                request.has_export = true;
            } else if argument == "--settings" {
                request.has_settings = true;
            } else if argument == "--menus" {
                request.has_menus = true;
            } else if argument == "--recent" {
                request.has_recent = true;
            } else if argument == "--find" {
                request.find = arguments
                    .next()
                    .map(|value| value.to_string_lossy().into_owned());
            } else if argument == "--hover" || argument == "--entry" {
                let is_raw = argument == "--entry";
                request.hover = arguments
                    .next()
                    .map(|value| (value.to_string_lossy().into_owned(), is_raw));
            } else if argument == "--drag" {
                request.drag = arguments
                    .next()
                    .map(|value| value.to_string_lossy().into_owned());
            } else if argument == "--type" {
                request.typed = arguments
                    .next()
                    .map(|value| value.to_string_lossy().into_owned());
            } else if argument == "--search" {
                request.search = arguments
                    .next()
                    .map(|value| value.to_string_lossy().into_owned());
            } else if argument == "--cursor" {
                request.cursor = arguments
                    .next()
                    .and_then(|value| value.to_str().and_then(|value| value.parse::<usize>().ok()));
            } else if !argument.to_string_lossy().starts_with("-psn_") {
                // An old macOS launch passes a process serial number; it
                // names nothing to open.
                request.target = Some(PathBuf::from(argument));
            }
        }

        request
    }
}

/// The vault a note opens in: the remembered vault when it holds the note,
/// else the note's project, else the note's folder.
fn vault_for(note: &Path, remembered: Option<&Path>) -> PathBuf {
    let folder = note.parent().unwrap_or(note).to_owned();

    remembered
        .filter(|vault| note.starts_with(vault))
        .map(Path::to_owned)
        .or_else(|| {
            Document::open(note, None)
                .ok()
                .map(|project| project.project.root)
        })
        .unwrap_or(folder)
}

/// The app the request asks for.
fn open(request: &Request) -> Result<App, String> {
    let target = request
        .target
        .as_deref()
        .map(|target| {
            std::fs::canonicalize(target).map_err(|error| format!("{}: {error}", target.display()))
        })
        .transpose()?;

    match (&request.pages, target) {
        (Some(project), _) => lay_out(project, None)
            .map(App::pages)
            .map_err(|error| error.to_string()),
        (None, Some(target)) => {
            let mut app = App::launch(request.snapshot.is_none());
            if target.is_dir() {
                app.open_vault(&target, None);
            } else {
                let vault = vault_for(&target, app.remembered_vault().as_deref());
                app.open_vault(&vault, Some(&target));
            }
            Ok(app)
        }
        (None, None) => {
            let mut app = App::launch(request.snapshot.is_none());
            if request.has_recent {
                app.show_remembered_recent();
            }
            Ok(app)
        }
    }
}

fn main() -> ExitCode {
    let is_background = std::env::args_os()
        .nth(1)
        .is_some_and(|argument| argument == BACKGROUND_ARGUMENT);

    if is_background {
        sync_in_background()
    } else {
        windowed()
    }
}

/// Runs the `beresta` command beside the app as the background sync, `sync
/// --watch`, with no window, appending what it says to the sync's log, and
/// ends as it ends, so what started it can start it again; the sync ends
/// when this does. Windows's
/// scheduled task starts the sync this way, since the command is a console
/// program, which would open a window of its own.
fn sync_in_background() -> ExitCode {
    let command = std::env::current_exe()
        .map(|app| app.with_file_name(format!("beresta{}", std::env::consts::EXE_SUFFIX)));
    let log = beresta::platform::background::log_file().and_then(|log| {
        log.parent().map(std::fs::create_dir_all);
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)
            .ok()
    });
    let mut sync = std::process::Command::new(command.unwrap_or_else(|_| "beresta".into()));
    // The input stays open while this process lives, and the sync stops when
    // it closes, so the sync never outlives what started it: Windows ends a
    // task's process alone, not the processes it started.
    sync.args(["sync", "--watch", "--until-input-closes"])
        .stdin(std::process::Stdio::piped());
    if let Some(log) = log
        && let Ok(copy) = log.try_clone()
    {
        sync.stdout(log).stderr(copy);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        /// Windows's flag for a console program started with no window.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        sync.creation_flags(CREATE_NO_WINDOW);
    }
    let ended = sync.spawn().ok().and_then(|mut child| {
        let held = child.stdin.take();
        let status = child.wait().ok();
        drop(held);

        status.and_then(|status| status.code())
    });

    ended
        .and_then(|code| u8::try_from(code).ok())
        .map_or(ExitCode::FAILURE, ExitCode::from)
}

/// Opens the app's window, on what the arguments name.
fn windowed() -> ExitCode {
    let request = Request::parse(std::env::args_os().skip(1));
    let result = open(&request).and_then(|mut app| {
        if let Some(size) = request.size {
            app.resize((f64::from(size.0), f64::from(size.1)));
        }
        // A cursor placed from the command line, for a snapshot of what it
        // reveals.
        if let (Some(offset), Mode::Workspace(workspace)) = (request.cursor, &mut app.mode) {
            let height = workspace.visible_height();
            if let Some(pane) = workspace.note.as_mut() {
                pane.editor.select(offset, offset);
                pane.editor.set_has_cursor(true);
                pane.relayout();
                for character in request.typed.as_deref().unwrap_or_default().chars() {
                    pane.key(
                        beresta_app::note::Action::Type(character.to_string()),
                        std::time::Instant::now(),
                    );
                }
                pane.reveal_cursor(height);
            }
        }
        if let Mode::Workspace(workspace) = &mut app.mode {
            if request.has_outline {
                workspace.toggle_panel(beresta_app::workspace::Panel::Outline);
            }
            if request.is_reading {
                workspace.toggle_reading();
            }
            if request.has_devices {
                workspace.show_devices();
            }
            if request.has_profiles {
                workspace.show_profiles();
            }
            if request.has_export {
                workspace.show_export(None);
            }
            if request.has_settings {
                workspace.show_settings();
            }
            if request.has_menus {
                open_drawn_menus(workspace);
            }
            if let Some(query) = &request.search {
                workspace.show_search();
                workspace.edit_search(&FieldChange::Type(query.clone()));
            }
            if request.is_paged {
                workspace.show_pages();
            }
            if let Some(query) = &request.find {
                workspace.show_find();
                workspace.edit_find(&FieldChange::Type(query.clone()));
            }
            if let Some((text, is_raw)) = &request.hover {
                let height = workspace.visible_height();
                if let Some(pane) = workspace.note.as_mut()
                    && let Some(offset) = pane.editor.text().find(text.as_str())
                    && let Some(caret) = pane.view.caret(offset + 1)
                {
                    pane.scroll = (f64::from(caret.top) - 0.3 * height).max(0.0);
                    let point = (caret.x, caret.top + 0.5 * caret.height);
                    pane.show_aside(point, *is_raw, height);
                }
            }
        }
        if let (Mode::Workspace(workspace), Some(name)) = (&mut app.mode, &request.drag) {
            let rows = workspace.sidebar.rows(&workspace.vault);
            let dragged = rows
                .iter()
                .position(|row| row.node.shown_name() == name)
                .map(|n| (rows[n].node.path.clone(), n));
            if let Some((path, n)) = dragged {
                let row = beresta_app::sidebar::ROW;
                let point = (
                    90.0,
                    workspace.sidebar.row_top(&workspace.vault, n + 2) + 0.15 * row,
                );
                workspace.drag_row_to(&path, point);
            }
        }
        if let Some(path) = &request.snapshot {
            snapshot(&mut app, path)
        } else {
            let event_loop = EventLoop::<app::Wake>::with_user_event()
                .build()
                .map_err(|error| error.to_string())?;
            app.set_proxy(event_loop.create_proxy());
            event_loop
                .run_app(&mut app)
                .map_err(|error| error.to_string())?;
            app.failure.map_or(Ok(()), Err)
        }
    });

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("beresta-app: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Mode;
    use beresta::document::layout::fonts::FontBook;
    use beresta::document::layout::pages::{Item, Page};
    use beresta::document::layout::style::RuleStyle;
    use beresta::document::layout::units::Color;
    use beresta_app::view::PageView;

    #[test]
    fn the_command_line_names_a_target_pages_and_a_snapshot() {
        let arguments = [
            "Notes",
            "--snapshot",
            "out.png",
            "--size",
            "1194x810",
            "--cursor",
            "12",
            "--find",
            "gauge field",
            "--type",
            "[@",
            "--entry",
            "[@page",
            "--devices",
            "--profiles",
            "--export",
            "--drag",
            "1. Fibers",
            "-psn_0_1",
        ];
        let request = Request::parse(arguments.iter().map(std::ffi::OsString::from));
        assert_eq!(
            request,
            Request {
                target: Some(PathBuf::from("Notes")),
                pages: None,
                snapshot: Some(PathBuf::from("out.png")),
                size: Some((1194, 810)),
                cursor: Some(12),
                typed: Some("[@".to_owned()),
                find: Some("gauge field".to_owned()),
                search: None,
                is_paged: false,
                has_outline: false,
                is_reading: false,
                has_devices: true,
                has_profiles: true,
                has_export: true,
                has_settings: false,
                has_menus: false,
                has_recent: false,
                hover: Some(("[@page".to_owned(), true)),
                drag: Some("1. Fibers".to_owned()),
            }
        );
        let request = Request::parse(["--pages", "Book"].iter().map(std::ffi::OsString::from));
        assert_eq!(request.pages, Some(PathBuf::from("Book")));
        assert_eq!(request.target, None);
    }

    #[test]
    fn a_launch_that_does_not_remember_opens_nothing_it_was_not_given() {
        let app = App::launch(false);
        assert!(app.remembered_vault().is_none());
        assert!(matches!(app.mode, Mode::Welcome(_)));
    }

    #[test]
    fn a_note_opens_in_the_remembered_vault_when_that_holds_it() {
        let root = tempfile::tempdir().expect("a temporary directory");
        for file in [
            "Book/.beresta/profiles/book.toml",
            "Book/One.md",
            "Loose/Two.md",
        ] {
            let path = root.path().join(file);
            std::fs::create_dir_all(path.parent().expect("a parent")).expect("it is made");
            std::fs::write(&path, file).expect("the file is written");
        }
        let one = root.path().join("Book/One.md");
        assert_eq!(vault_for(&one, Some(root.path())), root.path());
        let elsewhere = root.path().join("Loose");
        assert_eq!(vault_for(&one, Some(&elsewhere)), root.path().join("Book"));
        let two = root.path().join("Loose/Two.md");
        assert_eq!(vault_for(&two, None), elsewhere);
    }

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
            marks: Vec::new(),
        };
        let view = PageView::new(vec![page], (100.0, 100.0), (148.0, 148.0));
        let mode = Mode::Pages {
            book: Box::new(FontBook::new()),
            page_size: (100.0, 100.0),
            view,
        };
        let mut app = App::with_mode(String::new(), mode, (148.0, 148.0), None);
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
