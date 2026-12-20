//! Quick open (⌘O or ⌘P): a field above the desk that finds a note by
//! letters of its name and folder, in order but not together.

use std::path::{Path, PathBuf};

use beresta::document::layout::pages::Item;
use beresta::document::render::screen::PAPER;

use crate::ui::{self, ACTIVE, BORDER, LabelLook, MUTED, Ui};
use crate::vault::Vault;

/// The panel's width, at most.
pub const WIDTH: f32 = 620.0;
/// The height of the field.
pub const FIELD: f32 = 46.0;
/// The height of a row.
pub const ROW: f32 = 30.0;
/// How many candidates are shown at most.
const SHOWN: usize = 50;
/// The space around the rows.
const PAD: f32 = 6.0;

/// A note that can be chosen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    /// Where it is.
    pub path: PathBuf,
    /// Its name without `.md`.
    pub label: String,
    /// The folder it is in, within the vault.
    pub detail: String,
}

/// How well `query` matches `text`: none unless every character of the
/// query is found in order; more for characters found together and found
/// soon.
#[must_use]
pub fn fuzzy_score(query: &str, text: &str) -> Option<f32> {
    let text: Vec<char> = text.to_lowercase().chars().collect();
    let mut score = 0.0;
    let mut position = 0;
    let mut consecutive = 0.0;
    let mut is_found = true;
    for character in query.to_lowercase().chars() {
        let found = text
            .iter()
            .skip(position)
            .position(|other| *other == character)
            .map(|offset| position + offset);
        match found {
            Some(found) => {
                consecutive = if found == position {
                    consecutive + 1.0
                } else {
                    0.0
                };
                #[allow(clippy::cast_precision_loss, reason = "a gap is at most ten")]
                let gap = (found - position).min(10) as f32;
                score += 1.0 + 2.0 * consecutive - 0.1 * gap;
                position = found + 1;
            }
            None => is_found = false,
        }
    }

    is_found.then_some(score)
}

/// Where a point falls on the panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    /// The candidate in this place.
    Row(usize),
    /// The panel, but no candidate.
    Panel,
    /// Outside the panel.
    Outside,
}

/// The quick open panel, open.
#[derive(Clone, Debug, PartialEq)]
pub struct QuickOpen {
    candidates: Vec<Candidate>,
    /// What has been typed.
    pub query: String,
    /// The candidates matching it, best first, by their place.
    filtered: Vec<usize>,
    /// The one Enter opens, by its place among the filtered.
    pub selected: usize,
}

impl QuickOpen {
    /// The panel over the notes of `vault`, with nothing typed.
    #[must_use]
    pub fn new(vault: &Vault) -> Self {
        let candidates = vault
            .notes()
            .into_iter()
            .map(|note| Candidate {
                path: note.path.clone(),
                label: note.shown_name().to_owned(),
                detail: folder_within(&vault.root, &note.path),
            })
            .collect();
        let mut quick_open = Self {
            candidates,
            query: String::new(),
            filtered: Vec::new(),
            selected: 0,
        };
        quick_open.filter();

        quick_open
    }

    fn filter(&mut self) {
        let query = self.query.trim();
        let mut scored: Vec<(usize, f32)> = self
            .candidates
            .iter()
            .enumerate()
            .filter_map(|(n, candidate)| {
                let whole = format!("{}/{}", candidate.detail, candidate.label);
                // A name that does not match on its own counts against the
                // candidate, as in the earlier editor.
                let label = fuzzy_score(query, &candidate.label).unwrap_or(-1.0);
                let score = fuzzy_score(query, &whole)
                    .map(|whole| whole + label)
                    .filter(|score| query.is_empty() || *score >= 0.0);
                score.map(|score| (n, score))
            })
            .collect();
        // A stable sort keeps the tree's order among equal scores.
        scored.sort_by(|a, b| b.1.total_cmp(&a.1));
        self.filtered = scored.into_iter().take(SHOWN).map(|(n, _)| n).collect();
        self.selected = 0;
    }

    /// The candidates shown, best first.
    #[must_use]
    pub fn shown(&self) -> Vec<&Candidate> {
        self.filtered.iter().map(|n| &self.candidates[*n]).collect()
    }

    /// Types `text` into the field.
    pub fn type_text(&mut self, text: &str) {
        self.query.push_str(text);
        self.filter();
    }

