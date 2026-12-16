//! The inline grammar: what a paragraph, a heading, or a cell says, as nodes.
//!
//! Math, code spans, and the bracketed constructs (`[@…]`, `[^…]`, `[[…]]`,
//! `![[…]]`) are atomic and found first, left to right; emphasis and
//! strikethrough are then matched by `CommonMark`'s delimiter rules, and links
//! by its bracket rules. Text is whatever no node covers.

use crate::document::format::lines::Segments;
use crate::document::format::syntax::{Span, SyntaxKind, SyntaxNode};

/// The inline nodes of `segments`, with spans in the note.
#[must_use]
pub fn parse_inlines(segments: &Segments) -> Vec<SyntaxNode> {
    let mut parser = InlineParser {
        text: segments.text.as_bytes(),
        source: &segments.text,
        pieces: Vec::new(),
    };
    parser.scan();
    let nodes = parser.finish();

    nodes
        .into_iter()
        .map(|node| to_source(node, segments))
        .collect()
}

/// A node's spans, moved from the joined text to the note.
fn to_source(node: SyntaxNode, segments: &Segments) -> SyntaxNode {
    let span = Span::new(
        segments.to_source(node.span.start),
        segments.to_source(node.span.end),
    );
    let children = node
        .children
        .into_iter()
        .map(|child| to_source(child, segments))
        .collect();

    SyntaxNode {
        kind: node.kind,
        span,
        children,
    }
}

/// What the scan has found so far, in order.
enum Piece {
    /// A finished node.
    Node(SyntaxNode),
    /// A run of `*`, `_`, or `~` that may open or close emphasis.
    Delimiter(Delimiter),
    /// An opening `[` or `![` that may begin a link or an image.
    Bracket {
        start: usize,
        is_image: bool,
        is_active: bool,
    },
}

#[derive(Clone, Copy)]
struct Delimiter {
    character: u8,
    start: usize,
    length: usize,
    original_length: usize,
    can_open: bool,
    can_close: bool,
}

struct InlineParser<'a> {
    text: &'a [u8],
    source: &'a str,
    pieces: Vec<Piece>,
}

