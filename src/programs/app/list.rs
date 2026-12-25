//! A list in the sidebar's place: rows of one height under a line naming it, scrolled, and
//! the row the pointer is over. The outline and the problems list are lists, each drawing its
//! own rows; this is where every list's rows are.

use beresta::document::layout::pages::Item;
use beresta::document::layout::units::Color;

use crate::sidebar::{HEADER, WIDTH};
use crate::ui;

/// The room around the rows, as the file tree leaves it.
pub const PAD: f32 = 6.0;

/// The height of the line naming the list above its rows.
pub const TITLE: f32 = 30.0;

/// Where a list's rows are: how far they are scrolled, which the pointer is over, and how
/// tall each is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct List {
    /// How far down the rows are scrolled.
    pub scroll: f32,
    /// The row the pointer is over.
    pub hovered: Option<usize>,
    /// The height of a row.
    pub row: f32,
}

impl List {
    /// A list of rows `row` tall, at its top.
    #[must_use]
    pub fn new(row: f32) -> Self {
        Self {
            scroll: 0.0,
            hovered: None,
            row,
        }
    }

    /// Where the rows begin, before scrolling.
    #[must_use]
    pub fn rows_top() -> f32 {
        HEADER + TITLE
    }

    /// Where the first row is drawn, as the list is scrolled.
    #[must_use]
    pub fn first_top(&self) -> f32 {
        Self::rows_top() + PAD - self.scroll
    }

    /// The row at height `y` of the window, among `count`.
    #[must_use]
    pub fn row_at(&self, y: f32, count: usize) -> Option<usize> {
        let inside = y - Self::rows_top() - PAD + self.scroll;
        // Rows are a few hundred at most, far inside f32's whole numbers.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let n = (inside / self.row).floor() as usize;

        (y >= Self::rows_top() && inside >= 0.0 && n < count).then_some(n)
    }

    /// Scrolls the rows by `amount`, among `count`, in a window `height` tall, no further than
    /// the last row shows.
    pub fn scroll_by(&mut self, amount: f32, count: usize, height: f32) {
        #[allow(clippy::cast_precision_loss, reason = "a list's rows are few")]
        let rows = count as f32 * self.row;
        let most = (Self::rows_top() + 2.0 * PAD + rows - height).max(0.0);
        self.scroll = (self.scroll + amount).clamp(0.0, most);
    }

    /// The rows among `count` that show in a window `height` tall, each with its top.
    pub fn shown(&self, count: usize, height: f32) -> impl Iterator<Item = (usize, f32)> {
        let (first, row) = (self.first_top(), self.row);
        // Rows are a few hundred at most, each top exact in f32.
        #[allow(clippy::cast_precision_loss)]
        let top_of = move |n: usize| first + n as f32 * row;

        (0..count)
            .map(move |n| (n, top_of(n)))
            .filter(move |&(_, top)| top + row > Self::rows_top() && top < height)
    }

    /// The fill behind the row whose top is `top`, in `color`: the one hovered, or the one
    /// current.
    #[must_use]
    pub fn fill(&self, top: f32, color: Color) -> Item {
        ui::fill((PAD, top), (WIDTH - 2.0 * PAD, self.row), color)
    }

    /// The fill behind the whole list, below the sidebar's header in a window `height` tall.
    #[must_use]
    pub fn background(height: f32) -> Item {
        ui::fill((0.0, HEADER), (WIDTH - 1.0, height - HEADER), ui::CHROME)
    }

    /// The band the list's name is written on, drawn over rows scrolled under it.
    #[must_use]
    pub fn title_band() -> Item {
        ui::fill((0.0, HEADER), (WIDTH - 1.0, TITLE), ui::CHROME)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_is_found_where_it_is_drawn_and_scrolling_stops_at_either_end() {
        let mut list = List::new(20.0);
        let first = list.first_top();
        assert_eq!(list.row_at(first + 1.0, 3), Some(0));
        assert_eq!(list.row_at(first + 45.0, 3), Some(2));
        assert_eq!(list.row_at(first + 61.0, 3), None, "past the last row");
        assert_eq!(list.row_at(List::rows_top() - 1.0, 3), None, "on the title");
        list.scroll_by(-50.0, 3, 400.0);
        assert!(list.scroll.abs() < f32::EPSILON, "it stops at the top");
        list.scroll_by(1000.0, 3, 400.0);
        assert!(
            list.scroll.abs() < f32::EPSILON,
            "a short list does not scroll"
        );
        list.scroll_by(1.0e6, 100, 400.0);
        let most = List::rows_top() + 2.0 * PAD + 100.0 * 20.0 - 400.0;
        assert!(
            (list.scroll - most).abs() < 0.01,
            "it stops at the last row"
        );
        let shown: Vec<_> = list.shown(100, 400.0).collect();
        assert!(
            shown.first().is_some_and(|&(n, _)| n > 0),
            "the first is scrolled away"
        );
        assert!(
            shown.last().is_some_and(|&(n, _)| n == 99),
            "the last shows"
        );
        assert!(
            shown
                .iter()
                .filter(|&&(_, top)| top >= List::rows_top())
                .all(|&(n, top)| list.row_at(top + 1.0, 100) == Some(n)),
            "each row shown is found where it is drawn"
        );
    }
}