    /// Takes back the last character typed.
    pub fn backspace(&mut self) {
        self.query.pop();
        self.filter();
    }

    /// Moves the choice down by `step`, or up when it is negative.
    pub fn step(&mut self, step: isize) {
        let last = self.filtered.len().saturating_sub(1);
        self.selected = self.selected.saturating_add_signed(step).min(last);
    }

    /// The note in place `n` among those shown.
    #[must_use]
    pub fn choice(&self, n: usize) -> Option<PathBuf> {
        self.filtered
            .get(n)
            .map(|index| self.candidates[*index].path.clone())
    }

    /// The panel's top-left corner and width, in a window `size` big.
    #[must_use]
    pub fn frame(size: (f32, f32)) -> (f32, f32, f32) {
        let width = WIDTH.min(0.9 * size.0);

        (0.5 * (size.0 - width), 0.12 * size.1, width)
    }

    /// How many rows fit in a window `size` big.
    #[must_use]
    pub fn rows_fitting(&self, size: (f32, f32)) -> usize {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a window holds a few dozen rows"
        )]
        let fitting = ((0.6 * size.1 - FIELD - 2.0 * PAD) / ROW).max(1.0) as usize;

        fitting.min(self.filtered.len())
    }

    /// The first row shown, so the chosen one is in view.
    fn first_shown(&self, size: (f32, f32)) -> usize {
        let fitting = self.rows_fitting(size).max(1);

        (self.selected + 1).saturating_sub(fitting)
    }

    /// Where `point` falls, in a window `size` big.
    #[must_use]
    pub fn hit(&self, point: (f32, f32), size: (f32, f32)) -> Hit {
        let (left, top, width) = Self::frame(size);
        #[allow(clippy::cast_precision_loss, reason = "rows are few")]
        let height = FIELD + 2.0 * PAD + self.rows_fitting(size) as f32 * ROW;
        let inside =
            point.0 >= left && point.0 <= left + width && point.1 >= top && point.1 <= top + height;
        let below_field = point.1 - (top + FIELD + PAD);
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a row's place is small and not negative here"
        )]
        let row = (below_field >= 0.0)
            .then(|| (below_field / ROW).floor() as usize)
            .filter(|row| *row < self.rows_fitting(size))
            .map(|row| row + self.first_shown(size));

        match (inside, row) {
            (true, Some(row)) => Hit::Row(row),
            (true, None) => Hit::Panel,
            (false, _) => Hit::Outside,
        }
    }

    /// What is drawn, in a window `size` big.
    pub fn items(&self, ui: &mut Ui, size: (f32, f32)) -> Vec<Item> {
        let (left, top, width) = Self::frame(size);
        let fitting = self.rows_fitting(size);
        #[allow(clippy::cast_precision_loss, reason = "rows are few")]
        let height = FIELD + 2.0 * PAD + fitting as f32 * ROW;
        let mut items = vec![
            ui::fill((left - 1.0, top - 1.0), (width + 2.0, height + 2.0), BORDER),
            ui::fill((left, top), (width, height), PAPER),
            ui::fill((left, top + FIELD - 1.0), (width, 1.0), BORDER),
        ];
        let field = LabelLook {
            size: 16.0,
            ..LabelLook::PLAIN
        };
        let baseline = ui::baseline_in(top, FIELD, field);
        if self.query.is_empty() {
            items.extend(ui.label(
                "Open note…",
                field.in_color(MUTED),
                (left + 16.0, baseline),
                width - 32.0,
            ));
        } else {
            items.extend(ui.label(&self.query, field, (left + 16.0, baseline), width - 32.0));
        }
        let typed = ui.width(&self.query, field);
        items.push(ui::fill(
            (left + 16.0 + typed + 1.0, top + 13.0),
            (1.5, FIELD - 26.0),
            crate::note::CARET,
        ));
        let first = self.first_shown(size);
        let detail_look = LabelLook {
            size: 11.0,
            ..LabelLook::PLAIN.in_color(MUTED)
        };
        for (n, candidate) in self
            .shown()
            .into_iter()
            .enumerate()
            .skip(first)
            .take(fitting)
        {
            #[allow(clippy::cast_precision_loss, reason = "rows are few")]
            let row_top = top + FIELD + PAD + (n - first) as f32 * ROW;
            if n == self.selected {
                items.push(ui::fill(
                    (left + PAD, row_top),
                    (width - 2.0 * PAD, ROW),
                    ACTIVE,
                ));
            }
            let row_baseline = ui::baseline_in(row_top, ROW, LabelLook::PLAIN);
            let label_width = ui
                .width(&candidate.label, LabelLook::PLAIN)
                .min(0.6 * width);
            items.extend(ui.label(
                &candidate.label,
                LabelLook::PLAIN,
                (left + 16.0, row_baseline),
                0.6 * width,
            ));
            let detail_left = left + 16.0 + label_width + 10.0;
            items.extend(ui.label(
                &candidate.detail,
                detail_look,
                (detail_left, row_baseline),
                (left + width - 16.0 - detail_left).max(0.0),
            ));
        }

        items
    }
}

