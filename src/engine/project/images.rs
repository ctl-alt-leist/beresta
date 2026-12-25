//! Finding the image a figure names, and measuring it: done before a document is laid out,
//! so laying it out reads no file.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::project::paths::normalize;

/// The directories an image is looked for in at each level, in order.
pub const ASSET_DIRECTORIES: [&str; 2] = ["+figures", "+images"];

/// Where an image called `name`, named in a note in `note_directory`, may
/// be, in the order to try. Walking up from the note's directory to the
/// project root, each level's `+figures/` and then `+images/`; a name that
/// already begins with one of those is looked for as given at each level, not
/// prefixed again. Last, the name relative to the note.
#[must_use]
pub fn image_candidates(name: &str, note_directory: &Path, root: &Path) -> Vec<PathBuf> {
    let names_an_asset_directory = Path::new(name).components().next().is_some_and(|first| {
        ASSET_DIRECTORIES
            .iter()
            .any(|directory| first.as_os_str() == *directory)
    });
    let mut candidates: Vec<PathBuf> = levels(note_directory, root)
        .iter()
        .flat_map(|level| {
            let at_level: Vec<PathBuf> = if names_an_asset_directory {
                vec![normalize(&level.join(name))]
            } else {
                ASSET_DIRECTORIES
                    .iter()
                    .map(|directory| normalize(&level.join(directory).join(name)))
                    .collect()
            };

            at_level
        })
        .collect();
    candidates.push(normalize(&note_directory.join(name)));

    candidates
}

/// The image called `name` named in a note in `note_directory`: the first of
/// its candidates that is a file.
#[must_use]
pub fn find_image(name: &str, note_directory: &Path, root: &Path) -> Option<PathBuf> {
    image_candidates(name, note_directory, root)
        .into_iter()
        .find(|candidate| candidate.is_file())
}

/// The images a note in `note_directory` can name by their file name
/// alone: those in each level's `+figures/` and `+images/`, nearest first,
/// sorted within a directory, each name once, as the nearest wins.
#[must_use]
pub fn reachable_images(note_directory: &Path, root: &Path) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for level in levels(note_directory, root) {
        for directory in ASSET_DIRECTORIES {
            let mut here: Vec<String> = std::fs::read_dir(level.join(directory))
                .into_iter()
                .flatten()
                .flatten()
                .filter(|entry| entry.path().is_file() && is_image(&entry.path()))
                .filter_map(|entry| entry.file_name().into_string().ok())
                .filter(|name| !name.starts_with('.'))
                .collect();
            here.sort();
            for name in here {
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
    }

    names
}

/// Whether `path` names an image a figure can show, by its extension.
fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            matches!(
                extension.to_lowercase().as_str(),
                "svg" | "png" | "jpg" | "jpeg"
            )
        })
}

/// The directories from `note_directory` up to `root`, nearest first; only
/// the note's own when it is not inside the root.
fn levels(note_directory: &Path, root: &Path) -> Vec<PathBuf> {
    let top = normalize(root);
    let mut directory = normalize(note_directory);
    let mut levels = vec![directory.clone()];

    while directory != top && directory.starts_with(&top) && directory.pop() {
        levels.push(directory.clone());
    }

    levels
}

/// Whether `path` names an SVG file, by its extension.
#[must_use]
pub fn is_svg(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("svg"))
}

/// The size of the image at `path`, in its own units: an SVG's from its
/// view, any other from its pixels.
#[must_use]
pub fn image_size(path: &Path) -> Option<(f32, f32)> {
    #[allow(clippy::cast_precision_loss, reason = "image dimensions are small")]
    let size = if is_svg(path) {
        // Its size is its view's, which no font changes, so it is read
        // without the fonts its text would be drawn in.
        std::fs::read(path)
            .ok()
            .and_then(|data| usvg::Tree::from_data(&data, &usvg::Options::default()).ok())
            .map(|tree| (tree.size().width(), tree.size().height()))
    } else {
        imagesize::size(path)
            .ok()
            .map(|size| (size.width as f32, size.height as f32))
    };

    size
}

/// An image a figure shows: its file, and its size in its own units.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    /// The file.
    pub path: PathBuf,
    /// Its width and height: an SVG's from its view, any other's in pixels.
    pub size: (f32, f32),
}

/// The images a document's figures name, each found and measured once, by the directory of
/// the note that names it and its name; none for a name no file answers or that cannot be
/// read.
#[derive(Clone, Debug, Default)]
pub struct Images {
    found: HashMap<(PathBuf, String), Option<Image>>,
}

impl Images {
    /// The image `name` names, as a note in `note_directory` names it, if it was found.
    #[must_use]
    pub fn get(&self, name: &str, note_directory: &Path) -> Option<&Image> {
        self.found
            .get(&(note_directory.to_path_buf(), name.to_owned()))
            .and_then(Option::as_ref)
    }

    /// Finds and measures the image `name` names, from a note in `note_directory` of the
    /// project at `root`, unless it was found before.
    pub fn find(&mut self, name: &str, note_directory: &Path, root: &Path) {
        self.found
            .entry((note_directory.to_path_buf(), name.to_owned()))
            .or_insert_with(|| {
                find_image(name, note_directory, root)
                    .and_then(|path| image_size(&path).map(|size| Image { path, size }))
            });
    }

    /// Forgets every image, so each is found and measured again, as when a file changes.
    pub fn forget(&mut self) {
        self.found.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_reaches_the_images_of_its_level_and_those_above_the_nearest_first() {
        let root = tempfile::tempdir().expect("a temporary directory");
        let chapter = root.path().join("1. Chapter");
        for (folder, name) in [
            ("+figures", "shared.svg"),
            ("+figures", "loop.svg"),
            ("1. Chapter/+figures", "loop.svg"),
            ("1. Chapter/+images", "photo.jpg"),
            ("1. Chapter/+figures", "notes.txt"),
        ] {
            std::fs::create_dir_all(root.path().join(folder)).expect("the folder");
            std::fs::write(root.path().join(folder).join(name), "").expect("the file");
        }
        assert_eq!(
            reachable_images(&chapter, root.path()),
            ["loop.svg", "photo.jpg", "shared.svg"]
        );
    }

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

    #[test]
    fn an_image_is_measured_once_until_forgotten() {
        let root = tempfile::tempdir().expect("a temporary directory");
        let figures = root.path().join("+figures");
        std::fs::create_dir_all(&figures).expect("made");
        let svg = |width: u32| {
            format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="10"/>"#)
        };
        std::fs::write(figures.join("a.svg"), svg(20)).expect("written");
        let mut images = Images::default();
        images.find("a.svg", root.path(), root.path());
        images.find("b.svg", root.path(), root.path());
        assert_eq!(
            images.get("a.svg", root.path()).map(|image| image.size),
            Some((20.0, 10.0))
        );
        assert_eq!(images.get("b.svg", root.path()), None, "no such file");
        std::fs::write(figures.join("a.svg"), svg(40)).expect("written");
        images.find("a.svg", root.path(), root.path());
        assert_eq!(
            images.get("a.svg", root.path()).map(|image| image.size),
            Some((20.0, 10.0)),
            "measured once"
        );
        images.forget();
        images.find("a.svg", root.path(), root.path());
        assert_eq!(
            images.get("a.svg", root.path()).map(|image| image.size),
            Some((40.0, 10.0))
        );
    }
}
