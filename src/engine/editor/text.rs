//! Positions in a note's text: lines, words, and characters, as byte offsets
//! that always fall on character boundaries.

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
    let position = position.min(text.len());
    let from = text[..position].rfind('\n').map_or(0, |end| end + 1);
    let to = text[position..]
        .find('\n')
        .map_or(text.len(), |end| position + end);
    let number = 1 + text[..from].matches('\n').count();

    Line { number, from, to }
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
