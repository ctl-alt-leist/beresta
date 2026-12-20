//! The names offered as the writer types a link, a reference, or a
//! figure's image: a list under the cursor, the chosen one marked.

use beresta::document::layout::pages::Item;
use beresta::document::render::screen::PAPER;
use beresta::editor::completion::{Choice, Completion};

use crate::ui::{self, ACTIVE, BORDER, LabelLook, MUTED, Ui};

/// The list's width, at most.
const WIDTH: f32 = 420.0;
/// The height of a row.
const ROW: f32 = 24.0;
/// How many rows are shown at once.
const ROWS: usize = 8;
/// The space around the rows.
const PAD: f32 = 4.0;
/// How far below the cursor's line the list begins.
const GAP: f32 = 4.0;

/// The names offered at the cursor, and the one Enter takes.
#[derive(Clone, Debug, PartialEq)]
pub struct Completing {
    /// What is offered, and where the text it replaces begins.
    pub completion: Completion,
    /// The choice Enter takes, by its place.
    pub selected: usize,
}

impl Completing {
    /// The names of `completion`, the first chosen.
    #[must_use]
    pub fn new(completion: Completion) -> Self {
        Self {
            completion,
            selected: 0,
        }
    }

    /// The choice Enter takes.
    #[must_use]
    pub fn chosen(&self) -> Option<&Choice> {
        self.completion.choices.get(self.selected)
    }

    /// Moves the choice down by `step`, or up when it is negative, wrapping
    /// around the ends.
    pub fn step(&mut self, step: isize) {
        let count = self.completion.choices.len();
        if count > 0 {
            #[allow(
                clippy::cast_possible_wrap,
                clippy::cast_sign_loss,
                reason = "the choices are few"
            )]
            let moved = (self.selected as isize + step).rem_euclid(count as isize) as usize;
            self.selected = moved;
        }
    }

    /// The first row shown, so the chosen one is in view.
    fn first_shown(&self) -> usize {
        (self.selected + 1).saturating_sub(ROWS)
    }

    /// What is drawn for a cursor whose line ends at `below`, the cursor at
    /// `left`, in a window `size` big: the list beneath the line, or above
    /// it when there is no room beneath.
    pub fn items(&self, ui: &mut Ui, left: f32, below: (f32, f32), size: (f32, f32)) -> Vec<Item> {
        let shown = self.completion.choices.len().min(ROWS);
        #[allow(clippy::cast_precision_loss, reason = "rows are few")]
        let height = 2.0 * PAD + shown as f32 * ROW;
        let width = WIDTH.min(size.0 - 16.0).max(120.0);
        let x = left.min(size.0 - width - 8.0).max(8.0);
        let (line_top, line_bottom) = below;
        let top = if line_bottom + GAP + height <= size.1 - 30.0 {
            line_bottom + GAP
        } else {
            (line_top - GAP - height).max(0.0)
        };
        let mut items = vec![
            ui::fill((x - 1.0, top - 1.0), (width + 2.0, height + 2.0), BORDER),
            ui::fill((x, top), (width, height), PAPER),
        ];
        let detail_look = LabelLook {
            size: 11.0,
            ..LabelLook::PLAIN.in_color(MUTED)
        };
        let first = self.first_shown();
        for (n, choice) in self
            .completion
            .choices
            .iter()
            .enumerate()
            .skip(first)
            .take(ROWS)
        {
            #[allow(clippy::cast_precision_loss, reason = "rows are few")]
            let row_top = top + PAD + (n - first) as f32 * ROW;
            if n == self.selected {
                items.push(ui::fill(
                    (x + PAD, row_top),
                    (width - 2.0 * PAD, ROW),
                    ACTIVE,
                ));
            }
            let baseline = ui::baseline_in(row_top, ROW, LabelLook::PLAIN);
            let label_room = 0.65 * width;
            let label_width = ui.width(&choice.label, LabelLook::PLAIN).min(label_room);
            items.extend(ui.label(
                &choice.label,
                LabelLook::PLAIN,
                (x + 10.0, baseline),
                label_room,
            ));
            let detail_left = x + 10.0 + label_width + 10.0;
            items.extend(ui.label(
                &choice.detail,
                detail_look,
                (detail_left, baseline),
                (x + width - 10.0 - detail_left).max(0.0),
            ));
        }

        items
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use beresta::editor::completion::Kind;

    fn offered(count: usize) -> Completing {
        let choices = (0..count)
            .map(|n| Choice {
                label: format!("name-{n}"),
                detail: String::new(),
                kind: Kind::Citation,
            })
            .collect();

        Completing::new(Completion { from: 0, choices })
    }

    #[test]
    fn the_choice_steps_and_wraps_around_the_ends() {
        let mut completing = offered(3);
        completing.step(-1);
        assert_eq!(completing.selected, 2);
        completing.step(1);
        assert_eq!(completing.selected, 0);
        completing.step(1);
        assert_eq!(
            completing.chosen().map(|choice| choice.label.as_str()),
            Some("name-1")
        );
    }

    #[test]
    fn the_list_sits_under_the_line_or_over_it_near_the_bottom() {
        let completing = offered(12);
        let mut ui = Ui::new();
        let size = (1000.0, 800.0);
        let top_of = |items: &[Item]| match items.first() {
            Some(Item::Fill { origin, .. }) => origin.1 + 1.0,
            _ => f32::NAN,
        };
        let under = completing.items(&mut ui, 100.0, (100.0, 120.0), size);
        assert!((top_of(&under) - (120.0 + GAP)).abs() < 0.01);
        let over = completing.items(&mut ui, 100.0, (700.0, 720.0), size);
        assert!(top_of(&over) < 700.0);
        let labels = over
            .iter()
            .filter(|item| matches!(item, Item::Text { .. }))
            .count();
        assert!((ROWS..12 * 2).contains(&labels), "only the rows in view");
    }
}
