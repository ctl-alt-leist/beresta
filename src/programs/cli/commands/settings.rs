//! `beresta settings`: the device's folders, shown, set, or put back to
//! their defaults.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use beresta::history::{HistoryError, Setting, Settings, to_home};

/// Sets each folder in `changes`, a folder or with none its default, saves
/// the settings when anything changed, and shows them all.
///
/// # Errors
///
/// The settings cannot be read or saved, a folder given is not one, or the
/// output cannot be written.
pub fn run(
    changes: &[(Setting, Option<PathBuf>)],
    output: &mut impl Write,
) -> Result<ExitCode, HistoryError> {
    let mut settings = Settings::load()?;
    changes.iter().try_for_each(|(setting, folder)| {
        let whole = folder.as_deref().map(std::path::absolute).transpose();
        whole
            .map_err(|source| HistoryError::Io {
                path: folder.clone().unwrap_or_default(),
                source,
            })
            .and_then(|whole| settings.set(*setting, whole.as_deref()))
    })?;
    if !changes.is_empty() {
        settings.save()?;
    }
    show(&settings, output)?;

    Ok(ExitCode::SUCCESS)
}

/// Writes each folder setting: its folder in force, and whether it is set
/// or the default.
fn show(settings: &Settings, output: &mut impl Write) -> Result<(), HistoryError> {
    let lines = Setting::ALL.iter().map(|setting| {
        let folder = settings
            .in_force(*setting)
            .map_or_else(|| "none".to_owned(), |folder| shown(&folder));
        let source = match (settings.set_to(*setting), setting.default_source()) {
            (Some(_), _) => String::new(),
            (None, Some(source)) => format!("  (default: {source})"),
            (None, None) => "  (default)".to_owned(),
        };
        format!("{:<17}{folder}{source}", setting.label())
    });
    let written = lines
        .map(|line| writeln!(output, "{line}"))
        .collect::<std::io::Result<()>>();

    written.map_err(|source| HistoryError::Io {
        path: PathBuf::from("output"),
        source,
    })
}

/// `folder` as the writer knows it, from `~` within the home folder.
fn shown(folder: &Path) -> String {
    to_home(folder).display().to_string()
}
