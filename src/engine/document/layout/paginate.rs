//! Filling slices into pages.
//!
//! A slice is the smallest unit a page break may not split: a line of a
//! paragraph, a table row, a figure with its caption. Space between slices
//! belongs to the slice after it and is dropped at the top of a page. A
//! slice that keeps with the next breaks the page early when the run it
//! keeps does not fit, unless no page could hold that run.
//!
//! A figure is a float. It is set where it was written when it fits there;
//! otherwise it waits while the text after it fills the page, and opens the
//! next page, before that page's text, with any others waiting, in the
//! order they were written. A hard break, a title page or the start of a
//! chapter, and the end of the document send out every figure still
//! waiting first, so no figure crosses into another chapter.
//!
//! With several columns, slices fill the first column of a page, then the
//! next beside it, and the page turns after the last. A float that waits
//! opens the next column.

use std::collections::VecDeque;

use crate::document::layout::pages::{Item, Page};

/// The smallest unit a page break may not split.
pub enum Slice {
    /// Content, its items placed from the slice's top.
    Content {
        /// Space wanted above it, dropped at the top of a page.
        space_before: f32,
        /// Its height.
        height: f32,
        /// What it draws.
        items: Vec<Item>,
        /// Whether it stays on the page of the slice after it.
        keep_with_next: bool,
    },
    /// A figure and its caption, which may wait for a later page rather
    /// than leave a gap where it was written.
    Float {
        /// Space wanted above and below it.
        space: f32,
        /// Its height.
        height: f32,
        /// What it draws, placed from its top.
        items: Vec<Item>,
    },
    /// A page of its own, with no page number: a title page or a divider.
    TitlePage(Vec<Item>),
    /// The next slice starts a page.
    PageBreak,
}

/// Where text goes on a page: its columns, and the heights between which
/// they are filled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    /// The top of the text.
    pub top: f32,
    /// The bottom of the text.
    pub bottom: f32,
    /// The number of columns, at least one.
    pub columns: usize,
    /// From one column's left edge to the next's: a column's width and the
    /// gap between columns.
    pub column_step: f32,
}

/// The pages `slices` fill within `area`, each with whether it takes a page
/// number. Slices are set for the first column; the others are reached by
/// moving them right.
#[must_use]
pub fn paginate(slices: Vec<Slice>, area: Area) -> Vec<(Page, bool)> {
    let kept = kept_heights(&slices);
    let (top, bottom) = (area.top, area.bottom);
    let mut pager = Pager {
        area,
        pages: Vec::new(),
        current: Page::default(),
        column: 0,
        y: top,
        is_empty: true,
        gap: 0.0,
        waiting: VecDeque::new(),
    };

    for (slice, kept) in slices.into_iter().zip(kept) {
        match slice {
            Slice::TitlePage(items) => {
                pager.send_waiting();
                pager.finish_page();
                pager.pages.push((Page { items }, false));
            }
            Slice::PageBreak => {
                pager.send_waiting();
                pager.finish_page();
            }
            Slice::Content {
                space_before,
                height,
                items,
                keep_with_next,
            } => {
                let run = if keep_with_next && height + kept <= bottom - top {
                    kept
                } else {
                    0.0
                };
                // Floats that open a page may leave too little room, so
                // turn pages until the slice fits or stands alone.
                while !pager.is_empty && !pager.fits(space_before, height + run) {
                    pager.next_column();
                }
                pager.place(space_before, height, items);
            }
            Slice::Float {
                space,
                height,
                items,
            } => {
                let is_first = pager.waiting.is_empty();
                if is_first && (pager.is_empty || pager.fits(space, height)) {
                    pager.place_float(space, height, items);
                } else {
                    pager.waiting.push_back((space, height, items));
                }
            }
        }
    }
    pager.send_waiting();
    pager.finish_page();

    pager.pages
}

/// The state of filling pages.
struct Pager {
    area: Area,
    pages: Vec<(Page, bool)>,
    current: Page,
    /// The column being filled, from zero at the left.
    column: usize,
    /// How far down the current column is filled.
    y: f32,
    /// Whether the current column is empty.
    is_empty: bool,
    /// Space owed below the last float placed.
    gap: f32,
    /// Floats that did not fit where they were written, in order.
    waiting: VecDeque<(f32, f32, Vec<Item>)>,
}

