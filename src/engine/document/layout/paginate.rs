//! Filling slices into pages.
//!
//! A slice is the smallest unit a page break may not split: a line of a
//! paragraph, a table row, a figure with its caption. Space between slices
//! belongs to the slice after it and is dropped at the top of a column. A
//! slice that keeps with the next breaks the column early when the run it
//! keeps does not fit, unless no column could hold that run.
//!
//! With several columns, slices fill the first column of a page, then the
//! next beside it, and the page turns after the last.
//!
//! A figure is a float, placed by the first of these that holds it:
//!
//! 1. where it was written;
//! 2. later in its section: it waits while the text after it fills the
//!    column, and opens the next column, if its section is still running
//!    there;
//! 3. earlier in its section: in the same column, right after the section's
//!    heading when that heading is in the column, otherwise at the column's
//!    top, and the text it displaces moves on;
//! 4. steps 2 and 3 again within the section one level up;
//! 5. where it was written, leaving the rest of the column empty and
//!    opening the next with the figure.
//!
//! A line that cites a footnote carries it, and the footnote is set at the
//! foot of the column the line is set in, under a short rule; the text
//! above stops short of the footnotes its column holds.
//!
//! Figures waiting keep the order they were written in. A hard break, a
//! title page, and the end of the document end every section.

use std::collections::VecDeque;

use crate::document::layout::pages::{Item, Mark, Page, Written};
use crate::document::layout::style::{FigurePlacement, FloatReach, RuleStyle};

/// The smallest unit a page break may not split.
#[derive(Clone)]
pub enum Slice {
    /// Content, its items placed from the slice's top.
    Content {
        /// Space wanted above it, dropped at the top of a column.
        space_before: f32,
        /// Its height.
        height: f32,
        /// What it draws.
        items: Vec<Item>,
        /// Whether it stays in the column of the slice after it.
        keep_with_next: bool,
        /// The footnotes it cites, set at the foot of its column.
        footnotes: Vec<Footnote>,
    },
    /// A figure and its caption, which may be set elsewhere in its section
    /// rather than leave a gap where it was written.
    Float {
        /// Space wanted above and below it.
        space: f32,
        /// Its height.
        height: f32,
        /// What it draws, placed from its top.
        items: Vec<Item>,
        /// Whether it spans every column, at the top of a page.
        spans: bool,
    },
    /// The start of a section: it ends every section of its level and
    /// deeper.
    Section {
        /// Its heading's level, from 1 for a chapter.
        level: usize,
        /// How many slices after this one set its heading.
        heading: usize,
        /// Its title, for running heads.
        title: String,
        /// Where its heading was written, when a note holds it.
        written: Option<Written>,
    },
    /// Where the content after it was written, marked on the page that
    /// sets that content; it takes no room.
    Mark(Written),
    /// A page of its own, with no page number: a title page or a divider.
    TitlePage(Vec<Item>),
    /// The next slice starts a page.
    PageBreak,
}

/// What a numbered page's running heads may show: the chapter and section
/// begun first on the page, or else those carried onto it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Heads {
    /// The chapter's title.
    pub chapter: Option<String>,
    /// The section's title.
    pub section: Option<String>,
    /// Whether a chapter's heading opens the page, which then shows no head.
    pub opens_chapter: bool,
}

/// A footnote, set at a column's width.
#[derive(Clone, Debug, PartialEq)]
pub struct Footnote {
    /// Its height.
    pub height: f32,
    /// What it draws, placed from its top.
    pub items: Vec<Item>,
}

/// How footnotes sit at the foot of a column.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FootnoteRule {
    /// The space between the text and the first footnote; the rule is
    /// drawn in its middle.
    pub gap: f32,
    /// The space between footnotes.
    pub spacing: f32,
    /// The left edge of the first column, where the rule starts.
    pub left: f32,
    /// The rule's length.
    pub length: f32,
    /// The rule.
    pub rule: RuleStyle,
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
    /// How footnotes are set off from the text.
    pub footnotes: FootnoteRule,
    /// How far figures may move from where they are written.
    pub figures: FigurePlacement,
}

/// The pages `slices` fill within `area`, each with its running heads when
/// it takes a page number, and none when it is a title page. Slices are set for the first column; the others are reached by
/// moving them right.
#[must_use]
pub fn paginate(slices: Vec<Slice>, area: Area) -> Vec<(Page, Option<Heads>)> {
    let kept = kept_heights(&slices);
    let mut queue: VecDeque<(Slice, f32)> = slices.into_iter().zip(kept).collect();
    let mut pager = Pager::new(area);

    // The end of the document ends every section, as a page break does.
    queue.push_back((Slice::PageBreak, 0.0));

    while let Some((slice, kept)) = queue.pop_front() {
        // A slice that ends sections first settles the figures bound to
        // them; text a figure displaces is set again before it.
        let ending = match &slice {
            Slice::Section { level, .. } => Some(*level),
            Slice::TitlePage(_) | Slice::PageBreak => Some(0),
            Slice::Content { .. } | Slice::Float { .. } | Slice::Mark(_) => None,
        };
        let displaced = ending.map_or_else(Vec::new, |level| pager.settle(level));
        if displaced.is_empty() {
            pager.take(slice, kept);
        } else {
            queue.push_front((slice, kept));
            for entry in displaced.into_iter().rev() {
                queue.push_front(entry);
            }
        }
    }
    pager.finish_page(true);

    pager.pages
}

