//! Setting text: styled pieces shaped into glyph runs and broken into lines.
//!
//! A line may break only at a space or a forced break. Lines are filled
//! greedily; justified lines share the slack among their spaces, and the
//! last line of a paragraph keeps its natural spacing.

use crate::document::layout::fonts::{FontBook, FontId, Quick, QuickHasher};
use crate::document::layout::kept::{Kept, SetParagraph};
use std::sync::Arc;

use crate::document::layout::pages::{GlyphRun, Leads};
use crate::document::layout::style::{Align, FontChoice};
use crate::document::layout::units::Color;
use crate::document::math::layout::MathBox;

/// Faces tried for a character the chosen font lacks, in order: beresta's
/// own symbols before any one device's, so a symbol looks the same on every
/// device.
const FALLBACK_FAMILIES: [&str; 6] = [
    "STIX Two Text",
    "Beresta Symbols",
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
    /// Where it leads, when it is a link's text.
    pub link: Option<Arc<Leads>>,
}

/// A piece of a paragraph before it is set.
#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    /// Text without spaces in it, or with spaces that must not break.
    Text(String, TextLook),
    /// Set math, which never breaks, in the look of the text around it.
    Math(MathBox, TextLook),
    /// A space a line may break at, as wide as a space of the look before it.
    Space,
    /// A line break.
    Break,
    /// A mark of no width that the line holding it reports, as the footnote
    /// a reference cites.
    Anchor(usize),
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
    /// Where it leads, when it is a link's text.
    pub link: Option<Arc<Leads>>,
}

/// A set line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SetLine {
    /// Its runs.
    pub runs: Vec<Placed>,
    /// Its math, each box with its start from the line's left edge.
    pub boxes: Vec<(f32, MathBox)>,
    /// Its width.
    pub width: f32,
    /// How far its tallest text or math rises above the baseline.
    pub ascent: f32,
    /// How far its deepest text or math falls below.
    pub descent: f32,
    /// The ascent of its text alone, by its fonts' metrics: what sets the
    /// spacing of lines, which math changes only where it would collide.
    pub text_ascent: f32,
    /// The descent of its text alone.
    pub text_descent: f32,
    /// The size of its largest text, which with the line height sets the
    /// distance between lines.
    pub text_size: f32,
    /// The anchors in it, in order.
    pub anchors: Vec<usize>,
}

/// A part of a word: a raised glyph run, or set math.
enum Part {
    Run(GlyphRun, f32, Option<Arc<Leads>>),
    Math(MathBox),
}

/// How a fragment of a word may end a line.
enum Split {
    /// It does not end inside a word.
    None,
    /// After a hyphen written in the word, which stays as written.
    Explicit,
    /// At a hyphenation point, where a hyphen is added: its run, rise,
    /// and where it leads, as the word it ends does.
    Hyphen(GlyphRun, f32, Option<Arc<Leads>>),
}

/// One unbreakable word, or a fragment of one between hyphenation points:
/// its parts, as they are shaped.
struct Word {
    runs: Vec<Part>,
    anchors: Vec<usize>,
    width: f32,
    space_after: f32,
    breaks_after: bool,
    split: Split,
}

impl Word {
    fn new() -> Self {
        Self {
            runs: Vec::new(),
            anchors: Vec::new(),
            width: 0.0,
            space_after: 0.0,
            breaks_after: false,
            split: Split::None,
        }
    }

    /// The width a hyphen adds when a line ends after this word.
    fn hyphen_width(&self) -> f32 {
        match &self.split {
            Split::Hyphen(run, ..) => run.width(),
            Split::None | Split::Explicit => 0.0,
        }
    }
}

/// The badness TeX gives a line stretched or shrunk by `ratio` of what its
/// spaces allow. TeX caps it at 10000 and refuses a line past a tolerance;
/// beresta takes every line, so the badness keeps growing, and a paragraph
/// that must have loose lines spreads the slack over several rather than
/// leaving two words stretched across one.
fn badness(ratio: f32) -> f32 {
    100.0 * ratio.abs().powi(3)
}

/// A space may grow by half its width and shrink by a third, as TeX's do.
const STRETCH: f32 = 0.5;
const SHRINK: f32 = 1.0 / 3.0;

