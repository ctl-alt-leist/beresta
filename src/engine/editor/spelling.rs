//! Spelling: the words of a note's prose, and which of them a dictionary
//! does not know.
//!
//! Only prose is checked. Math, code, citations, references, links' targets,
//! wikilinks, HTML, directive lines, and every mark are passed over, and so
//! are the words that are plainly not English words: a word touching a
//! digit, an underscore, or a backslash, a word with a capital past its
//! first letter (an acronym, a name in code), and a single letter.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;

use spellbook::Dictionary;

use super::vocabulary::Vocabulary;

use crate::document::format::parse;
use crate::document::format::syntax::{SyntaxKind, SyntaxNode};
use crate::document::layout::fonts::Quick;

/// The American English dictionary beresta carries, from SCOWL by way of
/// Hunspell; its license is beside it.
const ENGLISH_AFFIXES: &str = include_str!("../../../assets/dictionaries/en-US.aff");
const ENGLISH_WORDS: &str = include_str!("../../../assets/dictionaries/en-US.dic");

/// The most suggestions offered for a word.
const SUGGESTIONS: usize = 5;

/// A dictionary; the words the writer has taught it are kept apart, in
/// vocabularies.
pub struct Speller {
    dictionary: Dictionary,
    /// What the dictionary has said of each word asked, as a note's words
    /// are asked again at each keystroke and most come again and again.
    known: RefCell<HashMap<String, bool, Quick>>,
}

impl Speller {
    /// The American English dictionary, with beresta's default lexicon, the
    /// words of mathematics and physics and the names of their makers, taken
    /// into it with the endings each takes; `None` only if the dictionary
    /// beresta carries could not be read.
    #[must_use]
    pub fn english() -> Option<Self> {
        Dictionary::new(ENGLISH_AFFIXES, ENGLISH_WORDS)
            .ok()
            .map(|mut dictionary| {
                for line in crate::defaults::lexicon_lines()
                    .map(str::trim)
                    .filter(|line| !line.is_empty() && !line.starts_with('#'))
                {
                    // A line the dictionary cannot read is passed over.
                    drop(dictionary.add(line));
                }
                Self {
                    dictionary,
                    known: RefCell::default(),
                }
            })
    }

    /// Whether `word` is spelled rightly.
    #[must_use]
    pub fn knows(&self, word: &str) -> bool {
        let said = self.known.borrow().get(word).copied();

        said.unwrap_or_else(|| {
            let knows = self.dictionary.check(&plain(word));
            self.known.borrow_mut().insert(word.to_owned(), knows);
            knows
        })
    }

    /// The words `word` may have been meant to be, likeliest first: the
    /// near words of `vocabularies` (a name misspelled is likelier meant as
    /// a name), then the dictionary's.
    #[must_use]
    pub fn suggestions(&self, word: &str, vocabularies: &[&Vocabulary]) -> Vec<String> {
        let mut suggestions: Vec<String> = Vec::new();
        for near in vocabularies
            .iter()
            .flat_map(|vocabulary| vocabulary.near(word))
        {
            if !suggestions.contains(&near) {
                suggestions.push(near);
            }
        }
        let mut guessed = Vec::new();
        self.dictionary.suggest(&plain(word), &mut guessed);
        for guess in guessed {
            if !suggestions.contains(&guess) {
                suggestions.push(guess);
            }
        }
        suggestions.truncate(SUGGESTIONS);

        suggestions
    }

    /// The words of `text`'s prose that neither the dictionary nor any of
    /// `vocabularies` knows.
    #[must_use]
    pub fn misspelled(
        &self,
        text: &str,
        tree: &SyntaxNode,
        vocabularies: &[&Vocabulary],
    ) -> Vec<Range<usize>> {
        words(text, tree)
            .into_iter()
            .filter(|word| {
                let word = &text[word.clone()];
                !self.knows(word) && !vocabularies.iter().any(|vocabulary| vocabulary.knows(word))
            })
            .collect()
    }
}

