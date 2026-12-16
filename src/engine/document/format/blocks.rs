//! The block grammar: a note's lines as blocks. `CommonMark`'s blocks and the
//! GitHub table, with the format's own: display math, directives, settings
//! attached to closing marks, and footnote definitions. A container (a quote,
//! a list item) strips its markers and parses what remains as blocks of its
//! own, so its contents keep their spans in the note.

use crate::document::format::directives::{Fence, is_closing, opening};
use crate::document::format::inlines::parse_inlines;
use crate::document::format::lines::{Line, Segments};
use crate::document::format::settings::group_end;
use crate::document::format::syntax::{Span, SyntaxKind, SyntaxNode};

/// The tags that open an HTML block running to the next blank line.
const HTML_BLOCK_TAGS: [&str; 62] = [
    "address",
    "article",
    "aside",
    "base",
    "basefont",
    "blockquote",
    "body",
    "caption",
    "center",
    "col",
    "colgroup",
    "dd",
    "details",
    "dialog",
    "dir",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "frame",
    "frameset",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "header",
    "hr",
    "html",
    "iframe",
    "legend",
    "li",
    "link",
    "main",
    "menu",
    "menuitem",
    "nav",
    "noframes",
    "ol",
    "optgroup",
    "option",
    "p",
    "param",
    "search",
    "section",
    "summary",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "title",
    "tr",
    "track",
    "ul",
];

/// The tags whose HTML block runs to the line that closes them.
const HTML_RAW_TAGS: [&str; 4] = ["script", "pre", "style", "textarea"];

/// The blocks of `lines`.
#[must_use]
pub fn parse_blocks(lines: &[Line<'_>]) -> Vec<SyntaxNode> {
    let mut parser = BlockParser { lines, position: 0 };
    let mut blocks = Vec::new();

    while parser.position < lines.len() {
        if lines[parser.position].is_blank() {
            parser.position += 1;
        } else {
            blocks.push(parser.block());
        }
    }

    blocks
}

struct BlockParser<'a, 'l> {
    lines: &'l [Line<'a>],
    position: usize,
}

