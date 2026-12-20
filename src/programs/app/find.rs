//! Finding: the find bar over the note (⌘F), which marks every match and
//! steps the selection through them, and the vault search in the sidebar
//! (⌘⇧F), which lists the matches in every note, grouped by note, as the
//! earlier editor's search panel did. Positions are in points from the
//! window's top-left corner.

use std::ops::Range;
use std::path::{Path, PathBuf};

use beresta::document::layout::pages::Item;
use beresta::document::layout::units::Color;
use beresta::document::render::screen::PAPER;

use crate::search::{Hit, matches, search};
use crate::sidebar::{HEADER, WIDTH};
use crate::ui::{self, ACTIVE, BORDER, HOVER, LabelLook, MUTED, Ui};
use crate::vault::Vault;

/// Behind a match, as the earlier editor marked one.
pub const MARK: Color = Color {
    red: 0xfb,
    green: 0xe7,
    blue: 0xa1,
};

/// The find bar's size.
const BAR: (f32, f32) = (320.0, 30.0);

/// The space between the find bar and the desk's top and right edges.
const BAR_INSET: f32 = 10.0;

/// The search field's height and its space from the panel's edges.
const FIELD: f32 = 28.0;
const FIELD_INSET: f32 = 8.0;

/// The heights of the summary line, a note's row, and a hit's row.
const SUMMARY: f32 = 20.0;
const NOTE_ROW: f32 = 26.0;
const HIT_ROW: f32 = 22.0;

/// The characters of a hit's context kept before the match, so the match
/// shows in a narrow sidebar.
const BEFORE_SHOWN: usize = 24;

/// The find bar over the note.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FindBar {
    /// What is sought.
    pub query: String,
}

impl FindBar {
    /// The matches in `text`.
    #[must_use]
    pub fn matches(&self, text: &str) -> Vec<Range<usize>> {
        matches(text, &self.query)
    }

    /// The match to select going `forward` from the selection `from..to`:
    /// the first that begins after the selection's start going forward, or
    /// the last that begins before it going back, wrapping at the ends.
    /// The same match again when typing has only lengthened it, since it
    /// begins where the selection does.
    #[must_use]
    pub fn next(
        &self,
        text: &str,
        (from, to): (usize, usize),
        forward: bool,
        is_typing: bool,
    ) -> Option<Range<usize>> {
        let found = self.matches(text);
        let chosen = if forward {
            found
                .iter()
                .find(|range| {
                    if is_typing {
                        range.start >= from
                    } else {
                        range.start > from || (range.start == from && range.end != to)
                    }
                })
                .or_else(|| found.first())
        } else {
            found
                .iter()
                .rev()
                .find(|range| range.start < from)
                .or_else(|| found.last())
        };

        chosen.cloned()
    }

    /// Where the bar is, on a desk whose right edge and top are given.
    #[must_use]
    pub fn origin(desk_right: f32, desk_top: f32) -> (f32, f32) {
        (desk_right - BAR_INSET - BAR.0, desk_top + BAR_INSET)
    }

    /// Whether `point` is on the bar at `origin`.
    #[must_use]
    pub fn contains(origin: (f32, f32), (x, y): (f32, f32)) -> bool {
        x >= origin.0 && x < origin.0 + BAR.0 && y >= origin.1 && y < origin.1 + BAR.1
    }

