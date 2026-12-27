//! The Settings card: the device's folders, each shown as the path in
//! force, which the writer may type, choose from the system's folder
//! dialog, or put back to its default, through the same engine calls as
//! `beresta settings`.

use std::path::{Path, PathBuf};

use beresta::document::layout::pages::Item;
use beresta::document::render::screen::PAPER;
use beresta::history::{Setting, Settings, to_home};

use crate::note::CARET;
use crate::ui::{self, BORDER, FAINT, HOVER, LabelLook, MUTED, Ui};

/// The card's width.
const WIDTH: f32 = 480.0;
/// The space inside its edge.
const INSET: f32 = 24.0;
/// The height of its head, its title.
const HEAD: f32 = 60.0;
/// The height of one folder's block: its name, its field, and its note.
const BLOCK: f32 = 84.0;
/// Where a block's field begins below its top, and its height.
const FIELD: (f32, f32) = (24.0, 30.0);
/// The foot, holding the Done button and anything to say.
const FOOT: f32 = 58.0;
/// A button's size.
const BUTTON: (f32, f32) = (84.0, 30.0);
/// The gap between a field and its Choose button.
const GAP: f32 = 8.0;

/// What a press on the card does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    /// Starts typing the folder of the setting.
    Field(Setting),
    /// Asks the system's dialog for the setting's folder.
    Choose(Setting),
    /// Puts the setting back to its default.
    Default(Setting),
    /// Closes the card.
    Done,
    /// Nothing, but the card keeps the press.
    Card,
    /// Lands beside the card, which closes it.
    Outside,
}

/// A folder being typed into its field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Typing {
    /// The setting the folder is for.
    pub setting: Setting,
    /// What is written so far.
    pub field: String,
}

/// The card that shows the device's folders and sets them.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    /// The settings as last read or set.
    pub settings: Settings,
    /// The folder being typed, if one is.
    pub typing: Option<Typing>,
    /// What went wrong last, shown in the foot until the next change.
    pub problem: Option<String>,
}

impl Card {
    /// The card over `settings`.
    #[must_use]
    pub fn of(settings: Settings) -> Self {
        Self {
            settings,
            typing: None,
            problem: None,
        }
    }

    /// Starts typing the folder of `setting`, from the one in force.
    pub fn start_typing(&mut self, setting: Setting) {
        let field = self
            .settings
            .in_force(setting)
            .map_or_else(String::new, |folder| shown(&folder));
        self.typing = Some(Typing { setting, field });
    }

    /// Sets `setting` to `folder`, or with none to its default: true when
    /// it changed, which leaves the settings to be saved. A folder that is
    /// not one is said in the foot and changes nothing.
    pub fn set(&mut self, setting: Setting, folder: Option<&Path>) -> bool {
        let before = self.settings.clone();
        let result = self.settings.set(setting, folder);
        self.problem = result.err().map(|error| error.to_string());

        self.settings != before
    }

    /// Sets the folder typed: true when it changed. The typing stops unless
    /// what was typed is no folder, so it can be mended.
    pub fn commit_typing(&mut self) -> bool {
        let typed = self.typing.clone();
        let is_changed = typed.as_ref().is_some_and(|typing| {
            let folder = PathBuf::from(typing.field.trim());
            self.set(typing.setting, Some(&folder))
        });
        if self.problem.is_none() {
            self.typing = None;
        }

        is_changed
    }

    /// Its top-left corner and size, in a window `size` big.
    #[must_use]
    pub fn frame(size: (f32, f32)) -> (f32, f32, f32, f32) {
        let width = WIDTH.min(0.9 * size.0);
        #[allow(clippy::cast_precision_loss, reason = "two folders")]
        let height = HEAD + Setting::ALL.len() as f32 * BLOCK + FOOT;
        (0.5 * (size.0 - width), 0.18 * size.1, width, height)
    }

    /// The `n`th folder's field and its Choose button, each a corner and a
    /// size.
    fn controls(size: (f32, f32), n: usize) -> [((f32, f32), (f32, f32)); 2] {
        let (left, top, width, _) = Self::frame(size);
        #[allow(clippy::cast_precision_loss, reason = "two folders")]
        let block = top + HEAD + n as f32 * BLOCK;
        let y = block + FIELD.0;
        let field_width = width - 2.0 * INSET - GAP - BUTTON.0;
        [
            ((left + INSET, y), (field_width, FIELD.1)),
            ((left + INSET + field_width + GAP, y), (BUTTON.0, FIELD.1)),
        ]
    }

