//! The app's chrome: its colors, its font, and the labels set in it. The
//! chrome is drawn as the same items a page is, so one painter draws both.

use beresta::document::layout::fonts::FontBook;
use beresta::document::layout::pages::Item;
use beresta::document::layout::style::FontChoice;
use beresta::document::layout::text::{Shaper, TextLook};
use beresta::document::layout::units::Color;

/// A color from its red, green, and blue.
#[must_use]
pub const fn color(red: u8, green: u8, blue: u8) -> Color {
    Color { red, green, blue }
}

// The chrome's neutrals are warm grays leaning, barely, toward the apricot of
// fresh inner birch bark: each keeps the lightness of the plain gray it was, so
// every contrast is what it was, and only its hue turns, its color kept near
// the edge of notice. The accents keep their own colors against them.

/// Behind the sidebar and the status bar.
pub const CHROME: Color = color(0xf4, 0xf2, 0xee);
/// Behind a row the pointer is over.
pub const HOVER: Color = color(0xea, 0xe5, 0xe0);
/// Behind the row of the open file.
pub const ACTIVE: Color = color(0xdf, 0xd9, 0xd3);
/// The lines between the parts of the window.
pub const BORDER: Color = color(0xe0, 0xda, 0xd4);
/// The rule under the title bar, fainter than the others.
pub const FAINT: Color = color(0xf1, 0xed, 0xe9);
/// The chrome's text.
pub const TEXT: Color = color(0x3d, 0x39, 0x35);
/// Text of less weight: scratch and auxiliary files, hints.
pub const MUTED: Color = color(0x8d, 0x86, 0x7d);

/// The size of the chrome's text, in points.
pub const SIZE: f32 = 13.0;

/// The chrome's typeface: the system's sans, or the nearest installed.
/// Windows's own, Segoe UI, comes before Arial, and its symbol face after,
/// since Arial lacks the chrome's symbols, the ⋯ of the sidebar among them.
fn font(weight: u16, italic: bool) -> FontChoice {
    FontChoice {
        families: [
            "Helvetica Neue",
            "Helvetica",
            "Inter",
            "Noto Sans",
            "DejaVu Sans",
            "Segoe UI",
            "Arial",
            "Segoe UI Symbol",
            "sans-serif",
        ]
        .map(str::to_owned)
        .to_vec(),
        weight,
        italic,
    }
}

/// How a label is set.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LabelLook {
    /// Its size in points.
    pub size: f32,
    /// Its color.
    pub color: Color,
    /// 400 regular, 600 semibold.
    pub weight: u16,
    /// Whether it is set in italic.
    pub italic: bool,
}

impl LabelLook {
    /// The chrome's ordinary text.
    pub const PLAIN: Self = Self {
        size: SIZE,
        color: TEXT,
        weight: 400,
        italic: false,
    };

    /// The same, in `color`.
    #[must_use]
    pub const fn in_color(self, color: Color) -> Self {
        Self { color, ..self }
    }

    /// The same, at `weight`.
    #[must_use]
    pub const fn at_weight(self, weight: u16) -> Self {
        Self { weight, ..self }
    }

    /// The same, in italic when `italic`.
    #[must_use]
    pub const fn in_italic(self, italic: bool) -> Self {
        Self { italic, ..self }
    }
}

/// The chrome's fonts.
pub struct Ui {
    /// The faces the chrome's labels are drawn from.
    pub book: FontBook,
}

impl Default for Ui {
    fn default() -> Self {
        Self::new()
    }
}

impl Ui {
    /// The chrome, with no faces loaded yet.
    #[must_use]
    pub fn new() -> Self {
        Self {
            book: FontBook::new(),
        }
    }

    fn shape(
        &mut self,
        text: &str,
        look: LabelLook,
    ) -> Vec<beresta::document::layout::pages::GlyphRun> {
        let mut setter = Shaper {
            book: &mut self.book,
        };
        let text_look = TextLook {
            font: font(look.weight, look.italic),
            size: look.size,
            color: look.color,
            rise: 0.0,
            link: None,
        };

        setter.shape(text, &text_look)
    }

    /// How wide `text` is set in `look`.
    pub fn width(&mut self, text: &str, look: LabelLook) -> f32 {
        self.shape(text, look)
            .iter()
            .map(beresta::document::layout::pages::GlyphRun::width)
            .sum()
    }

