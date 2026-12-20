//! Drawing pages to a screen, through Vello: the same items the PDF writer
//! draws, into a scene the GPU renders. Coordinates stay in points; the
//! caller's transform scales them to pixels and places the page.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use vello::Scene;
use vello::kurbo::{Affine, Line, Rect, Stroke};
use vello::peniko::{
    Blob, Color as Paint, Fill, FontData, ImageAlphaType, ImageBrush, ImageData, ImageFormat,
};

use crate::document::layout::fonts::{FontBook, FontId};
use crate::document::layout::pages::{Item, Page};
use crate::document::layout::units::Color;
use crate::document::render::svg;

/// The color of a page.
pub const PAPER: Color = Color {
    red: 255,
    green: 255,
    blue: 255,
};

/// A face as the painter knows it: its file's bytes, by where they are
/// held, and its index within a collection. A `FontId` names a face only
/// within its own book, and one painter draws from several books.
type FaceKey = (usize, u32);

/// Draws pages, keeping each font and image it has prepared for the GPU so
/// a page drawn again costs only its items.
#[derive(Default)]
pub struct Painter {
    // Each prepared font holds its bytes, so a key's address is not reused
    // by another face while the painter keeps it.
    fonts: HashMap<FaceKey, FontData>,
    images: HashMap<PathBuf, Option<ImageData>>,
}

/// A color as Vello takes it.
#[must_use]
pub fn paint(color: Color) -> Paint {
    Paint::from_rgb8(color.red, color.green, color.blue)
}

impl Painter {
    /// A painter with nothing prepared.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Draws `page`, of `size` in points, onto `scene` through `transform`:
    /// the paper, then its items in order.
    pub fn draw_page(
        &mut self,
        scene: &mut Scene,
        page: &Page,
        size: (f32, f32),
        book: &FontBook,
        transform: Affine,
    ) {
        let paper = Rect::new(0.0, 0.0, f64::from(size.0), f64::from(size.1));
        scene.fill(Fill::NonZero, transform, paint(PAPER), None, &paper);
        for item in &page.items {
            self.draw_item(scene, item, book, transform);
        }
    }

    /// Holds the picture encoded in `bytes` under `name`, as though read
    /// from a file of that name, so a picture built into a program is drawn
    /// as an image at that path is. Bytes that are not a picture leave
    /// nothing to draw.
    pub fn hold(&mut self, name: &Path, bytes: &[u8]) {
        let decoded = image::load_from_memory(bytes)
            .ok()
            .map(|picture| raster(picture.into_rgba8()));
        self.images.insert(name.to_owned(), decoded);
    }

    /// Lets go of the images at `paths`, so each is read again from its
    /// file where it is next drawn.
    pub fn forget(&mut self, paths: &[PathBuf]) {
        self.images.retain(|path, _| !paths.contains(path));
    }

    /// Draws one item.
    pub fn draw_item(
        &mut self,
        scene: &mut Scene,
        item: &Item,
        book: &FontBook,
        transform: Affine,
    ) {
        match item {
            Item::Text { origin, run } => {
                let font = self.font(run.font, book);
                let mut pen = origin.0;
                let glyphs = run.glyphs.iter().map(|glyph| {
                    let placed = vello::Glyph {
                        id: u32::from(glyph.id),
                        x: pen + glyph.x_offset * run.size,
                        y: origin.1 - glyph.y_offset * run.size,
                    };
                    pen += glyph.advance * run.size;
                    placed
                });
                scene
                    .draw_glyphs(&font)
                    .font_size(run.size)
                    .transform(transform)
                    .brush(paint(run.color))
                    .draw(Fill::NonZero, glyphs);
            }
            Item::Image { path, origin, size } => {
                if let Some(image) = self.image(path) {
                    let scale_x = f64::from(size.0) / f64::from(image.width);
                    let scale_y = f64::from(size.1) / f64::from(image.height);
                    let placed = transform
                        * Affine::translate((f64::from(origin.0), f64::from(origin.1)))
                        * Affine::scale_non_uniform(scale_x, scale_y);
                    scene.draw_image(&ImageBrush::new(image.clone()), placed);
                }
            }
            Item::Rule { from, to, style } => {
                let line = Line::new(
                    (f64::from(from.0), f64::from(from.1)),
                    (f64::from(to.0), f64::from(to.1)),
                );
                let stroke = Stroke::new(f64::from(style.width));
                scene.stroke(&stroke, transform, paint(style.color), None, &line);
            }
            Item::Fill {
                origin,
                size,
                color,
            } => {
                let rect = Rect::new(
                    f64::from(origin.0),
                    f64::from(origin.1),
                    f64::from(origin.0 + size.0),
                    f64::from(origin.1 + size.1),
                );
                scene.fill(Fill::NonZero, transform, paint(*color), None, &rect);
            }
        }
    }

    fn font(&mut self, id: FontId, book: &FontBook) -> FontData {
        let loaded = book.get(id);
        let key = (Arc::as_ptr(&loaded.data) as usize, loaded.index);

        self.fonts
            .entry(key)
            .or_insert_with(|| {
                let data: Arc<dyn AsRef<[u8]> + Send + Sync> = loaded.data.clone();
                FontData::new(Blob::new(data), loaded.index)
            })
            .clone()
    }