/// The demerits of ending a line at a hyphen, and of two such lines in a row.
const HYPHEN_DEMERITS: f32 = 50.0 * 50.0;
const DOUBLE_HYPHEN_DEMERITS: f32 = 3000.0;

/// Shapes text and breaks it into lines, with the fonts of the document.
pub struct Setter<'a> {
    /// The document's fonts.
    pub book: &'a mut FontBook,
    /// What was set before from them, to set again at once.
    pub kept: &'a mut Kept,
    /// Whether justified text breaks words at hyphenation points.
    pub hyphenates: bool,
}

/// Text shaped in a document's fonts, each character in the first face that has it.
pub struct Shaper<'a> {
    /// The document's fonts.
    pub book: &'a mut FontBook,
}

impl Shaper<'_> {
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
            let font = match primary {
                Some(id) if character.is_whitespace() || self.book.covers(id, character) => {
                    Some(id)
                }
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
            self.book
                .resolve(&choice)
                .filter(|id| self.book.covers(*id, character))
        })
    }

    fn shape_in(&mut self, font: FontId, text: String, look: &TextLook) -> GlyphRun {
        let glyphs = self.book.glyphs(font, &text);

        GlyphRun {
            font,
            size: look.size,
            color: look.color,
            text: text.into(),
            glyphs: glyphs.into(),
            stroke: 0.0,
        }
    }
}

