//! The commands, one module each. Each writes to the output it is given and
//! returns the status the command exits with.

pub mod arrange;
pub mod build;
pub mod check;
pub mod files;
pub mod format;
pub mod history;
pub mod library;
pub mod profiles;
pub mod settings;
pub mod sync;
pub mod toc;

use std::path::Path;

/// `path` as the writer knows it: from the project root when it is inside it.
fn shown(path: &Path, root: &Path) -> String {
    let shown = path
        .strip_prefix(root)
        .unwrap_or(path)
        .display()
        .to_string();

    shown
}
