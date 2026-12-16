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