/// A slice set in a column of the page being filled, which stays open to
/// change until the page is finished.
#[derive(Clone)]
struct Placed {
    slice: Slice,
    kept: f32,
}

/// A figure that did not fit where it was written.
struct Waiting {
    space: f32,
    height: f32,
    items: Vec<Item>,
    /// Whether it spans every column, and so waits for the top of a page.
    spans: bool,
    /// The deepest section level it may not leave by moving later.
    level: usize,
    /// How many slices of the open column come before where it was written.
    written_at: usize,
}

/// The state of filling pages.
struct Pager {
    area: Area,
    pages: Vec<(Page, Option<Heads>)>,
    current: Page,
    /// The column being filled, from zero at the left.
    column: usize,
    /// What the open column holds, top to bottom.
    placed: Vec<Placed>,
    /// How far down the open column is filled.
    y: f32,
    /// Space owed below the last float placed.
    gap: f32,
    /// The level of the section being set, 0 before any heading.
    level: usize,
    /// Figures that did not fit where they were written, in order.
    waiting: VecDeque<Waiting>,
    /// The chapter and section in force where the open column ends.
    carried: Heads,
    /// The heads of the current page, as its closed columns name them.
    heads: Heads,
    /// The chapter and section in force when the current page began.
    page_start: Heads,
    /// The page's columns closed so far, drawn when the page is finished.
    closed: Vec<Vec<Placed>>,
    /// The height of figures spanning every column at the top of the page.
    band: f32,
}

impl Pager {
    fn new(area: Area) -> Self {
        Self {
            area,
            pages: Vec::new(),
            current: Page::default(),
            column: 0,
            placed: Vec::new(),
            y: area.top,
            gap: 0.0,
            level: 0,
            waiting: VecDeque::new(),
            carried: Heads::default(),
            heads: Heads::default(),
            page_start: Heads::default(),
            closed: Vec::new(),
            band: 0.0,
        }
    }

    fn is_empty(&self) -> bool {
        !self
            .placed
            .iter()
            .any(|placed| !matches!(placed.slice, Slice::Section { .. } | Slice::Mark(_)))
    }

    /// Sets `slice` where the column has reached.
    fn take(&mut self, slice: Slice, kept: f32) {
        match slice {
            Slice::TitlePage(items) => {
                self.send_waiting();
                self.finish_page(true);
                self.pages.push((
                    Page {
                        items,
                        marks: Vec::new(),
                    },
                    None,
                ));
            }
            Slice::PageBreak => {
                self.send_waiting();
                self.finish_page(true);
            }
            Slice::Section { level, .. } => {
                self.level = level;
                self.placed.push(Placed { slice, kept });
            }
            Slice::Mark(_) => self.placed.push(Placed { slice, kept }),
            Slice::Content {
                space_before,
                height,
                keep_with_next,
                ref footnotes,
                ..
            } => {
                let run = if keep_with_next && height + kept <= self.area.bottom - self.area.top {
                    kept
                } else {
                    0.0
                };
                let notes: f32 = footnotes.iter().map(|note| note.height).sum();
                let notes_count = footnotes.len();
                // Floats that open a column may leave too little room, so
                // turn columns until the slice fits or stands alone.
                while !self.is_empty()
                    && !self.fits_with(space_before, height + run, notes, notes_count)
                {
                    self.next_column();
                }
                self.place(slice, kept);
            }
            Slice::Float {
                space,
                height,
                items,
                spans,
            } => {
                let is_first = self.waiting.is_empty();
                let spans = spans && self.area.columns > 1;
                if is_first && spans && self.at_page_top() {
                    self.place_band(space, height, items);
                } else if is_first
                    && !spans
                    && (self.is_empty()
                        || self.fits(space, height)
                        || self.area.figures.reach == FloatReach::Here)
                {
                    // A figure that may not move opens the next column
                    // where it does not fit, leaving a gap.
                    if !(self.is_empty() || self.fits(space, height)) {
                        self.next_column();
                    }
                    self.place(
                        Slice::Float {
                            space,
                            height,
                            items,
                            spans,
                        },
                        kept,
                    );
                } else {
                    self.waiting.push_back(Waiting {
                        space,
                        height,
                        items,
                        spans,
                        level: self.level,
                        written_at: self.placed.len(),
                    });
                }
            }
        }
    }

