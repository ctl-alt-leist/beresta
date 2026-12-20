//! The outline: the open note's headings, shown in the sidebar's place,
//! each indented by its level, the one the cursor is under marked.

use beresta::document::layout::pages::Item;
use beresta::editor::outline::Heading;

use crate::sidebar::{HEADER, INDENT, ROW, WIDTH};
use crate::ui::{self, ACTIVE, HOVER, LabelLook, MUTED, Ui};

/// The room around the rows, as the file tree leaves it.
const PAD: f32 = 6.0;

/// The height of the line naming the panel above the rows.
const TITLE: f32 = 30.0;

/// The outline panel, while it is open.
#[derive(Clone, Debug, Default)]
pub struct Outline {
    /// How far down the rows are scrolled.
    pub scroll: f32,
    /// The row the pointer is over.
    pub hovered: Option<usize>,
}

impl Outline {
    /// Where the rows begin, before scrolling.
    #[must_use]
    pub fn rows_top() -> f32 {
        HEADER + TITLE
    }

    /// The heading whose row is at height `y` of the window, among
    /// `count` headings.
    #[must_use]
    pub fn row_at(&self, y: f32, count: usize) -> Option<usize> {
        let inside = y - Self::rows_top() - PAD + self.scroll;
        // Rows are a few hundred at most, far inside f32's whole numbers.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let n = (inside / ROW).floor() as usize;

        (y >= Self::rows_top() && inside >= 0.0 && n < count).then_some(n)
    }

    /// Scrolls the rows by `amount`, among `count` headings, in a window
    /// `height` tall.
    pub fn scroll_by(&mut self, amount: f32, count: usize, height: f32) {
        #[allow(clippy::cast_precision_loss, reason = "a note has few headings")]
        let rows = count as f32 * ROW;
        let most = (Self::rows_top() + 2.0 * PAD + rows - height).max(0.0);
        self.scroll = (self.scroll + amount).clamp(0.0, most);
    }

    /// What is drawn below the sidebar's header in a window `height` tall:
    /// the panel's name, then a row for each of `headings`, `current`
    /// marked.
    pub fn items(
        &self,
        ui: &mut Ui,
        headings: &[Heading],
        current: Option<usize>,
        height: f32,
    ) -> Vec<Item> {
        let mut items = vec![ui::fill(
            (0.0, HEADER),
            (WIDTH - 1.0, height - HEADER),
            ui::CHROME,
        )];
        let shallowest = headings
            .iter()
            .map(|heading| heading.level)
            .min()
            .unwrap_or(1);
        let mut top = Self::rows_top() + PAD - self.scroll;
        for (n, heading) in headings.iter().enumerate() {
            let is_shown = top + ROW > Self::rows_top() && top < height;
            if is_shown {
                let is_current = current == Some(n);
                let look = LabelLook::PLAIN
                    .in_color(if heading.level > shallowest + 1 {
                        MUTED
                    } else {
                        ui::TEXT
                    })
                    .at_weight(if is_current { 500 } else { 400 });
                if is_current || self.hovered == Some(n) {
                    let color = if is_current { ACTIVE } else { HOVER };
                    items.push(ui::fill((PAD, top), (WIDTH - 2.0 * PAD, ROW), color));
                }
                let depth = f32::from(heading.level - shallowest);
                let left = PAD + 8.0 + depth * INDENT;
                let title = if heading.title.is_empty() {
                    "Untitled"
                } else {
                    &heading.title
                };
                items.extend(ui.label(
                    title,
                    look,
                    (left, ui::baseline_in(top, ROW, look)),
                    WIDTH - PAD - 8.0 - left,
                ));
            }
            top += ROW;
        }
        // The panel's name is drawn over rows scrolled under it.
        items.push(ui::fill((0.0, HEADER), (WIDTH - 1.0, TITLE), ui::CHROME));
        let small = LabelLook {
            size: 11.0,
            ..LabelLook::PLAIN.in_color(MUTED)
        };
        let name = if headings.is_empty() {
            "No headings"
        } else {
            "Outline"
        };
        items.extend(ui.label(
            name,
            small,
            (PAD + 8.0, ui::baseline_in(HEADER, TITLE, small)),
            WIDTH,
        ));

        items
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_is_found_under_the_pointer_as_the_outline_scrolls() {
        let mut outline = Outline::default();
        let first = Outline::rows_top() + PAD;
        assert_eq!(outline.row_at(first + 0.5 * ROW, 3), Some(0));
        assert_eq!(outline.row_at(first + 2.5 * ROW, 3), Some(2));
        assert_eq!(outline.row_at(first + 3.5 * ROW, 3), None);
        assert_eq!(outline.row_at(HEADER + 1.0, 3), None, "the panel's name");
        outline.scroll_by(ROW, 40, 400.0);
        assert_eq!(outline.row_at(first + 0.5 * ROW, 40), Some(1));
        outline.scroll_by(-5.0 * ROW, 40, 400.0);
        assert!(outline.scroll.abs() < f32::EPSILON, "it stops at the top");
        outline.scroll_by(1000.0 * ROW, 3, 400.0);
        assert!(
            outline.scroll.abs() < f32::EPSILON,
            "a short outline does not scroll"
        );
    }
}
