//! `beresta check`: problems in the project and in its document, lines
//! longer than the line length, figures written as HTML, departures from
//! the house layout among them, and fonts only this device has, with a
//! failing status when there are any.

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use beresta::document::format::{lint, wrap};
use beresta::document::layout::fonts::{self, FontBook};
use beresta::document::layout::style::Style;
use beresta::document::model::{BlockKind, Document};
use beresta::issues::Issue;
use beresta::project::Project;

/// Prints the problems in the project's configuration and in its document,
/// such as a reference that names nothing, and fails when there are any.
pub fn run(
    project: &Project,
    document: &Document,
    output: &mut impl Write,
) -> io::Result<ExitCode> {
    let long = long_lines(project, document);
    let html = html_figures(project, document);
    let layout = layout(project, document);
    let title = beresta::project::titles::issue(project);
    let style = Style::from_profile(&project.profile).0;
    let device_fonts = fonts::device_only(&fonts::found(
        &mut FontBook::for_project(&project.root),
        &style,
    ));
    let issues: Vec<&Issue> = project
        .issues
        .iter()
        .chain(&document.issues)
        .chain(&long)
        .chain(&html)
        .chain(&layout)
        .chain(&title)
        .chain(&device_fonts)
        .collect();
    let status = if issues.is_empty() {
        writeln!(output, "no problems in {}", project.folder().display())?;

        ExitCode::SUCCESS
    } else {
        write_issues(&issues, &project.root, output)?;

        ExitCode::FAILURE
    };

    Ok(status)
}

/// A problem for each note with paragraph lines longer than the project's
/// line length, naming them.
fn long_lines(project: &Project, document: &Document) -> Vec<Issue> {
    let width = project.line_length();
    document
        .notes
        .iter()
        .filter_map(|note| {
            let lines = wrap::long_lines(&note.source, width);
            let named: Vec<String> = lines.iter().map(ToString::to_string).collect();
            let origin = project
                .root
                .join(&note.place.relative)
                .display()
                .to_string();
            let message = match named.as_slice() {
                [] => None,
                [line] => Some(format!(
                    "line {line} runs past {width} characters; beresta format wraps it"
                )),
                _ => Some(format!(
                    "lines {} run past {width} characters; beresta format wraps them",
                    named.join(", ")
                )),
            };
            message.map(|message| Issue::new(origin, message))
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
            let origin = project
                .root
                .join(&note.place.relative)
                .display()
                .to_string();
            lint::findings(&note.source, &rules)
                .into_iter()
                .map(move |finding| {
                    Issue::new(
                        origin.clone(),
                        format!("line {}: {}", finding.line, finding.message),
                    )
                })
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
            let origin = project
                .root
                .join(&note.place.relative)
                .display()
                .to_string();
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
                    Issue::new(
                        origin.clone(),
                        format!(
                            "line {line} is a figure written in HTML, which is not drawn; \
                             write it as a ::: figure"
                        ),
                    )
                })
        })
        .collect()
}

/// Writes `issues`, under a heading, when there are any.
pub fn write_issues(issues: &[&Issue], root: &Path, output: &mut impl Write) -> io::Result<()> {
    if !issues.is_empty() {
        writeln!(output)?;
        writeln!(output, "{} problems", issues.len())?;
        for issue in issues {
            let origin = super::shown(Path::new(&issue.origin), root);
            writeln!(output, "  {origin}: {}", issue.message)?;
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_figure_written_in_html_is_named_with_its_line() {
        let root = tempfile::tempdir().expect("a temporary directory");
        std::fs::create_dir_all(root.path().join(".beresta/profiles")).expect("the anchor");
        std::fs::write(root.path().join(".beresta/profiles/book.toml"), "").expect("the profile");
        std::fs::write(
            root.path().join("Note.md"),
            "Text.\n\n<figure>\n<img src=\"a.svg\">\n</figure>\n\n<div>kept</div>\n",
        )
        .expect("the note");
        let project = Project::open(root.path(), None).expect("it opens");
        let document = Document::read(&project).expect("it reads");
        let mut output = Vec::new();
        let status = run(&project, &document, &mut output).expect("it runs");
        let printed = String::from_utf8(output).expect("text");
        assert!(printed.contains("1 problems"), "{printed}");
        assert!(
            printed.contains("line 3 is a figure written in HTML"),
            "{printed}"
        );
        assert_eq!(status, ExitCode::FAILURE);
    }
}
