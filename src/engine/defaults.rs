//! The built-in defaults, embedded from `assets/` so that the engine carries
//! exactly one copy of them and every program reads the same values: the
//! base every profile rests on, the built-in profiles (beresta's own,
//! `beresta:book` and `beresta:article`, and the external library of journals'
//! and publishers'), the default lexicon, and the math font beresta carries.
//!
//! The defaults are also written out, into the configuration folder's
//! `profiles/beresta/` and `profiles/external/`, `lexicon/defaults/`, and
//! `fonts/defaults/`, so the
//! writer can read them
//! and copy one to change it. beresta reads its own embedded copies, never
//! those files, so a default means the same thing to every writer of one
//! version of beresta; the files are rewritten whenever they differ.

use crate::files::DEFAULTS_FOLDER;
use std::path::Path;
use std::sync::LazyLock;

use toml::Table;

use crate::files::write_atomically;
use crate::history::HistoryError;

/// The base: every key a profile may set, with its value. Every profile is
/// laid over it.
pub const BASE: &str = include_str!("../../assets/profiles/beresta/base.toml");

/// A profile built into beresta: its name, the title a menu shows, and its
/// text.
#[derive(Clone, Copy, Debug)]
pub struct Builtin {
    /// Its name within its shelf, as `article` in `beresta:article`.
    pub name: &'static str,
    /// What a person reads, as `Article`.
    pub title: &'static str,
    /// The profile itself.
    pub text: &'static str,
}

/// The shelves of profiles built into beresta: its own, which every document
/// can rest on, and the external library, each a journal's, a publisher's,
/// or a known book design's, read from its own class files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Shelf {
    /// beresta's own profiles, `beresta:<name>`.
    Beresta,
    /// The journals', publishers', and designers', `external:<name>`.
    External,
}

impl Shelf {
    /// Both shelves, beresta's own first.
    pub const ALL: [Self; 2] = [Self::Beresta, Self::External];

    /// The word that names the shelf in a profile's name, before the colon,
    /// and the folder it is written out to.
    #[must_use]
    pub const fn prefix(self) -> &'static str {
        match self {
            Self::Beresta => "beresta",
            Self::External => "external",
        }
    }

    /// The profiles on the shelf, in the order a menu lists them.
    #[must_use]
    pub const fn profiles(self) -> &'static [Builtin] {
        match self {
            Self::Beresta => &BERESTA,
            Self::External => &EXTERNAL,
        }
    }

    /// The profile on the shelf called `name`, whatever its case.
    #[must_use]
    pub fn find(self, name: &str) -> Option<&'static Builtin> {
        self.profiles()
            .iter()
            .find(|builtin| builtin.name.eq_ignore_ascii_case(name))
    }
}

/// Makes the entry of a built-in profile from its shelf's folder in
/// `assets/profiles/`.
macro_rules! builtin {
    ($folder:literal, $name:literal, $title:literal) => {
        Builtin {
            name: $name,
            title: $title,
            text: include_str!(concat!(
                "../../assets/profiles/",
                $folder,
                "/",
                $name,
                ".toml"
            )),
        }
    };
}

/// beresta's own profiles.
const BERESTA: [Builtin; 2] = [
    builtin!("beresta", "article", "Article"),
    builtin!("beresta", "book", "Book"),
];

/// The external library, by title.
const EXTERNAL: [Builtin; 10] = [
    builtin!("external", "aip", "AIP"),
    builtin!("external", "ams", "AMS"),
    builtin!("external", "classic-thesis", "Classic Thesis"),
    builtin!("external", "elsevier", "Elsevier"),
    builtin!("external", "jhep", "JHEP"),
    builtin!("external", "physical-review", "Physical Review"),
    builtin!("external", "quantum", "Quantum"),
    builtin!("external", "scipost", "SciPost"),
    builtin!("external", "springer-nature", "Springer Nature"),
    builtin!("external", "tufte", "Tufte"),
];

/// The default lexicon, by file name within `defaults/`: words a line each,
/// in the dictionary's own form, a word with the endings it takes after a
/// slash (`bivector/SM`).
const LEXICON: [(&str, &str); 4] = [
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
    (
        "writing.txt",
        include_str!("../../assets/lexicon/defaults/writing.txt"),
    ),
];

