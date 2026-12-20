//! `beresta files`: the notes that compile, in order, one path per line.

use std::io::{self, Write};
use std::process::ExitCode;

use beresta::project::Project;

/// Lists the project's notes in document order, from the project root.
pub fn run(project: &Project, output: &mut impl Write) -> io::Result<ExitCode> {
    for place in &project.notes {
        writeln!(output, "{}", place.relative.display())?;
    }

    Ok(ExitCode::SUCCESS)
}
