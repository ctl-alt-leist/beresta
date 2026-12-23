//! Color science for the themes: sRGB, OKLab and its polar form OKLCH, APCA's contrast, and
//! bringing a color into the sRGB gamut. The same functions, in Python, are in
//! `docs/+code/color.py`, where the reasoning behind them is drawn.

use crate::document::layout::units::Color;

/// A color in OKLab: lightness from 0 (black) to 1 (white), and the green-red and blue-yellow
/// opponent axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lab {
    /// Lightness.
    pub l: f64,
    /// Green (negative) to red (positive).
    pub a: f64,
    /// Blue (negative) to yellow (positive).
    pub b: f64,
}

/// A color in OKLCH: lightness, chroma, and hue in degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lch {
    /// Lightness.
    pub l: f64,
    /// Chroma.
    pub c: f64,
    /// Hue, in degrees.
    pub h: f64,
}

/// An sRGB channel's value from 0 to 1, its transfer function undone.
fn to_linear(value: f64) -> f64 {
    if value <= 0.040_45 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

/// A linear channel's value with sRGB's transfer function applied.
fn from_linear(value: f64) -> f64 {
    if value <= 0.003_130_8 {
        12.92 * value
    } else {
        1.055 * value.max(0.0).powf(1.0 / 2.4) - 0.055
    }
}

/// A channel from 0 to 255 as a share.
fn share(channel: u8) -> f64 {
    f64::from(channel) / 255.0
}

/// A share as a channel, clipped into the byte.
fn channel(value: f64) -> u8 {
    // Clamped into 0..=255 first, so the cast loses nothing.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let byte = (value.clamp(0.0, 1.0) * 255.0).round() as u8;

    byte
}

impl Lab {
    /// The OKLab of an sRGB color.
    #[must_use]
    pub fn from_color(color: Color) -> Self {
        let (red, green, blue) = (
            to_linear(share(color.red)),
            to_linear(share(color.green)),
            to_linear(share(color.blue)),
        );
        // The cone responses, long, medium, and short, compressed.
        let long =
            (0.412_221_470_8 * red + 0.536_332_536_3 * green + 0.051_445_992_9 * blue).cbrt();
        let medium =
            (0.211_903_498_2 * red + 0.680_699_545_1 * green + 0.107_396_956_6 * blue).cbrt();
        let short =
            (0.088_302_461_9 * red + 0.281_718_837_6 * green + 0.629_978_700_5 * blue).cbrt();

        Self {
            l: 0.210_454_255_3 * long + 0.793_617_785 * medium - 0.004_072_046_8 * short,
            a: 1.977_998_495_1 * long - 2.428_592_205 * medium + 0.450_593_709_9 * short,
            b: 0.025_904_037_1 * long + 0.782_771_766_2 * medium - 0.808_675_766 * short,
        }
    }

    /// Its linear sRGB, unclipped, so a color outside the gamut has a channel outside [0, 1].
    #[must_use]
    pub fn linear(self) -> [f64; 3] {
        let long = (self.l + 0.396_337_777_4 * self.a + 0.215_803_757_3 * self.b).powi(3);
        let medium = (self.l - 0.105_561_345_8 * self.a - 0.063_854_172_8 * self.b).powi(3);
        let short = (self.l - 0.089_484_177_5 * self.a - 1.291_485_548 * self.b).powi(3);

        [
            4.076_741_662_1 * long - 3.307_711_591_3 * medium + 0.230_969_929_2 * short,
            -1.268_438_004_6 * long + 2.609_757_401_1 * medium - 0.341_319_396_5 * short,
            -0.004_196_086_3 * long - 0.703_418_614_7 * medium + 1.707_614_701 * short,
        ]
    }

    /// Whether it lies within the sRGB cube.
    #[must_use]
    pub fn is_in_gamut(self) -> bool {
        const TOLERANCE: f64 = 1e-4;

        self.linear()
            .iter()
            .all(|value| (-TOLERANCE..=1.0 + TOLERANCE).contains(value))
    }

    /// The sRGB color nearest it: its chroma lowered at its own lightness and hue, by
    /// bisection, until it fits the gamut, the least change that keeps both.
    #[must_use]
    pub fn to_color(self) -> Color {
        let l = self.l.clamp(0.0, 1.0);
        let scaled = |scale: f64| Self {
            l,
            a: scale * self.a,
            b: scale * self.b,
        };
        let fitted = if scaled(1.0).is_in_gamut() {
            scaled(1.0)
        } else {
            let (mut low, mut high) = (0.0, 1.0);
            for _ in 0..16 {
                let middle = f64::midpoint(low, high);
                if scaled(middle).is_in_gamut() {
                    low = middle;
                } else {
                    high = middle;
                }
            }
            scaled(low)
        };
        let [r, g, b] = fitted.linear();

        Color {
            red: channel(from_linear(r)),
            green: channel(from_linear(g)),
            blue: channel(from_linear(b)),
        }
    }

    /// Its polar form.
    #[must_use]
    pub fn polar(self) -> Lch {
        Lch {
            l: self.l,
            c: self.a.hypot(self.b),
            h: self.b.atan2(self.a).to_degrees().rem_euclid(360.0),
        }
    }
}

impl Lch {
    /// Its rectangular form.
    #[must_use]
    pub fn rectangular(self) -> Lab {
        let angle = self.h.to_radians();

        Lab {
            l: self.l,
            a: self.c * angle.cos(),
            b: self.c * angle.sin(),
        }
    }
}

/// APCA's screen luminance of an sRGB color: a simple 2.4 power of each channel, weighted,
/// then softly clamped near black.
#[must_use]
pub fn screen_luminance(color: Color) -> f64 {
    let y = 0.212_672_9 * share(color.red).powf(2.4)
        + 0.715_152_2 * share(color.green).powf(2.4)
        + 0.072_175 * share(color.blue).powf(2.4);

    if y < 0.022 {
        y + (0.022 - y).powf(1.414)
    } else {
        y
    }
}

/// APCA's contrast of text of screen luminance `text` on paper of `paper` before its offset
/// and its cutoff, signed by polarity, positive for dark on light: smooth through zero, so
/// the faintest tint of a background keeps a little.
#[must_use]
pub fn strength(text: f64, paper: f64) -> f64 {
    if paper >= text {
        1.14 * (paper.powf(0.56) - text.powf(0.57))
    } else {
        1.14 * (paper.powf(0.65) - text.powf(0.62))
    }
}

/// `strength` in the polarity `is_dark` names, whichever of the two is lighter.
#[must_use]
pub fn strength_in(text: f64, paper: f64, is_dark: bool) -> f64 {
    if is_dark {
        1.14 * (paper.powf(0.65) - text.powf(0.62))
    } else {
        1.14 * (paper.powf(0.56) - text.powf(0.57))
    }
}

/// The screen luminance of text whose `strength` on paper of `paper` is `signed`, in the
/// polarity `is_dark` names: `strength` solved for the text.
#[must_use]
pub fn text_luminance(signed: f64, paper: f64, is_dark: bool) -> f64 {
    if is_dark {
        (paper.powf(0.65) - signed / 1.14).max(0.0).powf(1.0 / 0.62)
    } else {
        (paper.powf(0.56) - signed / 1.14).max(0.0).powf(1.0 / 0.57)
    }
}

/// APCA's Lc of `text` on `paper`, unsigned: about 90 is ideal for body text and 75 the least
/// for it.
#[must_use]
pub fn contrast(text: Color, paper: Color) -> f64 {
    let signed = strength(screen_luminance(text), screen_luminance(paper));

    (100.0 * (signed.abs() - 0.027)).max(0.0)
}

/// The OKLab lightness of the gray whose screen luminance is `y`.
#[must_use]
pub fn gray_lightness(y: f64) -> f64 {
    to_linear(y.clamp(0.0, 1.0).powf(1.0 / 2.4)).cbrt()
}

/// The screen luminance of the gray of OKLab lightness `l`.
#[must_use]
pub fn gray_luminance(l: f64) -> f64 {
    from_linear(l.clamp(0.0, 1.0).powi(3))
        .clamp(0.0, 1.0)
        .powf(2.4)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(text: &str) -> Color {
        Color::parse(text).expect("a color")
    }

    #[test]
    fn oklab_has_white_at_one_and_black_at_zero_and_comes_back() {
        let white = Lab::from_color(hex("#ffffff"));
        assert!((white.l - 1.0).abs() < 1e-4 && white.a.abs() < 1e-4 && white.b.abs() < 1e-4);
        assert!(Lab::from_color(hex("#000000")).l.abs() < 1e-9);
        for text in ["#1a3a5c", "#c9dcf2", "#fe640b", "#8a6d3b", "#7f7f7f"] {
            let color = hex(text);
            assert_eq!(Lab::from_color(color).to_color(), color, "{text}");
            let polar = Lab::from_color(color).polar().rectangular();
            assert_eq!(polar.to_color(), color, "{text} through OKLCH");
        }
    }

    #[test]
    fn a_color_beyond_the_gamut_keeps_its_lightness_and_hue() {
        let vivid = Lch {
            l: 0.7,
            c: 0.4,
            h: 150.0,
        };
        assert!(!vivid.rectangular().is_in_gamut());
        let fitted = Lab::from_color(vivid.rectangular().to_color()).polar();
        assert!((fitted.l - 0.7).abs() < 0.01, "{fitted:?}");
        assert!((fitted.h - 150.0).abs() < 2.0, "{fitted:?}");
        assert!(fitted.c < 0.4);
    }

    #[test]
    fn apca_matches_its_published_values() {
        // The reference values of APCA 0.0.98G-4g.
        let cases = [
            ("#888888", "#ffffff", 63.06),
            ("#ffffff", "#888888", 68.54),
            ("#000000", "#aaaaaa", 58.15),
            ("#aaaaaa", "#000000", 56.24),
        ];
        for (text, paper, expected) in cases {
            let lc = contrast(hex(text), hex(paper));
            assert!((lc - expected).abs() < 0.1, "{text} on {paper}: {lc}");
        }
    }

    #[test]
    fn strength_solved_for_the_text_gives_the_text_back() {
        for (text, paper) in [(0.05, 0.9), (0.8, 0.03), (0.3, 0.31)] {
            let signed = strength(text, paper);
            let found = text_luminance(signed, paper, text > paper);
            assert!((found - text).abs() < 1e-9, "{text} on {paper}: {found}");
        }
        for y in [0.0, 0.1, 0.5, 1.0] {
            assert!((gray_luminance(gray_lightness(y)) - y).abs() < 1e-9);
        }
    }
}
