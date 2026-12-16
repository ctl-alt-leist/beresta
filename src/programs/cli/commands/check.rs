//! `pinax check`: problems in the project and in its document, and a failing
//! status when there are any.

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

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
    let issues: Vec<&Issue> = project.issues.iter().chain(&document.issues).collect();
    let status = if issues.is_empty() {
        writeln!(output, "no problems in {}", project.root.display())?;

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
            writeln!(output, "  {origin}: {}", issue.message)?;
        }
    }

    Ok(())
}
