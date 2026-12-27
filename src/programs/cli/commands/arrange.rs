//! `beresta move`, `beresta rename`, `beresta renumber`, `beresta new`, and
//! `beresta trash`: arranging the files of a project so their numerals keep
//! the order and the links to what moved still find it, each rename and
//! mended note said in a line.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::Failure;

use beresta::ops::arrange::{self, Change, Place};
use beresta::project::paths::is_note_name;
use beresta::project::roles::{Division, Role};

/// Makes a new empty note, or folder, at `path`. A numbered name takes its
/// number's place in its run, and a plain one is numbered at `at`, from 1,
/// or as an appendix when `as_appendix`; otherwise it stays unnumbered. The
/// names after it are renumbered, and the links to them mended.
///
/// # Errors
///
/// When a file is already there, or the note cannot be made, placed, or
/// said.
pub fn new(
    path: &Path,
    is_folder: bool,
    at: Option<usize>,
    as_appendix: bool,
    output: &mut impl Write,
) -> Result<ExitCode, Failure> {
    let path = absolute(path);
    let name = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let path = if is_folder || is_note_name(&name) {
        path
    } else {
        path.with_file_name(format!("{name}.md"))
    };
    let folder = path.parent().map_or_else(PathBuf::new, Path::to_path_buf);
    let beside: Vec<String> = std::fs::read_dir(&folder)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|item| item.file_name().to_string_lossy().into_owned())
        .collect();
    let beside: Vec<&str> = beside.iter().map(String::as_str).collect();
    let division = Division::of(&name, &beside);
    let role = match (as_appendix, division.role, at) {
        (true, _, _) => Role::Appendix,
        (false, Role::Plain, Some(_)) => Role::Chapter,
        (false, role, _) => role,
    };
    let position = at
        .map(|at| at.saturating_sub(1))
        .or_else(|| (division.number > 0).then(|| division.number as usize - 1))
        .unwrap_or(usize::MAX);
    let place = if role == Role::Plain {
        Place::Unnumbered
    } else {
        Place::Among { role, position }
    };
    let (_, change) = arrange::create(&path, is_folder, place, &links_root(&path))?;
    // What was made, then each rename, its own into its numbered name first.
    writeln!(output, "made {}", shown_path(&path))?;
    if !change.renames.is_empty() {
        tell(&change, output)?;
    }

    Ok(ExitCode::SUCCESS)
}

/// Moves `item` to the Trash and closes up the run it leaves, mending the
/// links to the names renumbered.
///
/// # Errors
///
/// When the Trash refuses it, or a name around it cannot be renumbered or
/// the change said.
pub fn trash(item: &Path, output: &mut impl Write) -> Result<ExitCode, Failure> {
    let item = absolute(item);
    let change = arrange::trash(&item, &links_root(&item), beresta::platform::trash)?;
    writeln!(output, "moved {} to the Trash", shown_path(&item))?;
    if !change.renames.is_empty() {
        tell(&change, output)?;
    }

    Ok(ExitCode::SUCCESS)
}

/// Moves `item` into `folder`, at `at` among its role's numbered names
/// there, from 1, or after the last; as an appendix when `as_appendix`.
///
/// # Errors
///
/// When the move cannot be made, or said.
pub fn move_to(
    item: &Path,
    folder: &Path,
    at: Option<usize>,
    as_appendix: bool,
    output: &mut impl Write,
) -> Result<ExitCode, Failure> {
    let item = absolute(item);
    let folder = absolute(folder);
    let role = if as_appendix {
        Role::Appendix
    } else {
        arrange::role_of(&item)?
    };
    let place = if role == Role::Plain {
        Place::Unnumbered
    } else {
        Place::Among {
            role,
            position: at.map_or(usize::MAX, |at| at.saturating_sub(1)),
        }
    };
    let change = arrange::move_to(&item, &folder, place, &links_root(&item))?;
    tell(&change, output)?;

    Ok(ExitCode::SUCCESS)
}

/// Renames `item` to `name`.
///
/// # Errors
///
/// When the rename cannot be made, or said.
pub fn rename(item: &Path, name: &str, output: &mut impl Write) -> Result<ExitCode, Failure> {
    let item = absolute(item);
    let change = arrange::rename(&item, name, &links_root(&item))?;
    tell(&change, output)?;

    Ok(ExitCode::SUCCESS)
}

/// Renumbers the runs of `folder`.
///
/// # Errors
///
/// When the renumbering cannot be made, or said.
pub fn renumber(folder: &Path, output: &mut impl Write) -> Result<ExitCode, Failure> {
    let folder = absolute(folder);
    let change = arrange::renumber(&folder, &links_root(&folder))?;
    tell(&change, output)?;

    Ok(ExitCode::SUCCESS)
}

/// Where links are read from: the project's root, or, outside a project,
/// the folder holding `path`.
fn links_root(path: &Path) -> PathBuf {
    beresta::project::find_root(path)
        .ok()
        .or_else(|| path.parent().map(Path::to_path_buf))
        .unwrap_or_default()
}

fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).map_or_else(
        |_| path.to_path_buf(),
        |path| beresta::project::paths::normalize(&path),
    )
}

/// Says each rename of `change` that a writer would see, and each note whose
/// links were mended.
fn tell(change: &Change, output: &mut impl Write) -> io::Result<()> {
    let shown: Vec<&arrange::Rename> = change
        .renames
        .iter()
        .filter(|rename| !is_hidden(&rename.from) && !is_hidden(&rename.to))
        .collect();
    let moved_through_hiding = moved_whole(change);
    for (from, to) in shown
        .iter()
        .map(|rename| (rename.from.clone(), rename.to.clone()))
        .chain(moved_through_hiding)
    {
        writeln!(output, "{} → {}", shown_path(&from), shown_path(&to))?;
    }
    for edit in &change.edits {
        writeln!(output, "mended the links in {}", shown_path(&edit.path))?;
    }
    if change.renames.is_empty() {
        writeln!(output, "nothing to change")?;
    }

    Ok(())
}

/// The moved name itself, from where it was to where it went, which went by
/// a hidden name between.
fn moved_whole(change: &Change) -> Option<(PathBuf, PathBuf)> {
    let first = change.renames.first()?;
    let last = change
        .renames
        .iter()
        .rev()
        .find(|rename| rename.from == first.to)?;

    // A name that came back to itself, as one made at its own number does,
    // did not move.
    (first.from != last.to).then(|| (first.from.clone(), last.to.clone()))
}

/// `path` from the current folder when it is within it, as the writer
/// named it.
fn shown_path(path: &Path) -> String {
    let here = std::env::current_dir().ok();
    let within = here
        .as_deref()
        .and_then(|here| path.strip_prefix(here).ok());

    within.unwrap_or(path).display().to_string()
}

fn is_hidden(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.to_string_lossy().starts_with('.'))
}
