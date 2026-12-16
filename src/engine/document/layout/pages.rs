//! Pages: what layout produces and every renderer draws. Coordinates are
//! points from the page's top-left corner, y growing down.

use std::ops::Range;
use std::path::PathBuf;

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
    /// The text the glyphs show, which a reader of the PDF copies.
    pub text: String,
    /// The glyphs.
    pub glyphs: Vec<Glyph>,
}

impl GlyphRun {
    /// The run's width in points.
    #[must_use]
    pub fn width(&self) -> f32 {
        self.glyphs.iter().map(|glyph| glyph.advance).sum::<f32>() * self.size
    }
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
}

impl Item {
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
        }
    }
}

/// A page and what is drawn on it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    /// The items, in drawing order.
    pub items: Vec<Item>,
}
