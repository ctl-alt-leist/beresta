//! `beresta build`: the PDF written beside what was built, and the problems
//! found on the way.

use std::io::{self, Write};
use std::process::ExitCode;

use beresta::build::Build;

/// Reports where the PDF went, its length, and any problems.
pub fn report(build: &Build, output: &mut impl Write) -> io::Result<ExitCode> {
    writeln!(
        output,
        "wrote {} ({} pages)",
        build.output.display(),
        build.pages
    )?;
    if !build.issues.is_empty() {
        writeln!(output)?;
        writeln!(output, "{} problems", build.issues.len())?;
        for issue in &build.issues {
            writeln!(output, "  {issue}")?;
        }
    }

    Ok(ExitCode::SUCCESS)
}
