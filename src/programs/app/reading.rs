//! The reader: a whole project as one continuous, read-only document, its
//! notes in document order and numbered through, each laid out as the
//! editor lays it out with no cursor in it, so a block sits in the reader
//! where it sits in the editor.

use std::path::{Path, PathBuf};

use beresta::document::layout::pages::Item;
use beresta::editor::view::NoteView;

/// The space between one note and the next, in ems of the body text.
const NOTE_GAP_EMS: f32 = 3.0;

/// A note in the reader.
pub struct ReadNote {
    /// Its file.
    pub path: PathBuf,
    /// Where its top is in the reader's column.
    pub top: f32,
    /// It, laid out.
    pub view: NoteView,
}

/// The project as one document, and where the reader's window is in it.
pub struct Reading {
    /// The document's title.
    pub title: String,
    /// The notes, in document order.
    pub notes: Vec<ReadNote>,
    /// How far down the column the window's top is, in the column's
    /// points.
    pub scroll: f64,
}

impl Reading {
    /// The notes `views`, each with its file, stacked in order with a gap of
    /// a few lines of body text `size` between them, under `title`.
    #[must_use]
    pub fn new(title: String, views: Vec<(PathBuf, NoteView)>, size: f32) -> Self {
        let mut top = 0.0;
        let notes = views
            .into_iter()
            .map(|(path, view)| {
                let note = ReadNote { path, top, view };
                top += note.view.height + NOTE_GAP_EMS * size;
                note
            })
            .collect();

        Self {
            title,
            notes,
            scroll: 0.0,
        }
    }

    /// How tall the column of notes is.
    #[must_use]
    pub fn height(&self) -> f32 {
        self.notes
            .last()
            .map_or(0.0, |note| note.top + note.view.height)
    }

    /// The note at height `y` of the column: the last to begin at or above
    /// it.
    #[must_use]
    pub fn note_at(&self, y: f32) -> Option<&ReadNote> {
        self.notes
            .iter()
            .rev()
            .find(|note| note.top <= y)
            .or_else(|| self.notes.first())
    }

    /// Where the note at `path` begins in the column.
    #[must_use]
    pub fn top_of(&self, path: &Path) -> Option<f32> {
        self.notes
            .iter()
            .find(|note| note.path == path)
            .map(|note| note.top)
    }

    /// The source position at `(x, y)` of the column, and its note's file.
    #[must_use]
    pub fn point_at(&self, (x, y): (f32, f32)) -> Option<(PathBuf, usize)> {
        self.note_at(y)
            .map(|note| (note.path.clone(), note.view.hit(x, y - note.top)))
    }

    /// Scrolls by `amount` of the column's points, in a window `height` of
    /// them tall that may run a share of itself past the end.
    pub fn scroll_by(&mut self, amount: f64, height: f64) {
        let most = (f64::from(self.height()) - 0.5 * height).max(0.0);
        self.scroll = (self.scroll + amount).clamp(0.0, most);
    }

    /// What is drawn of the notes that reach into the column from `from`
    /// to `to`, placed in the column.
    #[must_use]
    pub fn items(&self, from: f32, to: f32) -> Vec<Item> {
        self.notes
            .iter()
            .filter(|note| note.top < to && note.top + note.view.height > from)
            .flat_map(|note| {
                note.view
                    .items
                    .iter()
                    .map(|item| item.clone().moved(0.0, note.top))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(height: f32) -> NoteView {
        NoteView {
            items: vec![Item::Fill {
                origin: (0.0, 0.0),
                size: (10.0, height),
                color: beresta::document::layout::units::Color {
                    red: 0,
                    green: 0,
                    blue: 0,
                },
            }],
            lines: Vec::new(),
            width: 100.0,
            height,
        }
    }

    #[test]
    fn notes_are_stacked_in_order_and_found_by_height() {
        let reading = Reading::new(
            "Book".to_owned(),
            vec![
                (PathBuf::from("1.md"), view(100.0)),
                (PathBuf::from("2.md"), view(50.0)),
            ],
            10.0,
        );
        let gap = NOTE_GAP_EMS * 10.0;
        assert_eq!(reading.top_of(Path::new("2.md")), Some(100.0 + gap));
        assert!((reading.height() - (150.0 + gap)).abs() < 0.01);
        let at = |y: f32| reading.note_at(y).map(|note| note.path.clone());
        assert_eq!(at(-5.0), Some(PathBuf::from("1.md")));
        assert_eq!(
            at(110.0),
            Some(PathBuf::from("1.md")),
            "the gap after a note"
        );
        assert_eq!(at(100.0 + gap + 1.0), Some(PathBuf::from("2.md")));
        assert_eq!(
            reading.items(0.0, 50.0).len(),
            1,
            "only what reaches the window"
        );
        assert_eq!(reading.items(0.0, 1000.0).len(), 2);
        let second = &reading.items(120.0, 1000.0)[0];
        assert!(
            matches!(second, Item::Fill { origin, .. } if (origin.1 - 100.0 - gap).abs() < 0.01)
        );
    }

    #[test]
    fn the_reader_scrolls_within_its_notes() {
        let mut reading = Reading::new(
            String::new(),
            vec![(PathBuf::from("1.md"), view(1000.0))],
            10.0,
        );
        reading.scroll_by(-50.0, 400.0);
        assert!(reading.scroll.abs() < 0.01);
        reading.scroll_by(5000.0, 400.0);
        assert!((reading.scroll - 800.0).abs() < 0.01, "{}", reading.scroll);
    }
}
