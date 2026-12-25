//! Keeping the source's lines to a length.
//!
//! What is drawn never depends on where a paragraph's source breaks, since
//! its lines join, so the length governs the source alone. A paragraph is
//! refilled greedily, its words kept in order and only the whitespace
//! between them changed: a space where the line has room, a line break and
//! the paragraph's continuation prefix where it has not. Inline math, code,
//! citations, links, and the like are never split, a line never begins
//! with what would read as a new block, and a hard break stays where it is.
//! What has a layout of its own (displays, tables, code, headings,
//! directive lines, footnotes, HTML) is left alone.

use crate::document::format::syntax::line_of;
use std::ops::Range;

use crate::document::format::parse;
use crate::document::format::syntax::{SyntaxKind, SyntaxNode};

/// The line length when nothing sets another.
pub const DEFAULT_LINE_LENGTH: usize = 120;

/// One change wrapping makes: the whitespace at `range` becomes `text`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rewrap {
    /// The whitespace between two words, in the source.
    pub range: Range<usize>,
    /// What replaces it: a space, or a line break and the prefix.
    pub text: String,
}

/// The changes that fill every paragraph of `source` to `width`
/// characters, in source order, none overlapping.
#[must_use]
pub fn rewraps(source: &str, width: usize) -> Vec<Rewrap> {
    let paragraphs = paragraphs(source);

    paragraphs
        .into_iter()
        .flat_map(|paragraph| fill(source, &paragraph, width))
        .collect()
}

/// The changes that fill the paragraph holding `offset`, if a paragraph
/// holds it, to `width` characters.
#[must_use]
pub fn rewraps_at(source: &str, offset: usize, width: usize) -> Vec<Rewrap> {
    rewraps_in_parsed(source, &parse(source), offset, width)
}

/// The changes [`rewraps_at`] finds, `tree` the parse of `source`, as an
/// editor holds one already.
#[must_use]
pub fn rewraps_in_parsed(
    source: &str,
    tree: &SyntaxNode,
    offset: usize,
    width: usize,
) -> Vec<Rewrap> {
    let mut paragraphs = Vec::new();
    collect_paragraphs(source, tree, 0, &mut paragraphs);

    paragraphs
        .into_iter()
        .find(|paragraph| (paragraph.span.start..=paragraph.span.end).contains(&offset))
        .map_or_else(Vec::new, |paragraph| fill(source, &paragraph, width))
}

/// `source` with every paragraph filled to `width` characters.
#[must_use]
pub fn wrap(source: &str, width: usize) -> String {
    let mut wrapped = String::with_capacity(source.len());
    let mut from = 0;
    for rewrap in rewraps(source, width) {
        wrapped.push_str(&source[from..rewrap.range.start]);
        wrapped.push_str(&rewrap.text);
        from = rewrap.range.end;
    }
    wrapped.push_str(&source[from..]);

    wrapped
}

/// The lines of `source`, counted from 1, that run past `width`
/// characters in a paragraph that wrapping would change.
#[must_use]
pub fn long_lines(source: &str, width: usize) -> Vec<usize> {
    let paragraphs = paragraphs(source);
    let mut lines = Vec::new();

    for paragraph in paragraphs {
        if !fill(source, &paragraph, width).is_empty() {
            let start = line_start(source, paragraph.span.start);
            let first = line_of(source, start);
            let paragraph_lines = source[start..paragraph.span.end].split('\n');
            for (number, line) in (first..).zip(paragraph_lines) {
                if line.chars().count() > width {
                    lines.push(number);
                }
            }
        }
    }

    lines
}

/// The block kinds whose paragraphs keep the layout they were given.
const KEPT: [SyntaxKind; 3] = [
    SyntaxKind::FootnoteDefinition,
    SyntaxKind::Table,
    SyntaxKind::HtmlBlock,
];

/// The inline kinds never split across lines.
const WHOLE: [SyntaxKind; 8] = [
    SyntaxKind::InlineMath,
    SyntaxKind::InlineCode,
    SyntaxKind::Citation,
    SyntaxKind::WikiLink,
    SyntaxKind::Link,
    SyntaxKind::Image,
    SyntaxKind::Autolink,
    SyntaxKind::FootnoteReference,
];

/// The paragraphs of `source` that wrapping may refill, in source order.
fn paragraphs(source: &str) -> Vec<SyntaxNode> {
    let mut paragraphs = Vec::new();
    collect_paragraphs(source, &parse(source), 0, &mut paragraphs);

    paragraphs
}

