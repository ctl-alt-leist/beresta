//! The built-in defaults, embedded from `assets/` so that the engine carries
//! exactly one copy of them and every program reads the same values: the
//! base every profile rests on, and the default profiles (`defaults/book`,
//! `defaults/article`, and the journals').
//!
//! The defaults are also written out, into the configuration folder's
//! `profiles/defaults/`, so the writer can read them
//! and copy one to change it. pinax reads its own embedded copies, never
//! those files, so a default means the same thing to every writer of one
//! version of pinax; the files are rewritten whenever they differ.

use std::path::Path;
use std::sync::LazyLock;

use toml::Table;

use crate::history::HistoryError;
use crate::history::store::write_atomically;

/// The base: every key a profile may set, with its value. Every profile is
/// laid over it.
pub const BASE: &str = include_str!("../../assets/profiles/defaults/base.toml");

/// The folder, within a profiles folder, that holds pinax's defaults, and
/// the prefix that names one.
pub const DEFAULTS_FOLDER: &str = "defaults";

/// The default profiles, by name within `defaults/`.
const PROFILES: [(&str, &str); 4] = [
    (
        "article",
        include_str!("../../assets/profiles/defaults/article.toml"),
    ),
    (
        "book",
        include_str!("../../assets/profiles/defaults/book.toml"),
    ),
    (
        "jhep",
        include_str!("../../assets/profiles/defaults/jhep.toml"),
    ),
    (
        "physical-review",
        include_str!("../../assets/profiles/defaults/physical-review.toml"),
    ),
];

/// What the written-out defaults say of themselves.
const PROFILES_README: &str = include_str!("../../assets/profiles/defaults/README.md");

/// The base, parsed once.
pub static BASE_TABLE: LazyLock<Table> = LazyLock::new(|| {
    BASE.parse()
        .expect("the embedded base profile is valid TOML, as a test checks")
});

/// The text of the default profile called `name` within `defaults/`.
#[must_use]
pub fn profile(name: &str) -> Option<&'static str> {
    let found = PROFILES
        .iter()
        .find(|(profile_name, _)| *profile_name == name)
        .map(|(_, text)| *text);

    found
}

/// The names of the default profiles within `defaults/`, in order.
pub fn profile_names() -> impl Iterator<Item = &'static str> {
    PROFILES.iter().map(|(name, _)| *name)
}

/// Writes the default profiles into `folder`'s `defaults/`, with the base
/// and a note saying what they are, when they differ from what is there;
/// a `.toml` file there that is not a default is taken away, so the folder
/// is always pinax's own. True when anything was written.
///
/// # Errors
///
/// When the folder cannot be read or written.
pub fn write_profiles(folder: &Path) -> Result<bool, HistoryError> {
    let files = PROFILES
        .iter()
        .map(|(name, text)| (format!("{name}.toml"), *text))
        .chain([
            ("base.toml".to_owned(), BASE),
            ("README.md".to_owned(), PROFILES_README),
        ]);

    write_folder(
        &folder.join(DEFAULTS_FOLDER),
        &files.collect::<Vec<_>>(),
        "toml",
    )
}

/// Makes `folder` hold `files`, each as given, and no other file ending in
/// `.<owned>`: writes each that differs, takes the strays away.
fn write_folder(
    folder: &Path,
    files: &[(String, &str)],
    owned: &str,
) -> Result<bool, HistoryError> {
    std::fs::create_dir_all(folder).map_err(|source| HistoryError::io(folder, source))?;
    let mut is_written = false;
    for (name, text) in files {
        let path = folder.join(name);
        let is_same = std::fs::read(&path).is_ok_and(|bytes| bytes == text.as_bytes());
        if !is_same {
            write_atomically(&path, text.as_bytes())?;
            is_written = true;
        }
    }
    let items = std::fs::read_dir(folder).map_err(|source| HistoryError::io(folder, source))?;
    for path in items.filter_map(Result::ok).map(|item| item.path()) {
        let name = path
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let is_stray = path.is_file()
            && path.extension().is_some_and(|extension| extension == owned)
            && !files.iter().any(|(own, _)| *own == name);
        if is_stray {
            std::fs::remove_file(&path).map_err(|source| HistoryError::io(&path, source))?;
            is_written = true;
        }
    }

    Ok(is_written)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_base_parses_and_names_no_file_of_a_document() {
        let table = &*BASE_TABLE;

        assert!(table.contains_key("typography"));
        assert!(table.contains_key("bibliography"));
        let bibliography = table
            .get("bibliography")
            .and_then(toml::Value::as_table)
            .expect("a table");
        assert!(
            !bibliography.contains_key("references_file"),
            "the references belong to the document"
        );
    }

    #[test]
    fn every_default_profile_parses() {
        for name in profile_names() {
            let text = profile(name).unwrap_or_default();

            assert!(
                text.parse::<Table>().is_ok(),
                "defaults/{name} is valid TOML"
            );
        }
        assert_eq!(
            profile("base"),
            None,
            "the base is beneath every profile, not one"
        );
    }

    #[test]
    fn the_defaults_written_out_are_pinaxs_own_and_kept_so() {
        let folder = tempfile::tempdir().expect("a folder");
        assert!(write_profiles(folder.path()).expect("written"));
        let defaults = folder.path().join(DEFAULTS_FOLDER);
        for name in ["article.toml", "book.toml", "base.toml", "README.md"] {
            assert!(defaults.join(name).is_file(), "{name}");
        }
        assert!(
            !write_profiles(folder.path()).expect("read"),
            "nothing differs"
        );

        std::fs::write(defaults.join("book.toml"), "# changed\n").expect("written");
        std::fs::write(defaults.join("mine.toml"), "").expect("written");
        std::fs::write(defaults.join("notes.md"), "kept").expect("written");
        assert!(write_profiles(folder.path()).expect("written"));
        assert_eq!(
            std::fs::read_to_string(defaults.join("book.toml"))
                .ok()
                .as_deref(),
            profile("book")
        );
        assert!(
            !defaults.join("mine.toml").exists(),
            "only pinax's profiles"
        );
        assert!(defaults.join("notes.md").exists(), "other files are left");
    }
}