    /// The space above a slice wanting `space`: none at the top of a column.
    fn space_above(&self, space: f32) -> f32 {
        if self.is_empty() {
            0.0
        } else {
            space.max(self.gap)
        }
    }

    fn fits(&self, space: f32, height: f32) -> bool {
        self.fits_with(space, height, 0.0, 0)
    }

    /// Whether a slice fits with `count` more footnotes, `notes` high, at
    /// the foot of the column.
    fn fits_with(&self, space: f32, height: f32, notes: f32, count: usize) -> bool {
        self.y + self.space_above(space) + height <= self.bottom_with(notes, count)
    }

    /// Where the text must end, with `count` more footnotes `notes` high
    /// beside those the column holds.
    fn bottom_with(&self, notes: f32, count: usize) -> f32 {
        self.area.bottom - notes_area(self.area.footnotes, &self.placed, notes, count)
    }

    /// Whether nothing but figures spanning the page is on it yet.
    fn at_page_top(&self) -> bool {
        self.column == 0 && self.closed.is_empty() && self.is_empty()
    }

    /// Sets a figure across every column at the top of the page, below any
    /// set there before it; the columns begin below it.
    fn place_band(&mut self, space: f32, height: f32, items: Vec<Item>) {
        let top = self.top();
        self.current
            .items
            .extend(items.into_iter().map(|item| item.moved(0.0, top)));
        self.band += height + space;
        self.y = self.top();
        self.gap = 0.0;
    }

    /// The top of a column: below any figures spanning the page.
    fn top(&self) -> f32 {
        self.area.top + self.band
    }

    /// Adds a content slice or float to the open column.
    fn place(&mut self, slice: Slice, kept: f32) {
        let (space, height, gap) = match &slice {
            Slice::Content {
                space_before,
                height,
                ..
            } => (*space_before, *height, 0.0),
            Slice::Float { space, height, .. } => (*space, *height, *space),
            Slice::Section { .. } | Slice::Mark(_) | Slice::TitlePage(_) | Slice::PageBreak => {
                (0.0, 0.0, 0.0)
            }
        };
        self.y += self.space_above(space) + height;
        self.gap = gap;
        self.placed.push(Placed { slice, kept });
    }

    /// Settles the figures waiting when a section of `level` begins, 0 for
    /// the end of them all, and returns what a figure set earlier in the
    /// column displaced, to be set again.
    fn settle(&mut self, level: usize) -> Vec<(Slice, f32)> {
        let mut displaced = Vec::new();
        let figures = std::mem::take(&mut self.waiting);

        for mut figure in figures {
            figure.written_at = figure.written_at.min(self.placed.len());
            let parent = figure.level.saturating_sub(1);
            let has_parent = figure.level > 0 && self.area.figures.reach == FloatReach::Parent;
            let earlier = self.area.figures.earlier;
            // A figure behind one still waiting waits too, so none is ever
            // set before a figure written before it.
            if figure.level < level || !self.waiting.is_empty() || figure.spans {
                // Its section runs on, so it may still move later.
                self.waiting.push_back(figure);
            } else if let Some(at) = earlier
                .then(|| self.room_before(&figure, figure.level))
                .flatten()
            {
                displaced.extend(self.insert(at, figure));
            } else if has_parent && parent < level {
                // The section one level up runs on: wait in it.
                figure.level = parent;
                self.waiting.push_back(figure);
            } else if let Some(at) = (has_parent && earlier)
                .then(|| self.room_before(&figure, parent))
                .flatten()
            {
                displaced.extend(self.insert(at, figure));
            } else {
                displaced.extend(self.leave_gap(figure));
            }
        }

        displaced
    }

    /// Where in the open column a figure may go earlier within its section
    /// of `level`: right after that section's heading when the heading is in
    /// the column, otherwise at the column's top; none when it does not fit
    /// there.
    fn room_before(&self, figure: &Waiting, level: usize) -> Option<usize> {
        let at = self.placed[..figure.written_at]
            .iter()
            .enumerate()
            .rev()
            .find_map(|(marker, placed)| match placed.slice {
                Slice::Section {
                    level: start,
                    heading,
                    ..
                } if start <= level => Some(marker + 1 + heading),
                _ => None,
            })
            .map_or(0, |at| at.min(figure.written_at));
        // Nor before a figure written earlier: any in the column is.
        let at = at.max(self.after_figures());
        let top = self.height_to(at);
        let space = if at == 0 { 0.0 } else { figure.space };

        (top + space + figure.height <= self.bottom_with(0.0, 0)).then_some(at)
    }

