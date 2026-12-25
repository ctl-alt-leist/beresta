//! Positions in a note's text: lines, words, and characters, as byte offsets
//! that always fall on character boundaries.

use crate::document::format::syntax::line_of;
use std::ops::Range;

/// One line of the text, without its line break.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    /// Its number, counted from 1.
    pub number: usize,
    /// Where it starts.
    pub from: usize,
    /// Where it ends, before its line break.
    pub to: usize,
}

impl Line {
    /// Its text.
    #[must_use]
    pub fn text(self, text: &str) -> &str {
        &text[self.from..self.to]
    }

    /// Whether it holds nothing but spaces and tabs.
    #[must_use]
    pub fn is_blank(self, text: &str) -> bool {
        self.text(text).trim().is_empty()
    }
}

/// The line holding `position`.
#[must_use]
pub fn line_at(text: &str, position: usize) -> Line {
    let (from, to) = line_ends(text, position);
    let number = line_of(text, from);

    Line { number, from, to }
}

/// Where the line holding `position` starts and ends, found without
/// counting the lines before it.
#[must_use]
pub fn line_ends(text: &str, position: usize) -> (usize, usize) {
    let position = position.min(text.len());
    let from = text[..position].rfind('\n').map_or(0, |end| end + 1);
    let to = text[position..]
        .find('\n')
        .map_or(text.len(), |end| position + end);

    (from, to)
}

/// Line `number`, counted from 1, if the text has it.
#[must_use]
pub fn line(text: &str, number: usize) -> Option<Line> {
    lines(text).nth(number.checked_sub(1)?)
}

/// How many lines the text has; an empty text has one.
#[must_use]
pub fn line_count(text: &str) -> usize {
    1 + text.matches('\n').count()
}

/// Every line, in order.
pub fn lines(text: &str) -> impl Iterator<Item = Line> + '_ {
    let mut from = Some(0);
    let mut number = 0;

    std::iter::from_fn(move || {
        from.map(|start| {
            number += 1;
            let end = text[start..].find('\n').map(|end| start + end);
            from = end.map(|end| end + 1);
            Line {
                number,
                from: start,
                to: end.unwrap_or(text.len()),
            }
        })
    })
}

/// The text between two positions, clamped to the text.
#[must_use]
pub fn slice(text: &str, from: usize, to: usize) -> &str {
    let to = to.min(text.len());
    let from = from.min(to);

    text.get(from..to).unwrap_or("")
}

/// The text of `width` bytes before `position`, or nothing at the start.
#[must_use]
pub fn before(text: &str, position: usize, width: usize) -> &str {
    position
        .checked_sub(width)
        .map_or("", |from| slice(text, from, position))
}

/// The position one character before `position`.
#[must_use]
pub fn previous_char(text: &str, position: usize) -> usize {
    text[..position.min(text.len())]
        .char_indices()
        .next_back()
        .map_or(0, |(at, _)| at)
}

/// The position one character after `position`.
#[must_use]
pub fn next_char(text: &str, position: usize) -> usize {
    let position = position.min(text.len());

    text[position..]
        .chars()
        .next()
        .map_or(position, |character| position + character.len_utf8())
}

