//! `beresta profiles`: the profile in force, the sources of its settings, the
//! profiles the project can be set through, the fonts it is set in and
//! where each was found, the document's information, the bibliography, and
//! any problems with them. It also writes beresta's default
//! profiles, lexicon, and fonts out to the configuration folder, where the
//! writer can read them and copy one to change it.

use std::io::{self, Write};
use std::process::ExitCode;

use beresta::defaults;
use beresta::document::layout::fonts::{self, FontBook, FontOrigin};
use beresta::document::layout::style::Style;
use beresta::project::profile::available;
use beresta::project::{Document, ProfileSource};

use super::shown;

/// Prints how the project is configured.
pub fn run(document: &Document, output: &mut impl Write) -> io::Result<ExitCode> {
    let root = &document.project.root;
    let profile = &document.profile;
    let text = &document.info;
    let profiles = available(root);
    // The defaults are read from beresta itself; one not written out is only
    // not there to read.
    if let Some(folder) = beresta::config::profiles() {
        drop(defaults::write_profiles(&folder));
    }
    if let Some(folder) = beresta::config::lexicon() {
        drop(defaults::write_lexicon(&folder));
    }
    if let Some(folder) = beresta::config::fonts() {
        drop(defaults::write_fonts(&folder));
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
    let names: Vec<&str> = profiles.iter().map(|listed| listed.name.as_str()).collect();
    writeln!(output, "profiles      {}", names.join(", "))?;
    writeln!(output)?;
    let style = Style::from_profile(profile).0;
    let found = fonts::found(&mut FontBook::for_project(root), &style);
    for (position, font) in found.iter().enumerate() {
        let label = if position == 0 { "fonts" } else { "" };
        let family = font.family.as_deref().unwrap_or("(none of them)");
        let origin = match &font.origin {
            Some(FontOrigin::Beresta) => "beresta".to_owned(),
            Some(FontOrigin::Project(path)) => shown(path, root),
            Some(FontOrigin::Configuration(path) | FontOrigin::Installed(path)) => {
                path.display().to_string()
            }
            None => font.asked.join(", "),
        };
        let device = if font
            .origin
            .as_ref()
            .is_some_and(FontOrigin::is_this_device_only)
        {
            ", this device only"
        } else {
            ""
        };
        writeln!(
            output,
            "{label:<13} {:<13} {family} ({origin}{device})",
            font.role
        )?;
    }
    writeln!(output)?;
    writeln!(
        output,
        "title         {}",
        text.title.as_deref().unwrap_or("(none)")
    )?;
    if let Some(subtitle) = &text.subtitle {
        writeln!(output, "subtitle      {subtitle}")?;
    }
    let authors: Vec<String> = text
        .authors
        .iter()
        .map(|author| match &author.affiliation {
            Some(affiliation) => format!("{} ({affiliation})", author.name),
            None => author.name.clone(),
        })
        .collect();
    writeln!(output, "authors       {}", authors.join(", "))?;
    if let Some(date) = &text.date {
        writeln!(output, "date          {date}")?;
    }
    match &document.bibliography {
        Some(bibliography) => writeln!(
            output,
            "bibliography  {} ({} works)",
            shown(&bibliography.path, root),
            bibliography.references.len()
        )?,
        None => writeln!(output, "bibliography  (none)")?,
    }
    super::check::write_issues(
        &document.issues.iter().collect::<Vec<_>>(),
        &document.project.root,
        output,
    )?;

    Ok(ExitCode::SUCCESS)
}
