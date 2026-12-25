//! SVG images: read once, with the fonts a document is set in for their
//! text, so a figure drawn as SVG prints as vectors and shows on screen at
//! any zoom.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use crate::defaults::FONTS as FONTS_CARRIED;
use crate::document::layout::fonts::font_files;
pub use crate::project::images::is_svg;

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