/// The folder `path` is in, within `root`, as the panel shows it.
fn folder_within(root: &Path, path: &Path) -> String {
    let folder = path.parent().unwrap_or(path);

    folder
        .strip_prefix(root)
        .unwrap_or(folder)
        .display()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::tests::vault_of;

    #[test]
    fn letters_in_order_match_and_together_score_higher() {
        assert!(fuzzy_score("gf", "The Gauge Field").is_some());
        assert!(fuzzy_score("fg", "Gauge").is_none());
        let together = fuzzy_score("gauge", "Gauge Field").expect("a match");
        let apart = fuzzy_score("gauge", "G a u g e").expect("a match");
        assert!(together > apart);
        assert_eq!(fuzzy_score("", "anything"), Some(0.0));
    }

    fn labels(quick_open: &QuickOpen) -> Vec<&str> {
        quick_open
            .shown()
            .iter()
            .map(|candidate| candidate.label.as_str())
            .collect()
    }

    #[test]
    fn typing_narrows_to_the_best_and_backspace_widens_again() {
        let root = vault_of(&[
            "Book/1. Fibers.md",
            "Book/2. The Gauge Field.md",
            "Notes/Fields.md",
        ]);
        let vault = Vault::read(root.path());
        let mut quick_open = QuickOpen::new(&vault);
        assert_eq!(labels(&quick_open).len(), 3);
        quick_open.type_text("gauge");
        assert_eq!(labels(&quick_open), ["2. The Gauge Field"]);
        assert_eq!(quick_open.shown()[0].detail, "Book");
        for _ in 0..4 {
            quick_open.backspace();
        }
        assert_eq!(quick_open.query, "g");
        assert_eq!(labels(&quick_open), ["2. The Gauge Field"]);
        quick_open.backspace();
        assert_eq!(labels(&quick_open).len(), 3);
    }

    #[test]
    fn a_weak_match_in_the_folder_alone_is_left_out() {
        let root = vault_of(&["aaaaaaaaaaq/Note.md", "Quiz.md"]);
        let vault = Vault::read(root.path());
        let mut quick_open = QuickOpen::new(&vault);
        quick_open.type_text("q");
        assert_eq!(labels(&quick_open), ["Quiz"]);
    }

    #[test]
    fn the_choice_moves_within_the_list_and_names_its_note() {
        let root = vault_of(&["A.md", "B.md", "C.md"]);
        let vault = Vault::read(root.path());
        let mut quick_open = QuickOpen::new(&vault);
        quick_open.step(-1);
        assert_eq!(quick_open.selected, 0);
        quick_open.step(1);
        quick_open.step(5);
        assert_eq!(quick_open.selected, 2);
        assert_eq!(quick_open.choice(2), Some(root.path().join("C.md")));
        assert_eq!(quick_open.choice(3), None);
    }

    #[test]
    fn a_click_finds_its_row_or_falls_outside() {
        let root = vault_of(&["A.md", "B.md"]);
        let vault = Vault::read(root.path());
        let quick_open = QuickOpen::new(&vault);
        let size = (1200.0, 800.0);
        let (left, top, _) = QuickOpen::frame(size);
        let second = (left + 30.0, top + FIELD + PAD + 1.5 * ROW);
        assert_eq!(quick_open.hit(second, size), Hit::Row(1));
        assert_eq!(quick_open.hit((left + 30.0, top + 10.0), size), Hit::Panel);
        assert_eq!(quick_open.hit((5.0, 5.0), size), Hit::Outside);
    }
}
