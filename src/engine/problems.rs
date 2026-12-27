//! The problems of a document and its project, as `beresta check` and the
//! app's problems list both report them: what the project's configuration
//! and the document's references get wrong, lines longer than the line
//! length, figures written as HTML, departures from the house layout,
//! titles that disagree, fonts only this device has, and files too large
//! to sync unasked.

use crate::document::format::syntax::line_of;
use crate::document::format::{lint, wrap};
use crate::document::layout::fonts::{self, FontBook};
use crate::document::layout::style::Style;
use crate::document::model::{BlockKind, Text};
use crate::files::SYNC_RULES_FILE;
use crate::history::identity::project_syncs;
use crate::history::scan;
use crate::issues::Issue;
use crate::project::Document;
use crate::project::unsynced::megabytes;

/// Every problem of `document` and of `project`, the one holding it.
#[must_use]
pub fn of(document: &Document, text: &Text) -> Vec<Issue> {
    let style = Style::from_profile(&document.profile).0;
    let device_fonts = fonts::device_only(&fonts::found(
        &mut FontBook::for_project(&document.project.root),
        &style,
    ));
    let problems = document
        .issues
        .iter()
        .cloned()
        .chain(text.issues.iter().cloned())
        .chain(long_lines(document, text))
        .chain(html_figures(document, text))
        .chain(layout(document, text))
        .chain(crate::project::titles::issue(document))
        .chain(device_fonts)
        .chain(large_files(document))
        .chain(nested_projects(document))
        .chain(crate::project::structure::problems(document))
        .chain(portable_names(document))
        .collect();

    problems
}

/// The path of a note of `document`, as a problem names it.
fn origin(document: &Document, relative: &std::path::Path) -> String {
    document.project.root.join(relative).display().to_string()
}

/// A problem for each note with paragraph lines longer than the project's
/// line length, at the first of them, naming them all.
fn long_lines(document: &Document, text: &Text) -> Vec<Issue> {
    let width = document.line_length();
    text.notes
        .iter()
        .filter_map(|note| {
            let lines = wrap::long_lines(&note.source, width);
            let named: Vec<String> = lines.iter().map(ToString::to_string).collect();
            let message = match named.as_slice() {
                [] => None,
                [_] => Some(format!(
                    "the line runs past {width} characters; beresta format wraps it"
                )),
                _ => Some(format!(
                    "lines {} run past {width} characters; beresta format wraps them",
                    named.join(", ")
                )),
            };
            let origin = origin(document, &note.place.relative);
            message
                .zip(lines.first())
                .map(|(message, line)| Issue::at(origin, *line, message))
        })
        .collect()
}

/// A problem for each place a note departs from the house layout its
/// profile's `[source.checks]` holds.
fn layout(document: &Document, text: &Text) -> Vec<Issue> {
    let rules = lint::Rules::from_profile(&document.profile);
    text.notes
        .iter()
        .flat_map(|note| {
            let origin = origin(document, &note.place.relative);
            lint::findings(&note.source, &rules)
                .into_iter()
                .map(move |finding| Issue::at(origin.clone(), finding.line, finding.message))
        })
        .collect()
}

/// A problem for each figure written as an HTML `<figure>`, which is not
/// drawn: it is to be written as a `::: figure`.
fn html_figures(document: &Document, text: &Text) -> Vec<Issue> {
    text.notes
        .iter()
        .flat_map(|note| {
            let origin = origin(document, &note.place.relative);
            note.note
                .each_block()
                .into_iter()
                .filter(|block| {
                    matches!(&block.kind, BlockKind::Html { html }
                        if html.trim_start().to_lowercase().starts_with("<figure"))
                })
                .map(move |block| {
                    let line = line_of(&note.source, block.span.start);
                    Issue::at(
                        origin.clone(),
                        line,
                        "a figure written in HTML, which is not drawn; write it as a ::: figure",
                    )
                })
        })
        .collect()
}

/// A problem for each name of the project that not every system can keep,
/// since the project syncs to every system.
fn portable_names(document: &Document) -> Vec<Issue> {
    let root = &document.project.root;
    let files: Vec<String> = scan::shared_files(root)
        .unwrap_or_default()
        .into_iter()
        .map(|(path, _)| path)
        .collect();

    crate::project::portable::problems(root, &files)
}

/// A problem for each project within the document's project, and one when
/// the project lies within another: a project does not hold a project.
fn nested_projects(document: &Document) -> Vec<Issue> {
    let project = &document.project;
    let within = project.within().into_iter().map(|inner| {
        Issue::new(
            project.root.join(&inner).display().to_string(),
            format!(
                "is a project within the project {}, which leaves it out of its contents, \
                 history, and sync; make it a document of it, with +document.toml in place of \
                 its .beresta/, or move it out",
                project.root.display()
            ),
        )
    });
    let around = project.around().map(|outer| {
        Issue::new(
            project.root.display().to_string(),
            format!(
                "lies within the project {}, and a project does not hold a project; make it a \
                 document of that one, with +document.toml in place of its .beresta/, or move \
                 it out",
                outer.root.display()
            ),
        )
    });

    within.chain(around).collect()
}

/// A problem for each file of a project that syncs held back for its size,
/// until the writer keeps it or leaves it out.
fn large_files(document: &Document) -> Vec<Issue> {
    let held = if project_syncs(&document.project.root) {
        scan::held(&document.project.root).unwrap_or_default()
    } else {
        Vec::new()
    };

    held.into_iter()
        .map(|(path, size, limit)| {
            Issue::new(
                document.project.root.join(&path).display().to_string(),
                format!(
                    "{} is over the {} a file may be to sync unasked, so it waits; \
                     keep or leave {path} in .beresta/{SYNC_RULES_FILE}",
                    megabytes(size),
                    megabytes(limit)
                ),
            )
        })
        .collect()
}