impl InlineParser<'_> {
    fn byte(&self, position: usize) -> Option<u8> {
        self.text.get(position).copied()
    }

    fn scan(&mut self) {
        let mut position = 0;

        while position < self.text.len() {
            position = match self.text[position] {
                b'\\' => self.escape(position),
                b'`' => self.code_span(position),
                b'$' => self.math(position),
                b'*' | b'_' | b'~' => self.delimiter_run(position),
                b'!' | b'[' => self.open_bracket(position),
                b']' => self.close_bracket(position),
                b'<' => self.angle(position),
                b' ' => self.spaces(position),
                _ => position + 1,
            };
        }
    }

    // ========================================================================
    // Atomic constructs
    // ========================================================================

    fn escape(&mut self, position: usize) -> usize {
        let next = self.byte(position + 1);
        let end = match next {
            Some(b'\n') => {
                self.push(SyntaxNode::leaf(
                    SyntaxKind::HardBreak,
                    Span::new(position, position + 2),
                ));
                position + 2
            }
            Some(character) if character.is_ascii_punctuation() => {
                self.push(SyntaxNode::leaf(
                    SyntaxKind::Escape,
                    Span::new(position, position + 2),
                ));
                position + 2
            }
            _ => position + 1,
        };

        end
    }

    /// Two or more spaces before a line break keep the break.
    fn spaces(&mut self, position: usize) -> usize {
        let length = self.text[position..]
            .iter()
            .take_while(|byte| **byte == b' ')
            .count();
        let end = position + length;
        if length >= 2 && self.byte(end) == Some(b'\n') {
            self.push(SyntaxNode::leaf(
                SyntaxKind::HardBreak,
                Span::new(position, end + 1),
            ));
        }

        end
    }

    fn code_span(&mut self, position: usize) -> usize {
        let length = self.run_length(position, b'`');
        let mut search = position + length;
        let mut close = None;

        while close.is_none() && search < self.text.len() {
            if self.text[search] == b'`' {
                let run = self.run_length(search, b'`');
                close = (run == length).then_some(search);
                search += run;
            } else {
                search += 1;
            }
        }

        let end = match close {
            Some(close) => {
                let end = close + length;
                self.push(SyntaxNode::with_children(
                    SyntaxKind::InlineCode,
                    Span::new(position, end),
                    vec![
                        SyntaxNode::leaf(
                            SyntaxKind::CodeMark,
                            Span::new(position, position + length),
                        ),
                        SyntaxNode::leaf(SyntaxKind::CodeMark, Span::new(close, end)),
                    ],
                ));
                end
            }
            None => position + length,
        };

        end
    }

    /// `$…$` by pandoc's rules: the opener is not followed by whitespace,
    /// the closer is not preceded by whitespace nor followed by a digit, and
    /// `\$` is a dollar. `$$…$$` within a line is displayed math.
    fn math(&mut self, position: usize) -> usize {
        let width = if self.byte(position + 1) == Some(b'$') {
            2
        } else {
            1
        };
        let end = match self.math_close(position, width) {
            Some(close) => {
                let end = close + width;
                self.push(SyntaxNode::with_children(
                    SyntaxKind::InlineMath,
                    Span::new(position, end),
                    vec![
                        SyntaxNode::leaf(
                            SyntaxKind::MathMark,
                            Span::new(position, position + width),
                        ),
                        SyntaxNode::leaf(SyntaxKind::MathMark, Span::new(close, end)),
                    ],
                ));
                end
            }
            None => position + 1,
        };

        end
    }

    fn math_close(&self, start: usize, width: usize) -> Option<usize> {
        let content_start = start + width;
        let opens = width == 2
            || self
                .byte(content_start)
                .is_some_and(|byte| !byte.is_ascii_whitespace());
        let mut position = content_start;
        let mut close = None;

        while opens && close.is_none() && position < self.text.len() {
            match self.text[position] {
                b'\\' => position += 2,
                b'$' if width == 2 => {
                    if self.byte(position + 1) == Some(b'$') && position > content_start {
                        close = Some(position);
                    }
                    position += 1;
                }
                // A `$$` inside single-dollar math cannot close it.
                b'$' if self.byte(position + 1) == Some(b'$') => position += 2,
                b'$' => {
                    let before = self.text[position - 1];
                    let after = self.byte(position + 1);
                    if position > content_start
                        && !before.is_ascii_whitespace()
                        && !after.is_some_and(|byte| byte.is_ascii_digit())
                    {
                        close = Some(position);
                    }
                    position += 1;
                }
                _ => position += 1,
            }
        }

        close
    }

    /// `<https://…>` as an autolink, `<tag …>` as inline HTML, else text.
    fn angle(&mut self, position: usize) -> usize {
        let line_end = self.text[position..]
            .iter()
            .position(|byte| *byte == b'>')
            .map(|offset| position + offset);
        let end = match line_end {
            Some(close) => {
                let inner = &self.source[position + 1..close];
                if is_autolink(inner) {
                    self.push(SyntaxNode::with_children(
                        SyntaxKind::Autolink,
                        Span::new(position, close + 1),
                        vec![
                            SyntaxNode::leaf(
                                SyntaxKind::LinkMark,
                                Span::new(position, position + 1),
                            ),
                            SyntaxNode::leaf(SyntaxKind::Url, Span::new(position + 1, close)),
                            SyntaxNode::leaf(SyntaxKind::LinkMark, Span::new(close, close + 1)),
                        ],
                    ));
                    close + 1
                } else if is_html_tag(inner) {
                    self.push(SyntaxNode::leaf(
                        SyntaxKind::HtmlTag,
                        Span::new(position, close + 1),
                    ));
                    close + 1
                } else {
                    position + 1
                }
            }
            None => position + 1,
        };

        end
    }

    // ========================================================================
    // Brackets
    // ========================================================================

    /// `[[…]]`, `![[…]]`, `[@…]`, and `[^…]` are read whole; any other `[`
    /// or `![` may begin a link or an image.
    fn open_bracket(&mut self, position: usize) -> usize {
        let is_image = self.text[position] == b'!';
        let open = if is_image { position + 1 } else { position };
        let end = if self.byte(open) != Some(b'[') {
            position + 1
        } else if let Some(end) = self.bracketed(position, open, is_image) {
            end
        } else {
            self.pieces.push(Piece::Bracket {
                start: position,
                is_image,
                is_active: true,
            });
            open + 1
        };

        end
    }

    fn bracketed(&mut self, position: usize, open: usize, is_embed: bool) -> Option<usize> {
        let second = self.byte(open + 1);
        let node = match second {
            Some(b'[') => self
                .find_close_bracket(open + 2, true)
                .filter(|close| *close > open + 2)
                .map(|close| {
                    let end = close + 2;
                    let kind = if is_embed {
                        SyntaxKind::Embed
                    } else {
                        SyntaxKind::WikiLink
                    };
                    SyntaxNode::with_children(
                        kind,
                        Span::new(position, end),
                        vec![
                            SyntaxNode::leaf(
                                SyntaxKind::ReferenceMark,
                                Span::new(position, open + 2),
                            ),
                            SyntaxNode::leaf(SyntaxKind::ReferenceMark, Span::new(close, end)),
                        ],
                    )
                }),
            Some(marker @ (b'@' | b'^')) if !is_embed => self
                .find_close_bracket(open + 2, false)
                .filter(|close| *close > open + 2)
                .filter(|close| !(marker == b'^' && self.byte(close + 1) == Some(b':')))
                .map(|close| {
                    let kind = if marker == b'@' {
                        SyntaxKind::Citation
                    } else {
                        SyntaxKind::FootnoteReference
                    };
                    SyntaxNode::with_children(
                        kind,
                        Span::new(position, close + 1),
                        vec![
                            SyntaxNode::leaf(
                                SyntaxKind::ReferenceMark,
                                Span::new(position, open + 2),
                            ),
                            SyntaxNode::leaf(
                                SyntaxKind::ReferenceMark,
                                Span::new(close, close + 1),
                            ),
                        ],
                    )
                }),
            _ => None,
        };
        let end = node.map(|node| {
            let end = node.span.end;
            self.push(node);
            end
        });

        end
    }

    /// The closing `]` (or `]]`) on the same line, with no `[` before it.
    fn find_close_bracket(&self, from: usize, is_double: bool) -> Option<usize> {
        let mut position = from;
        let mut close = None;

        while close.is_none()
            && position < self.text.len()
            && !matches!(self.text[position], b'\n' | b'[')
        {
            if self.text[position] == b']' && (!is_double || self.byte(position + 1) == Some(b']'))
            {
                close = Some(position);
            }
            position += 1;
        }

        close
    }

    /// A `]` closes the latest open bracket: a link or an image when an
    /// address in parentheses follows, and text otherwise.
    fn close_bracket(&mut self, position: usize) -> usize {
        let opener = self
            .pieces
            .iter()
            .rposition(|piece| matches!(piece, Piece::Bracket { .. }));
        let end = match opener {
            Some(index) => {
                let Piece::Bracket {
                    start,
                    is_image,
                    is_active,
                } = self.pieces[index]
                else {
                    unreachable!("the piece was found as a bracket")
                };
                if let Some((url, end)) = self.destination(position + 1).filter(|_| is_active) {
                    self.make_link(index, start, is_image, position, url, end);
                    end
                } else {
                    self.pieces.remove(index);
                    position + 1
                }
            }
            None => position + 1,
        };

        end
    }

    /// The address in `(…)` at `position`: the span of the address and the
    /// position after the closing parenthesis.
    fn destination(&self, position: usize) -> Option<(Span, usize)> {
        let mut cursor = position;
        let mut found = None;

        if self.byte(cursor) == Some(b'(') {
            cursor += 1;
            cursor += self.text[cursor..]
                .iter()
                .take_while(|byte| matches!(byte, b' ' | b'\n'))
                .count();
            let url_start = cursor;
            let url_end = if self.byte(cursor) == Some(b'<') {
                let close = self.text[cursor..]
                    .iter()
                    .position(|byte| matches!(byte, b'>' | b'\n'));
                close
                    .filter(|offset| self.text[cursor + offset] == b'>')
                    .map(|offset| cursor + offset + 1)
            } else {
                let mut depth = 0_usize;
                let mut end = cursor;
                while end < self.text.len()
                    && !self.text[end].is_ascii_whitespace()
                    && !(self.text[end] == b')' && depth == 0)
                {
                    match self.text[end] {
                        b'(' => depth += 1,
                        b')' => depth -= 1,
                        _ => {}
                    }
                    end += 1;
                }
                Some(end)
            };

            if let Some(url_end) = url_end {
                cursor = url_end;
                cursor += self.text[cursor..]
                    .iter()
                    .take_while(|byte| matches!(byte, b' ' | b'\n'))
                    .count();
                if let Some(quote @ (b'"' | b'\'')) = self.byte(cursor) {
                    let close = self.text[cursor + 1..]
                        .iter()
                        .position(|byte| *byte == quote);
                    cursor = close.map_or(self.text.len(), |offset| cursor + 1 + offset + 1);
                    cursor += self.text[cursor.min(self.text.len())..]
                        .iter()
                        .take_while(|byte| matches!(byte, b' ' | b'\n'))
                        .count();
                }
                if self.byte(cursor) == Some(b')') {
                    let url = if self.byte(url_start) == Some(b'<') {
                        Span::new(url_start + 1, url_end - 1)
                    } else {
                        Span::new(url_start, url_end)
                    };
                    found = Some((url, cursor + 1));
                }
            }
        }

        found
    }

    fn make_link(
        &mut self,
        index: usize,
        start: usize,
        is_image: bool,
        close: usize,
        url: Span,
        end: usize,
    ) {
        let inner_pieces: Vec<Piece> = self.pieces.drain(index + 1..).collect();
        self.pieces.truncate(index);
        let mut children = process_emphasis(inner_pieces);
        let open_length = if is_image { 2 } else { 1 };
        children.push(SyntaxNode::leaf(
            SyntaxKind::LinkMark,
            Span::new(start, start + open_length),
        ));
        children.push(SyntaxNode::leaf(
            SyntaxKind::LinkMark,
            Span::new(close, close + 2),
        ));
        children.push(SyntaxNode::leaf(SyntaxKind::Url, url));
        children.push(SyntaxNode::leaf(
            SyntaxKind::LinkMark,
            Span::new(end - 1, end),
        ));
        let kind = if is_image {
            SyntaxKind::Image
        } else {
            SyntaxKind::Link
        };

        // A link may not contain a link, so the brackets before it close as text.
        if !is_image {
            for piece in &mut self.pieces {
                if let Piece::Bracket {
                    is_image: false,
                    is_active,
                    ..
                } = piece
                {
                    *is_active = false;
                }
            }
        }
        self.push(SyntaxNode::with_children(
            kind,
            Span::new(start, end),
            children,
        ));
    }

    // ========================================================================
    // Emphasis
    // ========================================================================

    fn delimiter_run(&mut self, position: usize) -> usize {
        let character = self.text[position];
        let length = self.run_length(position, character);
        let end = position + length;
        let before = self.source[..position].chars().next_back();
        let after = self.source[end..].chars().next();
        let is_space = |character: Option<char>| character.is_none_or(char::is_whitespace);
        let is_punctuation = |character: Option<char>| {
            character.is_some_and(|character| {
                character.is_ascii_punctuation()
                    || (!character.is_alphanumeric() && !character.is_whitespace())
            })
        };
        let left_flanking = !is_space(after)
            && (!is_punctuation(after) || is_space(before) || is_punctuation(before));
        let right_flanking = !is_space(before)
            && (!is_punctuation(before) || is_space(after) || is_punctuation(after));
        let (can_open, can_close) = if character == b'_' {
            (
                left_flanking && (!right_flanking || is_punctuation(before)),
                right_flanking && (!left_flanking || is_punctuation(after)),
            )
        } else {
            (left_flanking, right_flanking)
        };
        // Strikethrough is `~` or `~~`; a longer run is text.
        let is_delimiter = character != b'~' || length <= 2;

        if is_delimiter {
            self.pieces.push(Piece::Delimiter(Delimiter {
                character,
                start: position,
                length,
                original_length: length,
                can_open,
                can_close,
            }));
        }

        end
    }

    fn run_length(&self, position: usize, character: u8) -> usize {
        self.text[position..]
            .iter()
            .take_while(|byte| **byte == character)
            .count()
    }

    fn push(&mut self, node: SyntaxNode) {
        self.pieces.push(Piece::Node(node));
    }

    fn finish(self) -> Vec<SyntaxNode> {
        process_emphasis(self.pieces)
    }
}

