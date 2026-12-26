//! Pages: what layout produces and every renderer draws. Coordinates are
//! points from the page's top-left corner, y growing down.

use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;

use crate::document::layout::fonts::FontId;
use crate::document::layout::style::RuleStyle;
use crate::document::layout::units::Color;

/// One glyph of a run, its measures in ems of the run's size.
#[derive(Clone, Debug, PartialEq)]
pub struct Glyph {
    /// The glyph's id in its font.
    pub id: u16,
    /// How far it advances the pen.
    pub advance: f32,
    /// How far it is moved right of the pen.
    pub x_offset: f32,
    /// How far it is moved up.
    pub y_offset: f32,
    /// The bytes of the run's text it shows.
    pub text_range: Range<usize>,
}

/// A run of glyphs in one font, size, and color.
#[derive(Clone, Debug, PartialEq)]
pub struct GlyphRun {
    /// The font.
    pub font: FontId,
    /// The size in points.
    pub size: f32,
    /// The color.
    pub color: Color,
    /// The text the glyphs show, which a reader of the PDF copies; shared,
    /// as the editor draws a run kept from one layout to the next.
    pub text: Arc<str>,
    /// The glyphs.
    pub glyphs: Arc<[Glyph]>,
    /// The width of a line drawn along each glyph's outline, in points,
    /// which sets a glyph heavier where its font has no bold form for it;
    /// zero draws none.
    pub stroke: f32,
}

impl GlyphRun {
    /// The run's width in points.
    #[must_use]
    pub fn width(&self) -> f32 {
        self.glyphs.iter().map(|glyph| glyph.advance).sum::<f32>() * self.size
    }
}

/// Where a link on a page leads, as it was written.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Leads {
    /// A web address, or a file beside the note: `[text](address)`.
    Address(String),
    /// Another note, by its name: `[[Name]]`.
    Note(String),
    /// A work cited, or an equation, figure, or table referred to, by its
    /// key: `[@key]`, `[@eq:name]`.
    Key(String),
}

/// Something drawn on a page.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    /// Text, its baseline starting at `origin`.
    Text {
        /// The left end of the baseline.
        origin: (f32, f32),
        /// The glyphs.
        run: GlyphRun,
    },
    /// An image filling a rectangle.
    Image {
        /// The image file.
        path: PathBuf,
        /// Its top-left corner.
        origin: (f32, f32),
        /// Its width and height.
        size: (f32, f32),
    },
    /// A straight rule.
    Rule {
        /// Where it starts.
        from: (f32, f32),
        /// Where it ends.
        to: (f32, f32),
        /// Its width and color.
        style: RuleStyle,
    },
    /// A filled rectangle, as behind a code block.
    Fill {
        /// Its top-left corner.
        origin: (f32, f32),
        /// Its width and height.
        size: (f32, f32),
        /// Its color.
        color: Color,
    },
    /// Where a link's text is set, drawing nothing: a press there follows
    /// it.
    Link {
        /// Its top-left corner.
        origin: (f32, f32),
        /// Its width and height.
        size: (f32, f32),
        /// Where it leads.
        leads: Arc<Leads>,
    },
}

impl Item {
    /// Whether any of the item can reach between heights `from` and `to`:
    /// for text, whether its baseline is within twice its size of them, which
    /// holds the tallest glyph a font draws.
    #[must_use]
    pub fn reaches(&self, from: f32, to: f32) -> bool {
        let (top, bottom) = match self {
            Self::Text { origin, run } => (origin.1 - 2.0 * run.size, origin.1 + 2.0 * run.size),
            Self::Image { origin, size, .. }
            | Self::Fill { origin, size, .. }
            | Self::Link { origin, size, .. } => (origin.1, origin.1 + size.1),
            Self::Rule { from, to, style } => (
                from.1.min(to.1) - style.width,
                from.1.max(to.1) + style.width,
            ),
        };

        bottom >= from && top <= to
    }

    /// The item moved down by `amount`.
    #[must_use]
    pub fn moved_down(self, amount: f32) -> Self {
        self.moved(0.0, amount)
    }

    /// The item moved `right` and `down`.
    #[must_use]
    pub fn moved(self, right: f32, down: f32) -> Self {
        let shift = |point: (f32, f32)| (point.0 + right, point.1 + down);
        match self {
            Self::Text { origin, run } => Self::Text {
                origin: shift(origin),
                run,
            },
            Self::Image { path, origin, size } => Self::Image {
                path,
                origin: shift(origin),
                size,
            },
            Self::Rule { from, to, style } => Self::Rule {
                from: shift(from),
                to: shift(to),
                style,
            },
            Self::Fill {
                origin,
                size,
                color,
            } => Self::Fill {
                origin: shift(origin),
                size,
                color,
            },
            Self::Link {
                origin,
                size,
                leads,
            } => Self::Link {
                origin: shift(origin),
                size,
                leads,
            },
        }
    }
}

/// A page and what is drawn on it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    /// The items, in drawing order.
    pub items: Vec<Item>,
    /// Where the headings set on it were written, and how far down it each
    /// is, so that a heading chosen in the note can be found on the pages.
    pub marks: Vec<Mark>,
}

/// A heading on a page, by where it was written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    /// Its note, by its path from the project root.
    pub note: std::path::PathBuf,
    /// Where it starts in the note's text.
    pub offset: usize,
}

/// Where on a page a heading written at a place in a note is set.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    /// Where the heading was written.
    pub written: Written,
    /// How far down the page its first line's top is.
    pub y: f32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_item_reaches_the_heights_it_covers_and_text_its_glyphs_tallest() {
        let fill = Item::Fill {
            origin: (0.0, 100.0),
            size: (10.0, 20.0),
            color: Color::BLACK,
        };
        assert!(
            fill.reaches(110.0, 115.0) && fill.reaches(0.0, 100.0) && fill.reaches(120.0, 200.0)
        );
        assert!(!fill.reaches(0.0, 99.0) && !fill.reaches(121.0, 200.0));
        let rule = Item::Rule {
            from: (0.0, 50.0),
            to: (10.0, 40.0),
            style: RuleStyle {
                width: 1.0,
                color: Color::BLACK,
            },
        };
        assert!(rule.reaches(0.0, 39.5) && rule.reaches(50.5, 60.0));
        assert!(!rule.reaches(0.0, 38.0) && !rule.reaches(52.0, 60.0));
        let style = crate::document::layout::style::Style::from_profile(
            &crate::project::Profile::defaults(),
        )
        .0;
        let font = crate::document::layout::fonts::FontBook::new()
            .resolve(&style.text.font)
            .expect("a text font");
        let text = Item::Text {
            origin: (0.0, 100.0),
            run: GlyphRun {
                font,
                size: 10.0,
                color: Color::BLACK,
                text: "".into(),
                glyphs: Arc::new([]),
                stroke: 0.0,
            },
        };
        assert!(text.reaches(0.0, 81.0) && text.reaches(119.0, 200.0));
        assert!(!text.reaches(0.0, 79.0) && !text.reaches(121.0, 200.0));
    }
}