/// A word as the dictionary spells it: with a typewriter apostrophe.
fn plain(word: &str) -> String {
    word.replace('\u{2019}', "'")
}

/// The words of `text`'s prose that are checked, in order, as byte ranges.
#[must_use]
pub fn words(text: &str, tree: &SyntaxNode) -> Vec<Range<usize>> {
    let mut passed = Vec::new();
    passed_over(text, tree, 0, &mut passed);
    // Joined and in order, so each word finds the one span it may fall in
    // by halving.
    let passed = crate::editor::preview::joined(passed);

    runs(text)
        .into_iter()
        .filter(|word| is_checked(text, word))
        .filter(|word| {
            let after = passed.partition_point(|range| range.end <= word.start);
            passed
                .get(after)
                .is_none_or(|range| word.end <= range.start)
        })
        .collect()
}

/// The spans of what is not prose under `node`, whose spans are counted
/// from `offset` in `text`. A directive's body, kept whole by the parser,
/// is read as a note of its own, so a caption's math is passed over too.
fn passed_over(text: &str, node: &SyntaxNode, offset: usize, passed: &mut Vec<Range<usize>>) {
    let is_passed = node.kind.is_mark()
        || matches!(
            node.kind,
            SyntaxKind::BlockMath
                | SyntaxKind::UnclosedBlockMath
                | SyntaxKind::DirectiveLine
                | SyntaxKind::DirectiveHeader
                | SyntaxKind::FencedCode
                | SyntaxKind::IndentedCode
                | SyntaxKind::HtmlBlock
                | SyntaxKind::InlineCode
                | SyntaxKind::InlineMath
                | SyntaxKind::Image
                | SyntaxKind::Autolink
                | SyntaxKind::Url
                | SyntaxKind::Citation
                | SyntaxKind::FootnoteReference
                | SyntaxKind::WikiLink
                | SyntaxKind::Embed
                | SyntaxKind::Escape
                | SyntaxKind::HtmlTag
        );
    let span = offset + node.span.start..offset + node.span.end;
    if is_passed {
        passed.push(span);
    } else if node.kind == SyntaxKind::DirectiveBody {
        let body = &text[span.clone()];
        passed_over(body, &parse(body), span.start, passed);
    } else {
        for child in &node.children {
            passed_over(text, child, offset, passed);
        }
    }
}

/// The runs of letters in `text`, an apostrophe between two letters kept
/// within its word.
pub(crate) fn runs(text: &str) -> Vec<Range<usize>> {
    let mut runs = Vec::new();
    let mut start = None;
    let mut characters = text.char_indices().peekable();
    while let Some((at, character)) = characters.next() {
        let next_is_letter = characters
            .peek()
            .is_some_and(|(_, next)| next.is_alphabetic());
        let is_apostrophe = matches!(character, '\'' | '\u{2019}');
        let belongs =
            character.is_alphabetic() || (is_apostrophe && start.is_some() && next_is_letter);
        match (belongs, start) {
            (true, None) => start = Some(at),
            (false, Some(from)) => {
                runs.push(from..at);
                start = None;
            }
            _ => {}
        }
    }
    if let Some(from) = start {
        runs.push(from..text.len());
    }

    runs
}

