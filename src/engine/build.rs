//! Building: a project, or a directory or note inside it, compiled to a PDF
//! written beside it. a project's directory builds beside the directory, a
//! chapter's builds beside it in the project (`docs/+sample/The Gauge
//! Principle` builds `The Gauge Principle.pdf` there), and `x.md` builds `x.pdf`.
//!
//! A part of a project is numbered as it is in the whole, so a chapter
//! built alone shows the numbers the book gives it.

use std::path::{Path, PathBuf};

use crate::document::layout::flow::Flow;
use crate::document::layout::fonts::FontBook;
use crate::document::layout::pages::Page;
use crate::document::layout::style::Style;
use crate::document::model::Document;
use crate::document::render::pdf::{PdfError, PdfInfo, write_pdf};
use crate::issues::Issue;
use crate::project::paths::normalize;
use crate::project::{Entry, EntryKind, Project, ProjectError};

/// Why a build failed.
#[derive(Debug, thiserror::Error)]
pub enum BuildError {
    /// The project could not be read.
    #[error(transparent)]
    Project(#[from] ProjectError),
    /// The target is inside the project but not part of its document.
    #[error("{0} is not part of the document: it is scratch, auxiliary, or not a note")]
    NotInDocument(PathBuf),
    /// The PDF could not be written.
    #[error(transparent)]
    Pdf(#[from] PdfError),
    /// The PDF could not be saved.
    #[error("could not write {path}: {source}")]
    Write {
        /// Where it was to go.
        path: PathBuf,
        /// Why it failed.
        source: std::io::Error,
    },
}

/// A finished build.
#[derive(Debug)]
pub struct Build {
    /// Where the PDF was written.
    pub output: PathBuf,
    /// How many pages it has.
    pub pages: usize,
    /// Problems found on the way, none of which stopped the build.
    pub issues: Vec<Issue>,
}

/// A target laid out as pages, before it is drawn.
pub struct LaidOut {
    /// The pages.
    pub pages: Vec<Page>,
    /// Problems found on the way, none of which stopped the layout.
    pub issues: Vec<Issue>,
    /// The fonts the pages use.
    pub book: FontBook,
    /// The style the pages were set in.
    pub style: Style,
    /// The document's title, for the PDF's information.
    pub title: String,
    /// The document's authors.
    pub authors: Vec<String>,
    /// Where the target is, made absolute.
    pub target: PathBuf,
}

/// Where the PDF of `target` goes: beside it, named after it.
#[must_use]
pub fn output_path(target: &Path) -> PathBuf {
    let target =
        std::path::absolute(target).map_or_else(|_| target.to_path_buf(), |path| normalize(&path));
    let output = if target.is_dir() {
        let name = target
            .file_name()
            .map_or_else(|| "document".into(), std::ffi::OsStr::to_os_string);
        let mut file = name;
        file.push(".pdf");
        target.with_file_name(file)
    } else {
        target.with_extension("pdf")
    };

    output
}

/// Lays out `target` with the profile named `profile`, or the project's
/// own, as pages.
///
/// # Errors
///
/// When the project cannot be read or the target is not part of its
/// document.
pub fn lay_out(target: &Path, profile: Option<&str>) -> Result<LaidOut, BuildError> {
    let project = Project::open(target, profile)?;
    let document = Document::read(&project)?;
    let absolute =
        std::path::absolute(target).map_or_else(|_| target.to_path_buf(), |path| normalize(&path));
    let relative = absolute
        .strip_prefix(&project.root)
        .map_or_default(Path::to_path_buf);
    let is_whole = relative.as_os_str().is_empty();
    let scope: Vec<Entry> = if is_whole {
        project.contents.clone()
    } else {
        find_entry(&project.contents, &relative)
            .cloned()
            .map(|entry| vec![entry])
            .ok_or_else(|| BuildError::NotInDocument(relative.clone()))?
    };

    let (style, mut issues) = Style::from_profile(&project.profile);
    issues.extend(project.issues.iter().cloned());
    issues.extend(document.issues.iter().cloned());
    let mut book = FontBook::new();
    book.set_ligatures(style.text.has_ligatures);
    let (pages, flow_issues) =
        Flow::new(&style, &mut book, &project, &document).pages(&scope, is_whole);
    issues.extend(flow_issues);
    let title = if is_whole {
        project.title()
    } else {
        crate::project::roles::title_of(
            &relative
                .file_name()
                .map_or_default(|name| name.to_string_lossy().into_owned()),
        )
        .to_owned()
    };

    Ok(LaidOut {
        pages,
        issues,
        book,
        style,
        title,
        authors: project.document.authors.clone(),
        target: absolute,
    })
}

/// Builds `target` with the profile named `profile`, or the project's own,
/// and writes the PDF beside it.
///
/// # Errors
///
/// When the project cannot be read, the target is not part of its
/// document, or the PDF cannot be written or saved.
pub fn build(target: &Path, profile: Option<&str>) -> Result<Build, BuildError> {
    let LaidOut {
        pages,
        mut issues,
        book,
        style,
        title,
        authors,
        target,
    } = lay_out(target, profile)?;
    let info = PdfInfo { title, authors };
    let (bytes, pdf_issues) = write_pdf(&pages, style.page.size, &book, info)?;
    issues.extend(pdf_issues);

    let output = output_path(&target);
    write_atomically(&output, &bytes)?;

    Ok(Build {
        output,
        pages: pages.len(),
        issues,
    })
}

/// The entry at `relative` in `entries`, searched through their directories.
fn find_entry<'a>(entries: &'a [Entry], relative: &Path) -> Option<&'a Entry> {
    entries.iter().find_map(|entry| {
        if entry.relative == relative {
            Some(entry)
        } else if let EntryKind::Directory(children) = &entry.kind {
            find_entry(children, relative).filter(|_| relative.starts_with(&entry.relative))
        } else {
            None
        }
    })
}

/// Writes `bytes` to a file beside `path` and moves it into place, so a
/// reader never sees half a PDF.
fn write_atomically(path: &Path, bytes: &[u8]) -> Result<(), BuildError> {
    let mut temporary_name = path
        .file_name()
        .map_or_default(std::ffi::OsStr::to_os_string);
    temporary_name.push(".partial");
    let temporary = path.with_file_name(temporary_name);
    let failure = |source| BuildError::Write {
        path: path.to_path_buf(),
        source,
    };
    std::fs::write(&temporary, bytes).map_err(failure)?;
    std::fs::rename(&temporary, path).map_err(failure)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pdf_goes_beside_what_was_built() {
        let directory = tempfile::tempdir().expect("a temporary directory");
        let chapter = directory.path().join("The Gauge Principle");
        std::fs::create_dir(&chapter).expect("the chapter");
        let note = chapter.join("1. Fibers.md");

        assert_eq!(
            output_path(&chapter),
            directory.path().join("The Gauge Principle.pdf")
        );
        assert_eq!(output_path(&note), chapter.join("1. Fibers.pdf"));
    }
}
