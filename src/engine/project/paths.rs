//! The path rule: what each path in a project is, read from the prefixes of
//! its names. This is the one definition that compiling, the history, and the
//! sync all ask, so the three cannot disagree about a path.

use std::path::{Component, Path, PathBuf};

use crate::project::unsynced::SYNC_FILE;

/// The directory that marks a project's root and holds its profiles.
pub const PROJECT_DIRECTORY: &str = ".beresta";

/// The directory of profiles, `<name>.toml` each, in folders of their own
/// if the writer likes: in `.beresta/` for the project's, and in the
/// configuration folder for every project's.
pub const PROFILES_DIRECTORY: &str = "profiles";

/// The directory of the lexicon, words taken as spelled rightly, every
/// `.txt` file in it counting: in `.beresta/` for the project's, shared with
/// it and never compiled, and in the configuration folder for every
/// project's.
pub const LEXICON_DIRECTORY: &str = "lexicon";

/// The directory of fonts, every font file in it found before the fonts
/// further out: in `.beresta/` for the project's, shared with it so that it
/// is set the same way wherever it is opened, and in the configuration
/// folder for every project's on this device.
pub const FONTS_DIRECTORY: &str = "fonts";

/// The file in `.beresta/` that names the project, the same on every device it
/// syncs to, so it is known however its folder is named or moved.
pub const PROJECT_FILE: &str = "project.toml";

/// The file in `.beresta/` that makes a folder a library, a catalog of works
/// to read and cite, rather than a project, and holds its settings.
pub const LIBRARY_FILE: &str = "library.toml";

/// The endings of a font file, matched without regard to case.
pub const FONT_EXTENSIONS: [&str; 4] = ["otf", "ttf", "otc", "ttc"];

/// The file of the lexicon a word learned from a right click goes into.
pub const LEARNED_FILE: &str = "learned.txt";

/// The file, at the project root, that says what the document is.
pub const DOCUMENT_FILE: &str = "+document.toml";

/// A document's references, kept with it, when its `+document.toml` names
/// no other file.
pub const REFERENCES_FILE: &str = "+references.toml";

/// The extension of a note.
pub const NOTE_EXTENSION: &str = "md";

/// Files that sit beside the content without being part of it, matched
/// without regard to case.
const COMPANION_FILES: [&str; 2] = ["readme.md", "claude.md"];

/// The ending of an audio variant of a note, which sits beside its source.
const AUDIO_VARIANT_ENDING: &str = ".audio.md";

/// What the opening character of a name says about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prefix {
    /// `+name`: auxiliary, used by the build or built on its own, and shared.
    Auxiliary,
    /// `_name`: scratch, ignored, and kept on the device.
    Scratch,
    /// `.name`: hidden, and the device's own.
    Hidden,
    /// Any other name.
    Plain,
}

impl Prefix {
    /// The prefix of `name`.
    #[must_use]
    pub fn of(name: &str) -> Self {
        let prefix = match name.chars().next() {
            Some('+') => Self::Auxiliary,
            Some('_') => Self::Scratch,
            Some('.') => Self::Hidden,
            _ => Self::Plain,
        };

        prefix
    }
}

/// What a path is to its project.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Membership {
    /// The document's tree: notes and the directories that hold them, and
    /// any other file among them. Compiled when a note; shared.
    Content,
    /// Beside the content and not part of it: `+` paths (`+figures/`,
    /// `+document.toml`, `+papers/`), and the companion files `README.md`,
    /// `CLAUDE.md`, and audio variants (`*.audio.md`). Shared.
    Auxiliary,
    /// A profile: a `.toml` file directly inside `.beresta/`. Shared.
    Profile,
    /// A `_` path: scratch, ignored, and kept on the device.
    Scratch,
    /// A hidden path, or anything else in `.beresta/` (the build scratch, the
    /// history): the device's own.
    Local,
}

impl Membership {
    /// The membership of `relative`, a path from the project root. Each name
    /// along the path has a membership of its own, and the strictest decides,
    /// so everything inside `_archive/` is scratch and everything inside
    /// `+figures/` is auxiliary.
    #[must_use]
    pub fn of(relative: &Path) -> Self {
        let names: Vec<String> = relative
            .components()
            .filter_map(|component| match component {
                Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
                _ => None,
            })
            .collect();
        let membership = names
            .iter()
            .enumerate()
            .map(|(position, name)| own_membership(name, &names[position + 1..]))
            .fold(Self::Content, Self::stricter);

        membership
    }