    fn image(&mut self, path: &Path) -> Option<&ImageData> {
        self.images
            .entry(path.to_owned())
            .or_insert_with(|| decode(path))
            .as_ref()
    }
}

/// The most pixels an SVG is drawn to along its longer side, enough for a
/// figure across a large window at a high zoom.
const SVG_PIXELS: f32 = 2400.0;

/// An image file decoded to pixels, or none when it cannot be read: an SVG
/// is drawn to pixels first.
fn decode(path: &Path) -> Option<ImageData> {
    if svg::is_svg(path) {
        vector(path)
    } else {
        image::open(path)
            .ok()
            .map(|picture| raster(picture.into_rgba8()))
    }
}

/// An SVG drawn to pixels, its longer side `SVG_PIXELS` across.
fn vector(path: &Path) -> Option<ImageData> {
    let tree = svg::read(path).ok()?;
    let size = tree.size();
    let scale = SVG_PIXELS / size.width().max(size.height());
    let pixels = size.to_int_size().scale_by(scale)?;
    let mut canvas = resvg::tiny_skia::Pixmap::new(pixels.width(), pixels.height())?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut canvas.as_mut(),
    );
    let (width, height) = (canvas.width(), canvas.height());
    let data: Arc<dyn AsRef<[u8]> + Send + Sync> = Arc::new(canvas.take());

    // The canvas holds premultiplied color; the brush is told so.
    Some(ImageData {
        data: Blob::new(data),
        format: ImageFormat::Rgba8,
        alpha_type: ImageAlphaType::AlphaPremultiplied,
        width,
        height,
    })
}

/// A picture's pixels as the brush takes them.
fn raster(pixels: image::RgbaImage) -> ImageData {
    let (width, height) = pixels.dimensions();
    let data: Arc<dyn AsRef<[u8]> + Send + Sync> = Arc::new(pixels.into_raw());

    ImageData {
        data: Blob::new(data),
        format: ImageFormat::Rgba8,
        alpha_type: ImageAlphaType::Alpha,
        width,
        height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::layout::style::FontChoice;

    fn book_with(family: &str) -> (FontBook, Option<FontId>) {
        let mut book = FontBook::new();
        let id = book.resolve(&FontChoice {
            families: vec![family.to_owned()],
            weight: 400,
            italic: false,
        });

        (book, id)
    }

    #[test]
    fn an_svg_is_drawn_to_pixels_at_its_shape_with_its_alpha_premultiplied() {
        let folder = tempfile::tempdir().expect("a temporary directory");
        let path = folder.path().join("wide.svg");
        std::fs::write(
            &path,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="100"><rect width="400" height="100" fill="red" fill-opacity="0.5"/></svg>"#,
        )
        .expect("written");
        let image = decode(&path).expect("it is drawn");
        assert_eq!((image.width, image.height), (2400, 600));
        assert!(matches!(
            image.alpha_type,
            ImageAlphaType::AlphaPremultiplied
        ));
        let first = &image.data.data()[..4];
        // Half-covered red: red premultiplied by its alpha.
        assert!(
            first[0].abs_diff(first[3]) <= 1 && first[3] > 100,
            "{first:?}"
        );
        std::fs::write(&path, "no svg").expect("written");
        assert!(decode(&path).is_none());
    }

    #[test]
    fn an_image_forgotten_is_read_again_from_its_file() {
        let folder = tempfile::tempdir().expect("a temporary directory");
        let path = folder.path().join("box.svg");
        let svg = |width: u32| {
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="100"><rect width="{width}" height="100"/></svg>"#
            )
        };
        std::fs::write(&path, svg(400)).expect("written");
        let mut painter = Painter::new();
        let height = |painter: &mut Painter| painter.image(&path).map(|image| image.height);
        assert_eq!(height(&mut painter), Some(600));
        std::fs::write(&path, svg(100)).expect("written");
        assert_eq!(height(&mut painter), Some(600), "held until forgotten");
        painter.forget(&[folder.path().join("other.svg")]);
        assert_eq!(height(&mut painter), Some(600));
        painter.forget(std::slice::from_ref(&path));
        assert_eq!(height(&mut painter), Some(2400), "a square drawn again");
    }

    #[test]
    fn the_same_font_id_in_two_books_draws_each_books_face() {
        let (serif, serif_id) = book_with("serif");
        let (sans, sans_id) = book_with("sans-serif");
        let mut painter = Painter::new();
        if let (Some(serif_id), Some(sans_id)) = (serif_id, sans_id) {
            // Both books' first face has the same id.
            assert_eq!(serif_id, sans_id);
            assert_ne!(
                serif.get(serif_id).data.as_slice(),
                sans.get(sans_id).data.as_slice()
            );
            let first = painter.font(serif_id, &serif);
            let second = painter.font(sans_id, &sans);
            assert_ne!(first.data.data(), second.data.data());
        }
    }
}