    /// What is drawn at `origin`: the query, or a word for it while empty,
    /// a caret while `is_focused`, and which match is selected of how
    /// many; `place` is the selected match's place counted from one.
    pub fn items(
        &self,
        ui: &mut Ui,
        origin: (f32, f32),
        (place, count): (Option<usize>, usize),
        is_focused: bool,
    ) -> Vec<Item> {
        let (left, top) = origin;
        let look = LabelLook::PLAIN;
        let muted = look.in_color(MUTED);
        let baseline = ui::baseline_in(top, BAR.1, look);
        let mut items = vec![
            ui::fill((left - 1.0, top - 1.0), (BAR.0 + 2.0, BAR.1 + 2.0), BORDER),
            ui::fill(origin, BAR, PAPER),
        ];
        let tally = match (place, count) {
            (_, 0) if !self.query.is_empty() => "No matches".to_owned(),
            (_, 0) => String::new(),
            (Some(place), count) => format!("{place} of {count}"),
            (None, count) => format!("{count} found"),
        };
        let tally_width = ui.width(&tally, muted);
        items.extend(ui.label(
            &tally,
            muted,
            (left + BAR.0 - 10.0 - tally_width, baseline),
            tally_width + 1.0,
        ));
        let room = BAR.0 - 30.0 - tally_width;
        if self.query.is_empty() {
            items.extend(ui.label("Find in note", muted, (left + 10.0, baseline), room));
        } else {
            items.extend(ui.label(&self.query, look, (left + 10.0, baseline), room));
        }
        if is_focused {
            let typed = ui.width(&self.query, look).min(room);
            items.push(ui::fill(
                (left + 10.0 + typed + 1.0, top + 7.0),
                (1.5, BAR.1 - 14.0),
                crate::note::CARET,
            ));
        }

        items
    }
}

/// A row of the vault search's results.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultRow {
    /// A note's name, over its hits.
    Note(usize),
    /// A hit, by its place among the hits.
    Hit(usize),
}

/// The vault search, shown in the sidebar in place of the file tree.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SearchPanel {
    /// What is sought.
    pub query: String,
    /// What was found.
    pub hits: Vec<Hit>,
    /// The hit chosen by the arrow keys, which Enter opens.
    pub selected: usize,
    /// How far down the results are scrolled.
    pub scroll: f32,
    /// The row the pointer is over.
    pub hovered: Option<ResultRow>,
}

impl SearchPanel {
    /// Searches `vault` again for the query.
    pub fn run(&mut self, vault: &Vault) {
        self.hits = search(vault, &self.query);
        self.selected = 0;
        self.scroll = 0.0;
    }

    /// Moves the chosen hit by `step`, kept within the hits.
    pub fn step(&mut self, step: isize) {
        let last = self.hits.len().saturating_sub(1);
        self.selected = self.selected.saturating_add_signed(step).min(last);
    }

    /// The chosen hit.
    #[must_use]
    pub fn chosen(&self) -> Option<&Hit> {
        self.hits.get(self.selected)
    }

    /// The rows of results: each note's name, then its hits.
    #[must_use]
    pub fn rows(&self) -> Vec<ResultRow> {
        let mut rows = Vec::new();
        let mut last: Option<&Path> = None;
        for (n, hit) in self.hits.iter().enumerate() {
            if last != Some(hit.path.as_path()) {
                rows.push(ResultRow::Note(n));
                last = Some(&hit.path);
            }
            rows.push(ResultRow::Hit(n));
        }

        rows
    }

    /// The number of notes with hits.
    fn note_count(&self) -> usize {
        self.rows()
            .iter()
            .filter(|row| matches!(row, ResultRow::Note(_)))
            .count()
    }

    /// Where the results begin, before scrolling.
    #[must_use]
    pub fn results_top() -> f32 {
        HEADER + 2.0 * FIELD_INSET + FIELD + SUMMARY
    }

    /// The row at height `y` of the window, with its top.
    #[must_use]
    pub fn row_at(&self, y: f32) -> Option<ResultRow> {
        let mut top = Self::results_top() - self.scroll;
        let mut found = None;
        for row in self.rows() {
            let height = row_height(row);
            if found.is_none() && y >= top && y < top + height && y >= Self::results_top() {
                found = Some(row);
            }
            top += height;
        }

        found
    }

    /// The hit at height `y` of the window: a hit's row, or the first hit
    /// under a note's name.
    #[must_use]
    pub fn hit_at(&self, y: f32) -> Option<&Hit> {
        self.row_at(y).and_then(|row| match row {
            ResultRow::Note(n) | ResultRow::Hit(n) => self.hits.get(n),
        })
    }

