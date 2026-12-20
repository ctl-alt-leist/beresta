//! A record of what went wrong, for whoever looks into it later: each
//! problem the app told the writer, and each failure it met on its own,
//! appended with the time to `log.txt` in the state folder, where it can be
//! read on a Mac and copied from an iPad.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config;

/// The log's name in the state folder.
pub const FILE: &str = "log.txt";

/// The most the log grows to before its older half is let go.
const LIMIT: u64 = 256 * 1024;

/// The log in this device's state folder.
#[must_use]
pub fn file() -> Option<PathBuf> {
    config::state_folder().map(|folder| folder.join(FILE))
}

/// Writes `line` to this device's log. A log that cannot be written is let
/// be: a record of problems must never become one.
pub fn write(line: &str) {
    if let Some(path) = file() {
        drop(append(&path, line, now()));
    }
}

/// Appends `line`, after `seconds` since 1970 as a time in UTC, to the log
/// at `path`, first keeping only the newer half of a log grown past its
/// limit.
///
/// # Errors
///
/// The log or its folder cannot be read or written.
pub fn append(path: &Path, line: &str, seconds: u64) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let size = std::fs::metadata(path).map_or(0, |found| found.len());
    if size > LIMIT {
        let kept = std::fs::read_to_string(path)?;
        let half = kept.len() / 2;
        let from = kept[half..]
            .find('\n')
            .map_or(kept.len(), |at| half + at + 1);
        std::fs::write(path, &kept[from..])?;
    }
    let mut log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;

    writeln!(log, "{}  {line}", utc(seconds))
}

/// The seconds since 1970, now.
#[must_use]
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// `seconds` since 1970 as a date and time in UTC.
#[must_use]
pub fn utc(seconds: u64) -> String {
    let days = i64::try_from(seconds / 86_400).unwrap_or(0);
    let time = seconds % 86_400;
    // The civil calendar from a count of days, after Howard Hinnant.
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_shifted = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_shifted + 2) / 5 + 1;
    let month = if month_shifted < 10 {
        month_shifted + 3
    } else {
        month_shifted - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);

    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}Z",
        time / 3600,
        time % 3600 / 60,
        time % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_tells_the_time_in_utc() {
        assert_eq!(utc(0), "1970-01-01 00:00:00Z");
        assert_eq!(utc(951_782_400), "2000-02-29 00:00:00Z");
        assert_eq!(utc(1_797_633_845), "2026-12-18 22:44:05Z");
    }

    #[test]
    fn lines_are_appended_with_the_time_and_a_full_log_keeps_its_newer_half() {
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("state").join(FILE);
        append(&path, "first", 0).expect("written");
        append(&path, "second", 1).expect("written");
        assert_eq!(
            std::fs::read_to_string(&path).expect("read"),
            "1970-01-01 00:00:00Z  first\n1970-01-01 00:00:01Z  second\n"
        );

        let line = "x".repeat(99);
        let lines = usize::try_from(LIMIT / 100 + 10).expect("small");
        let full = (0..lines)
            .map(|n| [line.as_str(), &(n % 10).to_string(), "\n"].concat())
            .collect::<String>();
        std::fs::write(&path, &full).expect("written");
        append(&path, "last", 0).expect("written");
        let kept = std::fs::read_to_string(&path).expect("read");
        assert!(kept.len() < full.len() / 2 + 200, "the older half let go");
        assert!(kept.starts_with('x'), "from the start of a line");
        assert!(kept.ends_with("  last\n"));
    }
}
