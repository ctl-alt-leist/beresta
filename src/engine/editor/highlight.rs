//! Code split into tokens of the kinds the editor colors, `[editor.syntax]`
//! naming a color for each.

/// The kind of a piece of code, which names its color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Token {
    /// Whitespace, punctuation, and anything without a color of its own.
    Plain,
    /// A word of the language: in TOML, `true` and `false`.
    Keyword,
    /// A quoted string.
    String,
    /// A number or a date.
    Number,
    /// A comment, to the end of its line.
    Comment,
    /// A name being given a value: in TOML, a key.
    Function,
    /// A name of a kind: in TOML, a table's header.
    Type,
    /// An operator: in TOML, `=`.
    Operator,
}

/// A line of TOML as its pieces and their kinds, which together are the
/// whole line.
#[must_use]
pub fn toml(line: &str) -> Vec<(&str, Token)> {
    let mut pieces = Vec::new();
    let trimmed = line.trim_start();
    let indent = line.len() - trimmed.len();
    if indent > 0 {
        pieces.push((&line[..indent], Token::Plain));
    }
    if trimmed.starts_with('[') && !line.contains('=') {
        // A table's header, its comment after it.
        let (header, comment) = split_comment(trimmed);
        pieces.push((header, Token::Type));
        if !comment.is_empty() {
            pieces.push((comment, Token::Comment));
        }
    } else if trimmed.starts_with('#') {
        pieces.push((trimmed, Token::Comment));
    } else if let Some(equals) = key_end(trimmed) {
        let key = trimmed[..equals].trim_end();
        pieces.push((key, Token::Function));
        pieces.push((&trimmed[key.len()..equals], Token::Plain));
        pieces.push((&trimmed[equals..=equals], Token::Operator));
        value(&trimmed[equals + 1..], &mut pieces);
    } else {
        value(trimmed, &mut pieces);
    }

    pieces
}

/// Where a key's `=` is, outside any quotes.
fn key_end(line: &str) -> Option<usize> {
    let mut is_quoted = false;
    line.char_indices().find_map(|(at, character)| {
        if character == '"' {
            is_quoted = !is_quoted;
        }
        (character == '=' && !is_quoted).then_some(at)
    })
}

/// A line split before its comment, a `#` outside quotes.
fn split_comment(line: &str) -> (&str, &str) {
    let mut is_quoted = false;
    let at = line
        .char_indices()
        .find_map(|(at, character)| {
            if character == '"' {
                is_quoted = !is_quoted;
            }
            (character == '#' && !is_quoted).then_some(at)
        })
        .unwrap_or(line.len());

    line.split_at(at)
}

/// A value's pieces: strings, numbers, `true` and `false`, and the
/// punctuation of arrays and inline tables between them.
fn value<'a>(text: &'a str, pieces: &mut Vec<(&'a str, Token)>) {
    let mut rest = text;
    while !rest.is_empty() {
        let first = rest.chars().next().unwrap_or(' ');
        let length = if first == '"' || first == '\'' {
            // To the closing quote, past any escaped one.
            let mut is_escaped = false;
            let close = rest[1..].char_indices().find_map(|(at, character)| {
                let closes = character == first && !is_escaped;
                is_escaped = character == '\\' && !is_escaped;
                closes.then_some(at + 2)
            });
            close.unwrap_or(rest.len())
        } else if first == '#' {
            rest.len()
        } else {
            // A word runs to the next delimiter or the line's end; a
            // delimiter stands alone.
            match rest.find(|character: char| {
                character.is_whitespace() || "[]{},\"'#".contains(character)
            }) {
                Some(0) => first.len_utf8(),
                Some(end) => end,
                None => rest.len(),
            }
        };
        let (piece, after) = rest.split_at(length);
        let token = match first {
            '"' | '\'' => Token::String,
            '#' => Token::Comment,
            _ if piece == "true" || piece == "false" => Token::Keyword,
            _ if piece.starts_with(|character: char| {
                character.is_ascii_digit() || character == '-' || character == '+'
            }) =>
            {
                Token::Number
            }
            _ => Token::Plain,
        };
        pieces.push((piece, token));
        rest = after;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_toml_line_is_split_into_its_kinds_and_nothing_is_lost() {
        fn kinds(line: &str) -> Vec<(&str, Token)> {
            let pieces = toml(line);
            let joined: String = pieces.iter().map(|(piece, _)| *piece).collect();
            assert_eq!(joined, line, "the pieces are the whole line");
            pieces
                .into_iter()
                .filter(|(piece, _)| !piece.trim().is_empty())
                .collect()
        }
        assert_eq!(kinds("[[papers]]"), [("[[papers]]", Token::Type)]);
        assert_eq!(
            kinds("title = \"Area \\\"Laws\\\" # not a comment\""),
            [
                ("title", Token::Function),
                ("=", Token::Operator),
                ("\"Area \\\"Laws\\\" # not a comment\"", Token::String),
            ]
        );
        assert_eq!(
            kinds("year = 1993  # when"),
            [
                ("year", Token::Function),
                ("=", Token::Operator),
                ("1993", Token::Number),
                ("# when", Token::Comment),
            ]
        );
        assert_eq!(
            kinds("tags = [\"page-curve\", \"entropy\"]"),
            [
                ("tags", Token::Function),
                ("=", Token::Operator),
                ("[", Token::Plain),
                ("\"page-curve\"", Token::String),
                (",", Token::Plain),
                ("\"entropy\"", Token::String),
                ("]", Token::Plain),
            ]
        );
        assert_eq!(
            kinds("local = true"),
            [
                ("local", Token::Function),
                ("=", Token::Operator),
                ("true", Token::Keyword),
            ]
        );
        assert_eq!(kinds("# a note"), [("# a note", Token::Comment)]);
    }
}
