//! Setting text: styled pieces shaped into glyph runs and broken into lines.
//!
//! A line may break only at a space or a forced break. Lines are filled
//! greedily; justified lines share the slack among their spaces, and the
//! last line of a paragraph keeps its natural spacing.

use crate::document::layout::fonts::{FontBook, FontId};
use crate::document::layout::pages::{Glyph, GlyphRun};
use crate::document::layout::style::{Align, FontChoice};
use crate::document::layout::units::Color;

/// Faces tried for a character the chosen font lacks, in order.
const FALLBACK_FAMILIES: [&str; 5] = [
    "STIX Two Text",
    "STIXGeneral",
    "Apple Symbols",
    "Arial Unicode MS",
    "serif",
];

/// How a piece of text is set.
#[derive(Clone, Debug, PartialEq)]
pub struct TextLook {
    /// Its font.
    pub font: FontChoice,
    /// Its size in points.
    pub size: f32,
    /// Its color.
    pub color: Color,
    /// How far it is raised above the baseline, as for a footnote mark.
    pub rise: f32,
}

/// A piece of a paragraph before it is set.
#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    /// Text without spaces in it, or with spaces that must not break.
    Text(String, TextLook),
    /// A space a line may break at, as wide as a space of the look before it.
    Space,
    /// A line break.
    Break,
}

/// A glyph run placed on a line.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    /// Its start from the line's left edge.
    pub x: f32,
    /// How far it is raised.
    pub rise: f32,
    /// The glyphs.
    pub run: GlyphRun,
}

/// A set line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SetLine {
    /// Its runs.
    pub runs: Vec<Placed>,
    /// Its width.
    pub width: f32,
    /// How far its tallest text rises above the baseline.
    pub ascent: f32,
    /// How far its deepest text falls below.
    pub descent: f32,
}

/// One unbreakable word: its runs, as they are shaped.
struct Word {
    runs: Vec<(GlyphRun, f32)>,
    width: f32,
    space_after: f32,
    breaks_after: bool,
}

/// Shapes text and breaks it into lines, with the fonts of the document.
pub struct Setter<'a> {
    /// The document's fonts.
    pub book: &'a mut FontBook,
}

