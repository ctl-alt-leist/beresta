//! `beresta files`: the notes that compile, in order, one path per line.

use std::io::{self, Write};
use std::process::ExitCode;

use beresta::project::Document;

/// Lists the project's notes in document order, from the project root.
pub fn run(document: &Document, output: &mut impl Write) -> io::Result<ExitCode> {
    for place in &document.notes {
        writeln!(output, "{}", place.relative.display())?;
    }

    Ok(ExitCode::SUCCESS)
}