    /// The `n`th folder's Use Default button, beneath its Choose button.
    fn default_button(size: (f32, f32), n: usize) -> ((f32, f32), (f32, f32)) {
        let [_, (choose, extent)] = Self::controls(size, n);
        ((choose.0, choose.1 + FIELD.1 + 4.0), (extent.0, 22.0))
    }

    /// The Done button's corner.
    fn done(size: (f32, f32)) -> (f32, f32) {
        let (left, top, width, height) = Self::frame(size);
        (
            left + width - INSET - BUTTON.0,
            top + height - 0.5 * FOOT - 0.5 * BUTTON.1,
        )
    }

    /// What a press at `point` does, in a window `size` big; a folder left
    /// to its default has no Use Default button.
    #[must_use]
    pub fn hit(&self, point: (f32, f32), size: (f32, f32)) -> Hit {
        let inside = |(origin, extent): ((f32, f32), (f32, f32))| {
            point.0 >= origin.0
                && point.0 < origin.0 + extent.0
                && point.1 >= origin.1
                && point.1 < origin.1 + extent.1
        };
        let (left, top, width, height) = Self::frame(size);
        let on_folder = Setting::ALL.iter().enumerate().find_map(|(n, setting)| {
            let [field, choose] = Self::controls(size, n);
            let is_set = self.settings.set_to(*setting).is_some();
            if inside(field) {
                Some(Hit::Field(*setting))
            } else if inside(choose) {
                Some(Hit::Choose(*setting))
            } else if is_set && inside(Self::default_button(size, n)) {
                Some(Hit::Default(*setting))
            } else {
                None
            }
        });
        match on_folder {
            Some(hit) => hit,
            None if inside((Self::done(size), BUTTON)) => Hit::Done,
            None if inside(((left, top), (width, height))) => Hit::Card,
            None => Hit::Outside,
        }
    }

    /// What is drawn, in a window `size` big.
    pub fn items(&self, ui: &mut Ui, size: (f32, f32)) -> Vec<Item> {
        let (left, top, width, height) = Self::frame(size);
        let inner = width - 2.0 * INSET;
        let mut items = vec![
            ui::fill((left - 1.0, top - 1.0), (width + 2.0, height + 2.0), BORDER),
            ui::fill((left, top), (width, height), PAPER),
        ];
        let title = LabelLook {
            size: 17.0,
            ..LabelLook::PLAIN.at_weight(600)
        };
        items.extend(ui.label("Settings", title, (left + INSET, top + 36.0), inner));
        for (n, setting) in Setting::ALL.iter().enumerate() {
            items.extend(self.folder_items(ui, size, n, *setting));
        }
        let done = Self::done(size);
        if let Some(problem) = &self.problem {
            let look = LabelLook::PLAIN.in_color(crate::light::RED);
            let line = ui::baseline_in(done.1, BUTTON.1, look);
            items.extend(ui.label(problem, look, (left + INSET, line), inner - BUTTON.0 - GAP));
        }
        items.extend(button(ui, done, BUTTON, "Done", true));

        items
    }

    /// What the `n`th folder, `setting`, draws: its name, its field, its
    /// Choose button, and beneath them its default or the button back to it.
    fn folder_items(&self, ui: &mut Ui, size: (f32, f32), n: usize, setting: Setting) -> Vec<Item> {
        let [(field, extent), (choose, choose_extent)] = Self::controls(size, n);
        let small = LabelLook {
            size: 11.5,
            ..LabelLook::PLAIN.in_color(MUTED)
        };
        let mut items = ui.label(
            setting.label(),
            LabelLook::PLAIN.at_weight(600),
            (field.0, field.1 - 8.0),
            extent.0,
        );
        let typing = self
            .typing
            .as_ref()
            .filter(|typing| typing.setting == setting);
        let outline = if typing.is_some() { CARET } else { BORDER };
        items.push(ui::fill(
            (field.0 - 1.0, field.1 - 1.0),
            (extent.0 + 2.0, extent.1 + 2.0),
            outline,
        ));
        items.push(ui::fill(field, extent, FAINT));
        let text = typing.map_or_else(
            || {
                self.settings
                    .in_force(setting)
                    .map_or_else(|| "none".to_owned(), |folder| shown(&folder))
            },
            |typing| typing.field.clone(),
        );
        let line = ui::baseline_in(field.1, extent.1, LabelLook::PLAIN);
        let room = extent.0 - 16.0;
        let text = if typing.is_some() {
            text
        } else {
            tail(ui, &text, room)
        };
        items.extend(ui.label(&text, LabelLook::PLAIN, (field.0 + 8.0, line), room));
        if typing.is_some() {
            let end =
                (field.0 + 8.0 + ui.width(&text, LabelLook::PLAIN)).min(field.0 + extent.0 - 8.0);
            items.push(ui::fill(
                (end + 1.0, field.1 + 6.0),
                (1.5, extent.1 - 12.0),
                CARET,
            ));
        }
        items.extend(button(ui, choose, choose_extent, "Choose…", false));
        let note_line = field.1 + extent.1 + 17.0;
        if self.settings.set_to(setting).is_some() {
            let (corner, button_extent) = Self::default_button(size, n);
            let look = LabelLook::PLAIN.in_color(CARET);
            let label_width = ui.width("Use Default", look);
            items.extend(ui.label(
                "Use Default",
                look,
                (corner.0 + 0.5 * (button_extent.0 - label_width), note_line),
                button_extent.0,
            ));
        } else {
            let source = setting.default_source().map_or_else(
                || "The default".to_owned(),
                |source| format!("The default: {source}"),
            );
            items.extend(ui.label(&source, small, (field.0, note_line), extent.0));
        }

        items
    }
}

