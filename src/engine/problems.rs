//! The problems of a document and its project, as `beresta check` and the
//! app's problems list both report them: what the project's configuration
//! and the document's references get wrong, lines longer than the line
//! length, figures written as HTML, departures from the house layout,
//! titles that disagree, fonts only this device has, and files too large
//! to sync unasked.

use crate::document::format::{lint, wrap};
use crate::document::layout::fonts::{self, FontBook};
use crate::document::layout::style::Style;
use crate::document::model::{BlockKind, Document};
use crate::files::SYNC_RULES_FILE;
use crate::history::identity::project_syncs;
use crate::history::scan;
use crate::issues::Issue;
use crate::project::Project;
use crate::project::unsynced::megabytes;

/// Every problem of `document` and of `project`, the one holding it.
#[must_use]
pub fn of(project: &Project, document: &Document) -> Vec<Issue> {
    let style = Style::from_profile(&project.profile).0;
    let device_fonts = fonts::device_only(&fonts::found(
        &mut FontBook::for_project(&project.root),
        &style,
    ));
    let problems = project
        .issues
        .iter()
        .cloned()
        .chain(document.issues.iter().cloned())
        .chain(long_lines(project, document))
        .chain(html_figures(project, document))
        .chain(layout(project, document))
        .chain(crate::project::titles::issue(project))
        .chain(device_fonts)
        .chain(large_files(project))
        .collect();

    problems
}

/// The path of a note of `document`, as a problem names it.
fn origin(project: &Project, relative: &std::path::Path) -> String {
    project.root.join(relative).display().to_string()
}

/// A problem for each note with paragraph lines longer than the project's
/// line length, at the first of them, naming them all.
fn long_lines(project: &Project, document: &Document) -> Vec<Issue> {
    let width = project.line_length();
    document
        .notes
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
            let origin = origin(project, &note.place.relative);
            message
                .zip(lines.first())
                .map(|(message, line)| Issue::at(origin, *line, message))
        })
        .collect()
}

/// A problem for each place a note departs from the house layout its
/// profile's `[source.checks]` holds.
fn layout(project: &Project, document: &Document) -> Vec<Issue> {
    let rules = lint::Rules::from_profile(&project.profile);
    document
        .notes
        .iter()
        .flat_map(|note| {
            let origin = origin(project, &note.place.relative);
            lint::findings(&note.source, &rules)
                .into_iter()
                .map(move |finding| Issue::at(origin.clone(), finding.line, finding.message))
        })
        .collect()
}

/// A problem for each figure written as an HTML `<figure>`, which is not
/// drawn: it is to be written as a `::: figure`.
fn html_figures(project: &Project, document: &Document) -> Vec<Issue> {
    document
        .notes
        .iter()
        .flat_map(|note| {
            let origin = origin(project, &note.place.relative);
            note.note
                .each_block()
                .into_iter()
                .filter(|block| {
                    matches!(&block.kind, BlockKind::Html { html }
                        if html.trim_start().to_lowercase().starts_with("<figure"))
                })
                .map(move |block| {
                    let before = note.source.get(..block.span.start).unwrap_or_default();
                    let line = before.matches('\n').count() + 1;
                    Issue::at(
                        origin.clone(),
                        line,
                        "a figure written in HTML, which is not drawn; write it as a ::: figure",
                    )
                })
        })
        .collect()
}

/// A problem for each file of a project that syncs held back for its size,
/// until the writer keeps it or leaves it out.
fn large_files(project: &Project) -> Vec<Issue> {
    let held = if project_syncs(&project.root) {
        scan::held(&project.root).unwrap_or_default()
    } else {
        Vec::new()
    };

    held.into_iter()
        .map(|(path, size, limit)| {
            Issue::new(
                project.root.join(&path).display().to_string(),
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