/// The paragraphs under `node`, a node of a tree parsed from `source`
/// starting at `offset`, with their spans placed in `source`. A directive's
/// body, which the parser keeps whole, is parsed as source of its own, so a
/// figure's caption wraps as any paragraph does.
fn collect_paragraphs(
    source: &str,
    node: &SyntaxNode,
    offset: usize,
    paragraphs: &mut Vec<SyntaxNode>,
) {
    for child in &node.children {
        if child.kind == SyntaxKind::Paragraph {
            paragraphs.push(shifted(child, offset));
        } else if child.kind == SyntaxKind::DirectiveBody {
            let body = shifted(child, offset).span.range();
            collect_paragraphs(
                source,
                &parse(&source[body.clone()]),
                body.start,
                paragraphs,
            );
        } else if !KEPT.contains(&child.kind) {
            collect_paragraphs(source, child, offset, paragraphs);
        }
    }
}

/// `node` with every span moved `offset` bytes on.
fn shifted(node: &SyntaxNode, offset: usize) -> SyntaxNode {
    SyntaxNode {
        kind: node.kind,
        span: crate::document::format::syntax::Span::new(
            node.span.start + offset,
            node.span.end + offset,
        ),
        children: node
            .children
            .iter()
            .map(|child| shifted(child, offset))
            .collect(),
    }
}

/// The spans inside `node` that are never split.
fn whole_spans(node: &SyntaxNode, spans: &mut Vec<Range<usize>>) {
    for child in &node.children {
        if WHOLE.contains(&child.kind) {
            spans.push(child.span.range());
        } else {
            whole_spans(child, spans);
        }
    }
}

/// Where the line holding `offset` begins.
fn line_start(source: &str, offset: usize) -> usize {
    source[..offset]
        .rfind('\n')
        .map_or(0, |newline| newline + 1)
}

/// The prefix of a paragraph's later lines, from the text before its first
/// line's words: a quote's `>` kept, a list marker's width kept as spaces.
fn continuation(first_prefix: &str) -> String {
    first_prefix
        .chars()
        .map(|character| match character {
            '>' | '\t' => character,
            _ => ' ',
        })
        .collect()
}

/// Whether a line beginning with `word` would begin a block of another
/// kind: a heading, a list item, a quote, a display, a directive, a table,
/// a rule or underline, a fence, a footnote, or HTML.
fn starts_block(word: &str) -> bool {
    let is_heading = !word.is_empty() && word.len() <= 6 && word.chars().all(|c| c == '#');
    let is_bullet = matches!(word, "-" | "+" | "*");
    let digits = word.trim_end_matches(['.', ')']);
    let is_ordered = word.len() == digits.len() + 1
        && !digits.is_empty()
        && digits.len() <= 9
        && digits.chars().all(|c| c.is_ascii_digit());
    let is_rule = word.len() >= 3
        && (word.chars().all(|c| c == '-')
            || word.chars().all(|c| c == '*')
            || word.chars().all(|c| c == '_'));
    let is_underline = !word.is_empty() && word.chars().all(|c| c == '=');
    let is_footnote = word.starts_with("[^") && word.contains("]:");
    let is_html = word
        .strip_prefix('<')
        .and_then(|rest| rest.chars().next())
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '/' || c == '!');
    let marks = ["$$", "::", "```", "~~~", "|", ">"];

    is_heading
        || is_bullet
        || is_ordered
        || is_rule
        || is_underline
        || is_footnote
        || is_html
        || marks.iter().any(|mark| word.starts_with(mark))
}

/// One word of a paragraph and the whitespace before it.
struct Word {
    /// The whitespace before it; none for the first word.
    gap: Range<usize>,
    /// The word.
    text: Range<usize>,
}

/// The words of `paragraph`, each with the whitespace before it. The
/// whitespace between lines takes in the next line's prefix.
fn words(source: &str, paragraph: &SyntaxNode) -> Vec<Word> {
    let mut whole = Vec::new();
    whole_spans(paragraph, &mut whole);
    let span = paragraph.span.range();
    let bytes = source.as_bytes();
    let is_inside_whole = |at: usize| whole.iter().any(|range| range.start < at && at < range.end);
    let mut words = Vec::new();
    let mut at = span.start;

    while at < span.end {
        let gap_start = at;
        let mut is_line_start = false;
        while at < span.end
            && (bytes[at] == b' '
                || bytes[at] == b'\t'
                || bytes[at] == b'\n'
                || (is_line_start && bytes[at] == b'>'))
            && !is_inside_whole(at)
        {
            is_line_start = is_line_start || bytes[at] == b'\n';
            at += 1;
        }
        let word_start = at;
        while at < span.end && (is_inside_whole(at) || !matches!(bytes[at], b' ' | b'\t' | b'\n')) {
            at += 1;
        }
        if word_start < at {
            words.push(Word {
                gap: gap_start..word_start,
                text: word_start..at,
            });
        }
    }

    words
}

