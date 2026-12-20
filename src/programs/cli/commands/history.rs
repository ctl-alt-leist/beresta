//! `beresta history` and `beresta restore`: the project's revisions, and
//! bringing an earlier state back.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use beresta::history::{Change, History, HistoryError};

/// Lists the revisions, latest first, after recording the folder; with
/// `file`, only those that changed it.
///
/// # Errors
///
/// The history cannot be read, or the output written.
pub fn list(
    history: &mut History,
    file: Option<&Path>,
    output: &mut impl Write,
) -> Result<ExitCode, HistoryError> {
    history.record()?;
    let only = file.map(|file| project_path(history.root(), file));
    for listed in history.revisions()? {
        let changes = history.changes(listed.name)?;
        let touches = only
            .as_ref()
            .is_none_or(|path| changes.iter().any(|(changed, _)| changed == path));
        if touches {
            let labels: String = listed
                .labels
                .iter()
                .flat_map(|label| ["  \"", label.as_str(), "\""])
                .collect();
            let merge = if listed.revision.parents.len() > 1 {
                "  merge"
            } else {
                ""
            };
            writeln!(
                output,
                "{}  {}  {:<12} {}{merge}{labels}",
                listed.name.short(),
                date_time(listed.revision.time),
                listed.device_name,
                summary(&changes),
            )
            .map_err(write_error)?;
        }
    }

    Ok(ExitCode::SUCCESS)
}

/// Prints what one revision changed, path by path.
///
/// # Errors
///
/// No revision answers to `revision`, or the output cannot be written.
pub fn show(
    history: &History,
    revision: &str,
    output: &mut impl Write,
) -> Result<ExitCode, HistoryError> {
    let revision = history.find(revision)?;
    for (path, change) in history.changes(revision)? {
        let mark = match change {
            Change::Added => "added  ",
            Change::Changed => "changed",
            Change::Removed => "removed",
        };
        writeln!(output, "{mark}  {path}").map_err(write_error)?;
    }

    Ok(ExitCode::SUCCESS)
}

/// Records the folder and names the revision it stands at.
///
/// # Errors
///
/// The folder cannot be recorded, or the output written.
pub fn name(
    history: &mut History,
    label: &str,
    output: &mut impl Write,
) -> Result<ExitCode, HistoryError> {
    let revision = history.name(label)?;
    writeln!(output, "named {} \"{label}\"", revision.short()).map_err(write_error)?;

    Ok(ExitCode::SUCCESS)
}

/// Brings back `files`, or the whole project, as they were at `revision`.
///
/// # Errors
///
/// No revision answers to `revision`, or the folder cannot be written.
pub fn restore(
    history: &mut History,
    revision: &str,
    files: &[PathBuf],
    output: &mut impl Write,
) -> Result<ExitCode, HistoryError> {
    let revision = history.find(revision)?;
    let paths: Vec<String> = files
        .iter()
        .map(|file| project_path(history.root(), file))
        .collect();
    let written = history.restore(revision, &paths)?;
    writeln!(
        output,
        "restored {} files from {}",
        written.len(),
        revision.short()
    )
    .map_err(write_error)?;
    for path in written {
        writeln!(output, "  {path}").map_err(write_error)?;
    }

    Ok(ExitCode::SUCCESS)
}

/// `file`, given as the writer typed it, as a path from the project root.
pub fn project_path(root: &Path, file: &Path) -> String {
    let absolute = std::path::absolute(file).unwrap_or_else(|_| file.to_path_buf());
    let relative = absolute.strip_prefix(root).unwrap_or(file);

    relative
        .components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn summary(changes: &[(String, Change)]) -> String {
    let count = |kind| changes.iter().filter(|(_, change)| *change == kind).count();
    let parts: Vec<String> = [
        (Change::Added, "added"),
        (Change::Changed, "changed"),
        (Change::Removed, "removed"),
    ]
    .into_iter()
    .filter(|(kind, _)| count(*kind) > 0)
    .map(|(kind, word)| format!("{} {word}", count(kind)))
    .collect();

    if parts.is_empty() {
        "no changes".to_owned()
    } else {
        parts.join(", ")
    }
}

/// A time in seconds since 1970 as a UTC date and time, `2026-12-16 14:03`.
fn date_time(seconds: u64) -> String {
    let days = i64::try_from(seconds / 86_400).unwrap_or(0);
    let minutes = seconds % 86_400 / 60;
    // The civil calendar from a day count, after Howard Hinnant's method.
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);

    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}",
        minutes / 60,
        minutes % 60
    )
}

fn write_error(source: io::Error) -> HistoryError {
    HistoryError::io(Path::new("the output"), source)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_print_as_utc_dates() {
        assert_eq!(date_time(0), "1970-01-01 00:00");
        assert_eq!(date_time(951_782_400), "2000-02-29 00:00");
        assert_eq!(date_time(1_797_430_980), "2026-12-16 14:23");
    }
}
