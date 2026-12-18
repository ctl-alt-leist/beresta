//! Lowering: a note's syntax tree to its model. The tree keeps every
//! character, marks included; the model keeps what they mean. This is the
//! one place that knows both.

use crate::document::format::directives::{Fence, parse_header};
use crate::document::format::inlines::parse_inlines;
use crate::document::format::lines::{Line, Segments};
use crate::document::format::parse;
use crate::document::format::settings::{Settings, read_group};
use crate::document::format::syntax::{Span, SyntaxKind, SyntaxNode};
use crate::document::model::{
    Alignment, Block, BlockKind, Inline, InlineKind, Note, citation_keys,
};

/// The model of a note's source.
#[must_use]
pub fn read_note(source: &str) -> Note {
    read_parsed_note(source, &parse(source))
}

/// The model of a note's source, `tree` its parse.
#[must_use]
pub fn read_parsed_note(source: &str, tree: &SyntaxNode) -> Note {
    let lowering = Lowering { source };

    Note {
        blocks: lowering.blocks(&tree.children, true),
    }
}

struct Lowering<'a> {
    source: &'a str,
}

impl Lowering<'_> {
    fn slice(&self, span: Span) -> &str {
        &self.source[span.range()]
    }

    // ========================================================================
    // Blocks
    // ========================================================================

    fn blocks(&self, nodes: &[SyntaxNode], is_top_level: bool) -> Vec<Block> {
        nodes
            .iter()
            .filter_map(|node| self.block(node, is_top_level))
            .collect()
    }

    fn block(&self, node: &SyntaxNode, is_top_level: bool) -> Option<Block> {
        let kind = match node.kind {
            SyntaxKind::AtxHeading(level) | SyntaxKind::SetextHeading(level) => {
                Some(BlockKind::Heading {
                    level,
                    content: trim_edges(self.inlines(node)),
                })
            }
            SyntaxKind::Paragraph => Some(BlockKind::Paragraph {
                content: self.inlines(node),
            }),
            SyntaxKind::FootnoteDefinition => {
                let mark = node
                    .child(SyntaxKind::ReferenceMark)
                    .map_or("", |mark| self.slice(mark.span));
                Some(BlockKind::Footnote {
                    label: mark
                        .trim_start_matches("[^")
                        .trim_end_matches(':')
                        .trim_end_matches(']')
                        .to_owned(),
                    content: self.inlines(node),
                })
            }
            SyntaxKind::BlockMath => Some(self.block_math(node, is_top_level)),
            SyntaxKind::UnclosedBlockMath | SyntaxKind::UnclosedDirective => {
                Some(BlockKind::Unclosed {
                    text: self.slice(node.span).to_owned(),
                })
            }
            SyntaxKind::Directive | SyntaxKind::DirectiveLine => Some(self.directive(node)),
            SyntaxKind::BulletList | SyntaxKind::OrderedList => Some(self.list(node)),
            SyntaxKind::Blockquote => Some(BlockKind::Quote {
                blocks: self.blocks(&node.children, false),
            }),
            SyntaxKind::FencedCode => Some(BlockKind::Code {
                language: node
                    .child(SyntaxKind::CodeInfo)
                    .map_or("", |info| self.slice(info.span))
                    .to_owned(),
                text: node
                    .child(SyntaxKind::CodeText)
                    .map_or("", |text| self.slice(text.span))
                    .to_owned(),
            }),
            SyntaxKind::IndentedCode => Some(BlockKind::Code {
                language: String::new(),
                text: self.slice(node.span).to_owned(),
            }),
            SyntaxKind::Table => Some(self.table(node)),
            SyntaxKind::Rule => Some(BlockKind::Rule),
            SyntaxKind::HtmlBlock => Some(BlockKind::Html {
                html: self.slice(node.span).to_owned(),
            }),
            _ => None,
        };

        kind.map(|kind| Block {
            span: node.span,
            kind,
        })
    }

    /// A `$$` block at the top of the note, opening its line, is a display
    /// equation; inside a container it is displayed math, with no number
    /// and no settings.
    fn block_math(&self, node: &SyntaxNode, is_top_level: bool) -> BlockKind {
        let marks: Vec<Span> = node
            .children_of(SyntaxKind::MathMark)
            .map(|mark| mark.span)
            .collect();
        let equations: Vec<String> = marks
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| {
                strip_quote_markers(self.slice(Span::new(pair[0].end, pair[1].start)))
                    .trim()
                    .to_owned()
            })
            .collect();
        let opens_line =
            node.span.start == 0 || self.source.as_bytes()[node.span.start - 1] == b'\n';
        let kind = if is_top_level && opens_line {
            BlockKind::Equation {
                equations,
                settings: self.settings_of(node),
            }
        } else {
            BlockKind::DisplayMath { equations }
        };

        kind
    }

    fn settings_of(&self, node: &SyntaxNode) -> Settings {
        node.child(SyntaxKind::Settings)
            .map_or_default(|group| read_group(self.slice(group.span)))
    }

    /// A directive: its opening line's settings laid under its closing line's.
    fn directive(&self, node: &SyntaxNode) -> BlockKind {
        let header = node
            .child(SyntaxKind::DirectiveHeader)
            .and_then(|header| parse_header(self.slice(header.span)));
        let body_node = node.child(SyntaxKind::DirectiveBody);
        let body = body_node
            .map_or("", |body| self.slice(body.span))
            .to_owned();

        match header {
            Some(header) => {
                let settings = header.settings.laid_under(self.settings_of(node));
                if header.kind == "figure" && header.fence == Fence::Block {
                    BlockKind::Figure {
                        image: header.argument,
                        caption: body_node.map_or_default(|body| self.caption(body.span)),
                        body,
                        settings,
                    }
                } else {
                    BlockKind::Directive {
                        fence: header.fence,
                        name: header.kind,
                        argument: header.argument,
                        settings,
                        body,
                    }
                }
            }
            None => BlockKind::Unclosed {
                text: self.slice(node.span).to_owned(),
            },
        }
    }

    /// A caption is inline text, read across its lines so that no line of
    /// it opens a block, and its spans stay the note's.
    fn caption(&self, span: Span) -> Vec<Inline> {
        let lines: Vec<Line<'_>> = Line::split(self.slice(span))
            .into_iter()
            .map(|line| Line {
                text: line.text,
                offset: span.start + line.offset,
            })
            .filter(|line| !line.is_blank())
            .map(Line::trimmed)
            .collect();
        let content = match (lines.first(), lines.last()) {
            (Some(first), Some(last)) => {
                let nodes = parse_inlines(&Segments::new(&lines));
                self.lower_inlines(&nodes, Span::new(first.offset, last.end()))
            }
            _ => Vec::new(),
        };

        trim_edges(content)
    }

    fn list(&self, node: &SyntaxNode) -> BlockKind {
        let items: Vec<&SyntaxNode> = node.children_of(SyntaxKind::ListItem).collect();
        let start = items
            .first()
            .and_then(|item| item.child(SyntaxKind::ListMark))
            .and_then(|mark| {
                self.slice(mark.span)
                    .trim_end_matches(['.', ')'])
                    .parse()
                    .ok()
            })
            .unwrap_or(1);

        BlockKind::List {
            ordered: node.kind == SyntaxKind::OrderedList,
            start,
            items: items
                .into_iter()
                .map(|item| self.blocks(&item.children, false))
                .collect(),
        }
    }

    fn table(&self, node: &SyntaxNode) -> BlockKind {
        let cells = |row: &SyntaxNode| -> Vec<Vec<Inline>> {
            row.children_of(SyntaxKind::TableCell)
                .map(|cell| unescape_pipes(self.inlines(cell)))
                .collect()
        };
        let alignments =
            node.child(SyntaxKind::TableDelimiter)
                .map_or_else(Vec::new, |delimiter| {
                    let text = self.slice(delimiter.span).trim();
                    let text = text.strip_prefix('|').unwrap_or(text);
                    let text = text.strip_suffix('|').unwrap_or(text);
                    text.split('|').map(alignment).collect()
                });

        BlockKind::Table {
            alignments,
            header: node.child(SyntaxKind::TableHeader).map_or_default(cells),
            rows: node.children_of(SyntaxKind::TableRow).map(cells).collect(),
        }
    }

    // ========================================================================
    // Inlines
    // ========================================================================

    /// The inline content of a node: the text between its children, and its
    /// children lowered, marks dropped.
    fn inlines(&self, node: &SyntaxNode) -> Vec<Inline> {
        let start = node
            .children
            .iter()
            .filter(|child| {
                child.kind == SyntaxKind::HeadingMark || child.kind == SyntaxKind::ReferenceMark
            })
            .find(|child| child.span.start == node.span.start)
            .map_or(node.span.start, |mark| mark.span.end);

        self.lower_inlines(&node.children, Span::new(start, node.span.end))
    }

    /// `nodes` lowered, with the text that lies between them inside `range`.
    fn lower_inlines(&self, nodes: &[SyntaxNode], range: Span) -> Vec<Inline> {
        let mut inlines = Vec::new();
        let mut position = range.start;

        for node in nodes
            .iter()
            .filter(|node| node.span.start >= range.start && node.span.end <= range.end)
        {
            if node.span.start > position {
                self.push_text(&mut inlines, Span::new(position, node.span.start));
            }
            self.inline(node, &mut inlines);
            position = position.max(node.span.end);
        }
        if range.end > position {
            self.push_text(&mut inlines, Span::new(position, range.end));
        }

        inlines
    }

    /// Text, with any container markers on its continuation lines dropped
    /// and its lines joined by line breaks, merged into the text before it.
    fn push_text(&self, inlines: &mut Vec<Inline>, span: Span) {
        let text = strip_quote_markers(self.slice(span));
        push_text(inlines, span, &text);
    }

    fn inline(&self, node: &SyntaxNode, inlines: &mut Vec<Inline>) {
        let span = node.span;
        let content = |node: &SyntaxNode| self.lower_inlines(&node.children, inner_span(node));
        let kind = match node.kind {
            SyntaxKind::Emphasis => Some(InlineKind::Emphasis(content(node))),
            SyntaxKind::Strong => Some(InlineKind::Strong(content(node))),
            SyntaxKind::Strikethrough => Some(InlineKind::Strike(content(node))),
            SyntaxKind::InlineMath => {
                let width = node
                    .child(SyntaxKind::MathMark)
                    .map_or(1, |mark| mark.span.end - mark.span.start);
                Some(InlineKind::Math {
                    tex: strip_quote_markers(self.slice(inner_span(node)))
                        .trim()
                        .to_owned(),
                    display: width == 2,
                })
            }
            SyntaxKind::InlineCode => {
                Some(InlineKind::Code(self.slice(inner_span(node)).to_owned()))
            }
            SyntaxKind::Link => {
                let url = node
                    .child(SyntaxKind::Url)
                    .map_or("", |url| self.slice(url.span))
                    .to_owned();
                let text_end = node
                    .children_of(SyntaxKind::LinkMark)
                    .nth(1)
                    .map_or(span.end, |mark| mark.span.start);
                let text = Span::new(span.start + 1, text_end);
                Some(InlineKind::Link {
                    url,
                    content: self.lower_inlines(&node.children, text),
                })
            }
            SyntaxKind::Autolink => {
                let url = node
                    .child(SyntaxKind::Url)
                    .map_or("", |url| self.slice(url.span))
                    .to_owned();
                Some(InlineKind::Link {
                    url,
                    content: Vec::new(),
                })
            }
            SyntaxKind::Image => {
                let alt_end = node
                    .children_of(SyntaxKind::LinkMark)
                    .nth(1)
                    .map_or(span.end, |mark| mark.span.start);
                Some(InlineKind::Image {
                    source: node
                        .child(SyntaxKind::Url)
                        .map_or("", |url| self.slice(url.span))
                        .to_owned(),
                    alt: self.slice(Span::new(span.start + 2, alt_end)).to_owned(),
                })
            }
            SyntaxKind::Embed => {
                let inner = self.slice(inner_span(node));
                let source = inner.split('|').next().unwrap_or(inner).trim().to_owned();
                Some(InlineKind::Image {
                    alt: source.clone(),
                    source,
                })
            }
            SyntaxKind::WikiLink => {
                let inner_range = inner_span(node);
                let inner = self.slice(inner_range);
                let (target, shown_start) = match inner.find('|') {
                    Some(bar) => (&inner[..bar], inner_range.start + bar + 1),
                    None => (inner, inner_range.start),
                };
                let shown = Span::new(shown_start, inner_range.end);
                Some(InlineKind::WikiLink {
                    target: target.trim().to_owned(),
                    content: vec![Inline {
                        span: shown,
                        kind: InlineKind::Text(self.slice(shown).to_owned()),
                    }],
                })
            }
            // Each key brings its own `@`, the first included.
            SyntaxKind::Citation => Some(InlineKind::Cite(citation_keys(
                self.slice(Span::new(span.start + 1, span.end - 1)),
            ))),
            SyntaxKind::FootnoteReference => Some(InlineKind::FootnoteReference(
                self.slice(inner_span(node)).to_owned(),
            )),
            SyntaxKind::HardBreak => Some(InlineKind::Break),
            SyntaxKind::HtmlTag => Some(InlineKind::Html(self.slice(span).to_owned())),
            SyntaxKind::Escape => {
                push_text(inlines, span, &self.source[span.start + 1..span.end]);
                None
            }
            _ => None,
        };

        if let Some(kind) = kind {
            inlines.push(Inline { span, kind });
        }
    }
}

