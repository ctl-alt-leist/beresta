//! What layout has set before, kept to set again at once: formulas and paragraphs, from the
//! fonts of a [`FontBook`]. A keystroke changes one paragraph and one formula at most, so
//! the rest of a note is found here rather than set again. Kept apart from the book, which
//! knows fonts alone, and set again whenever the book's shaping changes.

use std::collections::HashMap;

use crate::document::layout::fonts::{FontBook, FontId, Quick};
use crate::document::layout::style::{Align, FontChoice};
use crate::document::layout::text::{Piece, SetLine};
use crate::document::math::layout::MathBox;

/// What layout has set, by what it was set from.
#[derive(Default)]
pub struct Kept {
    // Typesetting math is the slowest part of laying a note out, and a
    // keystroke changes one formula at most, so each is set once.
    typeset: HashMap<MathKey, (MathBox, Vec<String>), Quick>,
    // Breaking a paragraph into lines is the next slowest, and a keystroke
    // changes one paragraph, so each is set once, found by a fingerprint of
    // what it was set from and confirmed by comparing that whole.
    paragraphs: HashMap<u64, Vec<SetParagraph>, Quick>,
    paragraph_count: usize,
    // The edition of the book's shaping what is kept was set in.
    edition: u64,
}

/// A paragraph as it was set: what it was set from, and its lines.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SetParagraph {
    /// Its pieces.
    pub pieces: Vec<Piece>,
    /// The width, first-line indent, alignment, and whether words broke at
    /// hyphenation points.
    pub measure: (f32, f32, Align, bool),
    /// Its lines.
    pub lines: Vec<SetLine>,
}

/// The most paragraphs kept set at once, beyond which the store starts over.
const PARAGRAPHS_KEPT: usize = 16384;

/// What a formula is set from: its TeX, its size, whether it is displayed,
/// and the fonts and color it is set in.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct MathKey {
    /// The TeX, as typeset.
    pub tex: String,
    /// The size, by its bits, so the key can be hashed.
    pub size: u32,
    /// Whether it is set in display style.
    pub is_display: bool,
    /// The math font, if one is installed.
    pub math_font: Option<FontId>,
    /// The text face `\text` borrows.
    pub text_font: FontChoice,
    /// The color, as red, green, and blue.
    pub color: (u8, u8, u8),
}

/// The most formulas kept set at once, beyond which the store starts over.
const TYPESET_KEPT: usize = 8192;

impl Kept {
    /// Starts over when `book` shapes otherwise than when what is kept was set.
    fn follow(&mut self, book: &FontBook) {
        if self.edition != book.edition() {
            *self = Self {
                edition: book.edition(),
                ..Self::default()
            };
        }
    }

    /// The formula `key` describes, as it was set before, if it was.
    pub(crate) fn typeset(
        &mut self,
        book: &FontBook,
        key: &MathKey,
    ) -> Option<&(MathBox, Vec<String>)> {
        self.follow(book);

        self.typeset.get(key)
    }

    /// The lines of a paragraph set before from `pieces` at `measure`, if
    /// it was, found by its `fingerprint`.
    pub(crate) fn set_paragraph(
        &mut self,
        book: &FontBook,
        fingerprint: u64,
        pieces: &[Piece],
        measure: (f32, f32, Align, bool),
    ) -> Option<&Vec<SetLine>> {
        self.follow(book);

        self.paragraphs.get(&fingerprint).and_then(|kept| {
            kept.iter()
                .find(|paragraph| paragraph.measure == measure && paragraph.pieces == pieces)
                .map(|paragraph| &paragraph.lines)
        })
    }

    /// Keeps a paragraph as set, by its `fingerprint`, for the next time.
    pub(crate) fn keep_paragraph(
        &mut self,
        book: &FontBook,
        fingerprint: u64,
        paragraph: SetParagraph,
    ) {
        self.follow(book);
        if self.paragraph_count >= PARAGRAPHS_KEPT {
            self.paragraphs.clear();
            self.paragraph_count = 0;
        }
        self.paragraph_count += 1;
        self.paragraphs
            .entry(fingerprint)
            .or_default()
            .push(paragraph);
    }

    /// Keeps the formula `key` describes, as set, for the next time.
    pub(crate) fn keep_typeset(
        &mut self,
        book: &FontBook,
        key: MathKey,
        set: (MathBox, Vec<String>),
    ) {
        self.follow(book);
        if self.typeset.len() >= TYPESET_KEPT {
            self.typeset.clear();
        }
        self.typeset.insert(key, set);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kept_paragraph_is_found_only_for_its_own_pieces_and_measure() {
        let look = crate::document::layout::text::TextLook {
            font: FontChoice {
                families: vec!["serif".to_owned()],
                weight: 400,
                italic: false,
            },
            size: 11.0,
            color: crate::document::layout::units::Color::BLACK,
            rise: 0.0,
            link: None,
        };
        let pieces = vec![Piece::Text("one".to_owned(), look.clone())];
        let other = vec![Piece::Text("two".to_owned(), look)];
        let measure = (100.0, 0.0, Align::Justify, false);
        let lines = vec![SetLine::default(); 2];
        let mut book = FontBook::among(None, None);
        let mut kept = Kept::default();
        kept.keep_paragraph(
            &book,
            7,
            SetParagraph {
                pieces: pieces.clone(),
                measure,
                lines: lines.clone(),
            },
        );
        assert_eq!(kept.set_paragraph(&book, 7, &pieces, measure), Some(&lines));
        assert_eq!(
            kept.set_paragraph(&book, 7, &other, measure),
            None,
            "a shared fingerprint"
        );
        assert_eq!(
            kept.set_paragraph(&book, 7, &pieces, (90.0, 0.0, Align::Justify, false)),
            None
        );
        assert_eq!(kept.set_paragraph(&book, 8, &pieces, measure), None);
        book.set_ligatures(false);
        assert_eq!(
            kept.set_paragraph(&book, 7, &pieces, measure),
            None,
            "set with other features"
        );
    }

    #[test]
    fn what_was_set_from_one_book_is_not_taken_for_another() {
        let pieces = Vec::new();
        let measure = (100.0, 0.0, Align::Justify, false);
        let lines = vec![SetLine::default()];
        let first = FontBook::among(None, None);
        let mut kept = Kept::default();
        kept.keep_paragraph(
            &first,
            3,
            SetParagraph {
                pieces: pieces.clone(),
                measure,
                lines: lines.clone(),
            },
        );
        assert_eq!(
            kept.set_paragraph(&first, 3, &pieces, measure),
            Some(&lines)
        );
        let second = FontBook::among(None, None);
        assert_eq!(
            kept.set_paragraph(&second, 3, &pieces, measure),
            None,
            "another book's faces may have other ids"
        );
    }
}