    /// Whether the path is versioned and synced.
    #[must_use]
    pub fn is_shared(self) -> bool {
        matches!(self, Self::Content | Self::Auxiliary | Self::Profile)
    }

    /// How far the membership keeps a path from the shared document; of two
    /// equally strict, the outer name's decides.
    fn strictness(self) -> u8 {
        let strictness = match self {
            Self::Content => 0,
            Self::Auxiliary | Self::Profile => 1,
            Self::Scratch => 2,
            Self::Local => 3,
        };

        strictness
    }

    fn stricter(self, other: Self) -> Self {
        let stricter = if other.strictness() > self.strictness() {
            other
        } else {
            self
        };

        stricter
    }
}

/// The membership a name has on its own, given the names below it.
fn own_membership(name: &str, below: &[String]) -> Membership {
    // The folders count as what they hold, so the history opens them. Inside
    // `profiles/`, a name with no extension may be a folder of profiles; a
    // hidden or scratch name below is caught by its own membership.
    let has_extension = |name: &str, wanted: &str| {
        Path::new(name)
            .extension()
            .is_some_and(|extension| extension == wanted)
    };
    let is_profile = below
        .first()
        .is_some_and(|first| first == PROFILES_DIRECTORY)
        && below.last().is_some_and(|last| {
            Path::new(last).extension().is_none() || has_extension(last, "toml")
        });
    let is_lexicon = match below {
        [directory] => directory == LEXICON_DIRECTORY,
        [directory, file] => directory == LEXICON_DIRECTORY && has_extension(file, "txt"),
        _ => false,
    };
    let is_fonts = match below {
        [directory] => directory == FONTS_DIRECTORY,
        [directory, file] => directory == FONTS_DIRECTORY && is_font(Path::new(file)),
        _ => false,
    };
    let membership = if name == PROJECT_DIRECTORY {
        if below == [PROJECT_FILE] || below == [LIBRARY_FILE] || below == [SYNC_FILE] {
            Membership::Auxiliary
        } else if is_profile {
            Membership::Profile
        } else if is_lexicon || is_fonts {
            Membership::Auxiliary
        } else {
            Membership::Local
        }
    } else {
        match Prefix::of(name) {
            Prefix::Auxiliary => Membership::Auxiliary,
            Prefix::Scratch => Membership::Scratch,
            Prefix::Hidden => Membership::Local,
            Prefix::Plain if below.is_empty() && is_companion(name) => Membership::Auxiliary,
            Prefix::Plain => Membership::Content,
        }
    };

    membership
}

/// Whether `path` names a font file, by its ending.
#[must_use]
pub fn is_font(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        FONT_EXTENSIONS
            .iter()
            .any(|font| extension.eq_ignore_ascii_case(font))
    })
}

fn is_companion(name: &str) -> bool {
    let lower = name.to_lowercase();

    COMPANION_FILES.contains(&lower.as_str()) || lower.ends_with(AUDIO_VARIANT_ENDING)
}

/// Whether a file name is a note's.
#[must_use]
pub fn is_note_name(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|extension| extension == NOTE_EXTENSION)
}

/// Whether the file at `relative`, a path from the project root, compiles as
/// part of the document.
#[must_use]
pub fn compiles(relative: &Path) -> bool {
    let is_note = relative
        .file_name()
        .is_some_and(|name| is_note_name(&name.to_string_lossy()));

    is_note && Membership::of(relative) == Membership::Content
}

/// `path` with `.` and `..` resolved by name, without consulting the file
/// system, so that a path through a symlink keeps the name it was given.
#[must_use]
pub fn normalize(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();

    for component in path.components() {
        match component {
            Component::ParentDir => {
                normalized.pop();
            }
            Component::CurDir => {}
            other => normalized.push(other),
        }
    }

    normalized
}

#[cfg(test)]
mod tests {
    use super::*;

    fn membership(path: &str) -> Membership {
        Membership::of(Path::new(path))
    }

    #[test]
    fn notes_and_their_directories_are_content() {
        assert_eq!(membership("1. Fibers.md"), Membership::Content);
        assert_eq!(
            membership("I. Foundations/1. Introduction/1. History.md"),
            Membership::Content
        );
    }

    #[test]
    fn a_plus_path_and_everything_inside_it_is_auxiliary() {
        assert_eq!(membership("+document.toml"), Membership::Auxiliary);
        assert_eq!(membership("+figures/gauge/loop.svg"), Membership::Auxiliary);
        assert_eq!(
            membership("9. Chapter/+figures/a.png"),
            Membership::Auxiliary
        );
    }

