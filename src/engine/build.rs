//! Building: a project, or a directory or note inside it, compiled to a PDF
//! written beside it. a project's directory builds beside the directory, a
//! chapter's builds beside it in the project (`tests/projects/pendulum/The
//! Pendulum` builds `The Pendulum.pdf` there), and `x.md` builds `x.pdf`.
//!
//! A part of a project is numbered as it is in the whole, so a chapter
//! built alone shows the numbers the book gives it.

use std::path::{Path, PathBuf};

use crate::document::layout::flow::Flow;
use crate::document::layout::fonts::FontBook;
use crate::document::layout::kept::Kept;
use crate::document::layout::pages::Page;
use crate::document::layout::style::Style;
use crate::document::model::Text;
use crate::document::render::pdf::{PdfError, PdfInfo, write_pdf};
use crate::issues::Issue;
use crate::project::paths::normalize;
use crate::project::{Document, Entry, ProjectError};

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

impl From<crate::files::FileError> for BuildError {
    fn from(error: crate::files::FileError) -> Self {
        let crate::files::FileError { path, source } = error;

        Self::Write { path, source }
    }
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
    lay_out_as(target, profile, Standing::InDocument)
}

/// How part of a document is set when it is laid out without the rest.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Standing {
    /// As it falls in the whole document: its sections, equations, and
    /// figures numbered as there, and its pages from the page it begins on.
    #[default]
    InDocument,
    /// As a document of its own: numbered from the start, a note's own `#`
    /// its title, or else its name.
    Alone,
}