/// Whether a character is part of a word.
#[must_use]
pub fn is_word_char(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// The word at `position`: the run of word characters it touches, if any.
#[must_use]
pub fn word_at(text: &str, position: usize) -> Option<Range<usize>> {
    let line = line_at(text, position);
    let start = text[line.from..position]
        .char_indices()
        .rev()
        .take_while(|(_, character)| is_word_char(*character))
        .last()
        .map_or(position, |(at, _)| line.from + at);
    let end = text[position..line.to]
        .char_indices()
        .find(|(_, character)| !is_word_char(*character))
        .map_or(line.to, |(at, _)| position + at);

    (start < end).then_some(start..end)
}

/// The run of characters around `position` that `is_part` takes in,
/// within its line; empty at `position` when none touches it.
fn run_at(text: &str, position: usize, is_part: impl Fn(char) -> bool) -> Range<usize> {
    let line = line_at(text, position);
    let start = text[line.from..position]
        .char_indices()
        .rev()
        .take_while(|(_, character)| is_part(*character))
        .last()
        .map_or(position, |(at, _)| line.from + at);
    let end = text[position..line.to]
        .char_indices()
        .find(|(_, character)| !is_part(*character))
        .map_or(line.to, |(at, _)| position + at);

    start..end
}

/// What a double click at `position` selects: the word it touches, or,
/// when `is_whole`, everything touching it up to whitespace, so that
/// `half-baked` or `[@page-1993]` is taken whole. Off a word, the run of
/// characters of the kind it is on.
#[must_use]
pub fn word_or_token_at(text: &str, position: usize, is_whole: bool) -> Range<usize> {
    let after = text[position..].chars().next();
    let before = text[..position].chars().next_back();
    let on = after
        .filter(|character| !character.is_whitespace() || before.is_none_or(char::is_whitespace))
        .or(before)
        .map_or(CharKind::Space, kind);
    let range = if is_whole && on != CharKind::Space {
        run_at(text, position, |character| !character.is_whitespace())
    } else {
        run_at(text, position, |character| kind(character) == on)
    };

    range
}

/// The paragraph around `position`: its lines between blank lines, without
/// the line break that ends the last.
#[must_use]
pub fn paragraph_at(text: &str, position: usize) -> Range<usize> {
    let here = line_at(text, position);
    let mut from = here;
    let mut to = here;
    while let Some(previous) = from
        .from
        .checked_sub(1)
        .map(|end| line_at(text, end))
        .filter(|line| !line.is_blank(text) && !here.is_blank(text))
    {
        from = previous;
    }
    while let Some(next) = (to.to < text.len())
        .then(|| line_at(text, to.to + 1))
        .filter(|line| !line.is_blank(text) && !here.is_blank(text))
    {
        to = next;
    }

    from.from..to.to
}

/// Whether the sentence ends after the character ending at `at`: a
/// terminator, then any closing marks, then whitespace or the end.
fn ends_sentence(text: &str, at: usize) -> Option<usize> {
    let ending = text[..at].chars().next_back()?;
    let closes = text[at..]
        .char_indices()
        .find(|(_, character)| !matches!(character, ')' | '"' | '\'' | '’' | '”' | ']'))
        .map_or(text.len() - at, |(offset, _)| offset);
    let after = text[at + closes..].chars().next();
    let ends = matches!(ending, '.' | '!' | '?') && after.is_none_or(char::is_whitespace);

    ends.then_some(at + closes)
}

/// The sentence around `position`, within its paragraph: from after the
/// sentence before it ends to the end of its own closing mark.
#[must_use]
pub fn sentence_at(text: &str, position: usize) -> Range<usize> {
    let paragraph = paragraph_at(text, position);
    let starts: Vec<usize> = text[paragraph.start..position]
        .char_indices()
        .map(|(at, character)| paragraph.start + at + character.len_utf8())
        .filter_map(|at| ends_sentence(text, at))
        .filter(|end| *end <= position)
        .collect();
    let after_last = starts.last().copied().unwrap_or(paragraph.start);
    let start = text[after_last..paragraph.end]
        .char_indices()
        .find(|(_, character)| !character.is_whitespace())
        .map_or(after_last, |(at, _)| after_last + at);
    let end = text[position..paragraph.end]
        .char_indices()
        .map(|(at, character)| position + at + character.len_utf8())
        .find_map(|at| ends_sentence(text, at))
        .map_or(paragraph.end, |end| end.min(paragraph.end));

    start.min(position)..end
}

/// The kind of a character, for moving and deleting by word: a run of one
/// kind is one step.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CharKind {
    Word,
    Space,
    Other,
}

fn kind(character: char) -> CharKind {
    if is_word_char(character) {
        CharKind::Word
    } else if character.is_whitespace() {
        CharKind::Space
    } else {
        CharKind::Other
    }
}

