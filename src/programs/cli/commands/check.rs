//! `pinax check`: problems in the project, and a failing status when there
//! are any.

use std::io::{self, Write};
use std::process::ExitCode;

use pinax::project::Project;

/// Prints the project's issues and fails when there are any.
pub fn run(project: &Project, output: &mut impl Write) -> io::Result<ExitCode> {
    let status = if project.issues.is_empty() {
        writeln!(output, "no problems in {}", project.root.display())?;

        ExitCode::SUCCESS
    } else {
        write_issues(project, output)?;

        ExitCode::FAILURE
    };

    Ok(status)
}

/// Writes the project's issues, under a heading, when there are any.
pub fn write_issues(project: &Project, output: &mut impl Write) -> io::Result<()> {
    if !project.issues.is_empty() {
        writeln!(output)?;
        writeln!(output, "{} problems", project.issues.len())?;
        for issue in &project.issues {
            let origin = super::shown(std::path::Path::new(&issue.origin), &project.root);
            writeln!(output, "  {origin}: {}", issue.message)?;
        }
    }

    Ok(())
}