/// A button at `corner`, `extent` big, named `label`; the primary one is
/// filled with the accent.
fn button(
    ui: &mut Ui,
    corner: (f32, f32),
    extent: (f32, f32),
    label: &str,
    is_primary: bool,
) -> Vec<Item> {
    let (fill, look) = if is_primary {
        (CARET, LabelLook::PLAIN.at_weight(600).in_color(PAPER))
    } else {
        (HOVER, LabelLook::PLAIN)
    };
    let label_width = ui.width(label, look);
    let mut items = vec![ui::fill(corner, extent, fill)];
    items.extend(ui.label(
        label,
        look,
        (
            corner.0 + 0.5 * (extent.0 - label_width),
            ui::baseline_in(corner.1, extent.1, look),
        ),
        extent.0,
    ));

    items
}

/// `path` cut short at its front, a folder at a time, to fit in `width`,
/// since its last folders say most about where it is.
fn tail(ui: &mut Ui, path: &str, width: f32) -> String {
    let parts: Vec<&str> = path.split('/').collect();
    let fitted = (0..parts.len())
        .map(|n| {
            if n == 0 {
                path.to_owned()
            } else {
                format!("…/{}", parts[n..].join("/"))
            }
        })
        .find(|shown| ui.width(shown, LabelLook::PLAIN) <= width);

    fitted.unwrap_or_else(|| path.to_owned())
}

/// `folder` as the writer knows it, from `~` within the home folder.
fn shown(folder: &Path) -> String {
    to_home(folder).display().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (f32, f32) = (1194.0, 810.0);

    /// The middle of `(corner, extent)`.
    fn middle((corner, extent): ((f32, f32), (f32, f32))) -> (f32, f32) {
        (corner.0 + 0.5 * extent.0, corner.1 + 0.5 * extent.1)
    }

    #[test]
    fn a_folder_typed_is_set_and_one_that_is_none_is_said_and_kept_open() {
        let here = tempfile::tempdir().expect("a folder");
        let mut card = Card::of(Settings::default());
        let [field, choose] = Card::controls(SIZE, 1);
        assert_eq!(
            card.hit(middle(field), SIZE),
            Hit::Field(Setting::ProjectsFolder)
        );
        assert_eq!(
            card.hit(middle(choose), SIZE),
            Hit::Choose(Setting::ProjectsFolder)
        );
        let below = Card::default_button(SIZE, 1);
        assert_eq!(
            card.hit(middle(below), SIZE),
            Hit::Card,
            "nothing to go back to"
        );

        card.start_typing(Setting::ProjectsFolder);
        card.typing.as_mut().expect("typing").field =
            here.path().join("missing").display().to_string();
        assert!(!card.commit_typing());
        assert!(
            card.problem
                .as_deref()
                .is_some_and(|problem| problem.ends_with("is not a folder"))
        );
        assert!(card.typing.is_some(), "kept to be mended");

        card.typing.as_mut().expect("typing").field = here.path().display().to_string();
        assert!(card.commit_typing());
        assert_eq!(card.problem, None);
        assert_eq!(card.typing, None);
        assert_eq!(
            card.settings.set_to(Setting::ProjectsFolder),
            Some(here.path())
        );
        assert_eq!(
            card.hit(middle(below), SIZE),
            Hit::Default(Setting::ProjectsFolder)
        );
        assert!(card.set(Setting::ProjectsFolder, None));
        assert_eq!(card.settings.set_to(Setting::ProjectsFolder), None);
        assert_eq!(
            card.hit(middle((Card::done(SIZE), BUTTON)), SIZE),
            Hit::Done
        );
        assert_eq!(card.hit((2.0, 2.0), SIZE), Hit::Outside);
    }
}
