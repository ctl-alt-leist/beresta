//! Lengths, colors, and paper sizes as profiles write them, read into points.
//!
//! A point is 1/72 inch, the unit of PDF and of everything layout computes.
//! A pixel is 0.75pt and a rem 16px, as in print; an em is the current text size.

/// A length as written: an absolute amount, or a multiple of the text size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Length {
    /// Points.
    Points(f32),
    /// A multiple of the current text size.
    Ems(f32),
}

impl Length {
    /// Reads `"11pt"`, `"1.5rem"`, `"2em"`, `"2.2cm"`, `"1pc"`, `"0"`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let unit_start = text
            .find(|character: char| character.is_ascii_alphabetic() || character == '%')
            .unwrap_or(text.len());
        let amount: f32 = text[..unit_start].trim().parse().ok()?;
        let length = match &text[unit_start..] {
            "pt" => Some(Self::Points(amount)),
            "px" => Some(Self::Points(0.75 * amount)),
            // A rem is 16px and a pica 12pt: the same length.
            "rem" | "pc" => Some(Self::Points(12.0 * amount)),
            "em" => Some(Self::Ems(amount)),
            "in" => Some(Self::Points(72.0 * amount)),
            "cm" => Some(Self::Points(72.0 / 2.54 * amount)),
            "mm" => Some(Self::Points(72.0 / 25.4 * amount)),
            "" if amount == 0.0 => Some(Self::Points(0.0)),
            _ => None,
        };

        length
    }

    /// The length in points, with `em` the current text size.
    #[must_use]
    pub fn points(self, em: f32) -> f32 {
        match self {
            Self::Points(points) => points,
            Self::Ems(ems) => ems * em,
        }
    }
}

/// A color, each channel from 0 to 255.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Color {
    /// Red.
    pub red: u8,
    /// Green.
    pub green: u8,
    /// Blue.
    pub blue: u8,
}

impl Color {
    /// Black.
    pub const BLACK: Self = Self {
        red: 0,
        green: 0,
        blue: 0,
    };

    /// White, the paper's color in print.
    pub const WHITE: Self = Self {
        red: 255,
        green: 255,
        blue: 255,
    };

    /// Reads `"#1a3a5c"` or `"#abc"`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let hex = text.trim().strip_prefix('#')?;
        let channel = |digits: &str| u8::from_str_radix(digits, 16).ok();
        let color = match hex.len() {
            6 => Some(Self {
                red: channel(&hex[0..2])?,
                green: channel(&hex[2..4])?,
                blue: channel(&hex[4..6])?,
            }),
            3 => Some(Self {
                red: channel(&hex[0..1].repeat(2))?,
                green: channel(&hex[1..2].repeat(2))?,
                blue: channel(&hex[2..3].repeat(2))?,
            }),
            _ => None,
        };

        color
    }
}

/// A paper size in points, portrait: width then height. `name` is a paper
/// (`a4`, `letter`), a book's trim (`trade`, `digest`), or a size of the
/// writer's own, its width and height written `"6in x 9in"`.
#[must_use]
pub fn paper_size(name: &str) -> Option<(f32, f32)> {
    let millimeters = |width: f32, height: f32| (72.0 / 25.4 * width, 72.0 / 25.4 * height);
    let inches = |width: f32, height: f32| (72.0 * width, 72.0 * height);
    let name = name.trim().to_lowercase();
    let size = match name.as_str() {
        // ISO 216.
        "a3" => Some(millimeters(297.0, 420.0)),
        "a4" => Some(millimeters(210.0, 297.0)),
        "a5" => Some(millimeters(148.0, 210.0)),
        "a6" => Some(millimeters(105.0, 148.0)),
        "b4" => Some(millimeters(250.0, 353.0)),
        "b5" => Some(millimeters(176.0, 250.0)),
        "b6" => Some(millimeters(125.0, 176.0)),
        // North American.
        "letter" => Some(inches(8.5, 11.0)),
        "legal" => Some(inches(8.5, 14.0)),
        "tabloid" => Some(inches(11.0, 17.0)),
        "executive" => Some(inches(7.25, 10.5)),
        // Books' trims, as printers sell them.
        "pocket" => Some(inches(4.25, 6.87)),
        // Statement paper and the digest trim are one size.
        "statement" | "digest" => Some(inches(5.5, 8.5)),
        "trade" => Some(inches(6.0, 9.0)),
        "royal" => Some(millimeters(156.0, 234.0)),
        "crown-quarto" => Some(millimeters(189.0, 246.0)),
        "a-format" => Some(millimeters(110.0, 178.0)),
        "b-format" => Some(millimeters(129.0, 198.0)),
        "demy" => Some(millimeters(138.0, 216.0)),
        "textbook" => Some(inches(7.0, 10.0)),
        _ => own_size(&name),
    };

    size
}

