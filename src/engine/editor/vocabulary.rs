//! Vocabularies: words taken as spelled rightly beyond the dictionary. The
//! writer's own, kept one word to a line in a file (for every project, or
//! for one), and the names of the authors a project's references list.
//!
//! A vocabulary is a set of words, never folded into the dictionary, so one
//! project's words stay out of another's, and a vocabulary read again from
//! a file that changed replaces the old one whole.

use std::collections::BTreeSet;
use std::path::Path;

use crate::files::write_atomically;
use crate::history::HistoryError;
use crate::project::bibliography::Bibliography;

/// The most suggestions a vocabulary offers for a word.
const NEAR: usize = 3;

/// A set of words taken as spelled rightly.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Vocabulary {
    words: BTreeSet<String>,
}

impl Vocabulary {
    /// The words of a words file: one to a line, blank lines and lines
    /// opening with `#` passed over.
    #[must_use]
    pub fn from_lines(text: &str) -> Self {
        let words = text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(plain)
            .collect();

        Self { words }
    }

    /// The words file at `path`; empty when there is none.
    #[must_use]
    pub fn read(path: &Path) -> Self {
        Self::from_lines(&std::fs::read_to_string(path).unwrap_or_default())
    }

    /// The names of the authors `bibliography` lists, each name split as a
    /// note's words are, so that "Gerard 't Hooft" gives "Gerard" and
    /// "Hooft", and "Gell-Mann" gives "Gell" and "Mann".
    #[must_use]
    pub fn of_names(bibliography: &Bibliography) -> Self {
        let words = bibliography
            .references
            .values()
            .flat_map(|reference| {
                super::spelling::runs(&reference.authors)
                    .into_iter()
                    .map(|run| plain(&reference.authors[run]))
                    .filter(|name| name.chars().count() > 1)
                    .collect::<Vec<_>>()
            })
            .collect();

        Self { words }
    }

    /// Whether `word` is in the vocabulary: as written; or, written with a
    /// capital first letter or in capitals, as a lowercase word it holds;
    /// and, either way, with a possessive `'s` taken off.
    #[must_use]
    pub fn knows(&self, word: &str) -> bool {
        let word = plain(word);
        let bare = word.strip_suffix("'s").unwrap_or(&word);
        [word.as_str(), bare].into_iter().any(|form| {
            let lower = form.to_lowercase();
            let is_capitalized = form.chars().skip(1).all(|letter| !letter.is_uppercase())
                || form.chars().all(|letter| !letter.is_lowercase());
            self.words.contains(form) || (is_capitalized && self.words.contains(&lower))
        })
    }

    /// The words of the vocabulary `word` may have been meant to be: those
    /// a letter or two away from it, accents aside, nearest first.
    #[must_use]
    pub fn near(&self, word: &str) -> Vec<String> {
        let folded: Vec<char> = fold(word);
        let reach = if folded.len() < 6 { 1 } else { 2 };
        let mut near: Vec<(usize, &String)> = self
            .words
            .iter()
            .filter(|candidate| candidate.chars().count().abs_diff(folded.len()) <= reach)
            .map(|candidate| (distance(&folded, &fold(candidate)), candidate))
            .filter(|(apart, candidate)| *apart <= reach && candidate.as_str() != word)
            .collect();
        near.sort();

        near.into_iter()
            .take(NEAR)
            .map(|(_, candidate)| candidate.clone())
            .collect()
    }

    /// The words of both, as one vocabulary.
    #[must_use]
    pub fn joined(mut self, other: Self) -> Self {
        self.words.extend(other.words);

        self
    }

    /// How many words it holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.words.len()
    }

    /// Whether it holds no word.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }
}

/// Adds `word` to the words file at `path`, made if there is none. The file
/// is kept sorted, a word to a line, so two devices adding words apart
/// seldom touch the same line; comments stay at the top.
///
/// # Errors
///
/// When the file cannot be written.
pub fn add_word(path: &Path, word: &str) -> Result<(), HistoryError> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let (comments, words): (Vec<&str>, Vec<&str>) = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .partition(|line| line.trim_start().starts_with('#'));
    let mut words: BTreeSet<String> = words.into_iter().map(|line| plain(line.trim())).collect();
    words.insert(plain(word));
    let lines: Vec<String> = comments
        .into_iter()
        .map(str::to_owned)
        .chain(words)
        .collect();
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|source| HistoryError::io(folder, source))?;
    }

    write_atomically(path, format!("{}\n", lines.join("\n")).as_bytes()).map_err(HistoryError::from)
}