    /// Scrolls the results by `amount` in a window `height` tall.
    pub fn scroll_by(&mut self, amount: f32, height: f32) {
        let total: f32 = self.rows().into_iter().map(row_height).sum();
        let most = (Self::results_top() + total - height).max(0.0);
        self.scroll = (self.scroll + amount).clamp(0.0, most);
    }

    /// What is drawn below the sidebar's header, in a window `height`
    /// tall, with the caret in the field while `is_focused`; note names
    /// are shown relative to `root`.
    pub fn items(&self, ui: &mut Ui, root: &Path, height: f32, is_focused: bool) -> Vec<Item> {
        let mut items = Vec::new();
        let field_top = HEADER + FIELD_INSET;
        let field_width = WIDTH - 1.0 - 2.0 * FIELD_INSET;
        let look = LabelLook::PLAIN;
        let small = LabelLook {
            size: 11.0,
            ..look.in_color(MUTED)
        };
        let mut top = Self::results_top() - self.scroll;
        for row in self.rows() {
            let row_top = top;
            top += row_height(row);
            if row_top + row_height(row) > Self::results_top() && row_top < height {
                items.extend(self.row_items(ui, row, row_top, root));
            }
        }
        // The field and the summary are drawn over results scrolled under
        // them.
        items.push(ui::fill(
            (0.0, HEADER),
            (WIDTH - 1.0, Self::results_top() - HEADER),
            ui::CHROME,
        ));
        items.push(ui::fill(
            (FIELD_INSET - 1.0, field_top - 1.0),
            (field_width + 2.0, FIELD + 2.0),
            BORDER,
        ));
        items.push(ui::fill(
            (FIELD_INSET, field_top),
            (field_width, FIELD),
            PAPER,
        ));
        let baseline = ui::baseline_in(field_top, FIELD, look);
        let field_room = field_width - 16.0;
        if self.query.is_empty() {
            items.extend(ui.label(
                "Search vault…",
                look.in_color(MUTED),
                (FIELD_INSET + 8.0, baseline),
                field_room,
            ));
        } else {
            items.extend(ui.label(&self.query, look, (FIELD_INSET + 8.0, baseline), field_room));
        }
        if is_focused {
            let typed = ui.width(&self.query, look).min(field_room);
            items.push(ui::fill(
                (FIELD_INSET + 8.0 + typed + 1.0, field_top + 6.0),
                (1.5, FIELD - 12.0),
                crate::note::CARET,
            ));
        }
        let summary = match (self.hits.len(), self.query.trim().is_empty()) {
            (0, true) => String::new(),
            (0, false) => "No matches".to_owned(),
            (count, _) => format!("{count} matches in {} notes", self.note_count()),
        };
        items.extend(ui.label(
            &summary,
            small,
            (
                FIELD_INSET + 4.0,
                ui::baseline_in(field_top + FIELD + FIELD_INSET, SUMMARY, small),
            ),
            field_room,
        ));

        items
    }