/// The span between a node's first mark and its last.
fn inner_span(node: &SyntaxNode) -> Span {
    let marks: Vec<Span> = node
        .children
        .iter()
        .filter(|child| child.kind.is_mark() && child.kind != SyntaxKind::Url)
        .map(|child| child.span)
        .collect();
    let start = marks.first().map_or(node.span.start, |mark| mark.end);
    let end = marks
        .last()
        .filter(|_| marks.len() > 1)
        .map_or(node.span.end, |mark| mark.start);

    Span::new(start, end.max(start))
}

/// Adds text, merged into the text before it when they touch.
fn push_text(inlines: &mut Vec<Inline>, span: Span, text: &str) {
    let touches = inlines.last().is_some_and(|last| {
        matches!(last.kind, InlineKind::Text(_)) && last.span.end == span.start
    });

    if text.is_empty() {
        // Nothing to add.
    } else if touches {
        if let Some(Inline {
            span: last_span,
            kind: InlineKind::Text(last_text),
        }) = inlines.last_mut()
        {
            last_text.push_str(text);
            last_span.end = span.end;
        }
    } else {
        inlines.push(Inline {
            span,
            kind: InlineKind::Text(text.to_owned()),
        });
    }
}

/// Text from the source with the quote markers that open its continuation
/// lines removed.
fn strip_quote_markers(text: &str) -> String {
    let mut lines = text.split('\n');
    let mut stripped = lines.next().unwrap_or_default().to_owned();

    for line in lines {
        let mut rest = line.trim_start_matches([' ', '\t']);
        while let Some(after) = rest.strip_prefix('>') {
            rest = after
                .strip_prefix(' ')
                .unwrap_or(after)
                .trim_start_matches(['\t']);
        }
        let kept = if rest.len() < line.trim_start_matches([' ', '\t']).len() {
            rest
        } else {
            line.trim_start()
        };
        stripped.push('\n');
        stripped.push_str(kept);
    }

    stripped
}