/// Whether the whitespace `gap` holds a hard line break: two spaces or a
/// backslash before the line ends.
fn is_hard_break(source: &str, gap: &Range<usize>, before: &Range<usize>) -> bool {
    let whitespace = &source[gap.clone()];
    let ends_line = whitespace.contains('\n');
    let spaces = whitespace.split('\n').next().unwrap_or("");

    ends_line && (spaces.len() >= 2 || source[before.clone()].ends_with('\\'))
}

/// The changes that fill `paragraph` to `width` characters.
fn fill(source: &str, paragraph: &SyntaxNode, width: usize) -> Vec<Rewrap> {
    let start = line_start(source, paragraph.span.start);
    let first_prefix = &source[start..paragraph.span.start];
    let prefix = continuation(first_prefix);
    let prefix_width = prefix.chars().count();
    let words = words(source, paragraph);
    let mut changes = Vec::new();
    let mut column = first_prefix.chars().count();

    for (n, word) in words.iter().enumerate() {
        let length = source[word.text.clone()].chars().count();
        if n == 0 {
            column += length;
        } else if is_hard_break(source, &word.gap, &words[n - 1].text) {
            column = prefix_width + length;
        } else {
            let fits = column + 1 + length <= width;
            let text = if fits || starts_block(&source[word.text.clone()]) {
                column += 1 + length;
                " ".to_owned()
            } else {
                column = prefix_width + length;
                format!("\n{prefix}")
            };
            if source[word.gap.clone()] != text {
                changes.push(Rewrap {
                    range: word.gap.clone(),
                    text,
                });
            }
        }
    }

    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_paragraph_is_filled_to_the_width_and_joined_where_it_has_room() {
        assert_eq!(
            wrap("one two three four five six\n", 13),
            "one two three\nfour five six\n"
        );
        assert_eq!(wrap("one\ntwo\nthree\n", 40), "one two three\n");
        assert_eq!(wrap("short\n", 40), "short\n");
    }

    #[test]
    fn math_citations_and_code_are_never_split() {
        let source = "see $a + b = c$ and [@page-1993, p. 3] and `x y`\n";
        let wrapped = wrap(source, 10);
        assert!(wrapped.contains("$a + b = c$"), "{wrapped}");
        assert!(wrapped.contains("[@page-1993, p. 3]"), "{wrapped}");
        assert!(wrapped.contains("`x y`"), "{wrapped}");
    }

    #[test]
    fn no_line_begins_with_what_would_start_another_block() {
        for word in ["-", "1999.", "#", "$$", ">", "|", "---", "==="] {
            let source = format!("aaaa {word} bbbb\n");
            let wrapped = wrap(&source, 6);
            assert!(
                wrapped.lines().all(|line| !line.starts_with(word)),
                "{word}: {wrapped:?}"
            );
            assert_eq!(crate::document::format::parse(&wrapped).children.len(), 1);
        }
    }

    #[test]
    fn list_items_and_quotes_keep_their_prefixes() {
        assert_eq!(
            wrap("- one two three four\n", 12),
            "- one two\n  three four\n"
        );
        assert_eq!(
            wrap("> one two three four\n", 12),
            "> one two\n> three four\n"
        );
        assert_eq!(wrap("> one\n> two\n", 40), "> one two\n");
    }

    #[test]
    fn what_has_a_layout_of_its_own_is_left_alone() {
        let source = "# A heading that is long\n\n$$\na + b + c + d + e\n$$\n\n| a b c | d e f |\n|---|---|\n\n```\nlong code line here\n```\n";
        assert_eq!(wrap(source, 8), source);
    }

    #[test]
    fn a_figure_caption_wraps_and_its_lines_stay_as_they_are() {
        let source =
            "::: figure loop.svg\n\nThe curves $λ$ and $ξ$ never meet.\n\n:::{width = 0.6}\n";
        assert_eq!(
            wrap(source, 16),
            "::: figure loop.svg\n\nThe curves $λ$\nand $ξ$ never\nmeet.\n\n:::{width = 0.6}\n"
        );
    }

    #[test]
    fn a_hard_break_stays_and_the_long_lines_are_found() {
        assert_eq!(wrap("one  \ntwo three\n", 40), "one  \ntwo three\n");
        assert_eq!(wrap("one\\\ntwo\n", 40), "one\\\ntwo\n");
        let source = "# Title\n\none two three four five six\n";
        assert_eq!(long_lines(source, 13), [3]);
        assert_eq!(long_lines(&wrap(source, 13), 13), Vec::<usize>::new());
    }

    #[test]
    fn the_paragraph_at_the_cursor_is_filled_alone() {
        let source = "one two three\n\nfour five six\n";
        let changes = rewraps_at(source, 16, 9);
        assert_eq!(changes.len(), 1);
        assert!(changes[0].range.start > 14);
    }
}