/// Matches delimiter runs into emphasis, strong emphasis, and strikethrough,
/// by `CommonMark`'s rules, and returns the nodes; unmatched runs and
/// brackets are text.
fn process_emphasis(mut pieces: Vec<Piece>) -> Vec<SyntaxNode> {
    let mut closer_index = 0;

    while closer_index < pieces.len() {
        let closer = match &pieces[closer_index] {
            Piece::Delimiter(delimiter) if delimiter.can_close => Some(*delimiter),
            _ => None,
        };
        let opener_index = closer.and_then(|closer| {
            (0..closer_index).rev().find(|index| match &pieces[*index] {
                Piece::Delimiter(opener) => {
                    opener.can_open
                        && opener.character == closer.character
                        && matches_closer(opener, &closer)
                }
                _ => false,
            })
        });

        match (closer, opener_index) {
            (Some(closer), Some(opener_index)) => {
                let Piece::Delimiter(opener) = pieces[opener_index] else {
                    unreachable!("the opener was found as a delimiter")
                };
                let used = if closer.character == b'~' {
                    closer.length
                } else if opener.length >= 2 && closer.length >= 2 {
                    2
                } else {
                    1
                };
                let kind = match (closer.character, used) {
                    (b'~', _) => SyntaxKind::Strikethrough,
                    (_, 2) => SyntaxKind::Strong,
                    _ => SyntaxKind::Emphasis,
                };
                let mark = if closer.character == b'~' {
                    SyntaxKind::StrikethroughMark
                } else {
                    SyntaxKind::EmphasisMark
                };
                let open_mark = Span::new(
                    opener.start + opener.length - used,
                    opener.start + opener.length,
                );
                let close_mark = Span::new(closer.start, closer.start + used);
                let inner: Vec<Piece> = pieces.drain(opener_index + 1..closer_index).collect();
                let mut children: Vec<SyntaxNode> = inner
                    .into_iter()
                    .filter_map(|piece| match piece {
                        Piece::Node(node) => Some(node),
                        _ => None,
                    })
                    .collect();
                children.push(SyntaxNode::leaf(mark, open_mark));
                children.push(SyntaxNode::leaf(mark, close_mark));
                let node = SyntaxNode::with_children(
                    kind,
                    Span::new(open_mark.start, close_mark.end),
                    children,
                );

                // The node sits between what remains of the two runs.
                let mut replacement = Vec::new();
                if opener.length > used {
                    replacement.push(Piece::Delimiter(Delimiter {
                        length: opener.length - used,
                        ..opener
                    }));
                }
                replacement.push(Piece::Node(node));
                if closer.length > used {
                    replacement.push(Piece::Delimiter(Delimiter {
                        start: closer.start + used,
                        length: closer.length - used,
                        ..closer
                    }));
                }
                let closer_now = opener_index + 1;
                let added = replacement.len();
                pieces.splice(opener_index..=closer_now, replacement);
                closer_index = opener_index + added - usize::from(closer.length > used);
            }
            _ => closer_index += 1,
        }
    }

    let nodes = pieces
        .into_iter()
        .filter_map(|piece| match piece {
            Piece::Node(node) => Some(node),
            _ => None,
        })
        .collect();

    nodes
}