    /// `text` as it fits in `width`: whole when it fits, else cut short
    /// with an ellipsis.
    pub fn fit(&mut self, text: &str, look: LabelLook, width: f32) -> String {
        let mut fitted = text.to_owned();
        let mut characters: Vec<char> = text.chars().collect();
        while !characters.is_empty() && self.width(&fitted, look) > width {
            characters.pop();
            let kept: String = characters.iter().collect();
            fitted = format!("{}…", kept.trim_end());
        }

        fitted
    }

    /// `text` set in `look` with its baseline starting at `x`, `baseline`,
    /// cut short to fit in `width`.
    pub fn label(
        &mut self,
        text: &str,
        look: LabelLook,
        (x, baseline): (f32, f32),
        width: f32,
    ) -> Vec<Item> {
        let fitted = self.fit(text, look, width);
        let mut pen = x;

        self.shape(&fitted, look)
            .into_iter()
            .map(|run| {
                let origin = (pen, baseline);
                pen += run.width();
                Item::Text { origin, run }
            })
            .collect()
    }
}

/// A rectangle of `color`.
#[must_use]
pub fn fill(origin: (f32, f32), size: (f32, f32), color: Color) -> Item {
    Item::Fill {
        origin,
        size,
        color,
    }
}

/// Where a line of chrome text `height` tall puts its baseline, below its
/// top, so the text sits in its middle.
#[must_use]
pub fn baseline_in(top: f32, height: f32, look: LabelLook) -> f32 {
    // Cap height and descent of a sans are near 0.7 and 0.2 of its size;
    // centering what lies between them centers what the eye sees.
    top + 0.5 * height + 0.35 * look.size
}

/// A button of the chrome: a glyph, with a fill behind it while the
/// pointer is over it, as the earlier editor drew its buttons.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Button {
    /// Its top-left corner.
    pub origin: (f32, f32),
    /// Its glyph.
    pub glyph: &'static str,
    /// Its glyph's color.
    pub color: Color,
    /// Its glyph's size, in points.
    pub size: f32,
}

impl Button {
    /// A button's size.
    pub const SIZE: (f32, f32) = (26.0, 22.0);

    /// The button whose glyph is `glyph`, centered across a bar from `top`
    /// `height` tall, its left edge at `left`.
    #[must_use]
    pub fn in_bar(glyph: &'static str, left: f32, top: f32, height: f32) -> Self {
        Self {
            origin: (left, top + 0.5 * (height - Self::SIZE.1)),
            glyph,
            color: TEXT,
            size: 15.0,
        }
    }

    /// The button with its glyph at `size`.
    #[must_use]
    pub const fn at_size(self, size: f32) -> Self {
        Self { size, ..self }
    }

    /// The button with its glyph in `color`.
    #[must_use]
    pub const fn in_color(self, color: Color) -> Self {
        Self { color, ..self }
    }

    /// Whether `point` is on it.
    #[must_use]
    pub fn contains(&self, (x, y): (f32, f32)) -> bool {
        let (left, top) = self.origin;

        x >= left && x < left + Self::SIZE.0 && y >= top && y < top + Self::SIZE.1
    }

    /// What is drawn, with the hover fill when `is_hovered`.
    pub fn items(&self, ui: &mut Ui, is_hovered: bool) -> Vec<Item> {
        let look = LabelLook {
            size: self.size,
            ..LabelLook::PLAIN.in_color(self.color)
        };
        let glyph_width = ui.width(self.glyph, look);
        let (left, top) = self.origin;
        let mut items = Vec::new();
        if is_hovered {
            items.push(fill(self.origin, Self::SIZE, HOVER));
        }
        items.extend(ui.label(
            self.glyph,
            look,
            (
                left + 0.5 * (Self::SIZE.0 - glyph_width),
                baseline_in(top, Self::SIZE.1, look),
            ),
            Self::SIZE.0,
        ));

        items
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_too_long_is_cut_short_with_an_ellipsis() {
        let mut ui = Ui::new();
        let look = LabelLook::PLAIN;
        let whole = ui.width("Non-Abelian Fibers and Wilson Loops", look);
        assert!(whole > 0.0);
        assert_eq!(ui.fit("Fibers", look, whole), "Fibers");
        let cut = ui.fit("Non-Abelian Fibers and Wilson Loops", look, 0.5 * whole);
        assert!(cut.ends_with('…'));
        assert!(ui.width(&cut, look) <= 0.5 * whole);
    }

    #[test]
    fn a_label_is_text_on_its_baseline() {
        let mut ui = Ui::new();
        let items = ui.label("Fibers", LabelLook::PLAIN, (10.0, 20.0), 500.0);
        let first = items.first().expect("an item");
        assert!(matches!(
            first,
            Item::Text {
                origin: (10.0, 20.0),
                ..
            }
        ));
    }
}
