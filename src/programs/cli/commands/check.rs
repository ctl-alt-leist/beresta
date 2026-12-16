//! `pinax check`: problems in the project and in its document, lines
//! longer than the line length among them, and a failing status when there
//! are any.

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use pinax::document::format::wrap;
use pinax::document::model::Document;
use pinax::issues::Issue;
use pinax::project::Project;

/// Prints the problems in the project's configuration and in its document,
/// such as a reference that names nothing, and fails when there are any.
pub fn run(
    project: &Project,
    document: &Document,
    output: &mut impl Write,
) -> io::Result<ExitCode> {
    let long = long_lines(project, document);
    let issues: Vec<&Issue> = project
        .issues
        .iter()
        .chain(&document.issues)
        .chain(&long)
        .collect();
    let status = if issues.is_empty() {
        writeln!(output, "no problems in {}", project.root.display())?;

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
                    "line {line} runs past {width} characters; pinax format wraps it"
                )),
                _ => Some(format!(
                    "lines {} run past {width} characters; pinax format wraps them",
                    named.join(", ")
                )),
            };
            message.map(|message| Issue::new(origin, message))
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
