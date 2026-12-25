//! The problems list: what `beresta check` finds in the open note's
//! document and its project, shown in the sidebar's place, each problem a
//! row of what is wrong over where it is, a click from its place.

use std::path::Path;

use beresta::document::layout::pages::Item;
use beresta::issues::Issue;

use crate::sidebar::{HEADER, WIDTH};
use crate::ui::{self, HOVER, LabelLook, MUTED, Ui};

/// The room around the rows, as the file tree leaves it.
const PAD: f32 = 6.0;

/// The height of the line naming the panel above the rows.
const TITLE: f32 = 30.0;

/// The height of a row: a line for what is wrong, and one for where.
pub const ROW: f32 = 40.0;

/// The problems panel, while it is open.
#[derive(Clone, Debug, Default)]
pub struct ProblemsPanel {
    /// How far down the rows are scrolled.
    pub scroll: f32,
    /// The row the pointer is over.
    pub hovered: Option<usize>,
}

impl ProblemsPanel {
    /// Where the rows begin, before scrolling.
    #[must_use]
    pub fn rows_top() -> f32 {
        HEADER + TITLE
    }

    /// The problem whose row is at height `y` of the window, among `count`.
    #[must_use]
    pub fn row_at(&self, y: f32, count: usize) -> Option<usize> {
        let inside = y - Self::rows_top() - PAD + self.scroll;
        // Rows are a few hundred at most, far inside f32's whole numbers.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let n = (inside / ROW).floor() as usize;

        (y >= Self::rows_top() && inside >= 0.0 && n < count).then_some(n)
    }

    /// Scrolls the rows by `amount`, among `count` problems, in a window
    /// `height` tall.
    pub fn scroll_by(&mut self, amount: f32, count: usize, height: f32) {
        #[allow(clippy::cast_precision_loss, reason = "problems are few")]
        let rows = count as f32 * ROW;
        let most = (Self::rows_top() + 2.0 * PAD + rows - height).max(0.0);
        self.scroll = (self.scroll + amount).clamp(0.0, most);
    }

    /// What is drawn below the sidebar's header in a window `height` tall:
    /// the panel's name, then a row for each of `problems`, its place
    /// named from `root`.
    pub fn items(&self, ui: &mut Ui, problems: &[Issue], root: &Path, height: f32) -> Vec<Item> {
        let mut items = vec![ui::fill(
            (0.0, HEADER),
            (WIDTH - 1.0, height - HEADER),
            ui::CHROME,
        )];
        let small = LabelLook {
            size: 11.0,
            ..LabelLook::PLAIN.in_color(MUTED)
        };
        let left = PAD + 8.0;
        let row_width = WIDTH - PAD - 8.0 - left;
        let mut top = Self::rows_top() + PAD - self.scroll;
        for (n, problem) in problems.iter().enumerate() {
            let is_shown = top + ROW > Self::rows_top() && top < height;
            if is_shown {
                if self.hovered == Some(n) {
                    items.push(ui::fill((PAD, top), (WIDTH - 2.0 * PAD, ROW), HOVER));
                }
                let message = LabelLook::PLAIN.in_color(ui::TEXT);
                items.extend(ui.label(&problem.message, message, (left, top + 17.0), row_width));
                items.extend(ui.label(&place(problem, root), small, (left, top + 33.0), row_width));
            }
            top += ROW;
        }
        // The panel's name is drawn over rows scrolled under it.
        items.push(ui::fill((0.0, HEADER), (WIDTH - 1.0, TITLE), ui::CHROME));
        let name = match problems.len() {
            0 => "No problems".to_owned(),
            1 => "1 problem".to_owned(),
            count => format!("{count} problems"),
        };
        items.extend(ui.label(
            &name,
            small,
            (left, ui::baseline_in(HEADER, TITLE, small)),
            WIDTH,
        ));

        items
    }
}

/// Where `problem` is, as its row names it: its file from `root`, and its
/// line when it has one.
#[must_use]
pub fn place(problem: &Issue, root: &Path) -> String {
    let file = Path::new(&problem.origin);
    let shown = file.strip_prefix(root).unwrap_or(file).display();

    match problem.line {
        Some(line) => format!("{shown}, line {line}"),
        None => shown.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_is_found_under_the_pointer_and_names_its_place() {
        let panel = ProblemsPanel::default();
        let first = ProblemsPanel::rows_top() + PAD;
        assert_eq!(panel.row_at(first + 0.5 * ROW, 2), Some(0));
        assert_eq!(panel.row_at(first + 1.5 * ROW, 2), Some(1));
        assert_eq!(panel.row_at(first + 2.5 * ROW, 2), None);
        assert_eq!(panel.row_at(HEADER + 1.0, 2), None, "the panel's name");
        let root = Path::new("/Projects/Book");
        let at = Issue::at("/Projects/Book/1. Fibers.md", 12, "a line runs long");
        assert_eq!(place(&at, root), "1. Fibers.md, line 12");
        let whole = Issue::new("/Projects/Book/+code/movie.mp4", "it waits");
        assert_eq!(place(&whole, root), "+code/movie.mp4");
    }
}
