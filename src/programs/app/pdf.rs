//! A PDF shown in the app: its pages drawn to pixels as they come into
//! view, at the scale they are seen at, and let go once they leave it.

use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};
use vello::peniko::{Blob, ImageAlphaType, ImageData, ImageFormat};

/// How far the scale a page was drawn at may stray from the scale it is
/// seen at, as a fraction of it, before the page is drawn again.
const SCALE_TOLERANCE: f64 = 0.25;

/// The most pixels a page is drawn to along its longer side, which bounds
/// the memory a page takes at a high zoom.
const MOST_PIXELS: f64 = 6000.0;

/// An open PDF and the pages of it drawn so far.
pub struct PdfPages {
    /// The file.
    pub path: PathBuf,
    pdf: Pdf,
    /// Every page's size, in points, as it is shown: its crop box, turned
    /// by its rotation.
    pub sizes: Vec<(f64, f64)>,
    drawn: HashMap<usize, Drawn>,
}

/// A page drawn to pixels, and the scale it was drawn at.
struct Drawn {
    scale: f64,
    image: ImageData,
}

impl PdfPages {
    /// Reads the PDF at `path`.
    ///
    /// # Errors
    ///
    /// When the file cannot be read or is not a PDF it can make out.
    pub fn open(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
        let pdf = Pdf::new(bytes).map_err(|error| format!("{error:?}"))?;
        let sizes: Vec<(f64, f64)> = pdf
            .pages()
            .iter()
            .map(|page| {
                let (width, height) = page.render_dimensions();
                (f64::from(width), f64::from(height))
            })
            .collect();
        let opened = if sizes.is_empty() {
            Err("the PDF has no pages".to_owned())
        } else {
            Ok(Self {
                path: path.to_owned(),
                pdf,
                sizes,
                drawn: HashMap::new(),
            })
        };

        opened
    }

    /// Page `n` drawn at `scale` pixels a point, drawn now unless it was
    /// drawn already at near that scale.
    pub fn image(&mut self, n: usize, scale: f64) -> Option<&ImageData> {
        let (width, height) = self.sizes.get(n).copied().unwrap_or_default();
        let scale = scale.min(MOST_PIXELS / width.max(height).max(1.0));
        let is_stale = self
            .drawn
            .get(&n)
            .is_none_or(|drawn| (drawn.scale - scale).abs() > SCALE_TOLERANCE * scale);
        if is_stale && let Some(image) = self.draw(n, scale) {
            self.drawn.insert(n, Drawn { scale, image });
        }

        self.drawn.get(&n).map(|drawn| &drawn.image)
    }

    /// Lets go of every page drawn outside `kept`.
    pub fn keep(&mut self, kept: &Range<usize>) {
        self.drawn.retain(|n, _| kept.contains(n));
    }

    /// How many pages are drawn and held.
    #[cfg(test)]
    fn held(&self) -> usize {
        self.drawn.len()
    }

    /// Page `n` drawn to pixels at `scale`, on white.
    fn draw(&self, n: usize, scale: f64) -> Option<ImageData> {
        let page = self.pdf.pages().get(n)?;
        // The scale is bounded above by `MOST_PIXELS` a side, well inside f32.
        #[allow(clippy::cast_possible_truncation)]
        let scale = scale as f32;
        let pixmap = hayro::render(
            page,
            &RenderCache::new(),
            &InterpreterSettings::default(),
            &RenderSettings::default(),
            &PixmapSettings {
                x_scale: scale,
                y_scale: scale,
                bg_color: WHITE,
            },
        );
        let pixels: Vec<u8> = pixmap
            .data()
            .iter()
            .flat_map(|pixel| [pixel.r, pixel.g, pixel.b, pixel.a])
            .collect();
        let data: Arc<dyn AsRef<[u8]> + Send + Sync> = Arc::new(pixels);

        Some(ImageData {
            data: Blob::new(data),
            format: ImageFormat::Rgba8,
            alpha_type: ImageAlphaType::AlphaPremultiplied,
            width: u32::from(pixmap.width()),
            height: u32::from(pixmap.height()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A PDF made by the engine's own writer.
    fn written(folder: &Path) -> PathBuf {
        std::fs::create_dir_all(folder.join(".beresta/profiles")).expect("the anchor is made");
        let note = folder.join("Note.md");
        std::fs::write(&note, "# One\n\nWords.\n").expect("the note is written");

        beresta::build::build(&note, None)
            .expect("the note builds")
            .output
    }

    #[test]
    fn a_page_is_drawn_when_seen_again_at_another_scale_and_let_go_when_out_of_view() {
        let folder = tempfile::tempdir().expect("a temporary directory");
        let path = written(folder.path());
        let mut pages = PdfPages::open(&path).expect("the PDF opens");
        assert_eq!(pages.sizes.len(), 1, "one page");
        let (width, height) = pages.sizes[0];
        let image = pages.image(0, 2.0).expect("the page is drawn");
        assert_eq!(image.width, image_width(2.0, width));
        assert_eq!(image.height, image_width(2.0, height));
        let near = pages.image(0, 2.2).expect("the page is held").width;
        assert_eq!(
            near,
            image_width(2.0, width),
            "a near scale keeps the drawing"
        );
        let far = pages.image(0, 3.0).expect("the page is drawn again").width;
        assert_eq!(far, image_width(3.0, width));
        let huge = pages.image(0, 100.0).expect("the page is drawn").width;
        assert!(f64::from(huge) <= MOST_PIXELS + 1.0, "{huge}");
        pages.keep(&(0..1));
        assert_eq!(pages.held(), 1, "a page in view is kept");
        pages.keep(&(1..2));
        assert_eq!(pages.held(), 0);
        assert!(PdfPages::open(&folder.path().join("Note.md")).is_err());
    }

    fn image_width(scale: f64, width: f64) -> u32 {
        // Page sizes are a few hundred points; the product is a small whole.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let pixels = (scale * width).floor() as u32;

        pixels
    }
}
