//! A specimen sheet of math, for looking at where the typesetter puts things.
//!
//! ```text
//! cargo run --example specimen -- formulas.txt specimen.pdf [size] [math font]
//! ```
//!
//! The math font is STIX Two Math, the default, unless named; STIX Two Math
//! takes its display integrals from STIX Integrals D, as the default profile
//! does.
//!
//! Each line of the formulas file is one formula, set in display style; a
//! line starting `inline:` is set in text style, and `#` starts a comment.
//! Every row shows the TeX, the formula with its geometry drawn over it
//! (atom boxes in blue, glyph ink in red, the baseline in each box, the math
//! axis in green), and the formula clean, beside a line of body text at the
//! same size, so the math can be judged against the text around it.

use std::path::PathBuf;

use pinax::document::layout::fonts::{FontBook, FontId};
use pinax::document::layout::pages::{Item, Page};
use pinax::document::layout::style::{Align, FontChoice, RuleStyle};
use pinax::document::layout::text::{Piece, Setter, TextLook};
use pinax::document::layout::units::Color;
use pinax::document::math::layout::{MathSettings, Typesetter};
use pinax::document::render::pdf::{PdfInfo, write_pdf};
use pinax::document::tex::parse::parse;

const PAGE: (f32, f32) = (842.0, 595.0);
const MARGIN: f32 = 36.0;
const BLACK: Color = Color {
    red: 0,
    green: 0,
    blue: 0,
};
const AXIS: Color = Color {
    red: 0x20,
    green: 0xa0,
    blue: 0x40,
};
const GRAY: Color = Color {
    red: 0x80,
    green: 0x80,
    blue: 0x80,
};

fn font(family: &str, italic: bool) -> FontChoice {
    FontChoice {
        families: vec![family.to_owned(), "serif".to_owned()],
        weight: 400,
        italic,
    }
}

/// `text` set on one line with its baseline's left end at `origin`, and its width.
fn text_items(
    setter: &mut Setter,
    text: &str,
    look: &TextLook,
    origin: (f32, f32),
) -> (Vec<Item>, f32) {
    let mut items = Vec::new();
    let mut width = 0.0;
    for line in setter.set(
        &[Piece::Text(text.to_owned(), look.clone())],
        PAGE.0,
        0.0,
        Align::Left,
    ) {
        width += line.width;
        items.extend(line.runs.into_iter().map(|placed| Item::Text {
            origin: (origin.0 + placed.x, origin.1),
            run: placed.run,
        }));
    }

    (items, width)
}

/// The math font named by the fourth argument, STIX Two Math when none
/// is, and for STIX Two Math the integral font when it is installed.
fn math_fonts(
    book: &mut FontBook,
    arguments: &[String],
) -> Result<(FontId, Option<FontId>), String> {
    let family = arguments.get(3).map_or("STIX Two Math", String::as_str);
    let math_font = book
        .resolve(&font(family, false))
        .ok_or_else(|| format!("{family} is not installed"))?;
    let integral_font = if family == "STIX Two Math" {
        book.resolve(&font("STIXIntegralsD", false))
    } else {
        None
    };

    Ok((math_font, integral_font))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let source = PathBuf::from(arguments.first().ok_or("give a formulas file")?);
    let output = PathBuf::from(arguments.get(1).ok_or("give an output path")?);
    let size: f32 = arguments.get(2).map_or(Ok(24.0), |size| size.parse())?;
    let text = std::fs::read_to_string(&source)?;
    let mut book = FontBook::new();
    let (math_font, integral_font) = math_fonts(&mut book, &arguments)?;
    let text_font = font("Times New Roman", false);
    let label_look = TextLook {
        font: font("Menlo", false),
        size: 7.0,
        color: GRAY,
        rise: 0.0,
    };
    let body_look = TextLook {
        font: text_font.clone(),
        size,
        color: BLACK,
        rise: 0.0,
    };

    let mut pages = Vec::new();
    let mut page = Page::default();
    let mut y = MARGIN;

    for line in text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
    {
        let (tex, is_display) = line
            .strip_prefix("inline:")
            .map_or((line, true), |tex| (tex.trim(), false));
        let settings = MathSettings {
            math_font,
            integral_font,
            text_font: text_font.clone(),
            letter_font: None,
            size,
            color: BLACK,
        };
        let nodes = parse(tex);
        let (outlined, clean, axis, errors) = {
            let mut typesetter = Typesetter::new(&mut book, &settings);
            typesetter.outlines = true;
            let outlined = typesetter.set(&nodes, is_display);
            typesetter.outlines = false;
            let clean = typesetter.set(&nodes, is_display);
            (outlined, clean, typesetter.axis(), typesetter.errors)
        };
        let height = outlined.ascent + outlined.descent + 0.6 * size + 12.0;
        if y + height > PAGE.1 - MARGIN && !page.items.is_empty() {
            pages.push(std::mem::take(&mut page));
            y = MARGIN;
        }

        let mut label = tex.to_owned();
        if !errors.is_empty() {
            label = format!("{label}   [{}]", errors.join("; "));
        }
        let mut setter = Setter {
            book: &mut book,
            hyphenates: false,
        };
        page.items
            .extend(text_items(&mut setter, &label, &label_look, (MARGIN, y + 7.0)).0);
        let baseline = y + 12.0 + outlined.ascent;
        let width = outlined.width;
        page.items.push(Item::Rule {
            from: (MARGIN - 6.0, baseline - axis),
            to: (MARGIN + width + 6.0, baseline - axis),
            style: RuleStyle {
                width: 0.2,
                color: AXIS,
            },
        });
        page.items.extend(outlined.page_items(MARGIN, baseline));

        // The clean formula between two words of body text, to judge sizes.
        let gap = 0.3 * size;
        let mut x = MARGIN + width + 3.0 * size;
        let (before, before_width) = text_items(&mut setter, "text", &body_look, (x, baseline));
        page.items.extend(before);
        x += before_width + gap;
        let clean_width = clean.width;
        page.items.extend(clean.page_items(x, baseline));
        x += clean_width + gap;
        page.items
            .extend(text_items(&mut setter, "Hxy", &body_look, (x, baseline)).0);
        y += height;
    }
    pages.push(page);

    let (pdf, _) = write_pdf(
        &pages,
        PAGE,
        &book,
        PdfInfo {
            title: "Math specimen".to_owned(),
            authors: Vec::new(),
        },
    )?;
    std::fs::write(&output, pdf)?;
    println!("wrote {} ({} pages)", output.display(), pages.len());

    Ok(())
}