    #[test]
    fn companion_files_are_auxiliary_whatever_their_case() {
        assert_eq!(membership("README.md"), Membership::Auxiliary);
        assert_eq!(membership("1. Chapter/Claude.md"), Membership::Auxiliary);
        assert_eq!(
            membership("1. Chapter/2. Gauge.audio.md"),
            Membership::Auxiliary
        );
    }

    #[test]
    fn the_projects_lexicon_is_shared_and_the_rest_of_its_directory_kept_home() {
        assert_eq!(membership(".beresta/lexicon"), Membership::Auxiliary);
        assert_eq!(membership(".beresta/fonts"), Membership::Auxiliary);
        assert_eq!(
            membership(".beresta/fonts/Garamond.OTF"),
            Membership::Auxiliary
        );
        assert_eq!(membership(".beresta/fonts/notes.txt"), Membership::Local);
        assert_eq!(membership(".beresta/fonts/a/b.ttf"), Membership::Local);
        assert_eq!(membership(".beresta/fonts/_old.ttf"), Membership::Scratch);
        assert_eq!(
            membership(".beresta/lexicon/learned.txt"),
            Membership::Auxiliary
        );
        assert!(membership(".beresta/lexicon/gauge.txt").is_shared());
        assert_eq!(membership(".beresta/lexicon/notes.md"), Membership::Local);
        assert_eq!(
            membership(".beresta/lexicon/.hidden.txt"),
            Membership::Local
        );
        assert_eq!(
            membership(".beresta/lexicon/deep/words.txt"),
            Membership::Local
        );
        assert_eq!(
            membership(".beresta/history/learned.txt"),
            Membership::Local
        );
        assert_eq!(membership(".beresta/lexicon.txt"), Membership::Local);
        assert!(membership(".beresta/project.toml").is_shared());
        assert!(membership(".beresta/library.toml").is_shared());
        assert_eq!(
            membership(".beresta/history/project.toml"),
            Membership::Local
        );
    }

    #[test]
    fn a_directory_named_like_a_companion_is_content() {
        assert_eq!(membership("readme.md/1. Note.md"), Membership::Content);
    }

    #[test]
    fn scratch_is_never_shared_even_inside_an_auxiliary_path() {
        assert_eq!(membership("_archive/old.md"), Membership::Scratch);
        assert_eq!(membership("+papers/_drafts/a.md"), Membership::Scratch);
        assert!(!Membership::Scratch.is_shared());
    }

    #[test]
    fn profiles_are_shared_and_the_rest_of_the_project_directory_is_local() {
        assert_eq!(
            membership(".beresta/profiles/book.toml"),
            Membership::Profile
        );
        assert_eq!(membership(".beresta/profiles"), Membership::Profile);
        assert_eq!(membership(".beresta/book.toml"), Membership::Local);
        assert_eq!(
            membership(".beresta/profiles/journals/prl.toml"),
            Membership::Profile
        );
        assert_eq!(
            membership(".beresta/profiles/journals"),
            Membership::Profile
        );
        assert_eq!(
            membership(".beresta/profiles/_old/book.toml"),
            Membership::Scratch
        );
        assert_eq!(membership(".beresta/profiles/notes.txt"), Membership::Local);
        assert_eq!(membership(".beresta/build/note.pdf"), Membership::Local);
        assert_eq!(membership(".beresta/build/book.toml"), Membership::Local);
        assert_eq!(
            membership(".beresta/profiles/.hidden.toml"),
            Membership::Local
        );
        assert_eq!(
            membership("+audio/.beresta/profiles/audio.toml"),
            Membership::Auxiliary
        );
        assert_eq!(membership("+audio/.beresta/build/a.pdf"), Membership::Local);
    }

    #[test]
    fn hidden_paths_are_local() {
        assert_eq!(membership(".git/config"), Membership::Local);
        assert_eq!(membership("1. Chapter/.DS_Store"), Membership::Local);
    }

    #[test]
    fn only_content_notes_compile() {
        assert!(compiles(Path::new("1. Chapter/1. Note.md")));
        assert!(!compiles(Path::new("1. Chapter/data.csv")));
        assert!(!compiles(Path::new("README.md")));
        assert!(!compiles(Path::new("+papers/Note.md")));
        assert!(!compiles(Path::new("_drafts/Note.md")));
    }

    #[test]
    fn normalizing_resolves_dots_by_name() {
        assert_eq!(
            normalize(Path::new("/p/ch/../shared/./a.png")),
            PathBuf::from("/p/shared/a.png")
        );
    }
}
