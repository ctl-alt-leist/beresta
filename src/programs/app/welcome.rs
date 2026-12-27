//! The welcome screen, shown when no vault is open: the name, buttons to
//! make a new vault or open a folder as one, and the projects worked in
//! lately, each a press away.

use beresta::document::layout::pages::Item;
use beresta::document::render::screen::PAPER;
use beresta::history::to_home;

use crate::note::CARET;
use crate::state::Recent;
use crate::ui::{self, BORDER, FAINT, LabelLook, MUTED, Ui};

/// The width of the screen's column.
const COLUMN: f32 = 420.0;
/// A button's height.
const BUTTON: f32 = 34.0;
/// The gap between the two buttons.
const GAP: f32 = 12.0;
/// A recent project's row height.
const ROW: f32 = 44.0;
/// From the column's top down to the buttons.
const TO_BUTTONS: f32 = 64.0;
/// From the buttons' bottom down to the first recent project.
const TO_RECENT: f32 = 48.0;

/// What a press on the welcome screen does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    /// Makes a new folder to open as a vault.
    NewVault,
    /// Opens a folder as the vault.
    OpenVault,
    /// Opens the `n`th recent project, where it was.
    Recent(usize),
    /// Nothing.
    Nothing,
}

/// The column's left edge, top, and width, in a window `size` big.
fn column(size: (f32, f32)) -> (f32, f32, f32) {
    let width = COLUMN.min(0.9 * size.0);

    (0.5 * (size.0 - width), 0.26 * size.1, width)
}

/// The New Vault button's corner and size, and Open Vault's.
fn buttons(size: (f32, f32)) -> [((f32, f32), (f32, f32)); 2] {
    let (left, top, width) = column(size);
    let each = 0.5 * (width - GAP);
    let y = top + TO_BUTTONS;
    [
        ((left, y), (each, BUTTON)),
        ((left + each + GAP, y), (each, BUTTON)),
    ]
}

/// The `n`th recent project's row: its corner and size.
fn row(size: (f32, f32), n: usize) -> ((f32, f32), (f32, f32)) {
    let (left, top, width) = column(size);
    #[allow(clippy::cast_precision_loss, reason = "five rows")]
    let down = n as f32 * ROW;

    (
        (left - 10.0, top + TO_BUTTONS + BUTTON + TO_RECENT + down),
        (width + 20.0, ROW),
    )
}

/// What a press at `point` does, in a window `size` big, with `n_recent`
/// recent projects listed.
#[must_use]
pub fn hit(point: (f32, f32), size: (f32, f32), n_recent: usize) -> Hit {
    let inside = |(origin, extent): ((f32, f32), (f32, f32))| {
        point.0 >= origin.0
            && point.0 < origin.0 + extent.0
            && point.1 >= origin.1
            && point.1 < origin.1 + extent.1
    };
    let [new, open] = buttons(size);
    let recent = (0..n_recent).find(|n| inside(row(size, *n)));
    match recent {
        Some(n) => Hit::Recent(n),
        None if inside(new) => Hit::NewVault,
        None if inside(open) => Hit::OpenVault,
        None => Hit::Nothing,
    }
}

/// What the screen draws, in a window `size` big, with `recent` listed
/// and the row `hovered`, if any, marked.
pub fn items(
    ui: &mut Ui,
    size: (f32, f32),
    recent: &[Recent],
    hovered: Option<usize>,
) -> Vec<Item> {
    let (left, top, width) = column(size);
    let title = LabelLook {
        size: 28.0,
        ..LabelLook::PLAIN.at_weight(600)
    };
    let small = LabelLook {
        size: 11.5,
        ..LabelLook::PLAIN.in_color(MUTED)
    };
    let mut items = ui.label(crate::TITLE, title, (left, top + 24.0), width);
    items.extend(ui.label(
        "Open any folder of notes as a vault, or make a new one.",
        LabelLook::PLAIN.in_color(MUTED),
        (left, top + 46.0),
        width,
    ));
    let [new, open] = buttons(size);
    for ((corner, extent), label, is_primary) in
        [(new, "New Vault…", false), (open, "Open Vault…", true)]
    {
        let (fill, look) = if is_primary {
            (CARET, LabelLook::PLAIN.at_weight(600).in_color(PAPER))
        } else {
            (FAINT, LabelLook::PLAIN.at_weight(500))
        };
        items.push(ui::fill(
            (corner.0 - 1.0, corner.1 - 1.0),
            (extent.0 + 2.0, extent.1 + 2.0),
            BORDER,
        ));
        items.push(ui::fill(corner, extent, fill));
        let label_width = ui.width(label, look);
        items.extend(ui.label(
            label,
            look,
            (
                corner.0 + 0.5 * (extent.0 - label_width),
                ui::baseline_in(corner.1, extent.1, look),
            ),
            extent.0,
        ));
    }
    if !recent.is_empty() {
        let head = top + TO_BUTTONS + BUTTON + TO_RECENT - 12.0;
        items.extend(ui.label("Recent", small, (left, head), width));
    }
    for (n, project) in recent.iter().enumerate() {
        let (corner, extent) = row(size, n);
        if hovered == Some(n) {
            items.push(ui::fill(corner, extent, crate::ui::HOVER));
        }
        items.extend(ui.label(
            &project.name(),
            LabelLook::PLAIN.at_weight(600),
            (left, corner.1 + 19.0),
            width,
        ));
        let place = project
            .project
            .parent()
            .map_or_else(String::new, |folder| to_home(folder).display().to_string());
        items.extend(ui.label(&place, small, (left, corner.1 + 35.0), width));
    }

    items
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
    fn a_press_makes_or_opens_a_vault_or_reopens_a_recent_project() {
        let [new, open] = buttons(SIZE);
        assert_eq!(hit(middle(new), SIZE, 0), Hit::NewVault);
        assert_eq!(hit(middle(open), SIZE, 0), Hit::OpenVault);
        let second = middle(row(SIZE, 1));
        assert_eq!(hit(second, SIZE, 2), Hit::Recent(1));
        assert_eq!(hit(second, SIZE, 1), Hit::Nothing, "no second project");
        assert_eq!(hit((2.0, 2.0), SIZE, 2), Hit::Nothing);
    }
}
