//! `beresta check`: problems in the project and in its document, lines
//! longer than the line length, figures written as HTML, departures from
//! the house layout among them, and fonts only this device has, with a
//! failing status when there are any.

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use beresta::document::model::Document;
use beresta::issues::Issue;
use beresta::project::Project;

/// Prints the problems in the project's configuration and in its document,
/// such as a reference that names nothing, and fails when there are any.
pub fn run(
    project: &Project,
    document: &Document,
    output: &mut impl Write,
) -> io::Result<ExitCode> {
    let problems = beresta::problems::of(project, document);
    let issues: Vec<&Issue> = problems.iter().collect();
    let status = if issues.is_empty() {
        writeln!(output, "no problems in {}", project.folder().display())?;

        ExitCode::SUCCESS
    } else {
        write_issues(&issues, &project.root, output)?;

        ExitCode::FAILURE
    };

    Ok(status)
}

/// Writes `issues`, under a heading, when there are any.
pub fn write_issues(issues: &[&Issue], root: &Path, output: &mut impl Write) -> io::Result<()> {
    if !issues.is_empty() {
        writeln!(output)?;
        writeln!(output, "{} problems", issues.len())?;
        for issue in issues {
            let origin = super::shown(Path::new(&issue.origin), root);
            match issue.line {
                Some(line) => writeln!(output, "  {origin}:{line}: {}", issue.message)?,
                None => writeln!(output, "  {origin}: {}", issue.message)?,
            }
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
            printed.contains("Note.md:3: a figure written in HTML"),
            "{printed}"
        );
        assert_eq!(status, ExitCode::FAILURE);
    }
}
