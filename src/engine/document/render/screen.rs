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
use crate::theme::{Scheme, Table};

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
///
/// Every color it paints is toned through its scheme first, so the page and
/// the chrome around it, both written in print's colors, are shown in the
/// paper and ink the appearance chooses. Pictures are toned too, except
/// photographs, which keep their own colors.
pub struct Painter {
    // Each prepared font holds its bytes, so a key's address is not reused
    // by another face while the painter keeps it.
    fonts: HashMap<FaceKey, FontData>,
    images: HashMap<PathBuf, Option<ImageData>>,
    /// The scheme colors are toned through.
    scheme: Scheme,
    /// Each color toned so far through the scheme.
    toned: HashMap<Color, Color>,
    /// The scheme the pictures are toned through, which may lag the
    /// colors' while the slider moves, and each picture toned through it.
    picture_scheme: Scheme,
    toned_pictures: HashMap<PathBuf, ImageData>,
    /// Whether colors are drawn as they are, untoned, for the moment.
    is_as_is: bool,
    /// The window's own colors the theme dresses, each with the color it is
    /// drawn in, in place of its tone.
    dress: HashMap<Color, Color>,
}

impl Default for Painter {
    fn default() -> Self {
        Self {
            fonts: HashMap::new(),
            images: HashMap::new(),
            scheme: Scheme::PRINT,
            toned: HashMap::new(),
            picture_scheme: Scheme::PRINT,
            toned_pictures: HashMap::new(),
            is_as_is: false,
            dress: HashMap::new(),
        }
    }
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

    /// Tones every color through `scheme` from now on, and the pictures too
    /// when `with_pictures`: toning a picture takes a moment, so while the
    /// slider moves they keep the tone they had and follow once it rests.
    pub fn set_scheme(&mut self, scheme: Scheme, with_pictures: bool) {
        if scheme != self.scheme {
            self.scheme = scheme;
            self.toned.clear();
        }
        if with_pictures && scheme != self.picture_scheme {
            self.picture_scheme = scheme;
            self.toned_pictures.clear();
        }
    }

    /// The scheme colors are toned through.
    #[must_use]
    pub fn scheme(&self) -> Scheme {
        self.scheme
    }

    /// Draws each of the window's own colors in `dress` in the color it is
    /// paired with, as [`crate::theme::Theme::dress`] gives them, in place
    /// of its tone.
    pub fn set_dress(&mut self, dress: Vec<(Color, Color)>) {
        self.dress = dress.into_iter().collect();
    }

    /// `color` as the scheme shows it, or as the theme dresses it.
    pub fn tone(&mut self, color: Color) -> Color {
        let scheme = self.scheme;
        let dressed = self.dress.get(&color).copied();
        if self.is_as_is {
            color
        } else if let Some(dressed) = dressed {
            dressed
        } else {
            *self
                .toned
                .entry(color)
                .or_insert_with(|| scheme.tone(color))
        }
    }

