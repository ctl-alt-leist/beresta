//! `beresta toc`: the project as a table of contents.

use std::io::{self, Write};
use std::process::ExitCode;

use beresta::project::roles::Role;
use beresta::project::{Document, Entry, EntryKind};

/// The column the roles are written in.
const ROLE_COLUMN: usize = 56;

/// Prints the document's title and its contents as an indented outline,
/// each entry with its role. `depth` limits how deep directories open.
pub fn run(
    document: &Document,
    depth: Option<usize>,
    output: &mut impl Write,
) -> io::Result<ExitCode> {
    writeln!(output, "{}", document.title())?;
    if let Some(subtitle) = &document.info.subtitle {
        writeln!(output, "{subtitle}")?;
    }
    writeln!(output)?;
    write_entries(&document.contents, 0, false, depth, output)?;

    Ok(ExitCode::SUCCESS)
}

fn write_entries(
    entries: &[Entry],
    level: usize,
    inside_chapter: bool,
    depth: Option<usize>,
    output: &mut impl Write,
) -> io::Result<()> {
    for entry in entries {
        let name = format!(
            "{}{}",
            "  ".repeat(level),
            entry.name.strip_suffix(".md").unwrap_or(&entry.name)
        );
        let role = role_label(entry, inside_chapter);
        writeln!(
            output,
            "{}",
            format!("{name:<ROLE_COLUMN$} {role}").trim_end()
        )?;

        if let EntryKind::Directory(children) = &entry.kind
            && depth.is_none_or(|depth| level + 1 < depth)
        {
            let opens_chapter = inside_chapter || entry.division.role == Role::Chapter;
            write_entries(children, level + 1, opens_chapter, depth, output)?;
        }
    }

    Ok(())
}

/// What the outline calls an entry. A numbered note is a section of its
/// chapter and needs no label; a numbered directory inside a chapter is a
/// sub-chapter.
fn role_label(entry: &Entry, inside_chapter: bool) -> String {
    let is_directory = matches!(entry.kind, EntryKind::Directory(_));
    let division = entry.division;
    let label = match (division.role, is_directory) {
        (Role::Appendix, _) => division.letter.map_or_else(
            || "appendix".to_owned(),
            |letter| format!("appendix {letter}"),
        ),
        (Role::FrontMatter, _) => Role::FrontMatter.name().to_owned(),
        (Role::Chapter, true) if inside_chapter => "sub-chapter".to_owned(),
        (Role::Chapter | Role::Part, true) => division.role.name().to_owned(),
        _ => String::new(),
    };

    label
}