/// The fonts beresta carries, by file name within `defaults/`, so that a
/// document is set, and breaks, the same way on every device. For math, New
/// Computer Modern Math, which sets the default profiles' math, and TeX Gyre
/// Pagella Math, under the GUST Font License, and STIX Two Math, under the
/// SIL Open Font License, the last two for journals' profiles. For text,
/// Liberation Serif and Liberation Sans, as wide and as tall as Times New
/// Roman and Arial letter for letter, so a document breaks where it did in
/// those, under the SIL Open Font License, and `DejaVu` Sans Mono for code,
/// under the Bitstream Vera license; beresta's own profiles name them first. Beresta Symbols, a part
/// of `DejaVu` Sans, holds the arrows, shapes, and dingbats the app's bars
/// draw, which no font every device has holds.
pub const FONTS: [(&str, &[u8]); 16] = [
    (
        "NewCMMath-Regular.otf",
        include_bytes!("../../assets/fonts/defaults/NewCMMath-Regular.otf"),
    ),
    (
        "STIXTwoMath-Regular.otf",
        include_bytes!("../../assets/fonts/defaults/STIXTwoMath-Regular.otf"),
    ),
    (
        "texgyrepagella-math.otf",
        include_bytes!("../../assets/fonts/defaults/texgyrepagella-math.otf"),
    ),
    (
        "BerestaSymbols.ttf",
        include_bytes!("../../assets/fonts/defaults/BerestaSymbols.ttf"),
    ),
    (
        "LiberationSerif-Regular.ttf",
        include_bytes!("../../assets/fonts/defaults/LiberationSerif-Regular.ttf"),
    ),
    (
        "LiberationSerif-Bold.ttf",
        include_bytes!("../../assets/fonts/defaults/LiberationSerif-Bold.ttf"),
    ),
    (
        "LiberationSerif-Italic.ttf",
        include_bytes!("../../assets/fonts/defaults/LiberationSerif-Italic.ttf"),
    ),
    (
        "LiberationSerif-BoldItalic.ttf",
        include_bytes!("../../assets/fonts/defaults/LiberationSerif-BoldItalic.ttf"),
    ),
    (
        "LiberationSans-Regular.ttf",
        include_bytes!("../../assets/fonts/defaults/LiberationSans-Regular.ttf"),
    ),
    (
        "LiberationSans-Bold.ttf",
        include_bytes!("../../assets/fonts/defaults/LiberationSans-Bold.ttf"),
    ),
    (
        "LiberationSans-Italic.ttf",
        include_bytes!("../../assets/fonts/defaults/LiberationSans-Italic.ttf"),
    ),
    (
        "LiberationSans-BoldItalic.ttf",
        include_bytes!("../../assets/fonts/defaults/LiberationSans-BoldItalic.ttf"),
    ),
    (
        "DejaVuSansMono.ttf",
        include_bytes!("../../assets/fonts/defaults/DejaVuSansMono.ttf"),
    ),
    (
        "DejaVuSansMono-Bold.ttf",
        include_bytes!("../../assets/fonts/defaults/DejaVuSansMono-Bold.ttf"),
    ),
    (
        "DejaVuSansMono-Oblique.ttf",
        include_bytes!("../../assets/fonts/defaults/DejaVuSansMono-Oblique.ttf"),
    ),
    (
        "DejaVuSansMono-BoldOblique.ttf",
        include_bytes!("../../assets/fonts/defaults/DejaVuSansMono-BoldOblique.ttf"),
    ),
];

/// What the written-out defaults say of themselves.
const BERESTA_README: &str = include_str!("../../assets/profiles/beresta/README.md");
const EXTERNAL_README: &str = include_str!("../../assets/profiles/external/README.md");
const LEXICON_README: &str = include_str!("../../assets/lexicon/defaults/README.md");
const LEXICON_LICENSE: &str = include_str!("../../assets/lexicon/defaults/LICENSE.md");
const FONTS_README: &str = include_str!("../../assets/fonts/defaults/README.md");
const FONTS_LICENSES: [(&str, &str); 4] = [
    (
        "GUST-FONT-LICENSE.txt",
        include_str!("../../assets/fonts/defaults/GUST-FONT-LICENSE.txt"),
    ),
    (
        "STIX-OFL.txt",
        include_str!("../../assets/fonts/defaults/STIX-OFL.txt"),
    ),
    (
        "DEJAVU-LICENSE.txt",
        include_str!("../../assets/fonts/defaults/DEJAVU-LICENSE.txt"),
    ),
    (
        "LIBERATION-OFL.txt",
        include_str!("../../assets/fonts/defaults/LIBERATION-OFL.txt"),
    ),
];

/// The base, parsed once.
pub static BASE_TABLE: LazyLock<Table> = LazyLock::new(|| {
    BASE.parse()
        .expect("the embedded base profile is valid TOML, as a test checks")
});

/// The default lexicon's lines, every file's together.
pub fn lexicon_lines() -> impl Iterator<Item = &'static str> {
    LEXICON.iter().flat_map(|(_, text)| text.lines())
}