/// Whether the run of letters at `word` is a word to check: not a single
/// letter, not touching a digit, an underscore, or a backslash, and with no
/// capital past its first letter.
fn is_checked(text: &str, word: &Range<usize>) -> bool {
    let letters = &text[word.clone()];
    let touches = |character: Option<char>| {
        character.is_some_and(|character| {
            character.is_ascii_digit() || matches!(character, '_' | '\\' | '@' | '#' | '^' | '/')
        })
    };
    let before = text[..word.start].chars().next_back();
    let after = text[word.end..].chars().next();
    let is_long = letters.chars().count() > 1;
    let has_inner_capital = letters.chars().skip(1).any(char::is_uppercase);

    is_long && !has_inner_capital && !touches(before) && !touches(after)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::Editor;

    fn checked(text: &str) -> Vec<&str> {
        let editor = Editor::new(text);
        words(text, editor.tree())
            .into_iter()
            .map(|word| &text[word])
            .collect()
    }

    #[test]
    fn only_the_words_of_prose_are_checked() {
        let text = "# A Heading\n\nThe gauge field $A_μ$ is `code`, cited [@wald-1984] in [[Other Note]] \
                    with a mark[^note] and a [link](https://example.com/page).\n\n$$\nx = y\n$$\n\n\
                    ::: figure ray-fiber.svg\n\nIts caption, $\\text{eq}$ and `code`.\n\n:::{width = 0.8}\n";
        assert_eq!(
            checked(text),
            [
                "Heading", "The", "gauge", "field", "is", "cited", "in", "with", "mark", "and",
                "link", "Its", "caption", "and",
            ]
        );
    }

    #[test]
    fn what_is_plainly_not_an_english_word_is_passed_over() {
        let text = "Don\u{2019}t say SU2 or the QFT, x, var_name, \\alpha, or McDonald; it\u{2019}s fine.\n";
        assert_eq!(
            checked(text),
            [
                "Don\u{2019}t",
                "say",
                "or",
                "the",
                "or",
                "it\u{2019}s",
                "fine"
            ]
        );
    }

    #[test]
    fn a_word_asked_again_is_answered_as_it_was() {
        let speller = Speller::english().expect("the dictionary reads");
        for _ in 0..2 {
            assert!(speller.knows("received") && speller.knows("Received"));
            assert!(!speller.knows("recieved"));
        }
    }

    #[test]
    fn a_word_the_dictionary_lacks_is_marked_unless_a_vocabulary_holds_it() {
        let speller = Speller::english().expect("the dictionary reads");
        let text = "The quindles Quillfeather recieved, and it doesn\u{2019}t care.\n";
        let editor = Editor::new(text);
        let marked = |vocabularies: &[&Vocabulary]| -> Vec<&str> {
            speller
                .misspelled(text, editor.tree(), vocabularies)
                .into_iter()
                .map(|word| &text[word])
                .collect()
        };
        assert_eq!(marked(&[]), ["quindles", "Quillfeather", "recieved"]);
        assert!(
            speller
                .suggestions("recieved", &[])
                .contains(&"received".to_owned())
        );
        let mine = Vocabulary::from_lines("quindles\n");
        let names = Vocabulary::from_lines("Quillfeather\n");
        assert_eq!(marked(&[&mine, &names]), ["recieved"]);
        assert_eq!(
            speller.suggestions("Quilfeather", &[&mine, &names])[0],
            "Quillfeather"
        );
    }

    #[test]
    fn the_words_of_mathematics_and_physics_and_their_makers_come_with_beresta() {
        let speller = Speller::english().expect("the dictionary reads");
        let text = "Noether\u{2019}s bivectors and the fermions of an abelian cohomology, \
                    quantized, renormalized, and compactified, though not the bivectorz.\n";
        let editor = Editor::new(text);
        let marked: Vec<&str> = speller
            .misspelled(text, editor.tree(), &[])
            .into_iter()
            .map(|word| &text[word])
            .collect();

        assert_eq!(marked, ["bivectorz"]);
        assert!(
            speller
                .suggestions("bivectr", &[])
                .contains(&"bivector".to_owned())
        );
    }

    #[test]
    fn the_words_of_physics_as_it_is_written_come_with_beresta() {
        let speller = Speller::english().expect("the dictionary reads");
        let text = "Eigenstates of the plaquettes, the wavefunctions linearized and \
                    orthonormalized, the mutual informations of gapped Hamiltonians.\n";
        let editor = Editor::new(text);

        assert_eq!(speller.misspelled(text, editor.tree(), &[]), []);
    }
}