impl Setter<'_> {
    /// The face for `font`, or a fallback when no family of its stack is installed.
    fn font(&mut self, font: &FontChoice) -> Option<FontId> {
        self.book.resolve(font).or_else(|| {
            self.book.resolve(&FontChoice {
                families: vec!["serif".to_owned()],
                ..font.clone()
            })
        })
    }

    /// `text` shaped in `look`, split where the chosen face lacks a
    /// character and a fallback face has it.
    pub fn shape(&mut self, text: &str, look: &TextLook) -> Vec<GlyphRun> {
        let primary = self.font(&look.font);
        let mut segments: Vec<(Option<FontId>, String)> = Vec::new();

        for character in text.chars() {
            let has = |book: &FontBook, id: FontId| {
                book.get(id)
                    .face()
                    .is_some_and(|face| face.glyph_index(character).is_some())
            };
            let font = match primary {
                Some(id) if has(self.book, id) || character.is_whitespace() => Some(id),
                _ => self.fallback(character, look).or(primary),
            };
            match segments.last_mut() {
                Some((last, segment)) if *last == font => segment.push(character),
                _ => segments.push((font, character.to_string())),
            }
        }

        segments
            .into_iter()
            .filter_map(|(font, segment)| font.map(|font| self.shape_in(font, segment, look)))
            .collect()
    }

    fn fallback(&mut self, character: char, look: &TextLook) -> Option<FontId> {
        FALLBACK_FAMILIES.iter().find_map(|family| {
            let choice = FontChoice {
                families: vec![(*family).to_owned()],
                ..look.font.clone()
            };
            self.book.resolve(&choice).filter(|id| {
                self.book
                    .get(*id)
                    .face()
                    .is_some_and(|face| face.glyph_index(character).is_some())
            })
        })
    }

    fn shape_in(&self, font: FontId, text: String, look: &TextLook) -> GlyphRun {
        let loaded = self.book.get(font);
        let glyphs = loaded.face().map_or_else(Vec::new, |face| {
            let mut buffer = rustybuzz::UnicodeBuffer::new();
            buffer.push_str(&text);
            let shaped = rustybuzz::shape(&face, &[], buffer);
            let units = loaded.units_per_em;
            let clusters: Vec<usize> = shaped
                .glyph_infos()
                .iter()
                .map(|info| info.cluster as usize)
                .collect();
            shaped
                .glyph_infos()
                .iter()
                .zip(shaped.glyph_positions())
                .enumerate()
                .map(|(position, (info, place))| {
                    let start = clusters[position];
                    let end = clusters
                        .iter()
                        .copied()
                        .filter(|cluster| *cluster > start)
                        .min()
                        .unwrap_or(text.len());
                    #[allow(clippy::cast_precision_loss, reason = "font units are small integers")]
                    Glyph {
                        id: u16::try_from(info.glyph_id).unwrap_or(0),
                        advance: place.x_advance as f32 / units,
                        x_offset: place.x_offset as f32 / units,
                        y_offset: place.y_offset as f32 / units,
                        text_range: start..end,
                    }
                })
                .collect()
        });

        GlyphRun {
            font,
            size: look.size,
            color: look.color,
            text,
            glyphs,
        }
    }

    /// The width of a space in `look`.
    fn space_width(&mut self, look: &TextLook) -> f32 {
        self.shape(" ", look).iter().map(GlyphRun::width).sum()
    }

    /// Sets `pieces` in lines at most `width` wide, the first indented by `indent`.
    pub fn set(&mut self, pieces: &[Piece], width: f32, indent: f32, align: Align) -> Vec<SetLine> {
        let mut lines = Vec::new();
        let mut current: Vec<Word> = Vec::new();
        let mut used = indent;

        for word in self.words(pieces) {
            let space = current.last().map_or(0.0, |last| last.space_after);
            if !current.is_empty() && used + space + word.width > width {
                let line = self.line(
                    std::mem::take(&mut current),
                    width,
                    indent_for(&lines, indent),
                    align,
                    false,
                );
                lines.push(line);
                used = 0.0;
            }
            let space = current.last().map_or(0.0, |last| last.space_after);
            used += space + word.width;
            let breaks_after = word.breaks_after;
            current.push(word);
            if breaks_after {
                let line = self.line(
                    std::mem::take(&mut current),
                    width,
                    indent_for(&lines, indent),
                    align,
                    true,
                );
                lines.push(line);
                used = 0.0;
            }
        }
        if !current.is_empty() {
            let line = self.line(current, width, indent_for(&lines, indent), align, true);
            lines.push(line);
        }

        lines
    }

    fn words(&mut self, pieces: &[Piece]) -> Vec<Word> {
        let mut words: Vec<Word> = Vec::new();
        let mut open = false;
        let mut last_look: Option<&TextLook> = None;

        for piece in pieces {
            match piece {
                Piece::Text(text, look) => {
                    let runs = self.shape(text, look);
                    if !open {
                        words.push(Word {
                            runs: Vec::new(),
                            width: 0.0,
                            space_after: 0.0,
                            breaks_after: false,
                        });
                        open = true;
                    }
                    if let Some(word) = words.last_mut() {
                        for run in runs {
                            word.width += run.width();
                            word.runs.push((run, look.rise));
                        }
                    }
                    last_look = Some(look);
                }
                Piece::Space => {
                    let width = last_look.map_or(0.0, |look| self.space_width(look));
                    if let Some(word) = words.last_mut().filter(|_| open) {
                        word.space_after = width;
                    }
                    open = false;
                }
                Piece::Break => {
                    if let Some(word) = words.last_mut() {
                        word.breaks_after = true;
                    }
                    open = false;
                }
            }
        }

        words
    }

    fn line(
        &self,
        words: Vec<Word>,
        width: f32,
        indent: f32,
        align: Align,
        is_last: bool,
    ) -> SetLine {
        let natural: f32 = words.iter().map(|word| word.width).sum::<f32>()
            + words[..words.len() - 1]
                .iter()
                .map(|word| word.space_after)
                .sum::<f32>();
        let slack = (width - indent - natural).max(0.0);
        #[allow(clippy::cast_precision_loss, reason = "a line holds few words")]
        let gaps = (words.len() - 1) as f32;
        let (start, stretch) = match align {
            Align::Justify if !is_last && gaps > 0.0 => (indent, slack / gaps),
            Align::Center => (indent + 0.5 * slack, 0.0),
            Align::Right => (indent + slack, 0.0),
            _ => (indent, 0.0),
        };
        let mut x = start;
        let mut line = SetLine::default();

        let count = words.len();
        for (position, word) in words.into_iter().enumerate() {
            for (run, rise) in word.runs {
                let loaded = self.book.get(run.font);
                line.ascent = line.ascent.max(loaded.ascent * run.size + rise);
                line.descent = line.descent.max(loaded.descent * run.size - rise);
                let run_width = run.width();
                line.runs.push(Placed { x, rise, run });
                x += run_width;
            }
            if position + 1 < count {
                x += word.space_after + stretch;
            }
        }
        line.width = x;

        line
    }
}

/// The first line is indented; the rest are not.
fn indent_for(lines: &[SetLine], indent: f32) -> f32 {
    if lines.is_empty() { indent } else { 0.0 }
}
