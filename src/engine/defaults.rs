//! The built-in defaults, embedded from `assets/` so that the engine carries
//! exactly one copy of them and every program reads the same values: the
//! base every profile rests on, the default profiles (`defaults/book`,
//! `defaults/article`, and the journals'), the default lexicon, and the
//! fonts pinax carries.
//!
//! The defaults are also written out, into the configuration folder's
//! `profiles/defaults/`, `lexicon/defaults/`, and `fonts/defaults/`, so the
//! writer can read them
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

/// The folder, within a profiles folder or a lexicon folder, that holds
/// pinax's defaults, and the prefix that names one.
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

/// The default lexicon, by file name within `defaults/`: words a line each,
/// in the dictionary's own form, a word with the endings it takes after a
/// slash (`bivector/SM`).
const LEXICON: [(&str, &str); 3] = [
    (
        "mathematics.txt",
        include_str!("../../assets/lexicon/defaults/mathematics.txt"),
    ),
    (
        "physics.txt",
        include_str!("../../assets/lexicon/defaults/physics.txt"),
    ),
    (
        "scientists.txt",
        include_str!("../../assets/lexicon/defaults/scientists.txt"),
    ),
];

/// The fonts pinax carries, by file name within `defaults/`: the math font
/// the default profiles set mathematics in and the integral signs they set
/// displays with, both under the SIL Open Font License, so that math is set
/// the same way on every device.
pub const FONTS: [(&str, &[u8]); 3] = [
    (
        "STIXTwoMath-Regular.otf",
        include_bytes!("../../assets/fonts/defaults/STIXTwoMath-Regular.otf"),
    ),
    (
        "STIXIntegralsD-Regular.otf",
        include_bytes!("../../assets/fonts/defaults/STIXIntegralsD-Regular.otf"),
    ),
    (
        "STIXIntegralsD-Bold.otf",
        include_bytes!("../../assets/fonts/defaults/STIXIntegralsD-Bold.otf"),
    ),
];

/// What the written-out defaults say of themselves.
const PROFILES_README: &str = include_str!("../../assets/profiles/defaults/README.md");
const LEXICON_README: &str = include_str!("../../assets/lexicon/defaults/README.md");
const LEXICON_LICENSE: &str = include_str!("../../assets/lexicon/defaults/LICENSE.md");
const FONTS_README: &str = include_str!("../../assets/fonts/defaults/README.md");
const FONTS_LICENSES: [(&str, &str); 2] = [
    (
        "OFL.txt",
        include_str!("../../assets/fonts/defaults/OFL.txt"),
    ),
    (
        "STIX-Font-License-2010.txt",
        include_str!("../../assets/fonts/defaults/STIX-Font-License-2010.txt"),
    ),
];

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

/// The default lexicon's lines, every file's together.
pub fn lexicon_lines() -> impl Iterator<Item = &'static str> {
    LEXICON.iter().flat_map(|(_, text)| text.lines())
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
        .map(|(name, text)| (format!("{name}.toml"), text.as_bytes()))
        .chain([
            ("base.toml".to_owned(), BASE.as_bytes()),
            ("README.md".to_owned(), PROFILES_README.as_bytes()),
        ]);

    write_folder(
        &folder.join(DEFAULTS_FOLDER),
        &files.collect::<Vec<_>>(),
        &["toml"],
    )
}

/// Writes the default lexicon into `folder`'s `defaults/`, as
/// [`write_profiles`] writes the profiles.
///
/// # Errors
///
/// When the folder cannot be read or written.
pub fn write_lexicon(folder: &Path) -> Result<bool, HistoryError> {
    let files = LEXICON
        .iter()
        .map(|(name, text)| ((*name).to_owned(), text.as_bytes()))
        .chain([
            ("README.md".to_owned(), LEXICON_README.as_bytes()),
            ("LICENSE.md".to_owned(), LEXICON_LICENSE.as_bytes()),
        ]);

    write_folder(
        &folder.join(DEFAULTS_FOLDER),
        &files.collect::<Vec<_>>(),
        &["txt"],
    )
}

/// Writes the fonts pinax carries into `folder`'s `defaults/`, with their
/// licenses, as [`write_profiles`] writes the profiles.
///
/// # Errors
///
/// When the folder cannot be read or written.
pub fn write_fonts(folder: &Path) -> Result<bool, HistoryError> {
    let files = FONTS
        .iter()
        .map(|(name, data)| ((*name).to_owned(), *data))
        .chain(
            FONTS_LICENSES
                .iter()
                .map(|(name, text)| ((*name).to_owned(), text.as_bytes())),
        )
        .chain([("README.md".to_owned(), FONTS_README.as_bytes())]);

    write_folder(
        &folder.join(DEFAULTS_FOLDER),
        &files.collect::<Vec<_>>(),
        &crate::project::paths::FONT_EXTENSIONS,
    )
}

/// Makes `folder` hold `files`, each as given, and no other file ending in
/// one of the `owned` extensions: writes each that differs, takes the
/// strays away.
fn write_folder(
    folder: &Path,
    files: &[(String, &[u8])],
    owned: &[&str],
) -> Result<bool, HistoryError> {
    std::fs::create_dir_all(folder).map_err(|source| HistoryError::io(folder, source))?;
    let mut is_written = false;
    for (name, text) in files {
        let path = folder.join(name);
        let is_same = std::fs::read(&path).is_ok_and(|bytes| bytes == *text);
        if !is_same {
            write_atomically(&path, text)?;
            is_written = true;
        }
    }
    let items = std::fs::read_dir(folder).map_err(|source| HistoryError::io(folder, source))?;
    for path in items.filter_map(Result::ok).map(|item| item.path()) {
        let name = path
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let is_stray = path.is_file()
            && path.extension().is_some_and(|extension| {
                owned.iter().any(|own| extension.eq_ignore_ascii_case(own))
            })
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

        let lexicon = folder.path().join("lexicon");
        assert!(write_lexicon(&lexicon).expect("written"));
        assert!(lexicon.join("defaults/physics.txt").is_file());
        assert!(lexicon.join("defaults/LICENSE.md").is_file());
    }

    #[test]
    fn the_fonts_pinax_carries_are_written_with_their_licenses_and_kept_so() {
        let folder = tempfile::tempdir().expect("a folder");
        let fonts = folder.path().join("fonts");
        assert!(write_fonts(&fonts).expect("written"));
        let defaults = fonts.join(DEFAULTS_FOLDER);
        for (name, data) in FONTS {
            assert_eq!(
                std::fs::read(defaults.join(name)).ok().as_deref(),
                Some(data)
            );
        }
        for name in ["OFL.txt", "STIX-Font-License-2010.txt", "README.md"] {
            assert!(defaults.join(name).is_file(), "{name}");
        }
        assert!(!write_fonts(&fonts).expect("read"), "nothing differs");

        std::fs::write(defaults.join("Stray.TTF"), "").expect("written");
        std::fs::write(defaults.join("STIXIntegralsD-Bold.otf"), "").expect("written");
        assert!(write_fonts(&fonts).expect("written"));
        assert!(!defaults.join("Stray.TTF").exists(), "only pinax's fonts");
        assert_eq!(
            std::fs::read(defaults.join("STIXIntegralsD-Bold.otf"))
                .ok()
                .map(|data| data.len()),
            Some(FONTS[2].1.len())
        );
    }
}
