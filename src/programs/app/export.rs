//! Export: the open note's whole document, or the note alone, built to a
//! PDF beside it, on a thread of its own so the window never waits.

use std::path::{Path, PathBuf};

/// How much is exported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// The whole document the note belongs to.
    Document,
    /// The note alone.
    Note,
}

/// What `scope` of the note at `note` builds: its project's root for the
/// whole document, the note itself for the note alone.
///
/// # Errors
///
/// When the note is in no project, which has no document to build.
pub fn target(note: &Path, scope: Scope) -> Result<PathBuf, String> {
    let root = beresta::project::find_root(note)
        .map_err(|_| format!("{} is in no project, so it has no PDF", display_name(note)))?;

    Ok(match scope {
        Scope::Document => root,
        Scope::Note => note.to_owned(),
    })
}

/// Builds `target` through `profile`, or its project's own when none:
/// what to say when it is done, or why it failed.
///
/// # Errors
///
/// When the build fails, with what failed.
pub fn run(target: &Path, profile: Option<&str>) -> Result<String, String> {
    let built = beresta::build::build(target, profile)
        .map_err(|error| format!("Export failed: {error}"))?;
    let pages = if built.pages == 1 { "page" } else { "pages" };

    Ok(format!(
        "Exported {}, {} {pages}",
        display_name(&built.output),
        built.pages
    ))
}

/// The file name of `path`, for a message.
fn display_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_exports_alone_or_with_its_document_and_says_where() {
        let root = tempfile::tempdir().expect("a folder");
        let project = root.path().join("Book");
        // A project with no profile file of its own builds with the
        // defaults.
        std::fs::create_dir_all(project.join(".beresta/profiles")).expect("made");
        let note = project.join("1. One.md");
        std::fs::write(&note, "# One\n\nSome text.\n").expect("written");
        std::fs::write(project.join("2. Two.md"), "# Two\n\nMore text.\n").expect("written");

        assert_eq!(target(&note, Scope::Note), Ok(note.clone()));
        let whole = target(&note, Scope::Document).expect("a project");
        assert_eq!(whole.canonicalize().ok(), project.canonicalize().ok());

        let said = run(&whole, None).expect("it builds");
        assert!(said.starts_with("Exported Book.pdf, "), "{said}");
        assert!(root.path().join("Book.pdf").is_file());
        let alone = run(&note, None).expect("it builds");
        assert_eq!(alone, "Exported 1. One.pdf, 1 page");
        assert!(project.join("1. One.pdf").is_file());

        let loose = root.path().join("Loose.md");
        std::fs::write(&loose, "text\n").expect("written");
        let refused = target(&loose, Scope::Note).expect_err("no project");
        assert!(refused.contains("Loose.md"), "{refused}");
        assert!(run(&root.path().join("Missing.md"), None).is_err());
        let refused = run(&note, Some("thesis")).expect_err("no such profile");
        assert!(refused.contains("thesis"), "{refused}");
        std::fs::write(project.join(".beresta/profiles/thesis.toml"), "").expect("written");
        assert!(run(&note, Some("thesis")).is_ok());
        assert!(run(&note, Some("beresta:article")).is_ok(), "beresta's own");
    }
}