    /// The place in the open column after the last figure in it.
    fn after_figures(&self) -> usize {
        self.placed
            .iter()
            .rposition(|placed| matches!(placed.slice, Slice::Float { .. }))
            .map_or(0, |last| last + 1)
    }

    /// How far down the column the slice at `at` would start.
    fn height_to(&self, at: usize) -> f32 {
        let mut y = self.top();
        let mut gap = 0.0;
        let mut is_empty = true;
        for placed in &self.placed[..at] {
            let (space, height, next_gap) = match &placed.slice {
                Slice::Content {
                    space_before,
                    height,
                    ..
                } => (*space_before, *height, 0.0),
                Slice::Float { space, height, .. } => (*space, *height, *space),
                _ => continue,
            };
            y += if is_empty { 0.0 } else { space.max(gap) } + height;
            gap = next_gap;
            is_empty = false;
        }

        y
    }

    /// Sets `figure` at `at` in the open column, and returns what followed
    /// it there, to be set again after it.
    fn insert(&mut self, at: usize, figure: Waiting) -> Vec<(Slice, f32)> {
        let after = self.reopen(at);
        self.place(
            Slice::Float {
                space: figure.space,
                height: figure.height,
                items: figure.items,
                spans: false,
            },
            0.0,
        );

        after
    }

    /// Ends the column where `figure` was written, leaving the rest of it
    /// empty, and opens the next with it.
    fn leave_gap(&mut self, figure: Waiting) -> Vec<(Slice, f32)> {
        let after = self.reopen(figure.written_at.max(self.after_figures()));
        self.next_column();
        self.place(
            Slice::Float {
                space: figure.space,
                height: figure.height,
                items: figure.items,
                spans: false,
            },
            0.0,
        );

        after
    }

    /// Takes everything from `at` out of the open column, which then ends
    /// where that slice began.
    fn reopen(&mut self, at: usize) -> Vec<(Slice, f32)> {
        let after: Vec<(Slice, f32)> = self
            .placed
            .drain(at..)
            .map(|placed| (placed.slice, placed.kept))
            .collect();
        let gap = self.placed.last().map_or(0.0, |placed| match placed.slice {
            Slice::Float { space, .. } => space,
            _ => 0.0,
        });
        self.y = self.height_to(self.placed.len());
        self.gap = gap;

        after
    }

    /// Closes the open column; it is drawn with the page.
    fn close_column(&mut self) {
        self.note_heads();
        let placed = std::mem::take(&mut self.placed);
        self.closed.push(placed);
        self.y = self.top();
        self.gap = 0.0;
    }

    /// Draws `placed` as column `column`: its slices from the top, its
    /// footnotes at its foot under their rule.
    fn draw_column(&mut self, column: usize, placed: Vec<Placed>) {
        #[allow(clippy::cast_precision_loss, reason = "a page has few columns")]
        let x = column as f32 * self.area.column_step;
        let rule = self.area.footnotes;
        let notes_top = self.area.bottom - notes_area(rule, &placed, 0.0, 0);
        let mut items = Vec::new();
        if notes_top < self.area.bottom {
            let y = notes_top + 0.5 * rule.gap;
            items.push(Item::Rule {
                from: (rule.left, y),
                to: (rule.left + rule.length, y),
                style: rule.rule,
            });
        }
        let mut note_y = notes_top + rule.gap;
        for note in notes_of(&placed) {
            let top = note_y;
            items.extend(note.items.iter().cloned().map(|item| item.moved(0.0, top)));
            note_y += note.height + rule.spacing;
        }
        let mut y = self.top();
        let mut gap = 0.0;
        let mut is_empty = true;
        // A heading's place is the top of the first slice that sets it.
        let mut marking = Vec::new();
        for placed in placed {
            let (space, height, slice_items, next_gap) = match placed.slice {
                Slice::Section {
                    written: Some(written),
                    ..
                }
                | Slice::Mark(written) => {
                    marking.push(written);
                    continue;
                }
                Slice::Content {
                    space_before,
                    height,
                    items,
                    ..
                } => (space_before, height, items, 0.0),
                Slice::Float {
                    space,
                    height,
                    items,
                    ..
                } => (space, height, items, space),
                _ => continue,
            };
            y += if is_empty { 0.0 } else { space.max(gap) };
            let top = y;
            self.current
                .marks
                .extend(marking.drain(..).map(|written| Mark { written, y: top }));
            items.extend(slice_items.into_iter().map(|item| item.moved(0.0, top)));
            y += height;
            gap = next_gap;
            is_empty = false;
        }
        self.current
            .items
            .extend(items.into_iter().map(|item| item.moved(x, 0.0)));
    }