impl<'a> BlockParser<'a, '_> {
    fn line(&self, index: usize) -> Option<Line<'a>> {
        self.lines.get(index).copied()
    }

    /// The block opening at the current line, which is not blank.
    fn block(&mut self) -> SyntaxNode {
        let line = self.lines[self.position];
        let node = if line.indent() >= 4 {
            Some(self.indented_code())
        } else {
            self.fenced_code()
                .or_else(|| self.block_math())
                .or_else(|| self.directive())
                .or_else(|| self.atx_heading())
                .or_else(|| self.rule())
                .or_else(|| self.blockquote())
                .or_else(|| self.list())
                .or_else(|| self.html_block(true))
                .or_else(|| self.footnote_definition())
                .or_else(|| self.table())
        };

        node.unwrap_or_else(|| self.paragraph())
    }

    // ========================================================================
    // Leaf blocks
    // ========================================================================

    fn paragraph(&mut self) -> SyntaxNode {
        let start = self.position;
        let mut end = start + 1;
        let mut underline = None;

        while underline.is_none() && end < self.lines.len() {
            let line = self.lines[end];
            let next = self.line(end + 1);
            if line.is_blank() {
                break;
            } else if let Some(level) = setext_level(line) {
                underline = Some((end, level));
            } else if interrupts_paragraph(line)
                || (next.is_some_and(is_delimiter_row) && table_header_cells(line, next).is_some())
            {
                break;
            } else {
                end += 1;
            }
        }

        let content: Vec<Line<'a>> = self.lines[start..end]
            .iter()
            .map(|line| line.trimmed())
            .collect();
        let first = content[0];
        let node = if let Some((underline_index, level)) = underline {
            let underline_line = self.lines[underline_index].trimmed();
            self.position = underline_index + 1;
            let mut children = parse_inlines(&Segments::new(&content));
            children.push(SyntaxNode::leaf(
                SyntaxKind::HeadingMark,
                Span::new(underline_line.offset, underline_line.end()),
            ));
            SyntaxNode::with_children(
                SyntaxKind::SetextHeading(level),
                Span::new(first.offset, underline_line.end()),
                children,
            )
        } else {
            self.position = end;
            let last = content[content.len() - 1];
            SyntaxNode::with_children(
                SyntaxKind::Paragraph,
                Span::new(first.offset, last.end()),
                parse_inlines(&Segments::new(&content)),
            )
        };

        node
    }

    fn atx_heading(&mut self) -> Option<SyntaxNode> {
        let line = self.lines[self.position].trimmed();
        let level = heading_level(line.text)?;
        self.position += 1;
        let marks_end = line.offset + level;
        let mut content = line.from(level).trimmed();
        let mut children = vec![SyntaxNode::leaf(
            SyntaxKind::HeadingMark,
            Span::new(line.offset, marks_end),
        )];

        // An optional closing run of `#`, after a space, is a mark too.
        let without_trailing = content.text.trim_end();
        let closing_start = without_trailing.trim_end_matches('#').len();
        let has_closing = closing_start < without_trailing.len()
            && (closing_start == 0 || without_trailing[..closing_start].ends_with([' ', '\t']));
        if has_closing {
            children.push(SyntaxNode::leaf(
                SyntaxKind::HeadingMark,
                Span::new(
                    content.offset + closing_start,
                    content.offset + without_trailing.len(),
                ),
            ));
            content.text = content.text[..closing_start].trim_end();
        } else {
            content.text = without_trailing;
        }
        children.extend(parse_inlines(&Segments::new(&[content])));
        let level = u8::try_from(level).unwrap_or(6);

        Some(SyntaxNode::with_children(
            SyntaxKind::AtxHeading(level),
            Span::new(line.offset, line.end()),
            children,
        ))
    }

    fn rule(&mut self) -> Option<SyntaxNode> {
        let line = self.lines[self.position].trimmed();
        let node = is_rule(line.text).then(|| {
            self.position += 1;
            SyntaxNode::leaf(SyntaxKind::Rule, Span::new(line.offset, line.end()))
        });

        node
    }

    fn indented_code(&mut self) -> SyntaxNode {
        let start = self.position;
        let mut end = start;

        while self
            .line(end)
            .is_some_and(|line| line.is_blank() || line.indent() >= 4)
        {
            end += 1;
        }
        while end > start && self.lines[end - 1].is_blank() {
            end -= 1;
        }
        self.position = end;
        let first = self.lines[start];
        let last = self.lines[end - 1];

        SyntaxNode::leaf(
            SyntaxKind::IndentedCode,
            Span::new(first.offset, last.end()),
        )
    }

    fn fenced_code(&mut self) -> Option<SyntaxNode> {
        let line = self.lines[self.position].trimmed();
        let fence_character = line
            .text
            .chars()
            .next()
            .filter(|character| matches!(character, '`' | '~'))?;
        let fence_length = line
            .text
            .chars()
            .take_while(|character| *character == fence_character)
            .count();
        let info = line.from(fence_length).trimmed();
        let is_fence = fence_length >= 3 && !(fence_character == '`' && info.text.contains('`'));

        is_fence.then(|| {
            let mut children = vec![SyntaxNode::leaf(
                SyntaxKind::CodeMark,
                Span::new(line.offset, line.offset + fence_length),
            )];
            if !info.text.trim().is_empty() {
                let info_text = info.text.trim_end();
                children.push(SyntaxNode::leaf(
                    SyntaxKind::CodeInfo,
                    Span::new(info.offset, info.offset + info_text.len()),
                ));
            }
            let content_start = self.position + 1;
            let mut index = content_start;
            let mut closing = None;

            while closing.is_none() && index < self.lines.len() {
                let candidate = self.lines[index];
                let trimmed = candidate.trimmed();
                let run = trimmed
                    .text
                    .chars()
                    .take_while(|character| *character == fence_character)
                    .count();
                if candidate.indent() < 4
                    && run >= fence_length
                    && trimmed.text[run..].trim().is_empty()
                {
                    closing = Some((index, trimmed));
                } else {
                    index += 1;
                }
            }

            if index > content_start {
                let first = self.lines[content_start];
                let last = self.lines[index - 1];
                children.push(SyntaxNode::leaf(
                    SyntaxKind::CodeText,
                    Span::new(first.offset, last.end()),
                ));
            }
            let end = if let Some((closing_index, trimmed)) = closing {
                children.push(SyntaxNode::leaf(
                    SyntaxKind::CodeMark,
                    Span::new(trimmed.offset, trimmed.end()),
                ));
                self.position = closing_index + 1;
                trimmed.end()
            } else {
                self.position = self.lines.len();
                self.lines[self.lines.len() - 1].end()
            };

            SyntaxNode::with_children(
                SyntaxKind::FencedCode,
                Span::new(line.offset, end),
                children,
            )
        })
    }

    fn html_block(&mut self, may_be_any_tag: bool) -> Option<SyntaxNode> {
        let line = self.lines[self.position].trimmed();
        let ending = html_block_start(line.text, may_be_any_tag)?;
        let start = self.position;
        let mut end = start;

        let last = match ending {
            HtmlEnding::BlankLine => {
                while self.line(end + 1).is_some_and(|next| !next.is_blank()) {
                    end += 1;
                }
                end
            }
            HtmlEnding::Contains(marker) => {
                while !contains_ignoring_case(self.lines[end].text, marker)
                    && end + 1 < self.lines.len()
                {
                    end += 1;
                }
                end
            }
        };
        self.position = last + 1;

        Some(SyntaxNode::leaf(
            SyntaxKind::HtmlBlock,
            Span::new(line.offset, self.lines[last].end()),
        ))
    }

    fn footnote_definition(&mut self) -> Option<SyntaxNode> {
        let line = self.lines[self.position].trimmed();
        let label_end = line
            .text
            .strip_prefix("[^")
            .and_then(|rest| rest.find("]:"))
            .map(|end| end + 2)?;
        let mark_end = label_end + 2;
        let start = self.position;
        let mut end = start + 1;

        while self
            .line(end)
            .is_some_and(|next| !next.is_blank() && !interrupts_paragraph(next))
        {
            end += 1;
        }
        self.position = end;
        let mut content = vec![line.from(mark_end).trimmed()];
        content.extend(self.lines[start + 1..end].iter().map(|next| next.trimmed()));
        let mut children = vec![SyntaxNode::leaf(
            SyntaxKind::ReferenceMark,
            Span::new(line.offset, line.offset + mark_end),
        )];
        children.extend(parse_inlines(&Segments::new(&content)));

        Some(SyntaxNode::with_children(
            SyntaxKind::FootnoteDefinition,
            Span::new(line.offset, self.lines[end - 1].end()),
            children,
        ))
    }

    fn table(&mut self) -> Option<SyntaxNode> {
        let header = self.lines[self.position];
        let delimiter = self
            .line(self.position + 1)
            .filter(|line| is_delimiter_row(*line))?;
        let header_cells = table_header_cells(header, Some(delimiter))?;
        let mut children = vec![
            SyntaxNode::with_children(
                SyntaxKind::TableHeader,
                Span::new(header.trimmed().offset, header.end()),
                header_cells,
            ),
            SyntaxNode::leaf(
                SyntaxKind::TableDelimiter,
                Span::new(delimiter.trimmed().offset, delimiter.end()),
            ),
        ];
        let mut index = self.position + 2;

        while self
            .line(index)
            .is_some_and(|line| !line.is_blank() && !interrupts_paragraph(line))
        {
            let row = self.lines[index];
            children.push(SyntaxNode::with_children(
                SyntaxKind::TableRow,
                Span::new(row.trimmed().offset, row.end()),
                table_cells(row),
            ));
            index += 1;
        }
        self.position = index;

        Some(SyntaxNode::with_children(
            SyntaxKind::Table,
            Span::new(header.trimmed().offset, self.lines[index - 1].end()),
            children,
        ))
    }

    // ========================================================================
    // The format's blocks
    // ========================================================================

    /// A display block: one or more `$$…$$` equations opening a line, and the
    /// settings attached to the last `$$`. `$$x$$ and more text` is a
    /// paragraph with displayed math in it.
    fn block_math(&mut self) -> Option<SyntaxNode> {
        let line = self.lines[self.position].trimmed();
        let opens = line.text.starts_with("$$");
        // Scanned past the opening `$$` only when there is one: a shorter
        // line, or one starting with a wider character, has no byte 2.
        let first = scan_delimiters(line.text, if opens { 2 } else { line.text.len() }, true);
        let is_block = opens
            && first
                .trailing_at
                .is_none_or(|trailing| line.text[trailing..].starts_with('{'));

        is_block.then(|| {
            let mut marks = vec![Span::new(line.offset, line.offset + 2)];
            marks.extend(
                first
                    .delimiters
                    .iter()
                    .map(|at| Span::new(line.offset + at, line.offset + at + 2)),
            );
            let mut inside = first.inside;
            let mut index = self.position;

            while inside && index + 1 < self.lines.len() {
                index += 1;
                let next = self.lines[index];
                let scan = scan_delimiters(next.text, 0, true);
                marks.extend(
                    scan.delimiters
                        .iter()
                        .map(|at| Span::new(next.offset + at, next.offset + at + 2)),
                );
                inside = scan.inside;
            }

            let mut children: Vec<SyntaxNode> = marks
                .iter()
                .map(|mark| SyntaxNode::leaf(SyntaxKind::MathMark, *mark))
                .collect();
            let kind = if inside {
                SyntaxKind::UnclosedBlockMath
            } else {
                let last_mark = marks[marks.len() - 1];
                let (settings, last_index) =
                    self.attach_settings(index, last_mark.end - self.lines[index].offset);
                children.extend(settings);
                index = last_index;
                SyntaxKind::BlockMath
            };
            self.position = index + 1;

            SyntaxNode::with_children(
                kind,
                Span::new(line.offset, self.lines[index].end()),
                children,
            )
        })
    }

    /// A `:::` block runs from its opening line to a line opening with `:::`,
    /// which may carry settings; its body is kept whole for its kind to read.
    /// A `::` instruction is its opening line alone.
    fn directive(&mut self) -> Option<SyntaxNode> {
        let line = self.lines[self.position].trimmed();
        let (fence, _, _) = opening(line.text)?;
        let header = SyntaxNode::leaf(
            SyntaxKind::DirectiveHeader,
            Span::new(line.offset, line.end()),
        );
        let node = match fence {
            Fence::Line => {
                self.position += 1;
                SyntaxNode::with_children(SyntaxKind::DirectiveLine, header.span, vec![header])
            }
            Fence::Block => {
                let mut children = vec![header];
                let mut index = self.position + 1;
                let mut closing = None;

                while closing.is_none() && index < self.lines.len() {
                    if is_closing(self.lines[index].trimmed().text) {
                        closing = Some(index);
                    } else {
                        index += 1;
                    }
                }
                if index > self.position + 1 {
                    let first = self.lines[self.position + 1];
                    let last = self.lines[index - 1];
                    children.push(SyntaxNode::leaf(
                        SyntaxKind::DirectiveBody,
                        Span::new(first.offset, last.end()),
                    ));
                }
                let (kind, last_index) = match closing {
                    Some(closing_index) => {
                        let closing_line = self.lines[closing_index].trimmed();
                        children.push(SyntaxNode::leaf(
                            SyntaxKind::DirectiveMark,
                            Span::new(closing_line.offset, closing_line.offset + 3),
                        ));
                        let column = closing_line.offset + 3 - self.lines[closing_index].offset;
                        let (settings, last_index) = self.attach_settings(closing_index, column);
                        children.extend(settings);
                        (SyntaxKind::Directive, last_index)
                    }
                    None => (SyntaxKind::UnclosedDirective, self.lines.len() - 1),
                };
                self.position = last_index + 1;
                SyntaxNode::with_children(
                    kind,
                    Span::new(line.offset, self.lines[last_index].end()),
                    children,
                )
            }
        };

        Some(node)
    }

    /// The settings attached to a closing mark that ends at `column` of line
    /// `index`: a `{` after the mark, or opening the next line, starts them,
    /// and they run to the brace that closes them or, unclosed, to the next
    /// blank line. Returns them and the last line they take.
    fn attach_settings(&self, index: usize, column: usize) -> (Option<SyntaxNode>, usize) {
        let line = self.lines[index];
        let rest = line.from(column);
        let start = if rest.trimmed().text.starts_with('{') {
            Some((index, rest.trimmed()))
        } else if rest.is_blank() {
            self.line(index + 1)
                .map(Line::trimmed)
                .filter(|next| next.text.starts_with('{'))
                .map(|next| (index + 1, next))
        } else {
            None
        };

        let attached = match start {
            Some((first_index, first)) => {
                let mut text = first.text.to_owned();
                let mut last = first_index;
                while group_end(&text, 0).is_none()
                    && self.line(last + 1).is_some_and(|next| !next.is_blank())
                {
                    last += 1;
                    text.push('\n');
                    text.push_str(self.lines[last].text);
                }
                let node = SyntaxNode::leaf(
                    SyntaxKind::Settings,
                    Span::new(first.offset, self.lines[last].end()),
                );
                (Some(node), last)
            }
            None => (None, index),
        };

        attached
    }

    // ========================================================================
    // Containers
    // ========================================================================

    fn blockquote(&mut self) -> Option<SyntaxNode> {
        let first = self.lines[self.position].trimmed();
        let opens = first.text.starts_with('>');

        opens.then(|| {
            let mut stripped = Vec::new();
            let mut marks = Vec::new();
            let mut index = self.position;

            while let Some(line) = self.line(index) {
                let trimmed = line.trimmed();
                if line.indent() < 4 && trimmed.text.starts_with('>') {
                    marks.push(SyntaxNode::leaf(
                        SyntaxKind::QuoteMark,
                        Span::new(trimmed.offset, trimmed.offset + 1),
                    ));
                    let after = trimmed.from(1);
                    stripped.push(if after.text.starts_with(' ') {
                        after.from(1)
                    } else {
                        after
                    });
                } else if !line.is_blank()
                    && stripped
                        .last()
                        .is_some_and(|last: &Line<'_>| !last.is_blank())
                    && !interrupts_paragraph(line)
                {
                    stripped.push(trimmed);
                } else {
                    break;
                }
                index += 1;
            }
            self.position = index;
            let mut children = parse_blocks(&stripped);
            children.extend(marks);

            SyntaxNode::with_children(
                SyntaxKind::Blockquote,
                Span::new(first.offset, self.lines[index - 1].end()),
                children,
            )
        })
    }

    fn list(&mut self) -> Option<SyntaxNode> {
        let first_marker = list_marker(self.lines[self.position])?;
        let mut items = Vec::new();
        let mut loose_end = self.position;

        while let Some(marker) = self
            .line(self.position)
            .and_then(list_marker)
            .filter(|marker| marker.kind == first_marker.kind)
        {
            items.push(self.list_item(marker));
            loose_end = self.position;
            let mut next = self.position;
            while self.line(next).is_some_and(Line::is_blank) {
                next += 1;
            }
            let continues = self
                .line(next)
                .and_then(list_marker)
                .is_some_and(|following| following.kind == first_marker.kind);
            if continues {
                self.position = next;
            } else {
                break;
            }
        }
        self.position = loose_end;
        let kind = match first_marker.kind {
            ListKind::Bullet(_) => SyntaxKind::BulletList,
            ListKind::Ordered(_) => SyntaxKind::OrderedList,
        };
        let span = Span::new(items[0].span.start, items[items.len() - 1].span.end);

        Some(SyntaxNode::with_children(kind, span, items))
    }

    fn list_item(&mut self, marker: ListMarker) -> SyntaxNode {
        let line = self.lines[self.position];
        let mark = SyntaxNode::leaf(
            SyntaxKind::ListMark,
            Span::new(line.offset + marker.start, line.offset + marker.end),
        );
        let mut content = vec![line.from(marker.content_start)];
        let mut index = self.position + 1;

        while let Some(next) = self.line(index) {
            let previous_is_text = content.last().is_some_and(|last| !last.is_blank());
            if next.is_blank() {
                content.push(next);
            } else if next.indent() >= marker.content_column {
                content.push(next.dedented(marker.content_column));
            } else if previous_is_text && !interrupts_paragraph(next) && list_marker(next).is_none()
            {
                content.push(next.trimmed());
            } else {
                break;
            }
            index += 1;
        }
        while content.len() > 1 && content.last().is_some_and(|last| last.is_blank()) {
            content.pop();
            index -= 1;
        }
        self.position = index;
        let last = content[content.len() - 1];
        let mut children = vec![mark];
        children.extend(parse_blocks(&content));

        SyntaxNode::with_children(
            SyntaxKind::ListItem,
            Span::new(
                line.offset + marker.start,
                last.end().max(line.offset + marker.end),
            ),
            children,
        )
    }
}

