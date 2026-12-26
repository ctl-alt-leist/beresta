//! PDF: laid-out pages drawn through krilla.

use std::path::Path;

use krilla_svg::{SurfaceExt, SvgSettings};

use crate::document::render::svg;
use krilla::Document as PdfDocument;
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point, Rect, Size};
use krilla::image::Image;
use krilla::metadata::Metadata;
use krilla::page::PageSettings;
use krilla::paint::{Fill, Stroke};
use krilla::surface::Surface;
use krilla::text::KrillaGlyph;

use crate::document::layout::fonts::FontBook;
use crate::document::layout::pages::{Item, Page};
use crate::document::layout::units::Color;
use crate::issues::Issue;

/// Why a PDF could not be written.
#[derive(Debug, thiserror::Error)]
#[error("the PDF could not be written: {0}")]
pub struct PdfError(String);

/// What the PDF says of itself.
pub struct PdfInfo {
    /// The document's title.
    pub title: String,
    /// Its authors.
    pub authors: Vec<String>,
}

/// The bytes of a PDF of `pages`, with the images that could not be read.
///
/// # Errors
///
/// When krilla cannot finish the document, as when a font cannot be embedded.
pub fn write_pdf(
    pages: &[Page],
    size: (f32, f32),
    book: &FontBook,
    info: PdfInfo,
) -> Result<(Vec<u8>, Vec<Issue>), PdfError> {
    let mut document = PdfDocument::new();
    let mut issues = Vec::new();
    document.set_metadata(Metadata::new().title(info.title).authors(info.authors));

    for page in pages {
        let settings = PageSettings::from_wh(size.0, size.1)
            .ok_or_else(|| PdfError("the page has no size".to_owned()))?;
        let mut pdf_page = document.start_page_with(settings);
        let mut surface = pdf_page.surface();
        for item in &page.items {
            draw(&mut surface, item, book, &mut issues);
        }
        surface.finish();
        pdf_page.finish();
    }
    let bytes = document
        .finish()
        .map_err(|error| PdfError(error.to_string()))?;

    Ok((bytes, issues))
}

fn paint(color: Color) -> rgb::Color {
    rgb::Color::new(color.red, color.green, color.blue)
}

fn draw(surface: &mut Surface<'_>, item: &Item, book: &FontBook, issues: &mut Vec<Issue>) {
    match item {
        Item::Text { origin, run } => {
            let font = book.get(run.font);
            let glyphs: Vec<KrillaGlyph> = run
                .glyphs
                .iter()
                .map(|glyph| {
                    KrillaGlyph::new(
                        krilla::text::GlyphId::new(u32::from(glyph.id)),
                        glyph.advance,
                        glyph.x_offset,
                        glyph.y_offset,
                        0.0,
                        glyph.text_range.clone(),
                        None,
                    )
                })
                .collect();
            surface.set_fill(Some(Fill {
                paint: paint(run.color).into(),
                ..Fill::default()
            }));
            // A heavier glyph is filled and stroked along its outline.
            surface.set_stroke((run.stroke > 0.0).then(|| Stroke {
                paint: paint(run.color).into(),
                width: run.stroke,
                line_join: krilla::paint::LineJoin::Round,
                ..Stroke::default()
            }));
            surface.draw_glyphs(
                Point::from_xy(origin.0, origin.1),
                &glyphs,
                font.pdf.clone(),
                &run.text,
                run.size,
                false,
            );
            surface.set_stroke(None);
        }
        Item::Image { path, origin, size } => draw_image(surface, path, *origin, *size, issues),
        Item::Rule { from, to, style } => {
            let mut builder = PathBuilder::new();
            builder.move_to(from.0, from.1);
            builder.line_to(to.0, to.1);
            if let Some(path) = builder.finish() {
                surface.set_fill(None);
                surface.set_stroke(Some(Stroke {
                    paint: paint(style.color).into(),
                    width: style.width,
                    ..Stroke::default()
                }));
                surface.draw_path(&path);
                surface.set_stroke(None);
            }
        }
        // A link draws nothing; it is only where a press follows it.
        Item::Link { .. } => {}
        Item::Fill {
            origin,
            size,
            color,
        } => {
            let mut builder = PathBuilder::new();
            if let Some(rect) = Rect::from_xywh(origin.0, origin.1, size.0, size.1) {
                builder.push_rect(rect);
            }
            if let Some(path) = builder.finish() {
                surface.set_fill(Some(Fill {
                    paint: paint(*color).into(),
                    ..Fill::default()
                }));
                surface.draw_path(&path);
            }
        }
    }
}

/// Draws the image at `path` at `origin`, `size` across: an SVG as vector
/// paths, a JPEG or a PNG as pixels. One that cannot be read is an issue.
fn draw_image(
    surface: &mut Surface<'_>,
    path: &Path,
    origin: (f32, f32),
    size: (f32, f32),
    issues: &mut Vec<Issue>,
) {
    let placed = Size::from_wh(size.0, size.1);
    surface.push_transform(&krilla::geom::Transform::from_translate(origin.0, origin.1));
    if svg::is_svg(path) {
        match (svg::read(path), placed) {
            (Ok(tree), Some(placed)) => {
                surface.draw_svg(&tree, placed, SvgSettings::default());
            }
            (Err(error), _) => issues.push(Issue::new(path.display().to_string(), error)),
            (_, None) => {}
        }
    } else {
        let image = std::fs::read(path)
            .map_err(|error| error.to_string())
            .and_then(|data| {
                let is_jpeg = path
                    .extension()
                    .and_then(|extension| extension.to_str())
                    .is_some_and(|extension| {
                        matches!(extension.to_lowercase().as_str(), "jpg" | "jpeg")
                    });
                if is_jpeg {
                    Image::from_jpeg(data.into(), true)
                } else {
                    Image::from_png(data.into(), true)
                }
            });
        match (image, placed) {
            (Ok(image), Some(placed)) => surface.draw_image(image, placed),
            (Err(error), _) => issues.push(Issue::new(path.display().to_string(), error)),
            (_, None) => {}
        }
    }
    surface.pop();
}