    /// Notes the sections the open column begins for the page's heads.
    fn note_heads(&mut self) {
        let first_content = self
            .placed
            .iter()
            .position(|placed| !matches!(placed.slice, Slice::Section { .. } | Slice::Mark(_)));
        for (position, placed) in self.placed.iter().enumerate() {
            if let Slice::Section {
                level,
                heading,
                title,
                ..
            } = &placed.slice
            {
                let is_page_top = self.column == 0
                    && self.band == 0.0
                    && first_content.is_none_or(|first| position < first);
                match level {
                    1 => {
                        if self.heads.chapter.is_none() {
                            self.heads.chapter = Some(title.clone());
                            self.heads.opens_chapter = *heading > 0 && is_page_top;
                        }
                        self.carried.chapter = Some(title.clone());
                        self.carried.section = None;
                    }
                    2 => {
                        if self.heads.section.is_none() {
                            self.heads.section = Some(title.clone());
                        }
                        self.carried.section = Some(title.clone());
                    }
                    _ => {}
                }
            }
        }
    }

    /// Ends the current page, if anything is on it, evening out its
    /// columns first when `balance` is set: the page ends before its
    /// columns are full, at a break or the end of the document.
    fn finish_page(&mut self, balance: bool) {
        self.close_column();
        if balance {
            self.balance();
        }
        for (column, placed) in std::mem::take(&mut self.closed).into_iter().enumerate() {
            self.draw_column(column, placed);
        }
        let before = std::mem::replace(&mut self.page_start, self.carried.clone());
        let begun = std::mem::take(&mut self.heads);
        if !self.current.items.is_empty() {
            // A section begun on the page names it; otherwise the one in
            // force when the page began, unless a new chapter began here.
            let section = begun.section.or_else(|| {
                if begun.chapter.is_some() {
                    None
                } else {
                    before.section.clone()
                }
            });
            let heads = Heads {
                chapter: begun.chapter.or(before.chapter),
                section,
                opens_chapter: begun.opens_chapter,
            };
            self.pages
                .push((std::mem::take(&mut self.current), Some(heads)));
        }
        self.column = 0;
        self.band = 0.0;
        self.y = self.top();
        self.gap = 0.0;
    }

    /// Sets the page's slices again in its columns to the least height that
    /// holds them all, so its columns end level.
    fn balance(&mut self) {
        let columns = self.area.columns;
        let slices: Vec<(Slice, f32)> = self
            .closed
            .iter()
            .flatten()
            .map(|placed| (placed.slice.clone(), placed.kept))
            .collect();
        let top = self.top();
        let area = self.area;
        // The page's slices refilled with their foot at `bottom`, when they
        // fill no more columns than the page has.
        let fill = |bottom: f32| {
            let mut pager = Pager::new(Area {
                top,
                bottom,
                ..area
            });
            for (slice, kept) in slices.iter().cloned() {
                pager.take(slice, kept);
            }
            pager.close_column();
            let fits =
                pager.pages.is_empty() && pager.waiting.is_empty() && pager.closed.len() <= columns;

            fits.then_some(pager.closed)
        };
        if columns > 1 && self.waiting.is_empty() && fill(area.bottom).is_some() {
            let (mut low, mut high) = (top, area.bottom);
            for _ in 0..24 {
                let middle = f32::midpoint(low, high);
                if fill(middle).is_some() {
                    high = middle;
                } else {
                    low = middle;
                }
            }
            if let Some(closed) = fill(high) {
                self.closed = closed;
            }
        }
    }

    /// Ends the open column, and the page after its last, and opens the
    /// next with the floats waiting, as many as fit; the first always goes,
    /// so a float taller than the column still finds one.
    fn next_column(&mut self) {
        if self.column + 1 < self.area.columns {
            self.close_column();
            self.column += 1;
        } else {
            self.finish_page(false);
        }
        while let Some(figure) = self.waiting.front() {
            let goes = if figure.spans {
                self.at_page_top()
            } else {
                self.is_empty() || self.fits(figure.space, figure.height)
            };
            if !goes {
                break;
            }
            if let Some(figure) = self.waiting.pop_front() {
                if figure.spans {
                    self.place_band(figure.space, figure.height, figure.items);
                } else {
                    self.place(
                        Slice::Float {
                            space: figure.space,
                            height: figure.height,
                            items: figure.items,
                            spans: false,
                        },
                        0.0,
                    );
                }
            }
        }
        // Figures still waiting were written in a column now closed.
        for figure in &mut self.waiting {
            figure.written_at = 0;
        }
    }

    /// Sets every waiting float, in columns of their own after this one.
    fn send_waiting(&mut self) {
        while !self.waiting.is_empty() {
            self.next_column();
        }
    }
}

/// The footnotes the slices of a column carry.
fn notes_of(placed: &[Placed]) -> impl Iterator<Item = &Footnote> {
    placed.iter().flat_map(|placed| match &placed.slice {
        Slice::Content { footnotes, .. } => footnotes.as_slice(),
        _ => &[],
    })
}