impl Pager {
    /// The space above a slice wanting `space`: none at the top of a column.
    fn space_above(&self, space: f32) -> f32 {
        if self.is_empty {
            0.0
        } else {
            space.max(self.gap)
        }
    }

    fn fits(&self, space: f32, height: f32) -> bool {
        self.y + self.space_above(space) + height <= self.area.bottom
    }

    fn place(&mut self, space: f32, height: f32, items: Vec<Item>) {
        self.y += self.space_above(space);
        let y = self.y;
        #[allow(clippy::cast_precision_loss, reason = "a page has few columns")]
        let x = self.column as f32 * self.area.column_step;
        self.current
            .items
            .extend(items.into_iter().map(|item| item.moved(x, y)));
        self.y += height;
        self.is_empty = false;
        self.gap = 0.0;
    }

    fn place_float(&mut self, space: f32, height: f32, items: Vec<Item>) {
        self.place(space, height, items);
        self.gap = space;
    }

    /// Ends the current page, if anything is on it.
    fn finish_page(&mut self) {
        if !self.current.items.is_empty() {
            self.pages.push((std::mem::take(&mut self.current), true));
        }
        self.column = 0;
        self.start_column();
    }

    fn start_column(&mut self) {
        self.y = self.area.top;
        self.is_empty = true;
        self.gap = 0.0;
    }

    /// Ends the current column, and the page after its last, and opens the
    /// next with the floats waiting, as many as fit; the first always goes,
    /// so a float taller than the column still finds one.
    fn next_column(&mut self) {
        if self.column + 1 < self.area.columns {
            self.column += 1;
            self.start_column();
        } else {
            self.finish_page();
        }
        while let Some((space, height, _)) = self.waiting.front() {
            if !(self.is_empty || self.fits(*space, *height)) {
                break;
            }
            if let Some((space, height, items)) = self.waiting.pop_front() {
                self.place_float(space, height, items);
            }
        }
    }

    /// Sets every waiting float, in columns of their own after this one.
    fn send_waiting(&mut self) {
        while !self.waiting.is_empty() {
            self.next_column();
        }
    }
}

