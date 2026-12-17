//! Spelling: the words of a note's prose, and which of them a dictionary
//! does not know.
//!
//! Only prose is checked. Math, code, citations, references, links' targets,
//! wikilinks, HTML, directive lines, and every mark are passed over, and so
//! are the words that are plainly not English words: a word touching a
//! digit, an underscore, or a backslash, a word with a capital past its
//! first letter (an acronym, a name in code), and a single letter.

use std::ops::Range;

use spellbook::Dictionary;

use crate::document::format::parse;
use crate::document::format::syntax::{SyntaxKind, SyntaxNode};

/// The American English dictionary pinax carries, from SCOWL by way of
/// Hunspell; its license is beside it.
const ENGLISH_AFFIXES: &str = include_str!("../../../assets/dictionaries/en-US.aff");
const ENGLISH_WORDS: &str = include_str!("../../../assets/dictionaries/en-US.dic");

/// The most suggestions offered for a word.
const SUGGESTIONS: usize = 5;

/// A dictionary, with the words the writer has taught it.
pub struct Speller {
    dictionary: Dictionary,
}

impl Speller {
    /// The American English dictionary; `None` only if the dictionary
    /// pinax carries could not be read.
    #[must_use]
    pub fn english() -> Option<Self> {
        Dictionary::new(ENGLISH_AFFIXES, ENGLISH_WORDS)
            .ok()
            .map(|dictionary| Self { dictionary })
    }

    /// Takes `word` as spelled rightly from now on.
    pub fn learn(&mut self, word: &str) {
        let word = plain(word);
        // A word with a slash would be read as carrying affix flags.
        if !word.contains('/') {
            drop(self.dictionary.add(&word));
        }
    }

    /// Whether `word` is spelled rightly.
    #[must_use]
    pub fn knows(&self, word: &str) -> bool {
        self.dictionary.check(&plain(word))
    }

    /// The words `word` may have been meant to be, likeliest first.
    #[must_use]
    pub fn suggestions(&self, word: &str) -> Vec<String> {
        let mut suggestions = Vec::new();
        self.dictionary.suggest(&plain(word), &mut suggestions);
        suggestions.truncate(SUGGESTIONS);

        suggestions
    }

    /// The words of `text`'s prose that the dictionary does not know.
    #[must_use]
    pub fn misspelled(&self, text: &str, tree: &SyntaxNode) -> Vec<Range<usize>> {
        words(text, tree)
            .into_iter()
            .filter(|word| !self.knows(&text[word.clone()]))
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
    passed.sort_by_key(|range| range.start);

    runs(text)
        .into_iter()
        .filter(|word| is_checked(text, word))
        .filter(|word| {
            !passed
                .iter()
                .any(|range| range.start < word.end && word.start < range.end)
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
fn runs(text: &str) -> Vec<Range<usize>> {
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
    fn a_word_the_dictionary_lacks_is_marked_until_it_is_learned() {
        let mut speller = Speller::english().expect("the dictionary reads");
        let text = "The holonomies are recieved, and it doesn\u{2019}t care.\n";
        let editor = Editor::new(text);
        let marked = |speller: &Speller| -> Vec<&str> {
            speller
                .misspelled(text, editor.tree())
                .into_iter()
                .map(|word| &text[word])
                .collect()
        };
        assert_eq!(marked(&speller), ["holonomies", "recieved"]);
        assert!(
            speller
                .suggestions("recieved")
                .contains(&"received".to_owned())
        );
        speller.learn("holonomies");
        assert_eq!(marked(&speller), ["recieved"]);
    }
}