/// Writes the built-in profiles into `folder`, each shelf into a folder of
/// its own name, `beresta/` with the base, and each with a note saying what
/// it is, when they differ from what is there; a `.toml` file there that is
/// not one of them is taken away, so those folders are always beresta's own.
/// The folder the profiles were once written to, `defaults/`, is taken
/// away. True when anything was written.
///
/// # Errors
///
/// When the folder cannot be read or written.
pub fn write_profiles(folder: &Path) -> Result<bool, HistoryError> {
    let mut is_written = false;
    for shelf in Shelf::ALL {
        let readme = match shelf {
            Shelf::Beresta => BERESTA_README,
            Shelf::External => EXTERNAL_README,
        };
        let base = (shelf == Shelf::Beresta).then_some(("base.toml".to_owned(), BASE.as_bytes()));
        let files: Vec<(String, &[u8])> = shelf
            .profiles()
            .iter()
            .map(|builtin| (format!("{}.toml", builtin.name), builtin.text.as_bytes()))
            .chain(base)
            .chain([("README.md".to_owned(), readme.as_bytes())])
            .collect();
        is_written |= write_folder(&folder.join(shelf.prefix()), &files, &["toml"])?;
    }
    let old = folder.join(DEFAULTS_FOLDER);
    if old.is_dir() {
        std::fs::remove_dir_all(&old).map_err(|source| HistoryError::io(&old, source))?;
        is_written = true;
    }

    Ok(is_written)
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

/// Writes the fonts beresta carries into `folder`'s `defaults/`, with their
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
    fn every_built_in_profile_parses_and_is_found_by_its_name_in_any_case() {
        for shelf in Shelf::ALL {
            for builtin in shelf.profiles() {
                assert!(
                    builtin.text.parse::<Table>().is_ok(),
                    "{}:{} is valid TOML",
                    shelf.prefix(),
                    builtin.name
                );
            }
        }
        assert_eq!(
            Shelf::External
                .find("Physical-Review")
                .map(|builtin| builtin.title),
            Some("Physical Review")
        );
        assert!(
            Shelf::Beresta.find("physical-review").is_none(),
            "each shelf its own"
        );
        assert!(
            Shelf::Beresta.find("base").is_none(),
            "the base is beneath every profile, not one"
        );
    }

    #[test]
    fn the_profiles_written_out_are_berestas_own_and_kept_so() {
        let folder = tempfile::tempdir().expect("a folder");
        let old = folder.path().join("defaults");
        std::fs::create_dir_all(&old).expect("made");
        std::fs::write(old.join("article.toml"), "").expect("written");
        assert!(write_profiles(folder.path()).expect("written"));
        assert!(!old.exists(), "the old folder is taken away");
        let beresta = folder.path().join("beresta");
        for name in ["article.toml", "book.toml", "base.toml", "README.md"] {
            assert!(beresta.join(name).is_file(), "{name}");
        }
        let external = folder.path().join("external");
        for name in [
            "jhep.toml",
            "physical-review.toml",
            "tufte.toml",
            "README.md",
        ] {
            assert!(external.join(name).is_file(), "{name}");
        }
        assert!(
            !external.join("base.toml").exists(),
            "the base is beresta's"
        );
        assert!(
            !write_profiles(folder.path()).expect("read"),
            "nothing differs"
        );

        std::fs::write(beresta.join("book.toml"), "# changed\n").expect("written");
        std::fs::write(external.join("mine.toml"), "").expect("written");
        std::fs::write(beresta.join("notes.md"), "kept").expect("written");
        assert!(write_profiles(folder.path()).expect("written"));
        assert_eq!(
            std::fs::read_to_string(beresta.join("book.toml"))
                .ok()
                .as_deref(),
            Shelf::Beresta.find("book").map(|builtin| builtin.text)
        );
        assert!(
            !external.join("mine.toml").exists(),
            "only beresta's profiles"
        );
        assert!(beresta.join("notes.md").exists(), "other files are left");

        let lexicon = folder.path().join("lexicon");
        assert!(write_lexicon(&lexicon).expect("written"));
        assert!(lexicon.join("defaults/physics.txt").is_file());
        assert!(lexicon.join("defaults/LICENSE.md").is_file());
    }

    #[test]
    fn the_fonts_beresta_carries_are_written_with_their_licenses_and_kept_so() {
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
        for name in ["GUST-FONT-LICENSE.txt", "README.md"] {
            assert!(defaults.join(name).is_file(), "{name}");
        }
        assert!(!write_fonts(&fonts).expect("read"), "nothing differs");

        std::fs::write(defaults.join("Stray.TTF"), "").expect("written");
        std::fs::write(defaults.join("NewCMMath-Regular.otf"), "").expect("written");
        assert!(write_fonts(&fonts).expect("written"));
        assert!(!defaults.join("Stray.TTF").exists(), "only beresta's fonts");
        assert_eq!(
            std::fs::read(defaults.join("NewCMMath-Regular.otf"))
                .ok()
                .map(|data| data.len()),
            Some(FONTS[0].1.len())
        );
    }
}
