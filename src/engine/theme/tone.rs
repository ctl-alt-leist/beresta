//! The tone: how a color printed for white paper is shown in a scheme of paper and ink.
//!
//! Print's white becomes the scheme's paper and print's black its ink. Every other color is
//! placed between the two by the share of black's contrast it has on white, measured with
//! APCA, so a caption three-quarters as strong as body text in print is three-quarters as
//! strong on any paper, whichever way round the scheme is. Its hue is kept, its chroma scaled
//! by the scheme, and the neutral it sits on takes the tint of the paper and the ink, so grays
//! belong to the paper they are on. `docs/2. Developer Guide/13. Themes.md` draws why.

use crate::document::layout::units::Color;
use crate::theme::color::{
    Lab, gray_lightness, gray_luminance, strength, strength_in, text_luminance,
};

/// A paper and an ink, and how much of each color's chroma is kept.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scheme {
    /// What print's white becomes.
    pub paper: Lab,
    /// What print's black becomes.
    pub ink: Lab,
    /// The share of each color's chroma kept.
    pub chroma: f64,
}

impl Scheme {
    /// Print as it is: white paper, black ink, every color its own.
    pub const PRINT: Self = Self {
        paper: Lab {
            l: 1.0,
            a: 0.0,
            b: 0.0,
        },
        ink: Lab {
            l: 0.0,
            a: 0.0,
            b: 0.0,
        },
        chroma: 1.0,
    };

    /// Whether its ink is lighter than its paper.
    #[must_use]
    pub fn is_dark(&self) -> bool {
        self.ink.l > self.paper.l
    }

    /// Whether it shows print as it is.
    #[must_use]
    pub fn is_print(&self) -> bool {
        let near = |one: Lab, two: Lab| {
            (one.l - two.l).abs() < 1e-3
                && (one.a - two.a).abs() < 1e-3
                && (one.b - two.b).abs() < 1e-3
        };

        near(self.paper, Self::PRINT.paper)
            && near(self.ink, Self::PRINT.ink)
            && (self.chroma - 1.0).abs() < 1e-3
    }

    /// The color print's `color` becomes.
    #[must_use]
    pub fn tone(&self, color: Color) -> Color {
        if self.is_print() {
            color
        } else {
            self.tone_lab(Lab::from_color(color)).to_color()
        }
    }

    /// The OKLab color print's `lab` becomes, before the gamut is minded.
    #[must_use]
    pub fn tone_lab(&self, lab: Lab) -> Lab {
        // How far toward black the color stands from white: its gray's share of black's
        // contrast on white.
        let black = strength(0.0, 1.0);
        let share = (strength(gray_luminance(lab.l), 1.0) / black).clamp(0.0, 1.0);
        // In the scheme's polarity, from the paper's own strength, which APCA's unequal
        // exponents leave a little off zero, to the ink's.
        let is_dark = self.is_dark();
        let paper_y = gray_luminance(self.paper.l);
        let bare = strength_in(paper_y, paper_y, is_dark);
        let full = strength_in(gray_luminance(self.ink.l), paper_y, is_dark);
        let l = gray_lightness(text_luminance(
            bare + share * (full - bare),
            paper_y,
            is_dark,
        ));
        let span = self.ink.l - self.paper.l;
        let along = if span.abs() < 1e-6 {
            share
        } else {
            ((l - self.paper.l) / span).clamp(0.0, 1.0)
        };
        let tint = |paper: f64, ink: f64| (1.0 - along) * paper + along * ink;

        Lab {
            l,
            a: self.chroma * lab.a + tint(self.paper.a, self.ink.a),
            b: self.chroma * lab.b + tint(self.paper.b, self.ink.b),
        }
    }

    /// The paper as an sRGB color.
    #[must_use]
    pub fn paper_color(&self) -> Color {
        self.paper.to_color()
    }

    /// The ink as an sRGB color.
    #[must_use]
    pub fn ink_color(&self) -> Color {
        self.ink.to_color()
    }
}

/// The steps a side of the lookup a picture is toned through.
const SIDE: usize = 17;

/// A scheme's tone of every color, sampled on a cube of `SIDE` steps a side, through which a
/// picture's pixels are toned by trilinear lookup: a picture has millions of pixels, and the
/// tone is smooth.
pub struct Table {
    samples: Vec<[f32; 3]>,
}

impl Table {
    /// The table of `scheme`'s tone.
    #[must_use]
    pub fn new(scheme: &Scheme) -> Self {
        let step = |n: usize| {
            // A step of a 17-step side is far inside u8.
            #[allow(clippy::cast_possible_truncation)]
            let value = (n * 255 / (SIDE - 1)) as u8;

            value
        };
        let mut samples = Vec::with_capacity(SIDE * SIDE * SIDE);
        for r in 0..SIDE {
            for g in 0..SIDE {
                for b in 0..SIDE {
                    let toned = scheme.tone(Color {
                        red: step(r),
                        green: step(g),
                        blue: step(b),
                    });
                    samples.push([
                        f32::from(toned.red),
                        f32::from(toned.green),
                        f32::from(toned.blue),
                    ]);
                }
            }
        }

        Self { samples }
    }