// ============================================================================
// Line tests
// ============================================================================

/// The level of an ATX heading line, already trimmed: one to six `#`, then a
/// space or the end of the line.
fn heading_level(text: &str) -> Option<usize> {
    let level = text
        .chars()
        .take_while(|character| *character == '#')
        .count();
    let rest = &text[level..];
    let is_heading = (1..=6).contains(&level) && (rest.is_empty() || rest.starts_with([' ', '\t']));

    is_heading.then_some(level)
}

fn is_rule(text: &str) -> bool {
    let marks: Vec<char> = text
        .chars()
        .filter(|character| !matches!(character, ' ' | '\t'))
        .collect();
    let first = marks.first().copied();

    marks.len() >= 3
        && first.is_some_and(|first| matches!(first, '-' | '*' | '_'))
        && marks.iter().all(|character| Some(*character) == first)
}

/// The level of a setext underline: `=` for 1, `-` for 2.
fn setext_level(line: Line<'_>) -> Option<u8> {
    let text = line.text.trim();
    let level = match text.chars().next() {
        Some('=') if text.chars().all(|character| character == '=') => Some(1),
        Some('-') if text.chars().all(|character| character == '-') => Some(2),
        _ => None,
    };

    level.filter(|_| line.indent() < 4)
}

/// Whether `line` begins a block that may interrupt a paragraph.
fn interrupts_paragraph(line: Line<'_>) -> bool {
    let trimmed = line.trimmed().text;
    let starts_fence = trimmed.starts_with("```") || trimmed.starts_with("~~~");
    let starts_list = list_marker(line).is_some_and(|marker| {
        let has_content = !line.text[marker.end..].trim().is_empty();
        has_content
            && matches!(marker.kind, ListKind::Bullet(_) | ListKind::Ordered(_))
            && marker.number <= 1
    });

    line.indent() < 4
        && (starts_fence
            || trimmed.starts_with("$$")
            || opening(trimmed).is_some()
            || heading_level(trimmed).is_some()
            || is_rule(trimmed)
            || trimmed.starts_with('>')
            || starts_list
            || html_block_start(trimmed, false).is_some())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ListKind {
    Bullet(char),
    Ordered(char),
}

#[derive(Clone, Copy)]
struct ListMarker {
    kind: ListKind,
    number: u32,
    /// Where the marker starts and ends in the line's text.
    start: usize,
    end: usize,
    /// Where the item's content starts in the line's text, and the column
    /// its continuation lines are indented to.
    content_start: usize,
    content_column: usize,
}

fn list_marker(line: Line<'_>) -> Option<ListMarker> {
    let indent = line.text.len() - line.text.trim_start().len();
    let text = &line.text[indent..];
    let digits = text.chars().take_while(char::is_ascii_digit).count();
    let (kind, number, width) = match text.chars().next()? {
        bullet @ ('-' | '+' | '*') => (ListKind::Bullet(bullet), 0, 1),
        _ if (1..=9).contains(&digits) => {
            let delimiter = text[digits..]
                .chars()
                .next()
                .filter(|character| matches!(character, '.' | ')'))?;
            (
                ListKind::Ordered(delimiter),
                text[..digits].parse().unwrap_or(1),
                digits + 1,
            )
        }
        _ => None?,
    };
    let after = &text[width..];
    let spaces = after
        .chars()
        .take_while(|character| *character == ' ')
        .count();
    let is_marker = line.indent() < 4 && (after.is_empty() || after.starts_with([' ', '\t']));
    let padding = if after.trim().is_empty() || spaces > 4 {
        1
    } else {
        spaces
    };
    let end = indent + width;

    is_marker.then_some(ListMarker {
        kind,
        number,
        start: indent,
        end,
        content_start: (end + padding).min(line.text.len()),
        content_column: line.indent() + width + padding,
    })
}

/// How an HTML block ends.
enum HtmlEnding {
    BlankLine,
    Contains(&'static str),
}

/// How the HTML block opening `text` ends, if it opens one. A tag of any
/// name opens one only when it stands alone and is not interrupting a
/// paragraph.
fn html_block_start(text: &str, may_be_any_tag: bool) -> Option<HtmlEnding> {
    let rest = text.strip_prefix('<')?;
    let lower = rest.to_lowercase();
    let name: String = lower
        .trim_start_matches('/')
        .chars()
        .take_while(|character| character.is_ascii_alphanumeric() || *character == '-')
        .collect();
    let after_name = lower.trim_start_matches('/')[name.len()..].chars().next();
    let ends_name = after_name
        .is_none_or(|character| character.is_whitespace() || matches!(character, '>' | '/'));
    let ending = if lower.starts_with("!--") {
        Some(HtmlEnding::Contains("-->"))
    } else if let Some(raw) = HTML_RAW_TAGS
        .iter()
        .find(|tag| !lower.starts_with('/') && name == **tag)
    {
        let closing = match *raw {
            "script" => "</script>",
            "pre" => "</pre>",
            "style" => "</style>",
            _ => "</textarea>",
        };
        ends_name.then_some(HtmlEnding::Contains(closing))
    } else if ends_name
        && (HTML_BLOCK_TAGS.contains(&name.as_str())
            || (may_be_any_tag && !name.is_empty() && text.trim_end().ends_with('>')))
    {
        Some(HtmlEnding::BlankLine)
    } else {
        None
    };

    ending
}

fn contains_ignoring_case(text: &str, marker: &str) -> bool {
    text.to_lowercase().contains(marker)
}

/// A table's delimiter row: cells of dashes, with colons for alignment.
fn is_delimiter_row(line: Line<'_>) -> bool {
    let cells = split_cells(line);
    let is_row = line.indent() < 4
        && !cells.is_empty()
        && line.text.contains(['|', ':', '-'])
        && cells.iter().all(|(_, cell)| {
            let inner = cell.trim_start_matches(':').trim_end_matches(':');
            !inner.is_empty() && inner.chars().all(|character| character == '-')
        });

    is_row && (line.text.contains('|') || cells.len() > 1)
}

/// A table's header cells, when `line` has as many cells as the delimiter row.
fn table_header_cells(line: Line<'_>, delimiter: Option<Line<'_>>) -> Option<Vec<SyntaxNode>> {
    let delimiter_cells = delimiter.map(|delimiter| split_cells(delimiter).len())?;
    let cells = table_cells(line);
    let is_header = line.indent() < 4 && line.text.contains('|') && cells.len() == delimiter_cells;

    is_header.then_some(cells)
}

fn table_cells(line: Line<'_>) -> Vec<SyntaxNode> {
    let cells = split_cells(line)
        .into_iter()
        .map(|(offset, text)| {
            let cell = Line { text, offset };
            SyntaxNode::with_children(
                SyntaxKind::TableCell,
                Span::new(offset, offset + text.len()),
                parse_inlines(&Segments::new(&[cell])),
            )
        })
        .collect();

    cells
}

/// The cells of a table row, each trimmed, with its offset in the note: the
/// text between unescaped pipes, without the row's outer pipes.
fn split_cells(line: Line<'_>) -> Vec<(usize, &str)> {
    let trimmed = line.trimmed();
    let text = trimmed.text.trim_end();
    let mut cuts = vec![0];
    let mut is_escaped = false;

    for (position, character) in text.char_indices() {
        if character == '|' && !is_escaped {
            cuts.push(position);
        }
        is_escaped = character == '\\' && !is_escaped;
    }
    cuts.push(text.len());

    let mut cells: Vec<(usize, &str)> = cuts
        .windows(2)
        .map(|pair| {
            let start = if pair[0] == 0 && !text.starts_with('|') {
                0
            } else {
                pair[0] + 1
            };
            let raw = &text[start.min(pair[1])..pair[1]];
            let leading = raw.len() - raw.trim_start().len();
            (trimmed.offset + start + leading, raw.trim())
        })
        .collect();

    if text.starts_with('|') {
        cells.remove(0);
    }
    if text.ends_with('|') && text.len() > 1 {
        cells.pop();
    }

    cells
}

/// Where the `$$` delimiters of a line fall, alternating close and open from
/// `start`: between a close and the next open only spaces may come, which is
/// what lets `$$a$$ $$b$$` and a `$$$$` line hold several equations.
struct DelimiterScan {
    delimiters: Vec<usize>,
    inside: bool,
    trailing_at: Option<usize>,
}

fn scan_delimiters(text: &str, start: usize, inside_at_start: bool) -> DelimiterScan {
    let mut delimiters = Vec::new();
    let mut inside = inside_at_start;
    let mut position = start;
    let mut trailing_at = None;
    let mut scanning = true;

    while scanning {
        if inside {
            match text[position..].find("$$") {
                Some(offset) => {
                    delimiters.push(position + offset);
                    inside = false;
                    position += offset + 2;
                }
                None => scanning = false,
            }
        } else {
            let rest = &text[position..];
            let gap = rest.len() - rest.trim_start().len();
            if rest.trim().is_empty() {
                scanning = false;
            } else if rest[gap..].starts_with("$$") {
                delimiters.push(position + gap);
                inside = true;
                position += gap + 2;
            } else {
                trailing_at = Some(position + gap);
                scanning = false;
            }
        }
    }

    DelimiterScan {
        delimiters,
        inside,
        trailing_at,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str) -> Vec<SyntaxKind> {
        parse_blocks(&Line::split(text))
            .into_iter()
            .map(|node| node.kind)
            .collect()
    }

    #[test]
    fn headings_paragraphs_and_rules() {
        assert_eq!(
            kinds("# Title\n\nText\nmore text.\n\n---\n"),
            [
                SyntaxKind::AtxHeading(1),
                SyntaxKind::Paragraph,
                SyntaxKind::Rule
            ]
        );
        assert_eq!(kinds("Title\n====="), [SyntaxKind::SetextHeading(1)]);
        assert_eq!(kinds("#hashtag"), [SyntaxKind::Paragraph]);
    }

    #[test]
    fn display_math_interrupts_a_paragraph() {
        assert_eq!(
            kinds("Text\n$$\na\n$$\nmore"),
            [
                SyntaxKind::Paragraph,
                SyntaxKind::BlockMath,
                SyntaxKind::Paragraph
            ]
        );
        assert_eq!(kinds("$$a$$ is inline"), [SyntaxKind::Paragraph]);
        assert_eq!(kinds("$$\na"), [SyntaxKind::UnclosedBlockMath]);
    }

    #[test]
    fn several_equations_in_one_block() {
        let nodes = parse_blocks(&Line::split("$$a$$ $$b$$"));
        assert_eq!(nodes[0].children_of(SyntaxKind::MathMark).count(), 4);
        let nodes = parse_blocks(&Line::split("$$\na\n$$$$\nb\n$$"));
        assert_eq!(nodes[0].children_of(SyntaxKind::MathMark).count(), 4);
    }

    #[test]
    fn quotes_and_lists_hold_blocks() {
        assert_eq!(kinds("> quoted\n> lines"), [SyntaxKind::Blockquote]);
        let list = &parse_blocks(&Line::split("- one\n- two\n\n  more of two\n- three"))[0];
        assert_eq!(list.kind, SyntaxKind::BulletList);
        assert_eq!(list.children.len(), 3);
        assert_eq!(
            list.children[1].children_of(SyntaxKind::Paragraph).count(),
            2
        );
        assert_eq!(kinds("1. one\n2. two"), [SyntaxKind::OrderedList]);
    }

    #[test]
    fn a_nested_list_sits_inside_its_item() {
        let list = &parse_blocks(&Line::split("- one\n  - inner\n- two"))[0];
        assert_eq!(list.children.len(), 2);
        assert!(list.children[0].child(SyntaxKind::BulletList).is_some());
    }

    #[test]
    fn tables_with_math_in_their_cells() {
        let table = &parse_blocks(&Line::split("| a | b |\n| --- | :-: |\n| $x$ | y \\| z |"))[0];
        assert_eq!(table.kind, SyntaxKind::Table);
        let row = table.child(SyntaxKind::TableRow).unwrap();
        assert_eq!(row.children.len(), 2);
        assert_eq!(row.children[0].children[0].kind, SyntaxKind::InlineMath);
    }

    #[test]
    fn code_fences_hide_what_is_inside_them() {
        assert_eq!(kinds("```\n$$\na\n$$\n```"), [SyntaxKind::FencedCode]);
    }

    #[test]
    fn html_blocks_and_footnote_definitions() {
        assert_eq!(
            kinds("<figure>\n<img src=\"a.png\">\n</figure>"),
            [SyntaxKind::HtmlBlock]
        );
        assert_eq!(kinds("[^1]: The note."), [SyntaxKind::FootnoteDefinition]);
    }

    #[test]
    fn a_line_too_short_for_display_delimiters_is_a_paragraph() {
        assert_eq!(kinds("w"), [SyntaxKind::Paragraph]);
        assert_eq!(kinds("φ"), [SyntaxKind::Paragraph]);
        assert_eq!(kinds("$"), [SyntaxKind::Paragraph]);
    }
}
