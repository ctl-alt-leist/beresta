//! Spelling in the workspace: the dictionary, read when first wanted, the
//! words the writer has taught it, kept between launches, and the words
//! of the open note it does not know, found again when the note changes.

use std::collections::BTreeSet;
use std::ops::Range;
use std::path::PathBuf;

use pinax::editor::Editor;
use pinax::editor::spelling::Speller;

/// The workspace's spelling.
#[derive(Default)]
pub struct Spelling {
    /// Whether misspelled words are marked.
    pub is_on: bool,
    /// The dictionary, once read; `None` until spelling is first wanted.
    speller: Option<Speller>,
    /// The file of learned words, one to a line, if they are kept.
    learned: Option<PathBuf>,
    /// The words left unmarked while the app is open.
    ignored: BTreeSet<String>,
    /// The text last checked, and the misspelled words found in it.
    checked: Option<(String, Vec<Range<usize>>)>,
}

impl Spelling {
    /// Spelling marked, with the words learned kept in `learned`.
    #[must_use]
    pub fn new(learned: Option<PathBuf>) -> Self {
        Self {
            is_on: true,
            learned,
            ..Self::default()
        }
    }

    /// The dictionary, read the first time it is wanted with the words
    /// learned before.
    fn speller(&mut self) -> Option<&mut Speller> {
        if self.speller.is_none() {
            self.speller = Speller::english().map(|mut speller| {
                let learned = self
                    .learned
                    .as_ref()
                    .and_then(|path| std::fs::read_to_string(path).ok())
                    .unwrap_or_default();
                for word in learned
                    .lines()
                    .map(str::trim)
                    .filter(|word| !word.is_empty())
                {
                    speller.learn(word);
                }
                speller
            });
        }

        self.speller.as_mut()
    }

    /// The words of `editor`'s note the dictionary does not know, none
    /// while spelling is off.
    pub fn misspelled(&mut self, editor: &Editor) -> Vec<Range<usize>> {
        let text = editor.text();
        let is_fresh = self
            .checked
            .as_ref()
            .is_some_and(|(checked, _)| checked == text);
        if self.is_on && !is_fresh {
            let found = self
                .speller()
                .map_or_else(Vec::new, |speller| speller.misspelled(text, editor.tree()));
            self.checked = Some((text.to_owned(), found));
        }
        let ignored = &self.ignored;

        self.checked
            .as_ref()
            .filter(|_| self.is_on)
            .map_or_else(Vec::new, |(_, found)| {
                found
                    .iter()
                    .filter(|word| !ignored.contains(&text[(*word).clone()]))
                    .cloned()
                    .collect()
            })
    }

    /// The words `word` may have been meant to be.
    pub fn suggestions(&mut self, word: &str) -> Vec<String> {
        self.speller()
            .map_or_else(Vec::new, |speller| speller.suggestions(word))
    }

    /// Takes `word` as spelled rightly from now on, here and in every
    /// launch after.
    pub fn learn(&mut self, word: &str) {
        if let Some(speller) = self.speller() {
            speller.learn(word);
        }
        if let Some(path) = &self.learned {
            let mut words = std::fs::read_to_string(path).unwrap_or_default();
            if !words.is_empty() && !words.ends_with('\n') {
                words.push('\n');
            }
            words.push_str(word);
            words.push('\n');
            // A word not kept is still learned while the app is open.
            let kept = path
                .parent()
                .map(std::fs::create_dir_all)
                .and_then(Result::ok)
                .map(|()| pinax::history::store::write_atomically(path, words.as_bytes()));
            drop(kept);
        }
        self.checked = None;
    }

    /// Leaves `word` unmarked until the app quits.
    pub fn ignore(&mut self, word: &str) {
        self.ignored.insert(word.to_owned());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_learned_stays_learned_in_the_next_launch_and_one_ignored_does_not() {
        let folder = tempfile::tempdir().expect("a temporary directory");
        let learned = folder.path().join("state/words.txt");
        let editor = Editor::new("The holonomies are recieved and wrnog.\n");
        let words = |spelling: &mut Spelling| -> Vec<String> {
            spelling
                .misspelled(&editor)
                .into_iter()
                .map(|word| editor.text()[word].to_owned())
                .collect()
        };
        let mut spelling = Spelling::new(Some(learned.clone()));
        assert_eq!(words(&mut spelling), ["holonomies", "recieved", "wrnog"]);
        spelling.learn("holonomies");
        spelling.ignore("wrnog");
        assert_eq!(words(&mut spelling), ["recieved"]);
        spelling.is_on = false;
        assert_eq!(words(&mut spelling), Vec::<String>::new());

        let mut again = Spelling::new(Some(learned));
        assert_eq!(words(&mut again), ["recieved", "wrnog"]);
    }
}