impl Setter<'_> {
    /// `text` shaped in `look`, split where the chosen face lacks a
    /// character and a fallback face has it.
    pub fn shape(&mut self, text: &str, look: &TextLook) -> Vec<GlyphRun> {
        Shaper {
            book: &mut *self.book,
        }
        .shape(text, look)
    }

    /// The width of a space in `look`.
    pub fn space_width(&mut self, look: &TextLook) -> f32 {
        self.shape(" ", look).iter().map(GlyphRun::width).sum()
    }

    /// Sets `pieces` in lines at most `width` wide, the first indented by
    /// `indent`, choosing the breaks that set the paragraph best as a whole.
    pub fn set(&mut self, pieces: &[Piece], width: f32, indent: f32, align: Align) -> Vec<SetLine> {
        let measure = (width, indent, align, self.hyphenates);
        let fingerprint = fingerprint(pieces, measure);
        let kept = self
            .kept
            .set_paragraph(self.book, fingerprint, pieces, measure)
            .cloned();
        let lines = kept.unwrap_or_else(|| {
            let lines = self.set_afresh(pieces, width, indent, align);
            self.kept.keep_paragraph(
                self.book,
                fingerprint,
                SetParagraph {
                    pieces: pieces.to_vec(),
                    measure,
                    lines: lines.clone(),
                },
            );
            lines
        });

        lines
    }

    /// Sets `pieces` as [`Setter::set`] does when it has not set them before.
    fn set_afresh(
        &mut self,
        pieces: &[Piece],
        width: f32,
        indent: f32,
        align: Align,
    ) -> Vec<SetLine> {
        let words = self.words(pieces, align == Align::Justify);
        let ends = breaks(&words, width, indent, align == Align::Justify);
        let mut lines = Vec::with_capacity(ends.len());
        let mut words = words.into_iter();
        let mut start = 0;

        for end in ends {
            let mut line_words: Vec<Word> = words.by_ref().take(end - start).collect();
            let is_last =
                line_words.last().is_none_or(|word| word.breaks_after) || words.len() == 0;
            if let Some(word) = line_words.last_mut() {
                // A line ending at a hyphenation point shows the hyphen.
                if let Split::Hyphen(run, rise, link) =
                    std::mem::replace(&mut word.split, Split::None)
                {
                    word.width += run.width();
                    word.runs.push(Part::Run(run, rise, link));
                }
                word.space_after = 0.0;
            }
            let line = self.line(
                line_words,
                width,
                indent_for(&lines, indent),
                align,
                is_last,
            );
            lines.push(line);
            start = end;
        }

        lines
    }

    /// The words of `pieces`, cut into fragments a line may end after when `splits`.
    fn words(&mut self, pieces: &[Piece], splits: bool) -> Vec<Word> {
        let mut words: Vec<Word> = Vec::new();
        let mut open = false;
        let mut last_look: Option<&TextLook> = None;

        for piece in pieces {
            match piece {
                Piece::Text(text, look) => {
                    let fragments = if splits {
                        fragments(text, self.hyphenates)
                    } else {
                        vec![(text.clone(), false)]
                    };
                    for (fragment, splits) in fragments {
                        if !open {
                            words.push(Word::new());
                            open = true;
                        }
                        let runs = self.shape(&fragment, look);
                        let split = if !splits {
                            Split::None
                        } else if fragment.ends_with(['-', '–', '—']) {
                            Split::Explicit
                        } else {
                            let hyphen = self.shape("-", look).into_iter().next();
                            hyphen.map_or(Split::None, |run| {
                                Split::Hyphen(run, look.rise, look.link.clone())
                            })
                        };
                        if let Some(word) = words.last_mut() {
                            for run in runs {
                                word.width += run.width();
                                word.runs.push(Part::Run(run, look.rise, look.link.clone()));
                            }
                            if splits {
                                word.split = split;
                                open = false;
                            }
                        }
                    }
                    last_look = Some(look);
                }
                Piece::Math(set, look) => {
                    if !open {
                        words.push(Word::new());
                        open = true;
                    }
                    if let Some(word) = words.last_mut() {
                        word.width += set.width;
                        word.runs.push(Part::Math(set.clone()));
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
                Piece::Anchor(anchor) => {
                    // It belongs to the word it is written against.
                    if words.is_empty() {
                        words.push(Word::new());
                        open = true;
                    }
                    if let Some(word) = words.last_mut() {
                        word.anchors.push(*anchor);
                    }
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
        let natural: f32 = words
            .iter()
            .map(|word| word.width + word.space_after)
            .sum::<f32>();
        let space: f32 = words.iter().map(|word| word.space_after).sum::<f32>();
        let slack = width - indent - natural;
        // Justified spaces stretch and shrink in proportion to their widths,
        // and never shrink past what TeX allows.
        let (start, scale) = match align {
            Align::Justify if !is_last && space > 0.0 => (indent, (slack / space).max(-SHRINK)),
            Align::Justify if slack < 0.0 && space > 0.0 => (indent, (slack / space).max(-SHRINK)),
            Align::Center => (indent + 0.5 * slack.max(0.0), 0.0),
            Align::Right => (indent + slack.max(0.0), 0.0),
            _ => (indent, 0.0),
        };
        let mut x = start;
        let mut line = SetLine::default();

        for word in words {
            line.anchors.extend(word.anchors);
            for part in word.runs {
                match part {
                    Part::Run(run, rise, leads) => {
                        let loaded = self.book.get(run.font);
                        line.ascent = line.ascent.max(loaded.ascent * run.size + rise);
                        line.descent = line.descent.max(loaded.descent * run.size - rise);
                        if rise == 0.0 {
                            line.text_ascent = line.text_ascent.max(loaded.ascent * run.size);
                            line.text_descent = line.text_descent.max(loaded.descent * run.size);
                            line.text_size = line.text_size.max(run.size);
                        }
                        let run_width = run.width();
                        line.runs.push(Placed {
                            x,
                            rise,
                            run,
                            link: leads,
                        });
                        x += run_width;
                    }
                    Part::Math(set) => {
                        line.ascent = line.ascent.max(set.ascent);
                        line.descent = line.descent.max(set.descent);
                        let set_width = set.width;
                        line.boxes.push((x, set));
                        x += set_width;
                    }
                }
            }
            x += word.space_after * (1.0 + scale);
        }
        line.width = x;

        line
    }
}

/// `text` cut after the hyphens written in it, and at its hyphenation points
/// when `hyphenates`, each fragment marked with whether a line may end after it.
fn fragments(text: &str, hyphenates: bool) -> Vec<(String, bool)> {
    let mut fragments: Vec<(String, bool)> = Vec::new();
    let mut letters = String::new();
    let mut current = String::new();

    let flush_letters =
        |letters: &mut String, current: &mut String, fragments: &mut Vec<(String, bool)>| {
            let syllables: Vec<&str> = if hyphenates && letters.chars().count() >= 5 {
                hypher::hyphenate(letters, hypher::Lang::English).collect()
            } else {
                vec![letters.as_str()]
            };
            let count = syllables.len();
            for (position, syllable) in syllables.into_iter().enumerate() {
                current.push_str(syllable);
                if position + 1 < count {
                    fragments.push((std::mem::take(current), true));
                }
            }
            letters.clear();
        };

    for character in text.chars() {
        if character.is_alphabetic() {
            letters.push(character);
        } else {
            flush_letters(&mut letters, &mut current, &mut fragments);
            current.push(character);
            // A written hyphen between letters may end a line.
            if matches!(character, '-' | '–' | '—')
                && current.chars().filter(|c| c.is_alphabetic()).count() >= 2
            {
                fragments.push((std::mem::take(&mut current), true));
            }
        }
    }
    flush_letters(&mut letters, &mut current, &mut fragments);
    if !current.is_empty() {
        fragments.push((current, false));
    }
    // A fragment ending a run of text is not a split: what follows decides.
    if let Some(last) = fragments.last_mut() {
        last.1 = false;
    }

    fragments
}

/// Where lines end, as counts of words: the breaks of least total demerits,
/// as Knuth and Plass choose them, with every word end a candidate. A line
/// may be set tighter than its natural width only when `can_shrink`, since
/// only a justified line shrinks its spaces to fit.
fn breaks(words: &[Word], width: f32, indent: f32, can_shrink: bool) -> Vec<usize> {
    let count = words.len();
    // best[n]: the least demerits of setting the first n words, and the
    // break before the last line of that setting.
    let mut best: Vec<Option<(f32, usize)>> = vec![None; count + 1];
    best[0] = Some((0.0, 0));

    for end in 1..=count {
        let last = &words[end - 1];
        let is_last = end == count || last.breaks_after;
        let mut natural = last.width + last.hyphen_width();
        let mut space = 0.0;
        let mut start = end - 1;
        loop {
            let target = width - if start == 0 { indent } else { 0.0 };
            let ratio = if natural <= target {
                if is_last {
                    0.0
                } else if space > 0.0 {
                    (target - natural) / (STRETCH * space)
                } else {
                    100.0
                }
            } else if space > 0.0 && can_shrink {
                (target - natural) / (SHRINK * space)
            } else {
                -100.0
            };
            let fits = ratio >= -1.0;
            // A word too wide for any line still takes a line of its own.
            let forced = start + 1 == end && !fits;
            if let (Some((before, _)), true) = (best[start], fits || forced) {
                let mut demerits = (10.0 + badness(ratio)).powi(2);
                if forced {
                    demerits += 1.0e7;
                }
                if matches!(last.split, Split::Hyphen(..)) {
                    demerits += HYPHEN_DEMERITS;
                    if start > 0 && matches!(words[start - 1].split, Split::Hyphen(..)) {
                        demerits += DOUBLE_HYPHEN_DEMERITS;
                    }
                }
                let total = before + demerits;
                if best[end].is_none_or(|(least, _)| total < least) {
                    best[end] = Some((total, start));
                }
            }
            // Earlier starts only lengthen the line; a forced break ends the search.
            if start == 0 || ratio < -1.0 || words[start - 1].breaks_after {
                break;
            }
            start -= 1;
            natural += words[start].width + words[start].space_after;
            space += words[start].space_after;
        }
    }

    let mut ends = Vec::new();
    let mut end = count;
    while end > 0 {
        ends.push(end);
        end = best[end].map_or(end - 1, |(_, start)| start);
    }
    ends.reverse();

    ends
}

/// The first line is indented; the rest are not.
fn indent_for(lines: &[SetLine], indent: f32) -> f32 {
    if lines.is_empty() { indent } else { 0.0 }
}

/// A quick hash of what a paragraph is set from, to find it among those set
/// before; a match is confirmed by comparing the pieces themselves.
fn fingerprint(pieces: &[Piece], measure: (f32, f32, Align, bool)) -> u64 {
    use std::hash::{BuildHasher, Hash, Hasher};

    let mut hasher = Quick.build_hasher();
    let look = |hasher: &mut QuickHasher, look: &TextLook| {
        look.font.hash(hasher);
        look.size.to_bits().hash(hasher);
        look.rise.to_bits().hash(hasher);
        (look.color.red, look.color.green, look.color.blue).hash(hasher);
        look.link.hash(hasher);
    };
    for piece in pieces {
        match piece {
            Piece::Text(text, text_look) => {
                0_u8.hash(&mut hasher);
                text.hash(&mut hasher);
                look(&mut hasher, text_look);
            }
            Piece::Math(set, text_look) => {
                1_u8.hash(&mut hasher);
                set.width.to_bits().hash(&mut hasher);
                set.ascent.to_bits().hash(&mut hasher);
                set.descent.to_bits().hash(&mut hasher);
                set.items.len().hash(&mut hasher);
                look(&mut hasher, text_look);
            }
            Piece::Space => 2_u8.hash(&mut hasher),
            Piece::Break => 3_u8.hash(&mut hasher),
            Piece::Anchor(label) => {
                4_u8.hash(&mut hasher);
                label.hash(&mut hasher);
            }
        }
    }
    let (width, indent, align, hyphenates) = measure;
    width.to_bits().hash(&mut hasher);
    indent.to_bits().hash(&mut hasher);
    (align as u8).hash(&mut hasher);
    hyphenates.hash(&mut hasher);

    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(width: f32, space_after: f32) -> Word {
        Word {
            width,
            space_after,
            ..Word::new()
        }
    }

    #[test]
    fn a_symbol_no_font_on_every_device_holds_is_set_in_berestas_own() {
        let mut book = FontBook::new();
        let mut shaper = Shaper { book: &mut book };
        // A face beresta carries, so on every system, that holds none of
        // the symbols, so each falls back as it does past a face without it.
        let look = TextLook {
            font: FontChoice {
                families: vec!["TeX Gyre Pagella Math".to_owned()],
                weight: 400,
                italic: false,
            },
            size: 15.0,
            color: Color::BLACK,
            rise: 0.0,
            link: None,
        };
        for symbol in ["❖", "❐", "☷", "◐"] {
            let runs = shaper.shape(symbol, &look);
            let families: Vec<Option<String>> = runs
                .iter()
                .map(|run| shaper.book.family(run.font))
                .collect();

            assert_eq!(families, [Some("Beresta Symbols".to_owned())], "{symbol}");
        }
    }

    #[test]
    fn words_split_at_hyphenation_points_and_written_hyphens() {
        let fragments = fragments("extensive non-abelian", true);
        let texts: Vec<&str> = fragments.iter().map(|(text, _)| text.as_str()).collect();

        assert_eq!(texts, ["ex", "ten", "sive non-", "abelian"]);
        assert_eq!(fragments.iter().filter(|(_, splits)| *splits).count(), 3);
    }

    #[test]
    fn manual_hyphens_split_only_at_written_hyphens() {
        let fragments = fragments("extensive non-abelian", false);
        let texts: Vec<&str> = fragments.iter().map(|(text, _)| text.as_str()).collect();

        assert_eq!(texts, ["extensive non-", "abelian"]);
    }

    #[test]
    fn breaks_spread_the_space_over_the_paragraph() {
        // Breaking greedily, without shrinking, ends lines after words 2 and 4
        // and leaves both loose; shrinking the first line a little sets the
        // second nearly at its width.
        let words = vec![
            word(40.0, 10.0),
            word(40.0, 10.0),
            word(5.0, 10.0),
            word(40.0, 10.0),
            word(45.0, 10.0),
            word(5.0, 0.0),
        ];

        assert_eq!(breaks(&words, 100.0, 0.0, true), [3, 5, 6]);
    }

    #[test]
    fn a_paragraph_that_must_be_loose_spreads_the_slack_over_its_lines() {
        // The wide words 70 and 85 leave room on no line. With the badness
        // capped, a first line of two words stretched across the measure
        // costs no more than two lines that are merely loose; uncapped, the
        // slack is shared.
        let words = vec![
            word(10.0, 5.0),
            word(20.0, 5.0),
            word(10.0, 5.0),
            word(70.0, 5.0),
            word(10.0, 5.0),
            word(85.0, 0.0),
        ];

        assert_eq!(breaks(&words, 100.0, 0.0, false), [3, 5, 6]);
    }

    #[test]
    fn a_word_too_wide_takes_a_line_alone() {
        let words = vec![word(10.0, 5.0), word(300.0, 5.0), word(10.0, 0.0)];

        assert_eq!(breaks(&words, 100.0, 0.0, true), [1, 2, 3]);
    }
}
