//! `pinax profiles`: the profile in force, the sources of its settings, the
//! profiles the project can be set through, the document's information, the
//! bibliography, and any problems with them. It also writes pinax's default
//! profiles and lexicon out to the configuration folder, where the writer can
//! read them and copy one to change it.

use std::io::{self, Write};
use std::process::ExitCode;

use pinax::defaults;
use pinax::project::profile::available;
use pinax::project::{ProfileSource, Project};

use super::shown;

/// Prints how the project is configured.
pub fn run(project: &Project, output: &mut impl Write) -> io::Result<ExitCode> {
    let root = &project.root;
    let profile = &project.profile;
    let document = &project.document;
    let profiles = available(root);
    // The defaults are read from pinax itself; one not written out is only
    // not there to read.
    if let Some(folder) = pinax::config::profiles() {
        drop(defaults::write_profiles(&folder));
    }
    if let Some(folder) = pinax::config::lexicon() {
        drop(defaults::write_lexicon(&folder));
    }

    writeln!(output, "project       {}", root.display())?;
    writeln!(output, "profile       {}", profile.name)?;
    for (position, source) in profile.sources.iter().enumerate() {
        let label = if position == 0 { "settings" } else { "" };
        let source = match source {
            ProfileSource::File(path) => shown(path, root),
            other => other.to_string(),
        };
        writeln!(output, "{label:<13} {source}")?;
    }
    writeln!(output, "profiles      {}", profiles.join(", "))?;
    writeln!(output)?;
    writeln!(
        output,
        "title         {}",
        document.title.as_deref().unwrap_or("(none)")
    )?;
    if let Some(subtitle) = &document.subtitle {
        writeln!(output, "subtitle      {subtitle}")?;
    }
    writeln!(output, "authors       {}", document.authors.join(", "))?;
    if let Some(date) = &document.date {
        writeln!(output, "date          {date}")?;
    }
    match &project.bibliography {
        Some(bibliography) => writeln!(
            output,
            "bibliography  {} ({} works)",
            shown(&bibliography.path, root),
            bibliography.references.len()
        )?,
        None => writeln!(output, "bibliography  (none)")?,
    }
    super::check::write_issues(
        &project.issues.iter().collect::<Vec<_>>(),
        &project.root,
        output,
    )?;

    Ok(ExitCode::SUCCESS)
}