/// Where a step by word from `position` lands: over any spaces, then over
/// one run of word characters or of other characters, never across a line.
#[must_use]
pub fn word_step(text: &str, position: usize, forward: bool) -> usize {
    let line = line_at(text, position);
    let step = if forward {
        let rest = &text[position..line.to];
        let mut kinds = rest
            .char_indices()
            .map(|(at, character)| (at, kind(character)));
        let mut end = rest.len();
        let mut run = None;
        for (at, each) in kinds.by_ref() {
            match run {
                None if each == CharKind::Space => {}
                None => run = Some(each),
                Some(current) if current != each => {
                    end = at;
                    break;
                }
                Some(_) => {}
            }
        }
        if rest.is_empty() {
            next_char(text, position)
        } else {
            position + end
        }
    } else {
        let rest = &text[line.from..position];
        let mut start = 0;
        let mut run = None;
        for (at, character) in rest.char_indices().rev() {
            let each = kind(character);
            match run {
                None if each == CharKind::Space => {}
                None => run = Some(each),
                Some(current) if current != each => {
                    start = at + character.len_utf8();
                    break;
                }
                Some(_) => {}
            }
        }
        if rest.is_empty() {
            previous_char(text, position)
        } else {
            line.from + start
        }
    };

    step
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_double_click_takes_the_word_or_with_shift_the_whole_token() {
        let text = "a half-baked idea [@page-1993].";
        let at = text.find("baked").expect("there") + 2;
        assert_eq!(&text[word_or_token_at(text, at, false)], "baked");
        assert_eq!(&text[word_or_token_at(text, at, true)], "half-baked");
        let cite = text.find("page").expect("there");
        assert_eq!(&text[word_or_token_at(text, cite, true)], "[@page-1993].");
        assert_eq!(&text[word_or_token_at(text, 1, false)], "a");
        assert_eq!(&"a   b"[word_or_token_at("a   b", 2, false)], "   ");
    }

    #[test]
    fn a_triple_click_takes_the_sentence_or_with_shift_the_paragraph() {
        let text = "# Title\n\nOne sentence here. Then a second,\nwrapped one (with 0.5 in it). Last!\n\nNext.";
        let at = text.find("wrapped").expect("there");
        assert_eq!(
            &text[sentence_at(text, at)],
            "Then a second,\nwrapped one (with 0.5 in it)."
        );
        assert_eq!(
            &text[sentence_at(text, text.find("One").expect("there") + 1)],
            "One sentence here."
        );
        assert_eq!(
            &text[sentence_at(text, text.find("Last").expect("there"))],
            "Last!"
        );
        assert_eq!(
            &text[paragraph_at(text, at)],
            "One sentence here. Then a second,\nwrapped one (with 0.5 in it). Last!"
        );
        assert_eq!(&text[paragraph_at(text, 2)], "# Title");
    }

    #[test]
    fn lines_are_found_by_position_and_by_number() {
        let text = "one\ntwo\n\nfour";

        assert_eq!(
            line_at(text, 5),
            Line {
                number: 2,
                from: 4,
                to: 7
            }
        );
        assert_eq!(
            line_at(text, 8),
            Line {
                number: 3,
                from: 8,
                to: 8
            }
        );
        assert_eq!(
            line(text, 4),
            Some(Line {
                number: 4,
                from: 9,
                to: 13
            })
        );
        assert_eq!(line_count(text), 4);
        assert_eq!(line(text, 5), None);
    }

    #[test]
    fn a_word_is_the_run_of_word_characters_touched() {
        let text = "one word, here";

        assert_eq!(word_at(text, 5), Some(4..8));
        assert_eq!(word_at(text, 8), Some(4..8));
        assert_eq!(word_at(text, 9), None);
    }

    #[test]
    fn a_word_step_crosses_spaces_then_one_run() {
        let text = "one word, here";

        assert_eq!(word_step(text, 0, true), 3);
        assert_eq!(word_step(text, 3, true), 8);
        assert_eq!(word_step(text, 8, true), 9);
        assert_eq!(word_step(text, 14, false), 10);
        assert_eq!(word_step(text, 10, false), 8);
    }

    #[test]
    fn characters_step_over_whole_letters() {
        let text = "aφb";

        assert_eq!(next_char(text, 1), 3);
        assert_eq!(previous_char(text, 3), 1);
    }
}