    /// Draws one item in its own colors, untoned: what shows a scheme
    /// itself, as a swatch does.
    pub fn draw_item_as_is(
        &mut self,
        scene: &mut Scene,
        item: &Item,
        book: &FontBook,
        transform: Affine,
    ) {
        self.is_as_is = true;
        self.draw_item(scene, item, book, transform);
        self.is_as_is = false;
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
        let ground = self.tone(PAPER);
        scene.fill(Fill::NonZero, transform, paint(ground), None, &paper);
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
        self.toned_pictures.retain(|path, _| !paths.contains(path));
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
                let color = self.tone(run.color);
                let font = self.font(run.font, book);
                let mut pen = origin.0;
                let glyphs: Vec<vello::Glyph> = run
                    .glyphs
                    .iter()
                    .map(|glyph| {
                        let placed = vello::Glyph {
                            id: u32::from(glyph.id),
                            x: pen + glyph.x_offset * run.size,
                            y: origin.1 - glyph.y_offset * run.size,
                        };
                        pen += glyph.advance * run.size;
                        placed
                    })
                    .collect();
                scene
                    .draw_glyphs(&font)
                    .font_size(run.size)
                    .transform(transform)
                    .brush(paint(color))
                    .draw(Fill::NonZero, glyphs.iter().copied());
                // A heavier glyph is stroked along its outline as well.
                if run.stroke > 0.0 {
                    let stroke = vello::kurbo::Stroke::new(f64::from(run.stroke))
                        .with_join(vello::kurbo::Join::Round);
                    scene
                        .draw_glyphs(&font)
                        .font_size(run.size)
                        .transform(transform)
                        .brush(paint(color))
                        .draw(&stroke, glyphs.iter().copied());
                }
            }
            Item::Image { path, origin, size } => {
                if let Some(image) = self.picture(path) {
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
                let color = self.tone(style.color);
                scene.stroke(&stroke, transform, paint(color), None, &line);
            }
            // A link draws nothing; it is only where a press follows it.
            Item::Link { .. } => {}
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
                let color = self.tone(*color);
                scene.fill(Fill::NonZero, transform, paint(color), None, &rect);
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

    /// The picture at `path` as the scheme shows it: toned, unless it is
    /// a photograph or the scheme is print's.
    fn picture(&mut self, path: &Path) -> Option<ImageData> {
        let scheme = self.picture_scheme;
        let original = self.image(path)?.clone();
        let picture = if scheme.is_print() || is_photograph(path) {
            original
        } else {
            self.toned_pictures
                .entry(path.to_owned())
                .or_insert_with(|| toned(&original, &scheme))
                .clone()
        };

        Some(picture)
    }

    fn image(&mut self, path: &Path) -> Option<&ImageData> {
        self.images
            .entry(path.to_owned())
            .or_insert_with(|| decode(path))
            .as_ref()
    }
}

/// Whether the picture at `path` is a photograph, by the house's rule that
/// photographs are JPEGs and drawings SVGs or PNGs.
fn is_photograph(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| matches!(extension.to_ascii_lowercase().as_str(), "jpg" | "jpeg"))
}

/// `picture` toned through `scheme`, pixel by pixel through its table. A
/// premultiplied pixel is toned as the color it stands for.
fn toned(picture: &ImageData, scheme: &Scheme) -> ImageData {
    let table = Table::new(scheme);
    let is_premultiplied = matches!(picture.alpha_type, ImageAlphaType::AlphaPremultiplied);
    let mut pixels = picture.data.data().to_vec();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = pixel[3];
        if alpha == 0 {
            continue;
        }
        let straight = |channel: u8| {
            if is_premultiplied {
                let value = u32::from(channel) * 255 / u32::from(alpha);
                u8::try_from(value.min(255)).unwrap_or(u8::MAX)
            } else {
                channel
            }
        };
        let color = table.tone([straight(pixel[0]), straight(pixel[1]), straight(pixel[2])]);
        for (channel, value) in pixel.iter_mut().zip(color) {
            *channel = if is_premultiplied {
                u8::try_from(u32::from(value) * u32::from(alpha) / 255).unwrap_or(u8::MAX)
            } else {
                value
            };
        }
    }
    let data: Arc<dyn AsRef<[u8]> + Send + Sync> = Arc::new(pixels);

    ImageData {
        data: Blob::new(data),
        ..picture.clone()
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

    #[test]
    fn a_dressed_color_is_drawn_as_the_theme_says_and_the_rest_toned() {
        let mut painter = Painter::new();
        let theme = crate::theme::Theme::beresta();
        painter.set_scheme(theme.scheme_at(0.0), false);
        let own = Color::parse("#f4f2ee").expect("a color");
        let other = Color::parse("#3d3935").expect("a color");
        let dressed = Color::parse("#073642").expect("a color");
        painter.set_dress(vec![(own, dressed)]);
        assert_eq!(painter.tone(own), dressed);
        assert_eq!(painter.tone(other), theme.scheme_at(0.0).tone(other));
        painter.set_dress(Vec::new());
        assert_eq!(painter.tone(own), theme.scheme_at(0.0).tone(own));
    }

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