    /// Tones one pixel, its channels from 0 to 255.
    #[must_use]
    pub fn tone(&self, pixel: [u8; 3]) -> [u8; 3] {
        #[allow(clippy::cast_precision_loss)]
        let scale = (SIDE - 1) as f32 / 255.0;
        let place = |channel: u8| {
            let position = f32::from(channel) * scale;
            // The floor of a position within the cube is a small whole number.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let low = (position.floor() as usize).min(SIDE - 2);
            #[allow(clippy::cast_precision_loss)]
            let fraction = position - low as f32;
            (low, fraction)
        };
        let (r, fr) = place(pixel[0]);
        let (g, fg) = place(pixel[1]);
        let (b, fb) = place(pixel[2]);
        let at = |dr: usize, dg: usize, db: usize| {
            self.samples[((r + dr) * SIDE + g + dg) * SIDE + b + db]
        };
        let mut toned = [0u8; 3];
        for (n, value) in toned.iter_mut().enumerate() {
            let along_b = |dr, dg| at(dr, dg, 0)[n] * (1.0 - fb) + at(dr, dg, 1)[n] * fb;
            let along_g = |dr| along_b(dr, 0) * (1.0 - fg) + along_b(dr, 1) * fg;
            let mixed = along_g(0) * (1.0 - fr) + along_g(1) * fr;
            // Rounded within 0..=255.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let byte = mixed.round().clamp(0.0, 255.0) as u8;
            *value = byte;
        }

        toned
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::color::contrast;

    fn hex(text: &str) -> Color {
        Color::parse(text).expect("a color")
    }

    fn scheme(paper: &str, ink: &str, chroma: f64) -> Scheme {
        Scheme {
            paper: Lab::from_color(hex(paper)),
            ink: Lab::from_color(hex(ink)),
            chroma,
        }
    }

    #[test]
    fn print_is_shown_as_it_is() {
        for text in ["#1a3a5c", "#c9dcf2", "#fe640b", "#ffffff", "#000000"] {
            assert_eq!(Scheme::PRINT.tone(hex(text)), hex(text));
        }
        let nearly = scheme("#ffffff", "#000000", 1.0);
        assert_eq!(nearly.tone(hex("#4a7298")), hex("#4a7298"));
    }

    #[test]
    fn white_becomes_the_paper_and_black_the_ink() {
        let dark = scheme("#1c1b1a", "#e8e4de", 0.9);
        assert!(dark.is_dark());
        let close = |one: Color, two: Color| {
            one.red.abs_diff(two.red) <= 1
                && one.green.abs_diff(two.green) <= 1
                && one.blue.abs_diff(two.blue) <= 1
        };
        assert!(close(dark.tone(hex("#ffffff")), hex("#1c1b1a")));
        assert!(close(dark.tone(hex("#000000")), hex("#e8e4de")));
    }

    #[test]
    fn a_color_keeps_its_share_of_the_contrast_of_body_text() {
        let print = scheme("#ffffff", "#000000", 1.0);
        let dark = scheme("#1c1b1a", "#e8e4de", 1.0);
        let caption = hex("#6b6b6b");
        let share = |chosen: &Scheme| {
            let paper = chosen.paper_color();
            contrast(chosen.tone(caption), paper) / contrast(chosen.ink_color(), paper)
        };
        assert!(
            (share(&print) - share(&dark)).abs() < 0.05,
            "{} against {}",
            share(&print),
            share(&dark)
        );
    }

    #[test]
    fn a_color_keeps_its_hue() {
        let dark = scheme("#1c1b1a", "#e8e4de", 0.9);
        for text in ["#1a3a5c", "#b42318", "#40a02b"] {
            let before = Lab::from_color(hex(text)).polar();
            let after = Lab::from_color(dark.tone(hex(text))).polar();
            let turned = (after.h - before.h + 180.0).rem_euclid(360.0) - 180.0;
            assert!(turned.abs() < 8.0, "{text}: {before:?} to {after:?}");
            assert!(after.l > before.l, "{text} is lighter on dark paper");
        }
    }

    #[test]
    fn the_table_tones_as_the_scheme_does() {
        let soft = scheme("#3a332c", "#eadfcd", 0.8);
        let table = Table::new(&soft);
        for text in ["#ffffff", "#000000", "#4a7298", "#e1e6eb", "#888888"] {
            let color = hex(text);
            let direct = soft.tone(color);
            let looked = table.tone([color.red, color.green, color.blue]);
            let off = [
                direct.red.abs_diff(looked[0]),
                direct.green.abs_diff(looked[1]),
                direct.blue.abs_diff(looked[2]),
            ];
            assert!(off.iter().all(|channel| *channel <= 6), "{text}: {off:?}");
        }
    }
}
