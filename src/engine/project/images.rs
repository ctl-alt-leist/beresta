//! Finding the image a figure names.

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
}