/// The height the footnotes of `placed` take at the foot of their column,
/// with `count` more `notes` high, and the gap above them.
fn notes_area(rule: FootnoteRule, placed: &[Placed], notes: f32, count: usize) -> f32 {
    let held: f32 = notes_of(placed).map(|note| note.height).sum();
    let total = count + notes_of(placed).count();
    #[allow(clippy::cast_precision_loss, reason = "a column has few footnotes")]
    let between = total.saturating_sub(1) as f32 * rule.spacing;

    if total == 0 {
        0.0
    } else {
        rule.gap + held + notes + between
    }
}

/// For each slice, the height of the slices kept with it after it: the run
/// of content slices that each keep with the next, ending at the first that
/// does not. A float or a section's start does not break the run.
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
            Slice::Float { .. } | Slice::Section { .. } | Slice::Mark(_) => {}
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
            footnotes: Vec::new(),
        }
    }

    fn float(height: f32) -> Slice {
        Slice::Float {
            space: 2.0,
            height,
            items: vec![marker(height)],
            spans: false,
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
            footnotes: FootnoteRule {
                gap: 4.0,
                spacing: 1.0,
                left: 0.0,
                length: 10.0,
                rule: RuleStyle {
                    width: 0.5,
                    color: Color {
                        red: 0,
                        green: 0,
                        blue: 0,
                    },
                },
            },
            figures: FigurePlacement {
                reach: FloatReach::Parent,
                earlier: true,
            },
        }
    }

    /// Each page's slices, by height, top to bottom.
    fn heights(pages: &[(Page, Option<Heads>)]) -> Vec<Vec<f32>> {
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

        // The end of the document ends the figures' section, so they go
        // before their text, the small one after the one written before it.
        assert_eq!(heights(&pages), [vec![50.0, 10.0], vec![60.0, 20.0]]);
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

        // The break ends the section, so the figure goes before its text.
        assert_eq!(heights(&pages), [vec![50.0], vec![60.0], vec![20.0]]);
    }

    #[test]
    fn a_float_taller_than_the_page_still_gets_one() {
        let pages = paginate(
            vec![content(60.0, false), float(150.0), content(20.0, false)],
            area(100.0),
        );

        // It fits nowhere in its section, so it leaves a gap where written.
        assert_eq!(heights(&pages), [vec![60.0], vec![150.0], vec![20.0]]);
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

    fn section(level: usize) -> Slice {
        Slice::Section {
            level,
            heading: 1,
            title: String::new(),
            written: None,
        }
    }

    #[test]
    fn a_figure_waits_for_the_next_page_while_its_section_runs_on() {
        let pages = paginate(
            vec![
                section(2),
                content(10.0, true),
                content(50.0, false),
                float(50.0),
                content(30.0, false),
                content(30.0, false),
            ],
            area(100.0),
        );

        assert_eq!(heights(&pages), [vec![10.0, 50.0, 30.0], vec![50.0, 30.0]]);
    }

    #[test]
    fn a_figure_whose_section_ends_goes_after_its_heading() {
        let pages = paginate(
            vec![
                section(2),
                content(10.0, true),
                content(20.0, false),
                content(20.0, false),
                float(50.0),
                content(10.0, false),
                section(2),
                content(10.0, true),
                content(10.0, false),
            ],
            area(100.0),
        );

        // The figure goes between its heading and its text, which moves on.
        assert_eq!(
            heights(&pages),
            [vec![10.0, 50.0, 20.0], vec![20.0, 10.0, 10.0, 10.0]]
        );
    }

    #[test]
    fn a_figure_with_no_room_in_its_section_waits_in_the_one_above() {
        let pages = paginate(
            vec![
                section(2),
                content(10.0, false),
                content(60.0, false),
                section(3),
                content(10.0, true),
                content(10.0, false),
                float(50.0),
                section(3),
                content(10.0, true),
                content(30.0, false),
            ],
            area(100.0),
        );

        // Its subsection ends with no room after its heading, but its
        // section runs on, so it opens the next page there.
        assert_eq!(
            heights(&pages),
            [vec![10.0, 60.0, 10.0, 10.0], vec![50.0, 10.0, 30.0]]
        );
    }

    #[test]
    fn a_figure_with_no_room_anywhere_leaves_a_gap_where_written() {
        let pages = paginate(
            vec![
                section(1),
                content(10.0, true),
                section(2),
                content(10.0, true),
                content(60.0, false),
                float(95.0),
                content(10.0, false),
                section(1),
                content(10.0, false),
            ],
            area(100.0),
        );

        assert_eq!(
            heights(&pages),
            [vec![10.0, 10.0, 60.0], vec![95.0], vec![10.0, 10.0]]
        );
    }

    #[test]
    fn figures_set_earlier_keep_their_order() {
        let pages = paginate(
            vec![
                content(60.0, false),
                float(50.0),
                float(45.0),
                content(10.0, false),
            ],
            area(100.0),
        );

        assert_eq!(heights(&pages), [vec![50.0, 45.0], vec![60.0, 10.0]]);
    }

    /// A slice whose marker carries `id` as its left edge, so it can be
    /// followed through pagination.
    fn tagged(slice: Slice, id: usize) -> Slice {
        #[allow(clippy::cast_precision_loss, reason = "ids are small")]
        let tag = |items: Vec<Item>| {
            items
                .into_iter()
                .map(|item| item.moved(id as f32, 0.0))
                .collect()
        };
        match slice {
            Slice::Content {
                space_before,
                height,
                items,
                keep_with_next,
                footnotes,
            } => Slice::Content {
                space_before,
                height,
                items: tag(items),
                keep_with_next,
                footnotes,
            },
            Slice::Float {
                space,
                height,
                items,
                spans,
            } => Slice::Float {
                space,
                height,
                items: tag(items),
                spans,
            },
            other => other,
        }
    }

    #[test]
    fn figures_keep_their_order_and_no_slice_is_lost() {
        // A small linear congruential generator, so the cases repeat.
        let mut state: u64 = 0x2545_f491_4f6c_dd1d;
        let mut next = |bound: u64| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 33) % bound
        };

        for _ in 0..3000 {
            let mut slices = Vec::new();
            let mut figures = Vec::new();
            let mut contents = Vec::new();
            for id in 1..=(10 + next(39)) {
                #[allow(clippy::cast_possible_truncation, reason = "ids are small")]
                let id = id as usize;
                #[allow(clippy::cast_precision_loss, reason = "heights are small")]
                let slice = match next(10) {
                    0 => Slice::Section {
                        level: 1 + usize::try_from(next(3)).unwrap_or(0),
                        heading: 0,
                        title: String::new(),
                        written: None,
                    },
                    1 | 2 => {
                        figures.push(id);
                        let height = 5.0 + next(110) as f32;
                        if next(4) == 0 {
                            spanning(height)
                        } else {
                            float(height)
                        }
                    }
                    3 => Slice::PageBreak,
                    _ => {
                        contents.push(id);
                        content(2.0 + next(40) as f32, next(3) == 0)
                    }
                };
                slices.push(tagged(slice, id));
            }
            let columns = if next(2) == 0 {
                area(100.0)
            } else {
                two_columns()
            };
            let pages = paginate(slices, columns);
            #[allow(clippy::cast_possible_truncation, reason = "ids are small")]
            #[allow(clippy::cast_sign_loss, reason = "ids are positive")]
            let order: Vec<usize> = pages
                .iter()
                .flat_map(|(page, _)| &page.items)
                .filter_map(|item| match item {
                    // A second column adds 50 to the left edge; ids stay
                    // below 50.
                    Item::Fill { origin, .. } => Some(origin.0.round() as usize % 50),
                    _ => None,
                })
                .collect();
            let placed_figures: Vec<usize> = order
                .iter()
                .copied()
                .filter(|id| figures.contains(id))
                .collect();
            let mut placed_contents: Vec<usize> = order
                .iter()
                .copied()
                .filter(|id| contents.contains(id))
                .collect();
            placed_contents.sort_unstable();

            assert_eq!(placed_figures, figures);
            assert_eq!(placed_contents, contents);
        }
    }

    fn citing(height: f32, note: f32) -> Slice {
        Slice::Content {
            space_before: 1.0,
            height,
            items: vec![marker(height)],
            keep_with_next: false,
            footnotes: vec![Footnote {
                height: note,
                items: vec![marker(note)],
            }],
        }
    }

    /// Each page's markers as their top and height.
    fn tops(pages: &[(Page, Option<Heads>)]) -> Vec<Vec<(f32, f32)>> {
        pages
            .iter()
            .map(|(page, _)| {
                page.items
                    .iter()
                    .filter_map(|item| match item {
                        Item::Fill { origin, size, .. } => Some((origin.1, size.1)),
                        _ => None,
                    })
                    .collect()
            })
            .collect()
    }

    #[test]
    fn a_footnote_sits_at_the_foot_of_the_column_its_line_is_in() {
        let pages = paginate(vec![content(30.0, false), citing(10.0, 20.0)], area(100.0));
        let mut page = tops(&pages).remove(0);
        page.sort_by(|a, b| a.0.total_cmp(&b.0));

        // The note ends at the bottom, below its 4-point gap.
        assert_eq!(page, [(0.0, 30.0), (31.0, 10.0), (80.0, 20.0)]);
    }

    #[test]
    fn a_line_whose_footnote_does_not_fit_moves_on_with_it() {
        let pages = paginate(vec![content(60.0, false), citing(20.0, 20.0)], area(100.0));

        // 81 of text and 24 of note pass 100, so both open the next page.
        assert_eq!(heights(&pages), [vec![60.0], vec![20.0, 20.0]]);
    }

    #[test]
    fn text_stops_short_of_the_footnotes_its_column_holds() {
        let pages = paginate(
            vec![
                citing(10.0, 20.0),
                content(60.0, false),
                content(10.0, false),
            ],
            area(100.0),
        );

        // 10, 61, and the note's 24 leave too little for another 11. A
        // column draws its footnotes first.
        assert_eq!(heights(&pages), [vec![20.0, 10.0, 60.0], vec![10.0]]);
    }

    /// Each page's markers by their left edge.
    fn lefts(pages: &[(Page, Option<Heads>)]) -> Vec<Vec<f32>> {
        pages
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
            .collect()
    }

    #[test]
    fn the_last_page_of_two_columns_ends_them_level() {
        let two = Area {
            columns: 2,
            column_step: 50.0,
            ..area(100.0)
        };
        let slices = (0..4).map(|_| content(20.0, false)).collect();

        // Not four in the left column and none in the right.
        assert_eq!(lefts(&paginate(slices, two)), [vec![0.0, 0.0, 50.0, 50.0]]);
    }

    fn spanning(height: f32) -> Slice {
        Slice::Float {
            space: 2.0,
            height,
            items: vec![marker(height)],
            spans: true,
        }
    }

    fn two_columns() -> Area {
        Area {
            columns: 2,
            column_step: 50.0,
            ..area(100.0)
        }
    }

    #[test]
    fn a_spanning_figure_heads_the_page_and_the_columns_begin_below_it() {
        let pages = paginate(
            vec![spanning(30.0), content(40.0, false), content(40.0, false)],
            two_columns(),
        );
        let mut placed: Vec<(f32, f32)> = pages[0]
            .0
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Fill { origin, .. } => Some(*origin),
                _ => None,
            })
            .collect();
        placed.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));

        // The columns, evened out, each begin 32 down, below the figure.
        assert_eq!(placed, [(0.0, 0.0), (0.0, 32.0), (50.0, 32.0)]);
    }

    #[test]
    fn a_spanning_figure_written_below_the_top_waits_for_the_next_page() {
        let pages = paginate(
            vec![
                content(60.0, false),
                spanning(30.0),
                float(10.0),
                content(20.0, false),
            ],
            two_columns(),
        );

        // The figure after it waits behind it, so their order holds.
        assert_eq!(heights(&pages), [vec![60.0, 20.0], vec![30.0, 10.0]]);
    }

    fn limited(reach: FloatReach, earlier: bool) -> Area {
        Area {
            figures: FigurePlacement { reach, earlier },
            ..area(100.0)
        }
    }

    #[test]
    fn a_figure_set_here_leaves_a_gap_rather_than_move() {
        let slices = || vec![content(60.0, false), float(50.0), content(20.0, false)];

        // By default the end of the document ends its section, and it goes
        // before its text.
        assert_eq!(
            heights(&paginate(slices(), area(100.0))),
            [vec![50.0], vec![60.0, 20.0]]
        );
        assert_eq!(
            heights(&paginate(slices(), limited(FloatReach::Here, true))),
            [vec![60.0], vec![50.0, 20.0]]
        );
    }

    #[test]
    fn a_figure_kept_to_its_section_does_not_wait_in_the_one_above() {
        let slices = || {
            vec![
                section(2),
                content(10.0, false),
                content(50.0, false),
                section(3),
                content(10.0, true),
                content(5.0, false),
                float(50.0),
                content(10.0, false),
                section(3),
                content(10.0, true),
                content(10.0, false),
            ]
        };

        assert_eq!(
            heights(&paginate(slices(), area(100.0))),
            [vec![10.0, 50.0, 10.0, 5.0, 10.0], vec![50.0, 10.0, 10.0]]
        );
        assert_eq!(
            heights(&paginate(slices(), limited(FloatReach::Section, true))),
            [vec![10.0, 50.0, 10.0, 5.0], vec![50.0, 10.0, 10.0, 10.0]]
        );
    }

    #[test]
    fn a_figure_not_allowed_earlier_goes_later_or_leaves_a_gap() {
        let pages = paginate(
            vec![
                section(2),
                content(10.0, true),
                content(20.0, false),
                content(20.0, false),
                float(50.0),
                content(10.0, false),
                section(2),
                content(10.0, true),
                content(10.0, false),
            ],
            limited(FloatReach::Parent, false),
        );

        // Not after its heading on the first page, as it would go by
        // default, but at the top of the next.
        assert_eq!(heights(&pages)[1][0], 50.0);
    }
}