/// A size written `"6in x 9in"`: two lengths, neither a multiple of the
/// text size, and both more than nothing.
fn own_size(text: &str) -> Option<(f32, f32)> {
    let (width, height) = text.split_once('x')?;
    let length = |text: &str| match Length::parse(text)? {
        Length::Points(points) if points > 0.0 => Some(points),
        _ => None,
    };

    Some((length(width)?, length(height)?))
}

/// A margin written as a length or as a share of the paper: `"2cm"`, or
/// `"10%"` of `across`, the paper's width for a side margin and its height
/// for the top and the bottom, so a margin so written follows the paper.
#[must_use]
pub fn margin(text: &str, across: f32) -> Option<f32> {
    let text = text.trim();
    let margin = match text.strip_suffix('%') {
        Some(share) => share
            .trim()
            .parse::<f32>()
            .ok()
            .filter(|share| (0.0..50.0).contains(share))
            .map(|share| 0.01 * share * across),
        None => Length::parse(text).map(|length| length.points(12.0)),
    };

    margin
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_in_every_unit() {
        assert_eq!(Length::parse("11pt"), Some(Length::Points(11.0)));
        assert_eq!(Length::parse("1.5rem"), Some(Length::Points(18.0)));
        assert_eq!(Length::parse("16px"), Some(Length::Points(12.0)));
        assert_eq!(
            Length::parse("2em").map(|length| length.points(10.0)),
            Some(20.0)
        );
        assert_eq!(Length::parse("0"), Some(Length::Points(0.0)));
        assert!((Length::parse("2.54cm").unwrap().points(0.0) - 72.0).abs() < 1e-3);
        assert_eq!(Length::parse("12"), None);
        assert_eq!(Length::parse("wide"), None);
    }

    #[test]
    fn colors_and_paper() {
        assert_eq!(
            Color::parse("#1a3a5c"),
            Some(Color {
                red: 0x1a,
                green: 0x3a,
                blue: 0x5c
            })
        );
        assert_eq!(Color::parse("#fff").map(|color| color.red), Some(255));
        assert_eq!(paper_size("letter"), Some((612.0, 792.0)));
        assert_eq!(paper_size("Trade"), Some((432.0, 648.0)));
        assert_eq!(paper_size("6in x 9in"), Some((432.0, 648.0)));
        assert_eq!(paper_size("15cm x 0"), None);
        assert_eq!(paper_size("2em x 9in"), None);
        assert_eq!(paper_size("folio"), None);
    }

    #[test]
    fn a_margin_is_a_length_or_a_share_of_the_paper() {
        let near = |found: Option<f32>, wanted: f32| {
            found.is_some_and(|found| (found - wanted).abs() < 1e-3)
        };
        assert!(near(margin("1in", 600.0), 72.0));
        assert!(near(margin("10%", 600.0), 60.0));
        assert!(near(margin(" 12.5 % ", 400.0), 50.0));
        assert_eq!(margin("60%", 600.0), None);
        assert_eq!(margin("wide", 600.0), None);
    }
}