    fn row_items(&self, ui: &mut Ui, row: ResultRow, top: f32, root: &Path) -> Vec<Item> {
        let left = 2.0 * FIELD_INSET;
        let row_room = WIDTH - 1.0 - left - FIELD_INSET;
        let mut items = Vec::new();
        match row {
            ResultRow::Note(n) => {
                let look = LabelLook::PLAIN.at_weight(600);
                let path = self
                    .hits
                    .get(n)
                    .map_or_else(PathBuf::new, |hit| hit.path.clone());
                let shown = path.strip_prefix(root).unwrap_or(&path).with_extension("");
                let baseline = ui::baseline_in(top + 4.0, NOTE_ROW - 4.0, look);
                items.extend(ui.label(
                    &shown.display().to_string(),
                    look,
                    (left, baseline),
                    row_room,
                ));
            }
            ResultRow::Hit(n) => {
                let look = LabelLook {
                    size: 12.0,
                    ..LabelLook::PLAIN.in_color(ui::color(0x5b, 0x59, 0x53))
                };
                if n == self.selected {
                    items.push(ui::fill(
                        (FIELD_INSET, top),
                        (row_room + left - FIELD_INSET, HIT_ROW),
                        ACTIVE,
                    ));
                } else if self.hovered == Some(row) {
                    items.push(ui::fill(
                        (FIELD_INSET, top),
                        (row_room + left - FIELD_INSET, HIT_ROW),
                        HOVER,
                    ));
                }
                if let Some(hit) = self.hits.get(n) {
                    let baseline = ui::baseline_in(top, HIT_ROW, look);
                    let kept = hit.before.chars().count().saturating_sub(BEFORE_SHOWN);
                    let before = if kept > 0 {
                        format!("…{}", hit.before.chars().skip(kept).collect::<String>())
                    } else {
                        hit.before.clone()
                    };
                    let mut x = left + 6.0;
                    let end = left + row_room;
                    let before_width = ui.width(&before, look).min(end - x);
                    items.extend(ui.label(&before, look, (x, baseline), end - x));
                    x += before_width;
                    let matched_width = ui.width(&hit.matched, look).min((end - x).max(0.0));
                    items.push(ui::fill(
                        (x, top + 3.0),
                        (matched_width, HIT_ROW - 6.0),
                        MARK,
                    ));
                    items.extend(ui.label(&hit.matched, look, (x, baseline), (end - x).max(0.0)));
                    x += matched_width;
                    items.extend(ui.label(&hit.after, look, (x, baseline), (end - x).max(0.0)));
                }
            }
        }

        items
    }
}

fn row_height(row: ResultRow) -> f32 {
    match row {
        ResultRow::Note(_) => NOTE_ROW,
        ResultRow::Hit(_) => HIT_ROW,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::tests::vault_of;

    #[test]
    fn the_find_bar_steps_through_the_matches_and_wraps() {
        let bar = FindBar {
            query: "ab".to_owned(),
        };
        let text = "ab ab ab";
        assert_eq!(bar.next(text, (0, 0), true, false), Some(0..2));
        assert_eq!(bar.next(text, (0, 2), true, false), Some(3..5));
        assert_eq!(bar.next(text, (6, 8), true, false), Some(0..2));
        assert_eq!(bar.next(text, (3, 5), false, false), Some(0..2));
        assert_eq!(bar.next(text, (0, 2), false, false), Some(6..8));
        // Typing a longer query keeps the match it began.
        assert_eq!(bar.next(text, (3, 4), true, true), Some(3..5));
        assert_eq!(FindBar::default().next(text, (0, 0), true, false), None);
    }

    #[test]
    fn the_results_group_hits_under_their_notes_and_a_row_is_found_by_height() {
        let root = vault_of(&["One.md", "Two.md"]);
        std::fs::write(root.path().join("One.md"), "gauge\ngauge\n").expect("written");
        std::fs::write(root.path().join("Two.md"), "a gauge").expect("written");
        let vault = Vault::read(root.path());
        let mut panel = SearchPanel {
            query: "gauge".to_owned(),
            ..SearchPanel::default()
        };
        panel.run(&vault);
        assert_eq!(
            panel.rows(),
            [
                ResultRow::Note(0),
                ResultRow::Hit(0),
                ResultRow::Hit(1),
                ResultRow::Note(2),
                ResultRow::Hit(2)
            ]
        );
        let top = SearchPanel::results_top();
        assert_eq!(panel.row_at(top + 1.0), Some(ResultRow::Note(0)));
        assert_eq!(
            panel.row_at(top + NOTE_ROW + HIT_ROW + 1.0),
            Some(ResultRow::Hit(1))
        );
        assert_eq!(panel.row_at(top - 1.0), None);
        assert_eq!(
            panel
                .hit_at(top + 2.0 * NOTE_ROW + 2.0 * HIT_ROW + 1.0)
                .map(|hit| hit.range.clone()),
            Some(2..7)
        );
        panel.step(5);
        assert_eq!(panel.selected, 2);
        panel.step(-9);
        assert_eq!(panel.selected, 0);
    }
}
