//! The syntax tree: every construct of a note as a node with its span in the
//! source and its children, marks included. Text is what lies between a
//! node's children, so the tree loses nothing and never copies the source.

use std::ops::Range;

/// The line of `source` that `offset` falls on, counted from 1: how every reader of a note,
/// the editor, its problems, and the checks, numbers its lines.
#[must_use]
pub fn line_of(source: &str, offset: usize) -> usize {
    let before = source.get(..offset.min(source.len())).unwrap_or(source);

    1 + before.matches('\n').count()
}

/// A range of bytes in a note's source.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Span {
    /// The first byte.
    pub start: usize,
    /// The byte after the last.
    pub end: usize,
}

impl Span {
    /// The span from `start` to `end`.
    #[must_use]
    pub fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    /// The span as a range, for slicing the source.
    #[must_use]
    pub fn range(self) -> Range<usize> {
        self.start..self.end
    }

    /// Whether the span holds no bytes.
    #[must_use]
    pub fn is_empty(self) -> bool {
        self.start >= self.end
    }
}

/// What a node is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyntaxKind {
    // Blocks
    /// The whole note.
    Document,
    /// A paragraph.
    Paragraph,
    /// A heading written with `#` marks, at its level.
    AtxHeading(u8),
    /// A heading underlined with `=` (level 1) or `-` (level 2).
    SetextHeading(u8),
    /// A `$$` block, holding its math marks and any attached settings.
    BlockMath,
    /// A `$$` block that never closes.
    UnclosedBlockMath,
    /// A `:::` block directive.
    Directive,
    /// A `:::` block directive that never closes.
    UnclosedDirective,
    /// A `::` one-line instruction.
    DirectiveLine,
    /// A directive's opening line.
    DirectiveHeader,
    /// The lines between a directive's opening and closing lines.
    DirectiveBody,
    /// A blockquote.
    Blockquote,
    /// A list of `-`, `*`, or `+` items.
    BulletList,
    /// A list of numbered items.
    OrderedList,
    /// One item of a list.
    ListItem,
    /// A fenced code block.
    FencedCode,
    /// The language named after a code fence.
    CodeInfo,
    /// The text of a fenced code block.
    CodeText,
    /// A code block written by indenting it four spaces.
    IndentedCode,
    /// A table.
    Table,
    /// A table's header row.
    TableHeader,
    /// A table's body row.
    TableRow,
    /// A cell of a table row.
    TableCell,
    /// A footnote definition, `[^label]: text`.
    FootnoteDefinition,
    /// A thematic break.
    Rule,
    /// A block of raw HTML.
    HtmlBlock,

    // Inlines
    /// `*text*` or `_text_`.
    Emphasis,
    /// `**text**` or `__text__`.
    Strong,
    /// `~~text~~`.
    Strikethrough,
    /// `` `code` ``.
    InlineCode,
    /// `$…$`, or `$$…$$` within a line of text.
    InlineMath,
    /// `[text](url)`.
    Link,
    /// `![alt](url)`.
    Image,
    /// `<https://…>`.
    Autolink,
    /// The address of a link or an image.
    Url,
    /// `[@key]` or `[@a; @eq:b]`: citations and references.
    Citation,
    /// `[^label]`.
    FootnoteReference,
    /// `[[Note]]` or `[[Note|shown]]`.
    WikiLink,
    /// `![[image.svg]]`.
    Embed,
    /// `\*`: an escaped character.
    Escape,
    /// A line break kept in the text.
    HardBreak,
    /// An inline HTML tag.
    HtmlTag,

    // Marks
    /// `#` marks of a heading, or its underline.
    HeadingMark,
    /// A `$` or `$$` delimiter.
    MathMark,
    /// `{…}` settings.
    Settings,
    /// A directive's closing `:::`.
    DirectiveMark,
    /// A `>` marker.
    QuoteMark,
    /// A list item's bullet or number.
    ListMark,
    /// A code fence or a code span's backticks.
    CodeMark,
    /// `*`, `_`, `**`, or `__` around emphasis.
    EmphasisMark,
    /// `~~` around struck text.
    StrikethroughMark,
    /// The brackets and parentheses of a link or an image.
    LinkMark,
    /// The brackets of a citation, footnote reference, wikilink, embed, or
    /// footnote definition.
    ReferenceMark,
    /// The `|` and dashes that delimit a table.
    TableDelimiter,
}

impl SyntaxKind {
    /// Whether the node is a mark: syntax that carries no content of its own.
    #[must_use]
    pub fn is_mark(self) -> bool {
        matches!(
            self,
            Self::HeadingMark
                | Self::MathMark
                | Self::Settings
                | Self::DirectiveMark
                | Self::QuoteMark
                | Self::ListMark
                | Self::CodeMark
                | Self::EmphasisMark
                | Self::StrikethroughMark
                | Self::LinkMark
                | Self::ReferenceMark
                | Self::TableDelimiter
                | Self::Url
                | Self::CodeInfo
        )
    }
}

/// A node of the syntax tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyntaxNode {
    /// What the node is.
    pub kind: SyntaxKind,
    /// Where it is in the source.
    pub span: Span,
    /// Its children, in source order.
    pub children: Vec<SyntaxNode>,
}

impl SyntaxNode {
    /// A node with no children.
    #[must_use]
    pub fn leaf(kind: SyntaxKind, span: Span) -> Self {
        Self {
            kind,
            span,
            children: Vec::new(),
        }
    }

    /// A node with `children`, which are sorted into source order.
    #[must_use]
    pub fn with_children(kind: SyntaxKind, span: Span, mut children: Vec<SyntaxNode>) -> Self {
        children.sort_by_key(|child| child.span.start);

        Self {
            kind,
            span,
            children,
        }
    }

    /// The first child of `kind`.
    #[must_use]
    pub fn child(&self, kind: SyntaxKind) -> Option<&SyntaxNode> {
        self.children.iter().find(|child| child.kind == kind)
    }

    /// The children of `kind`.
    pub fn children_of(&self, kind: SyntaxKind) -> impl Iterator<Item = &SyntaxNode> {
        self.children.iter().filter(move |child| child.kind == kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_counted_from_one_and_an_offset_past_the_end_falls_on_the_last() {
        let source = "one\ntwo\n\nfour";
        assert_eq!(line_of(source, 0), 1);
        assert_eq!(line_of(source, 3), 1, "the line break ends its line");
        assert_eq!(line_of(source, 4), 2);
        assert_eq!(line_of(source, source.find("four").expect("there")), 4);
        assert_eq!(line_of(source, 1000), 4);
    }
}