/// Text at the edges of a heading or a caption loses its spaces.
fn trim_edges(mut inlines: Vec<Inline>) -> Vec<Inline> {
    if let Some(Inline {
        span,
        kind: InlineKind::Text(text),
    }) = inlines.first_mut()
    {
        let trimmed = text.trim_start();
        span.start = span.end - trimmed.len();
        *text = trimmed.to_owned();
    }
    if let Some(Inline {
        span,
        kind: InlineKind::Text(text),
    }) = inlines.last_mut()
    {
        let trimmed = text.trim_end();
        span.end = span.start + trimmed.len();
        *text = trimmed.to_owned();
    }
    inlines.retain(|inline| !matches!(&inline.kind, InlineKind::Text(text) if text.is_empty()));

    inlines
}

fn alignment(delimiter: &str) -> Alignment {
    let cell = delimiter.trim();
    let alignment = match (cell.starts_with(':'), cell.ends_with(':')) {
        (true, true) => Alignment::Center,
        (false, true) => Alignment::Right,
        (true, false) => Alignment::Left,
        (false, false) => Alignment::Default,
    };

    alignment
}

/// In a table cell `\|` is a pipe that does not end the cell, everywhere in
/// it, code and math included, as GitHub reads tables.
fn unescape_pipes(inlines: Vec<Inline>) -> Vec<Inline> {
    inlines
        .into_iter()
        .map(|inline| {
            let kind = match inline.kind {
                InlineKind::Code(text) => InlineKind::Code(text.replace("\\|", "|")),
                InlineKind::Math { tex, display } => InlineKind::Math {
                    tex: tex.replace("\\|", "|"),
                    display,
                },
                InlineKind::Emphasis(content) => InlineKind::Emphasis(unescape_pipes(content)),
                InlineKind::Strong(content) => InlineKind::Strong(unescape_pipes(content)),
                InlineKind::Strike(content) => InlineKind::Strike(unescape_pipes(content)),
                other => other,
            };
            Inline {
                span: inline.span,
                kind,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paragraph(source: &str) -> Vec<Inline> {
        match read_note(source).blocks.remove(0).kind {
            BlockKind::Paragraph { content } => content,
            other => panic!("expected a paragraph, found {other:?}"),
        }
    }

    #[test]
    fn text_between_inlines_is_kept() {
        let content = paragraph("The field $A_m$ and *its* curl.");
        let kinds: Vec<&InlineKind> = content.iter().map(|inline| &inline.kind).collect();

        assert_eq!(kinds[0], &InlineKind::Text("The field ".to_owned()));
        assert_eq!(
            kinds[1],
            &InlineKind::Math {
                tex: "A_m".to_owned(),
                display: false
            }
        );
        assert_eq!(
            kinds[3],
            &InlineKind::Emphasis(vec![Inline {
                span: Span::new(21, 24),
                kind: InlineKind::Text("its".to_owned())
            }])
        );
        assert_eq!(kinds[4], &InlineKind::Text(" curl.".to_owned()));
    }

    #[test]
    fn headings_lose_their_marks_and_edge_spaces() {
        let note = read_note("##  The Gauge Field ##");
        let BlockKind::Heading { level, content } = &note.blocks[0].kind else {
            panic!("expected a heading");
        };

        assert_eq!(*level, 2);
        assert_eq!(
            content[0].kind,
            InlineKind::Text("The Gauge Field".to_owned())
        );
    }

    #[test]
    fn escapes_are_their_character() {
        assert_eq!(paragraph(r"\$5")[0].kind, InlineKind::Text("$5".to_owned()));
    }

    #[test]
    fn citations_and_references() {
        assert_eq!(
            paragraph("see [@page-1993; @fig:loop].")[1].kind,
            InlineKind::Cite(vec!["page-1993".to_owned(), "fig:loop".to_owned()])
        );
    }

    #[test]
    fn a_figure_caption_is_inline_text() {
        let note = read_note("::: figure loop.svg\nThe *loop*\nand $x$.\n:::");
        let BlockKind::Figure { caption, .. } = &note.blocks[0].kind else {
            panic!("expected a figure");
        };

        assert_eq!(caption.len(), 5);
        assert_eq!(caption[0].kind, InlineKind::Text("The ".to_owned()));
    }
}
