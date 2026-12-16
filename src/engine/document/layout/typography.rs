//! Typographic punctuation: the straight quotes, doubled hyphens, and
//! three periods of a plain keyboard set as the marks a printed page uses.

/// `text` with curly quotes and apostrophes, `--` as an en dash, `---` as an
/// em dash, and `...` as an ellipsis. `before` is the character set just
/// ahead of `text`, which decides whether a leading quote opens or closes.
#[must_use]
pub fn smart_punctuation(text: &str, before: Option<char>) -> String {
    let characters: Vec<char> = text.chars().collect();
    let mut result = String::with_capacity(text.len());
    let mut previous = before;
    let mut position = 0;

    while position < characters.len() {
        let character = characters[position];
        let run = characters[position..]
            .iter()
            .take_while(|next| **next == character)
            .count();
        let (shown, consumed) = match character {
            '-' if run >= 3 => ('—', 3),
            '-' if run == 2 => ('–', 2),
            '.' if run == 3 => ('…', 3),
            '\'' if opens(previous) => ('‘', 1),
            '\'' => ('’', 1),
            '"' if opens(previous) => ('“', 1),
            '"' => ('”', 1),
            other => (other, 1),
        };
        result.push(shown);
        previous = Some(shown);
        position += consumed;
    }

    result
}

/// Whether a quote after `previous` opens: at the start of text, after a
/// space, or after an opening bracket, a dash, or another opening quote.
fn opens(previous: Option<char>) -> bool {
    previous.is_none_or(|character| {
        character.is_whitespace()
            || matches!(character, '(' | '[' | '{' | '—' | '–' | '“' | '‘' | '/')
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_open_and_close() {
        assert_eq!(smart_punctuation("\"a 'b' c\"", None), "“a ‘b’ c”");
    }

    #[test]
    fn apostrophes_close() {
        assert_eq!(
            smart_punctuation("the walker's heading", None),
            "the walker’s heading"
        );
    }

    #[test]
    fn a_quote_after_earlier_text_closes() {
        assert_eq!(smart_punctuation("s", Some('x')), "s");
        assert_eq!(smart_punctuation("'s", Some('x')), "’s");
        assert_eq!(smart_punctuation("'word", Some(' ')), "‘word");
    }

    #[test]
    fn dashes_and_ellipses() {
        assert_eq!(
            smart_punctuation("1--2 a---b wait...", None),
            "1–2 a—b wait…"
        );
    }
}