/// Lays out `target`, a project, or a note or directory in one, set as
/// `standing` says when it is part of the document, through the profile
/// named `profile`, or the project's own.
///
/// # Errors
///
/// When the project cannot be read or the target is not part of its
/// document.
pub fn lay_out_as(
    target: &Path,
    profile: Option<&str>,
    standing: Standing,
) -> Result<LaidOut, BuildError> {
    let absolute =
        std::path::absolute(target).map_or_else(|_| target.to_path_buf(), |path| normalize(&path));
    let opened = Document::open(target, profile);
    let in_document = opened.as_ref().is_ok_and(|document| {
        let relative = absolute
            .strip_prefix(&document.project.root)
            .map_or_default(Path::to_path_buf);
        relative == document.base
            || crate::project::tree::entry_at(&document.contents, &relative).is_some()
    });
    let is_note = absolute
        .extension()
        .is_some_and(|extension| extension == "md");
    // A note no document holds, a scratch note or one in no project, is set
    // as a document of its own, so it still prints with its figures.
    let (mut document, standing) = match opened {
        Ok(document) if in_document || !is_note => (document, standing),
        Ok(_) | Err(ProjectError::NotInProject(_)) if is_note => {
            (Document::loose(target, profile)?, Standing::Alone)
        }
        other => (other?, standing),
    };
    let relative = absolute
        .strip_prefix(&document.project.root)
        .map_or_default(Path::to_path_buf);
    let is_part = relative != document.base;
    let entry = if is_part {
        crate::project::tree::entry_at(&document.contents, &relative)
            .map(Some)
            .ok_or_else(|| BuildError::NotInDocument(relative.clone()))?
    } else {
        None
    };
    let name = crate::project::roles::title_of(
        &relative
            .file_name()
            .map_or_default(|name| name.to_string_lossy().into_owned()),
    )
    .to_owned();
    // A notebook's note is a document of its own wherever it is set.
    let is_alone = is_part && (standing == Standing::Alone || document.info.notebook);
    // A part set alone is the whole of a document of its own: the project
    // pruned to it, titled by its name unless it opens with its own title.
    if let (true, Some(entry)) = (is_alone, &entry) {
        document.contents = vec![entry.clone()];
        document
            .notes
            .retain(|place| place.relative.starts_with(&relative));
        document.info.title = Some(name.clone());
    }
    let text = Text::read(&document)?;
    let scope: Vec<Entry> = entry
        .filter(|_| !is_alone)
        .map_or_else(|| document.contents.clone(), |entry| vec![entry]);
    let is_whole = !is_part || is_alone;

    let (style, mut issues) = Style::from_profile(&document.profile);
    issues.extend(document.issues.iter().cloned());
    issues.extend(text.issues.iter().cloned());
    let mut book = FontBook::for_project(&document.project.root);
    book.set_ligatures(style.text.has_ligatures);
    let mut kept = Kept::default();
    let first_page = if is_whole {
        1
    } else {
        first_page_of(&style, (&mut book, &mut kept), &document, &text, &relative)
    };
    let (pages, flow_issues) = Flow::new(&style, &mut book, &mut kept, &document, &text)
        .starting_at(first_page)
        .pages(&scope, is_whole);
    issues.extend(flow_issues);
    let title = if is_whole { document.title() } else { name };

    Ok(LaidOut {
        pages,
        issues,
        book,
        style,
        title,
        authors: document
            .info
            .authors
            .iter()
            .map(|author| author.name.clone())
            .collect(),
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
    build_as(target, profile, Standing::InDocument)
}

/// Builds `target` as [`build_as`] does, or, when it is a notebook's folder,
/// each of its notes as the document of its own each is.
///
/// # Errors
///
/// As [`build_as`], at the first note that fails.
pub fn build_each(
    target: &Path,
    profile: Option<&str>,
    standing: Standing,
) -> Result<Vec<Build>, BuildError> {
    // A note in no project has no notebook around it, and is built alone.
    let notebook = Document::open(target, profile)
        .ok()
        .filter(|document| document.info.notebook && document.alone.is_none());
    let builds = if let Some(document) = notebook {
        document
            .notes
            .iter()
            .map(|place| {
                build_as(
                    &document.project.root.join(&place.relative),
                    profile,
                    standing,
                )
            })
            .collect::<Result<Vec<_>, _>>()?
    } else {
        vec![build_as(target, profile, standing)?]
    };

    Ok(builds)
}

/// Builds `target` as [`build`] does, part of a document set as
/// `standing` says.
///
/// # Errors
///
/// When the project cannot be read, the target is not part of its
/// document, or the PDF cannot be written or saved.
pub fn build_as(
    target: &Path,
    profile: Option<&str>,
    standing: Standing,
) -> Result<Build, BuildError> {
    let LaidOut {
        pages,
        mut issues,
        book,
        style,
        title,
        authors,
        target,
    } = lay_out_as(target, profile, standing)?;
    let info = PdfInfo { title, authors };
    let (bytes, pdf_issues) = write_pdf(&pages, style.page.size, &book, info)?;
    issues.extend(pdf_issues);

    let output = output_path(&target);
    crate::files::write_atomically(&output, &bytes)?;

    Ok(Build {
        output,
        pages: pages.len(),
        issues,
    })
}

/// The number of the page `relative`, a note or directory of the project,
/// begins on when the whole document is laid out: the first page marked
/// with anything written in it.
fn first_page_of(
    style: &Style,
    (book, kept): (&mut FontBook, &mut Kept),
    document: &Document,
    text: &Text,
    relative: &Path,
) -> usize {
    let (pages, _) = Flow::new(style, book, kept, document, text).pages(&document.contents, true);
    let found = pages.iter().position(|page| {
        page.marks
            .iter()
            .any(|mark| mark.written.note.starts_with(relative))
    });

    found.map_or(1, |index| index + 1)
}

/// The entry at `relative` in `entries`, searched through their directories.
#[cfg(test)]
mod tests {
    use super::*;

    /// The text drawn on `pages`, run by run.
    fn drawn_text(pages: &[crate::document::layout::pages::Page]) -> String {
        pages
            .iter()
            .flat_map(|page| &page.items)
            .filter_map(|item| match item {
                crate::document::layout::pages::Item::Text { run, .. } => {
                    Some(run.text.to_string())
                }
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn a_note_no_document_holds_is_laid_out_alone_with_its_figures_and_tables() {
        let folder = tempfile::tempdir().expect("a folder");
        let figure = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/projects/pendulum/The Pendulum/+figures/phase-plane.png");
        let source = "# A Loose Note\n\n| a | b |\n| - | - |\n| 1 | 2 |\n\n\
                      ::: figure phase-plane.png\n\nThe phase plane.\n\n:::\n";
        // A note in a folder of no project, and a scratch note in a project.
        let plain = folder.path().join("plain");
        let project = folder.path().join("project");
        for (root, note) in [(&plain, "Note.md"), (&project, "_moved/Draft.md")] {
            let note = root.join(note);
            let beside = note.parent().expect("a folder");
            std::fs::create_dir_all(root.join("+figures")).expect("a figures folder");
            std::fs::create_dir_all(beside).expect("the note's folder");
            std::fs::copy(&figure, root.join("+figures/phase-plane.png")).expect("the figure");
            std::fs::write(&note, source).expect("the note");
            if root == &project {
                std::fs::create_dir(project.join(".beresta")).expect("a project");
                std::fs::write(project.join("1. One.md"), "One.\n").expect("its note");
            }

            let laid_out = lay_out(&note, None).expect("it lays out");
            let items = || laid_out.pages.iter().flat_map(|page| &page.items);
            let text = drawn_text(&laid_out.pages);
            assert!(
                items()
                    .any(|item| matches!(item, crate::document::layout::pages::Item::Image { .. })),
                "{note:?}: the figure is drawn"
            );
            assert!(!text.contains(":::"), "{note:?}: no raw figure in {text}");
            assert!(!text.contains('|'), "{note:?}: no raw table in {text}");
            assert!(text.contains("A Loose Note"), "{note:?}: {text}");
            assert!(!text.contains("One."), "{note:?}: the note alone");
        }
    }

    #[test]
    fn the_works_cited_are_listed_at_the_end_as_they_are_cited() {
        let root = tempfile::tempdir().expect("a temporary directory");
        std::fs::create_dir_all(root.path().join(".beresta/profiles")).expect("the anchor");
        std::fs::write(
            root.path().join("works.toml"),
            "[[papers]]\nhandle = \"page-1993\"\nauthors = \"Don N. Page\"\nyear = 1993\n\
             title = \"Information in Black Hole Radiation\"\n\
             publication = \"Physical Review Letters 71\"\n\n\
             [[papers]]\nhandle = \"hawking-1975\"\nauthors = \"Stephen Hawking\"\n\
             year = 1975\ntitle = \"Particle Creation by Black Holes\"\n",
        )
        .expect("the bibliography");
        let note = root.path().join("1. One.md");
        std::fs::write(
            &note,
            "As shown [@page-1993], and before [@hawking-1975].\n",
        )
        .expect("the note");
        std::fs::write(
            root.path().join("+document.toml"),
            "[document]\nreferences = \"works.toml\"\n",
        )
        .expect("the document");
        let profile = |style: &str| format!("[bibliography]\ncitation_style = \"{style}\"\n");

        std::fs::write(
            root.path().join(".beresta/profiles/article.toml"),
            profile("numbered"),
        )
        .expect("the profile");
        let numbered = drawn_text(&lay_out(&note, None).expect("it lays out").pages);
        assert!(numbered.contains("References"), "{numbered}");
        assert!(
            numbered.contains("[1]") && numbered.contains("[2]"),
            "{numbered}"
        );
        let first = numbered.find("Don").expect("Page is listed");
        let second = numbered.find("Stephen").expect("Hawking is listed");
        assert!(first < second, "{numbered}");
        assert!(numbered.contains("(1993)."), "{numbered}");
        assert!(numbered.contains("71."), "{numbered}");

        std::fs::write(
            root.path().join(".beresta/profiles/article.toml"),
            profile("key"),
        )
        .expect("the profile");
        let by_key = drawn_text(&lay_out(&note, None).expect("it lays out").pages);
        assert!(
            by_key.replace(' ', "").contains("[page-1993]DonN.Page"),
            "{by_key}"
        );
        let first = by_key.find("Stephen").expect("Hawking is listed");
        let second = by_key.find("Don").expect("Page is listed");
        assert!(first < second, "{by_key}");
    }

    #[test]
    fn an_svg_figure_is_sized_by_its_view_and_printed_as_vectors() {
        let root = tempfile::tempdir().expect("a temporary directory");
        std::fs::create_dir_all(root.path().join(".beresta/profiles")).expect("the anchor");
        std::fs::write(root.path().join(".beresta/profiles/article.toml"), "")
            .expect("the profile");
        std::fs::create_dir(root.path().join("+figures")).expect("the figures");
        std::fs::write(
            root.path().join("+figures/wide.svg"),
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="100"><rect width="400" height="100" fill="teal"/></svg>"#,
        )
        .expect("the figure");
        let note = root.path().join("1. One.md");
        std::fs::write(
            &note,
            "Text.\n\n::: figure wide.svg\n\nA band.\n\n:::{width = 0.5}\n",
        )
        .expect("the note");

        let laid_out = lay_out(&note, None).expect("it lays out");
        let size = laid_out
            .pages
            .iter()
            .flat_map(|page| &page.items)
            .find_map(|item| match item {
                crate::document::layout::pages::Item::Image { path, size, .. }
                    if path.ends_with("wide.svg") =>
                {
                    Some(*size)
                }
                _ => None,
            })
            .expect("the figure is drawn");
        assert!((size.0 - 4.0 * size.1).abs() < 0.01, "{size:?}");
        let built = build(&note, None).expect("it builds");
        assert!(built.issues.is_empty(), "{:?}", built.issues);
        let pdf = std::fs::read(built.output).expect("the PDF");
        // Printed as paths, not pixels: no image is embedded.
        let marker = b"/Subtype/Image";
        let has_image = pdf.windows(marker.len()).any(|window| window == marker);
        assert!(!has_image);
    }

    #[test]
    fn each_heading_is_marked_on_its_page_by_where_it_was_written() {
        let root = tempfile::tempdir().expect("a temporary directory");
        std::fs::create_dir_all(root.path().join(".beresta/profiles")).expect("the anchor");
        let filler = "Words enough to fill a line of the page and then some more. ".repeat(40);
        let text =
            format!("# One\n\n{filler}\n\n{filler}\n\n## Two\n\n{filler}\n\n# Three\n\nEnd.\n");
        let note = root.path().join("1. One.md");
        std::fs::write(&note, &text).expect("the note");

        let laid_out = lay_out(&note, None).expect("it lays out");
        let marks: Vec<(usize, usize, f32)> = laid_out
            .pages
            .iter()
            .enumerate()
            .flat_map(|(n, page)| {
                page.marks
                    .iter()
                    .map(move |mark| (n, mark.written.offset, mark.y))
            })
            .collect();
        let expected: Vec<usize> = ["# One", "## Two", "# Three"]
            .iter()
            .map(|heading| text.find(heading).expect("written"))
            .collect();
        // Every block is marked; the headings are among them, in order.
        let marks: Vec<(usize, usize, f32)> = marks
            .into_iter()
            .filter(|mark| expected.contains(&mark.1))
            .fold(Vec::new(), |mut kept, mark| {
                if kept
                    .last()
                    .is_none_or(|last: &(usize, usize, f32)| last.1 != mark.1)
                {
                    kept.push(mark);
                }
                kept
            });
        let offsets: Vec<usize> = marks.iter().map(|mark| mark.1).collect();
        assert_eq!(offsets, expected);
        assert!(marks.iter().all(|mark| mark.2 > 0.0));
        assert!(
            marks[2].0 > marks[0].0,
            "the last is on a later page: {marks:?}"
        );
        let written = &laid_out.pages[marks[0].0].marks[0].written;
        assert_eq!(written.note, Path::new("1. One.md"));
        // Each mark sits at the top of the heading's own text.
        let page = &laid_out.pages[marks[1].0];
        let heading_top = page
            .items
            .iter()
            .find_map(|item| match item {
                crate::document::layout::pages::Item::Text { origin, run, .. }
                    if run.text.contains("Two") =>
                {
                    Some(origin.1)
                }
                _ => None,
            })
            .expect("the heading is drawn");
        assert!(heading_top > marks[1].2 && heading_top - marks[1].2 < 40.0);
    }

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
