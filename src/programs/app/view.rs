//! The paged view: a project's pages in a column on a desk, scrolled and
//! zoomed. This is geometry alone, so it is tested without a window; the
//! window turns it into a scene.

use beresta::document::layout::pages::{Page, Written};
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
    /// pixels: centered across at every zoom, a page wider than the window
    /// running past both its sides alike, and down the column below the
    /// scroll.
    #[must_use]
    pub fn page_origin(&self, n: usize) -> (f64, f64) {
        let index = f64::from(u32::try_from(n).unwrap_or(u32::MAX));
        let left = 0.5 * (self.window.0 - self.page_size.0 * self.zoom);
        let top = (GAP + index * (self.page_size.1 + GAP) - self.scroll) * self.zoom;

        (left, top)
    }

    /// The heading the reader has reached: of the headings set above a
    /// line `share` of the way down the window, the last in the document,
    /// whichever column it is in; above the first, the first. None where
    /// the pages hold no heading.
    #[must_use]
    pub fn heading_reached(&self, share: f64) -> Option<&Written> {
        let line = share * self.window.1;
        let reached = self.visible().end.min(self.pages.len());
        let passed = (0..reached)
            .flat_map(|n| {
                let top = self.page_origin(n).1;
                self.pages[n]
                    .marks
                    .iter()
                    .map(move |mark| (top + f64::from(mark.y) * self.zoom, &mark.written))
            })
            .filter(|(y, _)| *y <= line)
            .map(|(_, written)| written)
            .next_back();
        let first = || {
            self.pages
                .iter()
                .find_map(|page| page.marks.first())
                .map(|mark| &mark.written)
        };

        passed.or_else(first)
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

    /// The page under `point`, a point of the window in logical pixels,
    /// and how far down that page it is in points; none between pages.
    #[must_use]
    pub fn point_on(&self, point: (f64, f64)) -> Option<(usize, f64)> {
        let found = (0..self.pages.len()).find_map(|n| {
            let (left, top) = self.page_origin(n);
            let x = (point.0 - left) / self.zoom;
            let y = (point.1 - top) / self.zoom;
            let is_on =
                (0.0..=self.page_size.0).contains(&x) && (0.0..=self.page_size.1).contains(&y);
            is_on.then_some((n, y))
        });

        found
    }

    /// Where the link under `point`, a point of the window in logical
    /// pixels, leads; none when no link's text is there.
    #[must_use]
    pub fn link_at(
        &self,
        point: (f64, f64),
    ) -> Option<std::sync::Arc<beresta::document::layout::pages::Leads>> {
        let found = self.point_on(point).and_then(|(n, y)| {
            let x = (point.0 - self.page_origin(n).0) / self.zoom;
            self.pages[n].items.iter().find_map(|item| match item {
                beresta::document::layout::pages::Item::Link {
                    origin,
                    size,
                    leads,
                } => {
                    let is_on = (f64::from(origin.0)..=f64::from(origin.0 + size.0)).contains(&x)
                        && (f64::from(origin.1)..=f64::from(origin.1 + size.1)).contains(&y);
                    is_on.then(|| leads.clone())
                }
                _ => None,
            })
        });

        found
    }

    /// Where the content at `point` on the pages was written: the last
    /// mark at or above it, on its page or the pages before.
    #[must_use]
    pub fn written_at(
        &self,
        point: (f64, f64),
    ) -> Option<&beresta::document::layout::pages::Written> {
        let found = self.point_on(point).and_then(|(n, y)| {
            let on_page = self.pages[n]
                .marks
                .iter()
                .rev()
                .find(|mark| f64::from(mark.y) <= y + 2.0);
            on_page.or_else(|| {
                self.pages[..n]
                    .iter()
                    .rev()
                    .find_map(|page| page.marks.last())
            })
        });

        found.map(|mark| &mark.written)
    }

    /// The page and the place down it where `note`, from the project root,
    /// is at `offset`: the last mark of that note at or before the offset,
    /// or its first mark when none comes before.
    #[must_use]
    pub fn place_of(&self, note: &std::path::Path, offset: usize) -> Option<(usize, f64)> {
        let marks = || {
            self.pages.iter().enumerate().flat_map(|(n, page)| {
                page.marks
                    .iter()
                    .filter(|mark| mark.written.note == note)
                    .map(move |mark| (n, mark))
            })
        };
        let before = marks()
            .rfind(|(_, mark)| mark.written.offset <= offset)
            .map(|(n, mark)| (n, f64::from(mark.y)));

        before.or_else(|| marks().next().map(|(n, mark)| (n, f64::from(mark.y))))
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
    fn a_page_stays_centered_however_close_it_is_zoomed() {
        let mut pages = view(1);
        pages.resize((300.0, 900.0));
        for _ in 0..4 {
            let left = pages.page_origin(0).0;
            let right = pages.window.0 - (left + pages.page_size.0 * pages.zoom);
            assert!(
                (left - right).abs() < 1e-9,
                "{left} at the left, {right} at the right"
            );
            pages.zoom_step(true);
        }
    }

    #[test]
    fn the_heading_reached_is_the_last_above_the_reading_line_whatever_its_column() {
        use beresta::document::layout::pages::Mark;
        let mark = |note: &str, y: f32| Mark {
            written: Written {
                note: std::path::PathBuf::from(note),
                offset: 0,
            },
            y,
        };
        let mut pages = view(3);
        // Page 1 opens the abstract, page 2 holds two chapters' openings,
        // the second set high in the right-hand column, after the first.
        pages.pages[0].marks = vec![mark("0. Abstract.md", 100.0)];
        pages.pages[1].marks = vec![mark("1. One.md", 600.0), mark("2. Two.md", 50.0)];
        let reached = |pages: &PageView| {
            pages
                .heading_reached(0.4)
                .map(|written| written.note.display().to_string())
        };

        // At the top, the first heading is below the line, and it is named.
        assert_eq!(reached(&pages).as_deref(), Some("0. Abstract.md"));
        // Scrolled so page 2's top is at the line, the abstract is reached.
        pages.scroll = 2.0 * GAP + 800.0 - 360.0;
        assert_eq!(reached(&pages).as_deref(), Some("0. Abstract.md"));
        // Page 2's high heading passes the line before its low one; it comes
        // later in the document, so it names the note reached.
        pages.scroll += 100.0;
        assert_eq!(reached(&pages).as_deref(), Some("2. Two.md"));
        pages.scroll += 600.0;
        assert_eq!(reached(&pages).as_deref(), Some("2. Two.md"));
    }
}
