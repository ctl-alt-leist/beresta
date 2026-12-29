//! Renders a note as the app shows it at places along the appearance slider, one PNG each,
//! without a window: the stills `docs/+code/figures.py` lays out for `docs/2. Developer Guide/13. Themes.md`.
//!
//! ```bash
//! cargo run --release -p beresta-app --example appearance -- \
//!     <vault> <note> <folder> [--profile NAME] [--theme NAME] [--at TEXT] [--cursor TEXT] [--card] PLACE…
//! ```
//!
//! The note is opened in the editor, in a window of 1152 by 648 points at twice the usual zoom, drawn at
//! 1920 by 1080 pixels. `--at` scrolls `TEXT` a quarter of the way down, `--cursor` puts the
//! cursor at the end of `TEXT` so its source shows, and `--card` opens the appearance card.
//! Each still is named for its place, `0.50.png`.

use std::path::PathBuf;

use beresta_app::frame::{Offscreen, draw_workspace};
use beresta_app::state::Remembered;
use beresta_app::workspace::{Desk, Workspace};
use vello::Scene;

/// The window, in points, and the still, in pixels.
const WINDOW: (f32, f32) = (1152.0, 648.0);
const PIXELS: (u32, u32) = (1920, 1080);

/// The value given after `flag` among `arguments`, if any.
fn option(arguments: &[String], flag: &str) -> Option<String> {
    arguments
        .iter()
        .position(|argument| argument == flag)
        .and_then(|at| arguments.get(at + 1))
        .cloned()
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let usage = "appearance <vault> <note> <folder> [--profile NAME] [--theme NAME] [--at TEXT] [--cursor TEXT] [--card] PLACE…";
    let (vault, note, folder) = match arguments.as_slice() {
        [vault, note, folder, ..] => (
            PathBuf::from(vault),
            PathBuf::from(vault).join(note),
            PathBuf::from(folder),
        ),
        _ => panic!("{usage}"),
    };
    let flags = ["--profile", "--theme", "--at", "--cursor"];
    let places: Vec<f64> = arguments[3..]
        .iter()
        .enumerate()
        .filter(|(n, argument)| {
            !argument.starts_with("--")
                && (*n == 0 || !flags.contains(&arguments[3 + n - 1].as_str()))
        })
        .filter_map(|(_, argument)| argument.parse().ok())
        .collect();
    std::fs::create_dir_all(&folder).expect("the folder for the stills");
    let mut workspace =
        Workspace::reopened(&vault, WINDOW, &Remembered::default(), None, Some(&note));
    workspace.spelling.is_on = false;
    workspace.show_desk(Desk::Editor);
    workspace.zoom_to(workspace.zoom_step + 2);
    if let Some(profile) = option(&arguments, "--profile") {
        workspace.choose_profile(profile);
    }
    if let Some(theme) = option(&arguments, "--theme") {
        workspace.appearance.choose_theme(&theme);
    }
    let height = workspace.visible_height();
    if let Some(pane) = workspace.note.as_mut() {
        if let Some(text) = option(&arguments, "--at") {
            let offset = pane
                .editor
                .text()
                .find(&text)
                .expect("the text is in the note");
            let caret = pane.view.caret(offset + 1).expect("the text is laid out");
            pane.scroll = (f64::from(caret.top) - 0.25 * height).max(0.0);
        }
        if let Some(text) = option(&arguments, "--cursor") {
            let found = pane
                .editor
                .text()
                .find(&text)
                .expect("the text is in the note")
                + text.len();
            let scroll = pane.scroll;
            pane.select(found, found, height);
            pane.scroll = scroll;
            pane.editor.set_has_cursor(true);
        }
    }
    if arguments.iter().any(|argument| argument == "--card") {
        workspace.toggle_appearance_card();
    }
    let mut painter = beresta_app::backdrop::painter();
    let mut offscreen = Offscreen::new().expect("a GPU");
    let scale = f64::from(PIXELS.0) / f64::from(WINDOW.0);
    for place in places {
        workspace.appearance.set_place(place);
        let mut scene = Scene::new();
        draw_workspace(&mut scene, &mut painter, &mut workspace, scale);
        let ground = painter.scheme().tone(beresta_app::view::DESK);
        let pixels = offscreen
            .render(&scene, ground, PIXELS.0, PIXELS.1)
            .expect("the still renders");
        let path = folder.join(format!("{place:.2}.png"));
        image::save_buffer(&path, &pixels, PIXELS.0, PIXELS.1, image::ColorType::Rgba8)
            .expect("the still is written");
        println!("{}", path.display());
    }
}
