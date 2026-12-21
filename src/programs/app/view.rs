//! The paged view: a project's pages in a column on a desk, scrolled and
//! zoomed. This is geometry alone, so it is tested without a window; the
//! window turns it into a scene.

use beresta::document::layout::pages::Page;
use beresta::document::layout::units::Color;

/// The space around and between pages, in points.
pub const GAP: f64 = 24.0;

/// The color around the pages, the chrome's warm gray.
pub const DESK: Color = Color {
    red: 0xea,
    green: 0xe5,
    blue: 0xe0,
};

/// How far one step of the wheel or an arrow key scrolls, in points.
pub const LINE: f64 = 40.0;

/// The zoom steps ⌘= and ⌘- move between.
const ZOOMS: [f64; 9] = [0.5, 0.67, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 2.0];

/// How far down the window a place chosen elsewhere is set, as a share of
/// its height: near the top, with room above it to see what leads in.
pub const PLACED: f64 = 0.2;

/// The pages, and where the window looks at them.
pub struct PageView {
    /// The pages, in order.
    pub pages: Vec<Page>,
    /// Every page's size, in points.
    pub page_size: (f64, f64),
    /// The window's size, in logical pixels.
    pub window: (f64, f64),
    /// How many logical pixels a point takes.
    pub zoom: f64,
    /// How far down the column the window's top is, in points.
    pub scroll: f64,
}

impl PageView {
    /// The view of `pages` at the top, at zoom 1.
    #[must_use]
    pub fn new(pages: Vec<Page>, page_size: (f64, f64), window: (f64, f64)) -> Self {
        Self {
            pages,
            page_size,
            window,
            zoom: 1.0,
            scroll: 0.0,
        }
    }

    /// How tall the column of pages is, gaps included, in points.
    #[must_use]
    pub fn column_height(&self) -> f64 {
        let count = f64::from(u32::try_from(self.pages.len()).unwrap_or(u32::MAX));

        GAP + count * (self.page_size.1 + GAP)
    }

    /// The furthest the column scrolls: until its end meets the window's.
    #[must_use]
    pub fn max_scroll(&self) -> f64 {
        (self.column_height() - self.window.1 / self.zoom).max(0.0)
    }

    /// Scrolls by `points`, down when positive, staying within the column.
    pub fn scroll_by(&mut self, points: f64) {
        self.scroll = (self.scroll + points).clamp(0.0, self.max_scroll());
    }

    /// Where page `n`'s top-left corner is, in the window's logical
    /// pixels: centered across, and down the column below the scroll.
    #[must_use]
    pub fn page_origin(&self, n: usize) -> (f64, f64) {
        let index = f64::from(u32::try_from(n).unwrap_or(u32::MAX));
        let left = 0.5 * (self.window.0 - self.page_size.0 * self.zoom);
        let top = (GAP + index * (self.page_size.1 + GAP) - self.scroll) * self.zoom;

        (left.max(GAP * self.zoom), top)
    }

    /// The pages any part of which is in the window.
    #[must_use]
    pub fn visible(&self) -> std::ops::Range<usize> {
        let height = self.page_size.1 * self.zoom;
        let first = (0..self.pages.len())
            .find(|n| self.page_origin(*n).1 + height > 0.0)
            .unwrap_or(self.pages.len());
        let end = (first..self.pages.len())
            .find(|n| self.page_origin(*n).1 >= self.window.1)
            .unwrap_or(self.pages.len());

        first..end
    }

    /// Zooms one step in or out, keeping the point at the window's middle
    /// where it is.
    pub fn zoom_step(&mut self, closer: bool) {
        let middle = self.scroll + 0.5 * self.window.1 / self.zoom;
        let next = if closer {
            ZOOMS.iter().find(|zoom| **zoom > self.zoom + 1e-6)
        } else {
            ZOOMS.iter().rev().find(|zoom| **zoom < self.zoom - 1e-6)
        };
        self.zoom = next.copied().unwrap_or(self.zoom);
        self.scroll = (middle - 0.5 * self.window.1 / self.zoom).clamp(0.0, self.max_scroll());
    }

    /// Scrolls so that the point `y` down page `n` sits a fifth of the way
    /// down the window, or as near as the column allows.
    pub fn place(&mut self, n: usize, y: f64) {
        let index = f64::from(u32::try_from(n).unwrap_or(u32::MAX));
        let down = GAP + index * (self.page_size.1 + GAP) + y;
        self.scroll = (down - PLACED * self.window.1 / self.zoom).clamp(0.0, self.max_scroll());
    }

    /// Sets the window's size, keeping the scroll within the column.
    pub fn resize(&mut self, window: (f64, f64)) {
        self.window = window;
        self.scroll = self.scroll.clamp(0.0, self.max_scroll());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(count: usize) -> PageView {
        PageView::new(
            vec![Page::default(); count],
            (600.0, 800.0),
            (1000.0, 900.0),
        )
    }

    #[test]
    fn pages_stand_in_a_centered_column() {
        let pages = view(3);
        assert_eq!(pages.page_origin(0), (200.0, GAP));
        assert_eq!(pages.page_origin(1), (200.0, 2.0 * GAP + 800.0));
        assert_eq!(pages.column_height(), GAP + 3.0 * (800.0 + GAP));
    }

    #[test]
    fn scrolling_stays_within_the_column() {
        let mut pages = view(3);
        pages.scroll_by(-50.0);
        assert_eq!(pages.scroll, 0.0);
        pages.scroll_by(1.0e6);
        assert_eq!(pages.scroll, pages.column_height() - 900.0);
        let mut short = view(1);
        short.scroll_by(100.0);
        assert_eq!(short.scroll, 0.0);
    }

    #[test]
    fn only_the_pages_in_the_window_are_visible() {
        let mut pages = view(5);
        assert_eq!(pages.visible(), 0..2);
        pages.scroll_by(1000.0);
        assert_eq!(pages.visible(), 1..3);
    }

    #[test]
    fn zooming_keeps_the_middle_in_place() {
        let mut pages = view(5);
        pages.scroll_by(1000.0);
        let middle = pages.scroll + 0.5 * 900.0 / pages.zoom;
        pages.zoom_step(true);
        assert!((pages.zoom - 1.1).abs() < 1e-9);
        let after = pages.scroll + 0.5 * 900.0 / pages.zoom;
        assert!((after - middle).abs() < 1e-9);
        pages.zoom_step(false);
        pages.zoom_step(false);
        assert!((pages.zoom - 0.9).abs() < 1e-9);
    }

    #[test]
    fn a_narrow_window_keeps_a_margin_at_the_left() {
        let mut pages = view(1);
        pages.resize((300.0, 900.0));
        assert_eq!(pages.page_origin(0).0, GAP);
    }
}