/// `CommonMark`'s rule of three: when either run could both open and close,
/// their lengths may not sum to a multiple of three unless both are.
fn matches_closer(opener: &Delimiter, closer: &Delimiter) -> bool {
    let lengths_agree = if closer.character == b'~' {
        opener.length == closer.length
    } else {
        let is_ambiguous = opener.can_close || closer.can_open;
        let sum = opener.original_length + closer.original_length;
        !is_ambiguous
            || !sum.is_multiple_of(3)
            || (opener.original_length.is_multiple_of(3)
                && closer.original_length.is_multiple_of(3))
    };

    lengths_agree
}

fn is_autolink(inner: &str) -> bool {
    let scheme_length = inner.find(':').unwrap_or(0);
    let scheme = &inner[..scheme_length];
    let is_uri = (2..=32).contains(&scheme.len())
        && scheme.starts_with(|character: char| character.is_ascii_alphabetic())
        && scheme.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '+' | '.' | '-')
        })
        && !inner.contains(|character: char| character.is_whitespace() || character == '<');
    let is_email = inner.contains('@')
        && !inner.contains(|character: char| {
            character.is_whitespace() || matches!(character, '<' | '>')
        })
        && inner.split('@').count() == 2;

    is_uri || is_email
}

fn is_html_tag(inner: &str) -> bool {
    let name = inner.strip_prefix('/').unwrap_or(inner);
    let is_comment = inner.starts_with("!--") && inner.ends_with("--");
    let is_tag = name.starts_with(|character: char| character.is_ascii_alphabetic())
        && name
            .chars()
            .take_while(|character| !character.is_whitespace() && *character != '/')
            .all(|character| character.is_ascii_alphanumeric() || character == '-');

    is_comment || is_tag
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::format::lines::Line;

    fn kinds(text: &str) -> Vec<SyntaxKind> {
        let lines = Line::split(text);
        parse_inlines(&Segments::new(&lines))
            .into_iter()
            .map(|node| node.kind)
            .collect()
    }

    fn first(text: &str) -> SyntaxNode {
        let lines = Line::split(text);
        parse_inlines(&Segments::new(&lines)).remove(0)
    }

    #[test]
    fn inline_math_follows_pandocs_rules() {
        assert_eq!(kinds("the field $A_m$ here"), [SyntaxKind::InlineMath]);
        assert_eq!(kinds("costs $5 and $10"), []);
        assert_eq!(kinds("a $ b$"), []);
        assert_eq!(kinds("$a $"), []);
        assert_eq!(kinds(r"\$5"), [SyntaxKind::Escape]);
        assert_eq!(kinds("$$a$$ is displayed"), [SyntaxKind::InlineMath]);
    }

    #[test]
    fn emphasis_strong_and_both() {
        assert_eq!(kinds("*a*"), [SyntaxKind::Emphasis]);
        assert_eq!(kinds("**a**"), [SyntaxKind::Strong]);
        let both = first("***Left***");
        assert_eq!(both.kind, SyntaxKind::Emphasis);
        assert_eq!(
            both.children
                .iter()
                .filter(|child| child.kind == SyntaxKind::Strong)
                .count(),
            1
        );
        assert_eq!(kinds("snake_case_name"), []);
        assert_eq!(kinds("~~gone~~"), [SyntaxKind::Strikethrough]);
    }

    #[test]
    fn math_inside_emphasis_is_atomic() {
        let node = first("*the field $a*b$ here*");
        assert_eq!(node.kind, SyntaxKind::Emphasis);
        assert!(
            node.children
                .iter()
                .any(|child| child.kind == SyntaxKind::InlineMath)
        );
    }

    #[test]
    fn bracketed_constructs() {
        assert_eq!(kinds("[@page-1993]"), [SyntaxKind::Citation]);
        assert_eq!(kinds("see [@fig:loop; @eq:gauss]"), [SyntaxKind::Citation]);
        assert_eq!(kinds("[^1]"), [SyntaxKind::FootnoteReference]);
        assert_eq!(kinds("[[A Note|shown]]"), [SyntaxKind::WikiLink]);
        assert_eq!(kinds("![[loop.svg]]"), [SyntaxKind::Embed]);
        assert_eq!(kinds("[text](https://example.org)"), [SyntaxKind::Link]);
        assert_eq!(kinds("![alt](a.png)"), [SyntaxKind::Image]);
        assert_eq!(kinds("[not a link] here"), []);
    }

    #[test]
    fn code_spans_hide_what_is_inside_them() {
        assert_eq!(kinds("`$a$ and *b*`"), [SyntaxKind::InlineCode]);
    }

    #[test]
    fn spans_point_into_the_note() {
        let lines: Vec<Line<'_>> = Line::split("> a $x$\n> b")
            .into_iter()
            .map(|line| line.from(2))
            .collect();
        let nodes = parse_inlines(&Segments::new(&lines));

        assert_eq!(nodes[0].span, Span::new(4, 7));
    }
}
