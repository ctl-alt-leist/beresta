//! SVG images: read once, with the fonts a document is set in for their
//! text, so a figure drawn as SVG prints as vectors and shows on screen at
//! any zoom.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use crate::defaults::FONTS as FONTS_CARRIED;
use crate::document::layout::fonts::font_files;

/// Whether `path` names an SVG file, by its extension.
#[must_use]
pub fn is_svg(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("svg"))
}

/// The fonts an SVG's text is set in, loaded once: this device's
/// configuration folder's, beresta's own, and those installed, nearest first,
/// as a document's are found.
fn fonts() -> Arc<usvg::fontdb::Database> {
    static FONTS: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();

    FONTS
        .get_or_init(|| {
            let mut database = usvg::fontdb::Database::new();
            let configuration = crate::config::fonts();
            for path in configuration.map_or_else(Vec::new, |folder| font_files(&folder, true)) {
                drop(database.load_font_file(path));
            }
            for (_, data) in FONTS_CARRIED {
                drop(database.load_font_source(usvg::fontdb::Source::Binary(Arc::new(data))));
            }
            database.load_system_fonts();
            Arc::new(database)
        })
        .clone()
}

/// The SVG at `path` read as a tree, its images found beside it.
///
/// # Errors
///
/// When the file cannot be read or is not an SVG.
pub fn read(path: &Path) -> Result<usvg::Tree, String> {
    let data = std::fs::read(path).map_err(|error| error.to_string())?;
    let options = usvg::Options {
        resources_dir: path.parent().map(Path::to_path_buf),
        fontdb: fonts(),
        ..usvg::Options::default()
    };

    usvg::Tree::from_data(&data, &options).map_err(|error| error.to_string())
}

/// The size of the image at `path`, in its own units: an SVG's from its
/// view, any other from its pixels.
#[must_use]
pub fn image_size(path: &Path) -> Option<(f32, f32)> {
    #[allow(clippy::cast_precision_loss, reason = "image dimensions are small")]
    let size = if is_svg(path) {
        read(path)
            .ok()
            .map(|tree| (tree.size().width(), tree.size().height()))
    } else {
        imagesize::size(path)
            .ok()
            .map(|size| (size.width as f32, size.height as f32))
    };

    size
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_svg_is_read_and_sized_by_its_view() {
        let folder = tempfile::tempdir().expect("a temporary directory");
        let path = folder.path().join("box.SVG");
        std::fs::write(
            &path,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100" viewBox="0 0 200 100"><rect width="200" height="100" fill="red"/><text x="10" y="50">ψ</text></svg>"#,
        )
        .expect("written");
        assert!(is_svg(&path));
        assert_eq!(image_size(&path), Some((200.0, 100.0)));
        std::fs::write(&path, "not an svg").expect("written");
        assert_eq!(image_size(&path), None);
        assert!(!is_svg(Path::new("figure.png")));
    }
}
