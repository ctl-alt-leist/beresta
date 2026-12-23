//! `beresta library`: the library of works to read and cite: what is in it,
//! a search of it, its tags, its problems, its groups, the names of its
//! files, and citing a work in a project.

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use beresta::library::{Library, LibraryError, Query, Shelf, Work};

/// A line for one work: its year, its authors, its title, and its handle,
/// marked when its file is not on this device.
fn line(library: &Library, work: &Work) -> String {
    let year = work.year.as_deref().unwrap_or("    ");
    let here = if library.path_of(work).is_some() {
        " "
    } else {
        "·"
    };

    format!(
        "{year} {here} {}  {}  [{}]",
        work.authors, work.title, work.handle
    )
}

/// What is in the library: its works, books and the rest, how many are on
/// this device, its groups, and how many problems and loose files it has.
pub fn summary(library: &Library, output: &mut impl Write) -> io::Result<ExitCode> {
    let books = library.works.iter().filter(|work| work.is_book()).count();
    let here = library
        .works
        .iter()
        .filter(|work| library.path_of(work).is_some())
        .count();
    writeln!(output, "{}", library.root.display())?;
    writeln!(
        output,
        "{} works: {books} books, {} articles; {here} on this device",
        library.works.len(),
        library.works.len() - books
    )?;
    writeln!(
        output,
        "{} areas, {} kinds, {} tags",
        library.vocabulary.areas.len(),
        library.vocabulary.kinds.len(),
        library.vocabulary.tags.len()
    )?;
    for group in &library.groups {
        writeln!(output, "group {}: {} works", group.name, group.works.len())?;
    }
    writeln!(output, "files named by {}", library.pattern)?;
    if !library.loose.is_empty() {
        writeln!(output, "{} files no work names", library.loose.len())?;
    }
    if !library.issues.is_empty() {
        writeln!(
            output,
            "{} problems: beresta library check",
            library.issues.len()
        )?;
    }

    Ok(ExitCode::SUCCESS)
}

/// The works a search finds, one to a line, with how many.
pub fn find(library: &Library, query: &Query, output: &mut impl Write) -> io::Result<ExitCode> {
    let found = library.find(query);
    for work in &found {
        writeln!(output, "{}", line(library, work))?;
    }
    writeln!(output, "{} works", found.len())?;

    Ok(ExitCode::SUCCESS)
}

/// The tags among the works a search finds, the most carried first.
pub fn tags(library: &Library, query: &Query, output: &mut impl Write) -> io::Result<ExitCode> {
    for (tag, count) in Library::tags_among(&library.find(query)) {
        writeln!(output, "{count:>4}  {tag}")?;
    }

    Ok(ExitCode::SUCCESS)
}

/// The library's problems and the files no work names, failing when there
/// are any problems.
pub fn check(library: &Library, output: &mut impl Write) -> io::Result<ExitCode> {
    for issue in &library.issues {
        writeln!(output, "{}: {}", issue.origin, issue.message)?;
    }
    for file in &library.loose {
        writeln!(output, "{file}: no work names this file")?;
    }
    let status = if library.issues.is_empty() {
        writeln!(output, "no problems")?;
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    };

    Ok(status)
}

/// The renames the pattern, or the library's own, would make; with `apply`,
/// makes them and keeps the pattern as the library's.
///
/// # Errors
///
/// A file cannot be moved, or the catalog or settings written.
pub fn names(
    library: &mut Library,
    pattern: Option<&str>,
    apply: bool,
    output: &mut impl Write,
) -> Result<ExitCode, LibraryError> {
    let pattern = pattern.map_or_else(|| library.pattern.clone(), str::to_owned);
    let (renames, issues) = library.renames(&pattern);
    let written = (|| -> io::Result<()> {
        for rename in &renames {
            writeln!(output, "{}\n  → {}", rename.from, rename.to)?;
        }
        for issue in &issues {
            writeln!(output, "{}: {}", issue.origin, issue.message)?;
        }
        let verb = if apply {
            "renamed"
        } else {
            "to rename; --apply renames them"
        };
        writeln!(output, "{} {verb}", renames.len())
    })();
    written.map_err(|source| LibraryError::Write {
        path: library.root.clone(),
        source,
    })?;
    if apply {
        library.rename(&renames)?;
        if pattern != library.pattern {
            library.set_pattern(&pattern)?;
        }
    }

    Ok(ExitCode::SUCCESS)
}

/// What to do with a group.
pub struct GroupChange<'a> {
    /// The group.
    pub name: &'a str,
    /// Works to add, making the group when it is not there.
    pub add: &'a [String],
    /// Works to take out.
    pub remove: &'a [String],
    /// A new name.
    pub rename: Option<&'a str>,
    /// Whether to delete it.
    pub delete: bool,
}

/// Lists the groups, or makes the change to one and lists its works.
///
/// # Errors
///
/// The group or a work is not there, the name is taken, or the groups'
/// file cannot be written.
pub fn group(
    library: &mut Library,
    change: Option<&GroupChange<'_>>,
    output: &mut impl Write,
) -> Result<ExitCode, LibraryError> {
    let mut shown = None;
    if let Some(change) = change {
        let is_new = library.groups.iter().all(|group| group.name != change.name);
        if change.delete {
            library.delete_group(change.name)?;
        } else {
            if is_new && !change.add.is_empty() {
                library.make_group(change.name, change.add)?;
            } else if !change.add.is_empty() {
                library.add_to_group(change.name, change.add)?;
            }
            if !change.remove.is_empty() {
                library.remove_from_group(change.name, change.remove)?;
            }
            if let Some(new_name) = change.rename {
                library.rename_group(change.name, new_name)?;
            }
            shown = Some(change.rename.unwrap_or(change.name).to_owned());
        }
    }
    let written = (|| -> io::Result<()> {
        match &shown {
            Some(name) => {
                let query = Query {
                    group: Some(name.clone()),
                    ..Query::default()
                };
                for work in library.find(&query) {
                    writeln!(output, "{}", line(library, work))?;
                }
            }
            None => {
                for group in &library.groups {
                    writeln!(output, "{}: {} works", group.name, group.works.len())?;
                }
            }
        }
        Ok(())
    })();
    written.map_err(|source| LibraryError::Write {
        path: library.root.clone(),
        source,
    })?;

    Ok(ExitCode::SUCCESS)
}

/// Cites the work in the project at `project`, and prints the citation to
/// write.
///
/// # Errors
///
/// No work has the handle, or the project's files cannot be written.
pub fn cite(
    library: &Library,
    handle: &str,
    project: &Path,
    output: &mut impl Write,
) -> Result<ExitCode, LibraryError> {
    let root = beresta::project::find_document(project).unwrap_or_else(|_| project.to_path_buf());
    let copied = library.cite(&root, handle)?;
    let said = if copied {
        format!("[@{handle}]  copied into the project's references")
    } else {
        format!("[@{handle}]  already in the project's references")
    };
    writeln!(output, "{said}").map_err(|source| LibraryError::Write { path: root, source })?;

    Ok(ExitCode::SUCCESS)
}

/// The shelf the flags ask for.
#[must_use]
pub fn shelf(books: bool, articles: bool) -> Shelf {
    match (books, articles) {
        (true, _) => Shelf::Books,
        (_, true) => Shelf::Articles,
        _ => Shelf::All,
    }
}