/// For each slice, the height of the slices kept with it after it: the run
/// of content slices that each keep with the next, ending at the first that
/// does not. A float does not break the run, since it may be set elsewhere.
fn kept_heights(slices: &[Slice]) -> Vec<f32> {
    let mut kept = vec![0.0; slices.len()];
    // The next content slice: its space above and height, whether it keeps
    // with the one after it, and the run it keeps.
    let mut next: Option<(f32, f32, bool, f32)> = None;

    for (position, slice) in slices.iter().enumerate().rev() {
        match slice {
            Slice::Content {
                space_before,
                height,
                keep_with_next,
                ..
            } => {
                if let (true, Some((space, next_height, next_keeps, next_kept))) =
                    (*keep_with_next, next)
                {
                    let following = if next_keeps { next_kept } else { 0.0 };
                    kept[position] = space + next_height + following;
                }
                next = Some((*space_before, *height, *keep_with_next, kept[position]));
            }
            Slice::Float { .. } => {}
            Slice::TitlePage(_) | Slice::PageBreak => next = None,
        }
    }

    kept
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::layout::units::Color;

    fn content(height: f32, keep_with_next: bool) -> Slice {
        Slice::Content {
            space_before: 1.0,
            height,
            items: vec![marker(height)],
            keep_with_next,
        }
    }

    fn float(height: f32) -> Slice {
        Slice::Float {
            space: 2.0,
            height,
            items: vec![marker(height)],
        }
    }

    /// A filled rectangle as tall as its slice, standing for what it draws.
    fn marker(height: f32) -> Item {
        Item::Fill {
            origin: (0.0, 0.0),
            size: (1.0, height),
            color: Color {
                red: 0,
                green: 0,
                blue: 0,
            },
        }
    }

    /// One column from the top of the page down to `bottom`.
    fn area(bottom: f32) -> Area {
        Area {
            top: 0.0,
            bottom,
            columns: 1,
            column_step: 0.0,
        }
    }

    /// Each page's slices, by height, top to bottom.
    fn heights(pages: &[(Page, bool)]) -> Vec<Vec<f32>> {
        pages
            .iter()
            .map(|(page, _)| {
                page.items
                    .iter()
                    .filter_map(|item| match item {
                        Item::Fill { size, .. } => Some(size.1),
                        _ => None,
                    })
                    .collect()
            })
            .collect()
    }

    #[test]
    fn a_kept_run_measures_to_its_end() {
        let slices = vec![
            content(10.0, true),
            content(20.0, true),
            content(30.0, false),
            content(40.0, false),
        ];

        assert_eq!(kept_heights(&slices), [21.0 + 31.0, 31.0, 0.0, 0.0]);
    }

    #[test]
    fn a_float_does_not_part_a_heading_from_its_text() {
        let slices = vec![content(10.0, true), float(50.0), content(20.0, false)];

        assert_eq!(kept_heights(&slices), [21.0, 0.0, 0.0]);
    }

    #[test]
    fn a_float_that_fits_stays_where_it_was_written() {
        let pages = paginate(
            vec![content(10.0, false), float(30.0), content(10.0, false)],
            area(100.0),
        );

        assert_eq!(heights(&pages), [vec![10.0, 30.0, 10.0]]);
    }

    #[test]
    fn a_float_that_does_not_fit_waits_while_text_fills_the_page() {
        let pages = paginate(
            vec![
                content(60.0, false),
                float(50.0),
                content(20.0, false),
                content(20.0, false),
            ],
            area(100.0),
        );

        // The text after the figure fills the first page; the figure opens the next.
        assert_eq!(heights(&pages), [vec![60.0, 20.0], vec![50.0, 20.0]]);
    }

    #[test]
    fn waiting_floats_keep_their_order() {
        let pages = paginate(
            vec![
                content(60.0, false),
                float(50.0),
                float(10.0),
                content(20.0, false),
            ],
            area(100.0),
        );

        // The small figure fits, but does not jump the one written before it.
        assert_eq!(heights(&pages), [vec![60.0, 20.0], vec![50.0, 10.0]]);
    }

    #[test]
    fn a_page_break_sends_out_the_floats_waiting() {
        let pages = paginate(
            vec![
                content(60.0, false),
                float(50.0),
                Slice::PageBreak,
                content(20.0, false),
            ],
            area(100.0),
        );

        assert_eq!(heights(&pages), [vec![60.0], vec![50.0], vec![20.0]]);
    }

    #[test]
    fn a_float_taller_than_the_page_still_gets_one() {
        let pages = paginate(
            vec![content(60.0, false), float(150.0), content(20.0, false)],
            area(100.0),
        );

        assert_eq!(heights(&pages), [vec![60.0, 20.0], vec![150.0]]);
    }

    #[test]
    fn space_below_a_float_is_kept_before_the_text() {
        let pages = paginate(
            vec![content(60.0, false), float(30.0), content(10.0, false)],
            area(110.0),
        );
        let tops: Vec<f32> = pages[0]
            .0
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Fill { origin, .. } => Some(origin.1),
                _ => None,
            })
            .collect();

        assert_eq!(tops, [0.0, 62.0, 94.0]);
    }

    #[test]
    fn two_columns_fill_left_then_right_then_turn_the_page() {
        let two = Area {
            columns: 2,
            column_step: 50.0,
            ..area(100.0)
        };
        let slices = (0..5).map(|_| content(40.0, false)).collect();
        let pages = paginate(slices, two);
        let lefts: Vec<Vec<f32>> = pages
            .iter()
            .map(|(page, _)| {
                page.items
                    .iter()
                    .filter_map(|item| match item {
                        Item::Fill { origin, .. } => Some(origin.0),
                        _ => None,
                    })
                    .collect()
            })
            .collect();

        assert_eq!(lefts, [vec![0.0, 0.0, 50.0, 50.0], vec![0.0]]);
    }

    #[test]
    fn a_waiting_float_opens_the_next_column() {
        let two = Area {
            columns: 2,
            column_step: 50.0,
            ..area(100.0)
        };
        let pages = paginate(
            vec![
                content(60.0, false),
                float(50.0),
                content(20.0, false),
                content(20.0, false),
            ],
            two,
        );

        assert_eq!(heights(&pages), [vec![60.0, 20.0, 50.0, 20.0]]);
    }
}