/// A word as it is kept: with a typewriter apostrophe.
fn plain(word: &str) -> String {
    word.replace('\u{2019}', "'")
}

/// A word lowercased and stripped of its accents, for finding the names it
/// may have been meant to be: "Schrodinger" is a slip for "Schrödinger".
fn fold(word: &str) -> Vec<char> {
    word.to_lowercase()
        .chars()
        .map(|letter| match letter {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' => 'a',
            'ç' | 'č' | 'ć' => 'c',
            'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ě' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ñ' | 'ń' | 'ň' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ő' => 'o',
            'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' => 'u',
            'ý' | 'ÿ' => 'y',
            'š' | 'ś' => 's',
            'ž' | 'ź' | 'ż' => 'z',
            'ř' => 'r',
            'ł' => 'l',
            other => other,
        })
        .collect()
}

/// How many letters apart two words are: insertions, deletions,
/// substitutions, and swaps of neighbors.
fn distance(a: &[char], b: &[char]) -> usize {
    let mut rows = vec![(0..=b.len()).collect::<Vec<usize>>()];
    for m in 1..=a.len() {
        let mut row = vec![m; b.len() + 1];
        for n in 1..=b.len() {
            let cost = usize::from(a[m - 1] != b[n - 1]);
            let mut best = (rows[m - 1][n] + 1)
                .min(row[n - 1] + 1)
                .min(rows[m - 1][n - 1] + cost);
            if m > 1 && n > 1 && a[m - 1] == b[n - 2] && a[m - 2] == b[n - 1] {
                best = best.min(rows[m - 2][n - 2] + 1);
            }
            row[n] = best;
        }
        rows.push(row);
    }

    rows[a.len()][b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vocabulary_knows_its_words_capitalized_and_possessive_but_not_lowered_names() {
        let words = Vocabulary::from_lines("# mine\nholonomy\nHooft\n\nWald\u{2019}s\n");
        assert_eq!(words.len(), 3);
        assert!(words.knows("holonomy"));
        assert!(words.knows("Holonomy"), "at the start of a sentence");
        assert!(words.knows("HOLONOMY"));
        assert!(words.knows("Hooft"));
        assert!(words.knows("Hooft\u{2019}s"), "a possessive");
        assert!(!words.knows("hooft"), "a name is not a lowercase word");
        assert!(!words.knows("HoloNomy"));
        assert!(!words.knows("mine"), "a comment is not a word");
        assert!(words.knows("Wald's"));
        assert!(Vocabulary::default().is_empty());
    }

    #[test]
    fn the_names_of_a_bibliography_are_its_authors_split_as_words_are() {
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("works.toml");
        std::fs::write(
            &path,
            "[[papers]]\nhandle = \"thooft-1974\"\nauthors = \"Gerard 't Hooft\"\n\
             title = \"Magnetic Monopoles\"\n\n[[papers]]\nhandle = \"gell-mann-1964\"\n\
             authors = \"Murray Gell-Mann and Erwin Schrödinger\"\ntitle = \"Quarks\"\n",
        )
        .expect("written");
        let bibliography = Bibliography::read(&path, &mut Vec::new()).expect("read");
        let names = Vocabulary::of_names(&bibliography);
        for name in [
            "Gerard",
            "Hooft",
            "Murray",
            "Gell",
            "Mann",
            "Erwin",
            "Schrödinger",
        ] {
            assert!(names.knows(name), "{name}");
        }
        assert!(!names.knows("Monopoles"), "titles are not names");
        assert!(!names.knows("t"));
        assert_eq!(names.near("Schrodinger"), ["Schrödinger"]);
        assert_eq!(names.near("Hoft"), ["Hooft"]);
        assert_eq!(names.near("Hooft"), Vec::<String>::new());
        assert_eq!(names.near("Gearrd"), ["Gerard"], "a swap is one step");
    }

    #[test]
    fn a_word_added_keeps_the_file_sorted_and_its_comments_on_top() {
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("deep/words.txt");
        add_word(&path, "spinor").expect("written");
        add_word(&path, "holonomy").expect("written");
        add_word(&path, "spinor").expect("written");
        assert_eq!(
            std::fs::read_to_string(&path).ok().as_deref(),
            Some("holonomy\nspinor\n")
        );
        std::fs::write(&path, "# words of the book\nspinor\n").expect("written");
        add_word(&path, "anyon").expect("written");
        assert_eq!(
            std::fs::read_to_string(&path).ok().as_deref(),
            Some("# words of the book\nanyon\nspinor\n")
        );
        assert!(Vocabulary::read(&path).knows("anyon"));
    }
}
