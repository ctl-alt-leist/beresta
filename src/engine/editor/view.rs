//! The editor's layout: the note set block by block as the live preview
//! decides, rendered or as source, at the printed text width, in the
//! profile's typography. Every glyph keeps the source position it came
//! from, so the view can say where the cursor is drawn, which text a click
//! lands on, and what a selection covers.
//!
//! The layout is a column with its top-left corner at the origin, in
//! points; the window places and scales it. Each line of the column has
//! *stops*: the places a cursor can stand on it, each an x and a source
//! position, which every query reads.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::ops::Range;

use crate::document::format::syntax::{Span, SyntaxKind, SyntaxNode};
use crate::document::layout::flow::{Flow, MathFonts, line_box, line_items, set_math};
use crate::document::layout::fonts::{FontBook, Quick};
use crate::document::layout::kept::Kept;
use crate::document::layout::pages::Item;
use crate::document::layout::style::{Align, FontChoice, RuleStyle, Style, SyntaxColors};
use crate::document::layout::text::{Piece, SetLine, Setter, TextLook};
use crate::document::layout::units::Color;
use crate::document::model::Document;
use crate::document::model::document::number_footnotes;
use crate::document::model::read_parsed_note;
use crate::editor::Editor;
use crate::editor::highlight::{Language, Token};
use crate::editor::preview::{Look, Preview};
use crate::editor::text;
use crate::project::Project;

/// The color of revealed markup and source.
pub const SOURCE: Color = Color {
    red: 0x7a,
    green: 0x80,
    blue: 0x8c,
};

/// A place on a line where the cursor can stand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stop {
    /// How far across, in points.
    pub x: f32,
    /// The source position a cursor there is at.
    pub offset: usize,
}

/// A line of the column.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ViewLine {
    /// Where its top is.
    pub top: f32,
    /// How tall it is.
    pub height: f32,
    /// Where a cursor can stand on it, left to right.
    pub stops: Vec<Stop>,
    /// Whether it is a block drawn whole, as a figure or a display is, which
    /// a click enters at its start.
    pub is_block: bool,
    /// The constructs drawn in place of their source on it, a citation, a
    /// footnote mark, inline math, which a click anywhere on enters at
    /// their start, as it does a block.
    pub constructs: Vec<Construct>,
    /// Where a cursor on it stands, from its top, and how tall: the height
    /// of its letters, not of the whole line with its spacing and whatever
    /// tall math it holds.
    pub caret: (f32, f32),
}

impl ViewLine {
    /// The line moved `down`, the source positions on it by `along`.
    fn moved(&self, down: f32, along: isize) -> Self {
        let at = |offset: usize| offset.saturating_add_signed(along);
        Self {
            top: self.top + down,
            stops: self
                .stops
                .iter()
                .map(|stop| Stop {
                    offset: at(stop.offset),
                    ..*stop
                })
                .collect(),
            constructs: self
                .constructs
                .iter()
                .map(|construct| Construct {
                    offset: at(construct.offset),
                    ..*construct
                })
                .collect(),
            ..*self
        }
    }
}

/// A construct drawn in place of its source, across a line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Construct {
    /// Where it begins across.
    pub left: f32,
    /// Where it ends across.
    pub right: f32,
    /// Where its source begins.
    pub offset: usize,
}

/// Where the cursor is drawn: a vertical bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caret {
    /// How far across.
    pub x: f32,
    /// Where its top is.
    pub top: f32,
    /// How tall it is.
    pub height: f32,
}

/// The color of a piece of code of kind `token`, `plain` for one without
/// a color of its own.
fn token_color(token: Token, plain: Color, syntax: &SyntaxColors) -> Color {
    match token {
        Token::Plain => plain,
        Token::Keyword => syntax.keyword,
        Token::String => syntax.string,
        Token::Number => syntax.number,
        Token::Comment => syntax.comment,
        Token::Function => syntax.function,
        Token::Type => syntax.type_name,
        Token::Operator => syntax.operator,
    }
}

/// How tall a cursor is where no text sizes it, in ems of the body text:
/// about a serif's ascent and descent together.
const CARET_EMS: f32 = 1.1;

/// The gap between a reference's label and its text, in ems: LaTeX's
/// `\labelsep`.
const LABEL_GAP: f32 = 0.5;

/// The laid-out note.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NoteView {
    /// What is drawn.
    pub items: Vec<Item>,
    /// The lines, top to bottom.
    pub lines: Vec<ViewLine>,
    /// The column's width.
    pub width: f32,
    /// The column's height.
    pub height: f32,
}

impl NoteView {
    /// The figure or equation written at `start` in note `n` of
    /// `document`, set `width` wide as it prints, its number and caption
    /// with it; none when no block begins there.
    #[must_use]
    pub fn printed(
        style: &Style,
        book: &mut FontBook,
        kept: &mut Kept,
        project: &Project,
        document: &Document,
        (n, start): (usize, usize),
        width: f32,
    ) -> Option<NoteView> {
        let entry = document.notes.get(n)?;
        let block = entry
            .note
            .each_block()
            .into_iter()
            .find(|block| block.span.start == start)?;
        let path = project.root.join(&entry.place.relative);
        let directory = path.parent().unwrap_or(&project.root);
        let mut flow = Flow::new(style, book, kept, project, document);
        let (items, height) = flow.block_alone(block, entry, directory, width);

        Some(NoteView {
            items,
            lines: Vec::new(),
            width,
            height,
        })
    }

    /// Lines of code laid out `width` wide in the source look, each piece
    /// in the color `[editor.syntax]` gives its kind, a long line wrapping
    /// at its spaces. Nothing in it is a place for a cursor.
    #[must_use]
    pub fn code(
        lines: &[Vec<(&str, Token)>],
        style: &Style,
        book: &mut FontBook,
        kept: &mut Kept,
        width: f32,
    ) -> NoteView {
        let fonts = MathFonts::of(style, book);
        let empty = Editor::new("");
        let mut builder = Builder {
            text: "",
            preview: empty.preview(),
            style,
            setter: Setter {
                book,
                kept,
                hyphenates: false,
            },
            fonts,
            width,
            y: 0.0,
            items: Vec::new(),
            lines: Vec::new(),
            in_quote: false,
            setting: None,
            footnotes: BTreeMap::new(),
            first_indent: 0.0,
            hangs: false,
            hang: 0.0,
            kept: &mut KeptBlocks::default(),
            asked: RefCell::new(Vec::new()),
        };
        let look = builder.source_look(style.code.block_size);
        let syntax = &style.syntax;
        for line in lines {
            let mut pieces = Pieces::default();
            for (piece, token) in line {
                let color = token_color(*token, look.color, syntax);
                let colored = TextLook {
                    color,
                    ..look.clone()
                };
                // Spaces between words are where a long line may wrap.
                let mut words = piece.split(' ').peekable();
                while let Some(word) = words.next() {
                    pieces.text(word, &colored, Origin::Verbatim(0));
                    if words.peek().is_some() {
                        pieces.space();
                    }
                }
            }
            if pieces.list.is_empty() {
                let height = look.size * style.code.block_line_height;
                builder.empty_line(0.0, height, 0);
            } else {
                builder.set(
                    &pieces,
                    0.0,
                    width,
                    Align::Left,
                    style.code.block_line_height,
                    Vec::new(),
                );
            }
        }

        NoteView {
            items: builder.items,
            lines: Vec::new(),
            width,
            height: builder.y,
        }
    }

    /// The line, by its place in the column, and the stop a cursor at
    /// `offset` stands at: the stop at that position, or else the nearest
    /// before it, or the first; at a line's wrap, the earlier line.
    fn locate(&self, offset: usize) -> Option<(usize, Stop)> {
        let all = || {
            self.lines
                .iter()
                .enumerate()
                .flat_map(|(n, line)| line.stops.iter().map(move |stop| (n, *stop)))
        };

        all()
            .find(|(_, stop)| stop.offset == offset)
            .or_else(|| {
                all()
                    .filter(|(_, stop)| stop.offset <= offset)
                    .max_by_key(|(_, stop)| stop.offset)
            })
            .or_else(|| all().min_by_key(|(_, stop)| stop.offset))
    }

    /// Where a cursor at `offset` goes on the next line down, or up when
    /// not `forward`, standing as near as it can to `x`; none on the last
    /// line or the first.
    #[must_use]
    pub fn vertical(&self, offset: usize, forward: bool, x: f32) -> Option<usize> {
        let nearest = |line: &ViewLine| {
            line.stops
                .iter()
                .min_by(|a, b| (a.x - x).abs().total_cmp(&(b.x - x).abs()))
                .map(|stop| stop.offset)
        };

        self.locate(offset).and_then(|(n, _)| {
            if forward {
                self.lines.iter().skip(n + 1).find_map(nearest)
            } else {
                self.lines.iter().take(n).rev().find_map(nearest)
            }
        })
    }

    /// Where a cursor at `offset` is drawn.
    #[must_use]
    pub fn caret(&self, offset: usize) -> Option<Caret> {
        self.locate(offset).map(|(n, stop)| Caret {
            x: stop.x,
            top: self.lines[n].top + self.lines[n].caret.0,
            height: self.lines[n].caret.1,
        })
    }

    /// The source position a click at `x`, `y` lands on: on the line at
    /// that height, or the nearest line, the start of a block or of a
    /// construct drawn in place of its source if the click is on one, and
    /// otherwise the nearest stop.
    #[must_use]
    pub fn hit(&self, x: f32, y: f32) -> usize {
        let distance = |line: &ViewLine| {
            if y < line.top {
                line.top - y
            } else {
                (y - (line.top + line.height)).max(0.0)
            }
        };
        let line = self
            .lines
            .iter()
            .filter(|line| !line.stops.is_empty())
            .min_by(|a, b| distance(a).total_cmp(&distance(b)));

        line.and_then(|line| {
            let construct = line
                .constructs
                .iter()
                .find(|construct| construct.left <= x && x < construct.right);
            if line.is_block {
                line.stops.first().map(|stop| stop.offset)
            } else if let Some(construct) = construct {
                Some(construct.offset)
            } else {
                line.stops
                    .iter()
                    .min_by(|a, b| (a.x - x).abs().total_cmp(&(b.x - x).abs()))
                    .map(|stop| stop.offset)
            }
        })
        .unwrap_or(0)
    }

    /// The source position of what is drawn at `(x, y)`: the start of a
    /// construct drawn there, or the stop at or left of the point, which
    /// begins the character it is over; none between lines or left of one.
    #[must_use]
    pub fn under(&self, x: f32, y: f32) -> Option<usize> {
        let line = self
            .lines
            .iter()
            .find(|line| !line.is_block && line.top <= y && y < line.top + line.height)?;
        let construct = line
            .constructs
            .iter()
            .find(|construct| construct.left <= x && x < construct.right);
        // Beside the line no stop is left of the point, or the last is its
        // end, which no mark holds.
        let character = line
            .stops
            .iter()
            .filter(|stop| stop.x <= x)
            .max_by(|a, b| a.x.total_cmp(&b.x))
            .map(|stop| stop.offset);

        construct.map(|construct| construct.offset).or(character)
    }

    /// The rectangles that show a selection from `from` to `to`: on each
    /// line, from its first stop in the range to its last, as `(x, top,
    /// width, height)`.
    #[must_use]
    pub fn selection(&self, from: usize, to: usize) -> Vec<(f32, f32, f32, f32)> {
        selection_on(&self.lines, from, to)
    }

    /// The parts of [`NoteView::selection`] on the lines that reach between
    /// the heights `shown`, as a window shows them.
    #[must_use]
    pub fn selection_within(
        &self,
        from: usize,
        to: usize,
        shown: &Range<f32>,
    ) -> Vec<(f32, f32, f32, f32)> {
        // The lines run down the column in order, so those in view are found
        // by halving.
        let first = self
            .lines
            .partition_point(|line| line.top + line.height < shown.start);
        let count = self.lines[first..].partition_point(|line| line.top <= shown.end);

        selection_on(&self.lines[first..first + count], from, to)
    }
}

/// The rectangle, left, top, width, and height, that a selection from
/// `from` to `to` covers on each of `lines` it reaches.
fn selection_on(lines: &[ViewLine], from: usize, to: usize) -> Vec<(f32, f32, f32, f32)> {
    lines
        .iter()
        .filter_map(|line| {
            let (left, right, count) = line
                .stops
                .iter()
                .filter(|stop| stop.offset >= from && stop.offset <= to)
                .fold(
                    (f32::INFINITY, f32::NEG_INFINITY, 0),
                    |(left, right, count), stop| (left.min(stop.x), right.max(stop.x), count + 1),
                );
            (right > left || count > 1).then_some((left, line.top, right - left, line.height))
        })
        .collect()
}

/// Where each text piece's glyphs come from in the source.
#[derive(Clone, Copy)]
enum Origin {
    /// The piece is the source from this position on, byte for byte.
    Verbatim(usize),
    /// The piece stands for this span as a whole, as a bullet for its mark.
    Atom(Span),
    /// The piece stands for no source, as a heading's number does, and is
    /// stepped over: its one stop is after it, at this position.
    Drawn(usize),
}

/// Pieces of a paragraph with where each came from: an origin for each
/// text piece and a span for each piece of math, in order.
#[derive(Default)]
struct Pieces {
    list: Vec<Piece>,
    texts: Vec<(String, Origin)>,
    maths: Vec<Span>,
    /// The spaces after the last thing drawn, in their look, which the page
    /// does not set but a cursor typing on steps through.
    trailing: Option<(Range<usize>, TextLook)>,
}

impl Pieces {
    fn text(&mut self, text: &str, look: &TextLook, origin: Origin) {
        if !text.is_empty() {
            self.list.push(Piece::Text(text.to_owned(), look.clone()));
            self.texts.push((text.to_owned(), origin));
            self.trailing = None;
        }
    }

    /// A piece that is no text, math or a break.
    fn other(&mut self, piece: Piece) {
        self.list.push(piece);
        self.trailing = None;
    }

    /// A space written from `at`, `width` bytes, after what is drawn.
    fn written_space(&mut self, at: usize, width: usize, look: &TextLook) {
        self.space();
        match &mut self.trailing {
            Some((range, _)) if range.end == at => range.end += width,
            _ => self.trailing = Some((at..at + width, look.clone())),
        }
    }

    fn space(&mut self) {
        let after_space = matches!(self.list.last(), None | Some(Piece::Space | Piece::Break));
        if !after_space {
            self.list.push(Piece::Space);
        }
    }
}

/// How far through a paragraph's pieces its set lines have reached: the
/// text piece, the bytes of it already placed, and the math piece.
#[derive(Default)]
struct Reached {
    text: usize,
    consumed: usize,
    math: usize,
}

/// What a note is set among, so its figures, tables, code, and equations
/// are drawn as the document prints them, numbered: its project, the
/// project read as one document, and the note's place in that document.
/// The document's copy of the note must hold the text being edited.
pub struct Setting<'a> {
    /// The project.
    pub project: &'a Project,
    /// The project read as one document.
    pub document: &'a Document,
    /// The note's place among the document's notes.
    pub index: usize,
}

/// The width the editor sets a note in: the page's text width, so lines
/// break where they will on a page of one column. A page of several is
/// edited as one column that wide, unless `[editor] printed_columns` asks
/// for the column the page prints.
#[must_use]
pub fn measure(style: &Style) -> f32 {
    let page = &style.page;
    let [_, _, left, right] = page.margins;
    let body = page.size.0 - left - right;
    let columns = if style.printed_columns {
        page.columns
    } else {
        1
    };
    #[allow(clippy::cast_precision_loss, reason = "a page has few columns")]
    let count = columns.max(1) as f32;

    (body - (count - 1.0) * page.column_gap) / count
}

/// A question a block's layout asked of the document it is set among, its
/// offsets measured from the block's start once the layout is kept.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Query {
    /// The number of the heading starting here.
    Heading(usize),
    /// What the citation from here to there prints.
    Citation(usize, usize),
    /// The number the footnote of this label prints.
    Footnote(String),
    /// What the document numbers in a block it prints whole, from here to
    /// there, and where the note stands for its images.
    Printed(usize, usize),
}

impl Query {
    /// The query with its offsets moved by `amount`.
    fn moved(&self, amount: isize) -> Self {
        let at = |offset: usize| offset.saturating_add_signed(amount);
        match self {
            Self::Heading(start) => Self::Heading(at(*start)),
            Self::Citation(from, to) => Self::Citation(at(*from), at(*to)),
            Self::Footnote(label) => Self::Footnote(label.clone()),
            Self::Printed(from, to) => Self::Printed(at(*from), at(*to)),
        }
    }
}

/// A block as it was laid out, its top at zero and its source positions
/// counted from its start, with what it asked of the document.
struct KeptBlock {
    items: Vec<Item>,
    lines: Vec<ViewLine>,
    height: f32,
    asked: Vec<(Query, Option<String>)>,
    /// The layout it was last used in.
    used: u64,
}

/// The blocks of a note as they were laid out, so a keystroke sets again
/// only the block it changed and moves the rest into place. A block is
/// kept under its source, how the preview shows it, and its indent, and is
/// used again only while the document answers what it asked as before.
#[derive(Default)]
pub struct KeptBlocks {
    /// The style, width, and setting the blocks were laid out in; a change
    /// to any lets them all go.
    laid_out_in: Option<(Style, u32, bool)>,
    blocks: HashMap<String, KeptBlock, Quick>,
    layouts: u64,
}

impl KeptBlocks {
    /// Lets every kept block go, as when a file the note shows changes.
    pub fn clear(&mut self) {
        self.blocks.clear();
    }
}

struct Builder<'a> {
    text: &'a str,
    preview: Preview,
    style: &'a Style,
    setter: Setter<'a>,
    fonts: MathFonts,
    width: f32,
    y: f32,
    items: Vec<Item>,
    lines: Vec<ViewLine>,
    in_quote: bool,
    setting: Option<&'a Setting<'a>>,
    /// The number each footnote prints with, by its label.
    footnotes: BTreeMap<String, usize>,
    /// How far the next line set is indented, the first line of a paragraph
    /// that follows a paragraph, as the page indents it.
    first_indent: f32,
    /// Whether a paragraph that opens with a bold label is set as an entry
    /// of a list of references: the label in a column of its own, the text
    /// beside it, its lines all beginning where the first's text begins.
    hangs: bool,
    /// How far an entry's text stands from the column's left, past the
    /// widest label and a gap.
    hang: f32,
    /// Blocks laid out before.
    kept: &'a mut KeptBlocks,
    /// What the block being set has asked of the document.
    asked: RefCell<Vec<(Query, Option<String>)>>,
}

impl Builder<'_> {
    /// What the document answers `query`, offsets as in the note.
    fn answer(&self, query: &Query) -> Option<String> {
        let entry = self
            .setting
            .and_then(|setting| setting.document.notes.get(setting.index));
        match query {
            Query::Heading(start) => entry
                .and_then(|entry| entry.numbers.headings.get(start))
                .map(|number| number.trim_end().to_owned()),
            Query::Citation(from, to) => self.setting.and_then(|setting| {
                setting
                    .document
                    .citation_at(setting.index, *from)
                    .filter(|_| from < to)
                    .map(|keys| setting.document.citation_text(&keys))
            }),
            Query::Footnote(label) => self.footnotes.get(label).map(ToString::to_string),
            Query::Printed(from, to) => entry.map(|entry| {
                let mut said = format!("{}|", entry.place.relative.display());
                for (at, label) in entry.numbers.equations.range(from..to) {
                    let _ = write!(said, "e{}:{label}|", at - from);
                }
                for (at, label) in entry.numbers.figures.range(from..to) {
                    let _ = write!(said, "f{}:{label:?}|", at - from);
                }
                let _ = write!(said, "{:?}", entry.numbers.references);
                said
            }),
        }
    }

    /// What the document answers `query`, kept with the block being set.
    fn ask(&self, query: Query) -> Option<String> {
        let answer = self.answer(&query);
        self.asked.borrow_mut().push((query, answer.clone()));

        answer
    }

    fn body_look(&self) -> TextLook {
        TextLook {
            font: self.style.text.font.clone(),
            size: self.style.text.size,
            color: self.style.text.color,
            rise: 0.0,
            link: None,
        }
    }

    /// The look of revealed source standing in for text `size` big: the
    /// code font, scaled to sit with the text.
    fn source_look(&self, size: f32) -> TextLook {
        TextLook {
            font: self.style.code.font.clone(),
            size: size * self.style.source_scale,
            color: SOURCE,
            rise: 0.0,
            link: None,
        }
    }

    fn marks_look(look: &TextLook) -> TextLook {
        TextLook {
            color: SOURCE,
            ..look.clone()
        }
    }

    fn with_font(look: &TextLook, font: FontChoice) -> TextLook {
        TextLook {
            font,
            ..look.clone()
        }
    }

    // ========================================================================
    // Pieces
    // ========================================================================

    /// The visible source from `from` to `to` as words and spaces: hidden
    /// markup is left out, and a line break with the indentation after it,
    /// and in a quote its `>` marks, becomes one space.
    fn source_text(&self, from: usize, to: usize, look: &TextLook, out: &mut Pieces) {
        let mut position = from;
        let mut line_start = false;
        while position < to {
            let character = self.text[position..].chars().next().unwrap_or(' ');
            let width = character.len_utf8();
            let hidden = self.preview.hidden_at(position);
            if let Some(range) = hidden {
                position = range.end.min(to).max(position + width);
            } else if character == '\n' {
                out.space();
                line_start = true;
                position += width;
            } else if character.is_whitespace() || (line_start && self.in_quote && character == '>')
            {
                if !line_start {
                    out.written_space(position, width, look);
                }
                position += width;
            } else {
                let end = self.text[position..to]
                    .char_indices()
                    .find(|(at, c)| {
                        let at = position + at;
                        c.is_whitespace() || self.preview.hidden_at(at).is_some()
                    })
                    .map_or(to, |(at, _)| position + at)
                    // Each step takes at least the character it stands on.
                    .max(position + width);
                out.text(&self.text[position..end], look, Origin::Verbatim(position));
                line_start = false;
                position = end;
            }
        }
    }

    /// What the citation at `span` prints, when the note is set among its
    /// document.
    fn citation(&self, span: Span) -> Option<String> {
        self.ask(Query::Citation(span.start, span.end))
    }

    /// The number a footnote's mark or definition prints, raised and small
    /// beside text in `look`, as the pages print it; a label no reference
    /// cites prints as itself.
    fn footnote_mark(&self, node: &SyntaxNode, look: &TextLook) -> (String, TextLook) {
        let label = footnote_label(text::slice(self.text, node.span.start, node.span.end));
        let number = self
            .ask(Query::Footnote(label.to_owned()))
            .unwrap_or_else(|| label.to_owned());
        let mark = TextLook {
            size: 0.7 * look.size,
            rise: 0.35 * look.size,
            color: self.style.text.accent,
            ..look.clone()
        };

        (number, mark)
    }

    /// The pieces of an inline container: the source between its children,
    /// and each child as what it is.
    fn inline(&mut self, node: &SyntaxNode, look: &TextLook, out: &mut Pieces) {
        self.inline_between(node, node.span.start, node.span.end, look, out);
    }

    /// The part of `node` from `from` to `to`, its children that lie within.
    fn inline_between(
        &mut self,
        node: &SyntaxNode,
        from: usize,
        to: usize,
        look: &TextLook,
        out: &mut Pieces,
    ) {
        let mut position = from;
        for child in node
            .children
            .iter()
            .filter(|child| child.span.start >= from && child.span.end <= to)
        {
            self.source_text(position, child.span.start, look, out);
            self.inline_node(child, look, out);
            position = child.span.end.max(position);
        }
        self.source_text(position, to, look, out);
    }

    /// The number the document prints a heading with, if its level is
    /// numbered, from the note's place in the document.
    fn heading_number(&self, start: usize) -> Option<String> {
        self.ask(Query::Heading(start))
    }

    /// A heading's text, its number drawn after its marks: the number is the
    /// document's, made by the profile, so it stands for no source and the
    /// cursor steps over it.
    fn heading_text(&mut self, node: &SyntaxNode, look: &TextLook, out: &mut Pieces) {
        let span = node.span;
        let number = self.heading_number(span.start);
        let marks_end = node
            .child(SyntaxKind::HeadingMark)
            .filter(|mark| mark.span.start == span.start)
            .map_or(span.start, |mark| mark.span.end);
        let spaces = self.text[marks_end..span.end]
            .chars()
            .take_while(|character| *character == ' ' || *character == '\t')
            .count();
        let content = marks_end + spaces;
        self.inline_between(node, span.start, content, look, out);
        if let Some(number) = number.filter(|number| !number.is_empty()) {
            out.space();
            out.text(&number, look, Origin::Drawn(content));
            out.space();
        }
        self.inline_between(node, content, span.end, look, out);
    }

    fn inline_node(&mut self, node: &SyntaxNode, look: &TextLook, out: &mut Pieces) {
        let span = node.span;
        match node.kind {
            kind if kind.is_mark() => {
                self.source_text(span.start, span.end, &Self::marks_look(look), out);
            }
            SyntaxKind::Emphasis => {
                self.inline(node, &Self::with_font(look, look.font.italic()), out);
            }
            SyntaxKind::Strong => self.inline(node, &Self::with_font(look, look.font.bold()), out),
            SyntaxKind::InlineCode => {
                let code = TextLook {
                    font: self.style.code.font.clone(),
                    size: self.style.code.inline_size,
                    ..look.clone()
                };
                self.inline(node, &code, out);
            }
            SyntaxKind::Link | SyntaxKind::WikiLink => {
                let accent = TextLook {
                    color: self.style.text.accent,
                    ..look.clone()
                };
                self.inline(node, &accent, out);
            }
            SyntaxKind::InlineMath
                if self.preview.look_at(node.kind, span.start) == Some(Look::Rendered) =>
            {
                let width = node
                    .child(SyntaxKind::MathMark)
                    .map_or(1, |mark| mark.span.end - mark.span.start);
                let tex = text::slice(
                    self.text,
                    span.start + width,
                    span.end.saturating_sub(width),
                );
                let (set, _) = set_math(
                    &mut self.setter,
                    self.style,
                    self.fonts,
                    tex,
                    // Math sits with the text around it, smaller in a footnote.
                    self.style.math.inline_size * look.size / self.style.text.size,
                    false,
                );
                out.other(Piece::Math(set, look.clone()));
                out.maths.push(span);
            }
            SyntaxKind::Citation
                if self.preview.look_at(node.kind, span.start) == Some(Look::Rendered)
                    && self.citation(span).is_some() =>
            {
                let accent = TextLook {
                    color: self.style.text.accent,
                    ..look.clone()
                };
                let text = self.citation(span).unwrap_or_default();
                out.text(&text, &accent, Origin::Atom(span));
            }
            SyntaxKind::FootnoteReference
                if self.preview.look_at(node.kind, span.start) == Some(Look::Rendered) =>
            {
                let mark = self.footnote_mark(node, look);
                out.text(&mark.0, &mark.1, Origin::Atom(span));
            }
            SyntaxKind::Strikethrough | SyntaxKind::Escape => self.inline(node, look, out),
            SyntaxKind::HardBreak => out.other(Piece::Break),
            _ => {
                let source = self.source_look(look.size);
                self.source_text(span.start, span.end, &source, out);
            }
        }
    }

    // ========================================================================
    // Lines
    // ========================================================================

    /// Sets `pieces` as lines from `left`, `width` wide, adding their items
    /// and their lines with stops. `extra` stops go on the first line.
    fn set(
        &mut self,
        pieces: &Pieces,
        left: f32,
        width: f32,
        align: Align,
        line_height: f32,
        extra: Vec<Stop>,
    ) {
        let indent = std::mem::take(&mut self.first_indent);
        let lines = self.setter.set(&pieces.list, width, indent, align);
        let mut reached = Reached::default();
        let mut extra = Some(extra);
        for line in lines {
            let mut stops = extra.take().unwrap_or_default();
            let mut constructs = Vec::new();
            stops.extend(Self::stops_of(
                &line,
                left,
                pieces,
                &mut reached,
                &mut constructs,
            ));
            stops.sort_by(|a, b| a.x.total_cmp(&b.x));
            let (height, baseline) = line_box(&line, line_height);
            let caret = if line.text_ascent + line.text_descent > 0.0 {
                (
                    baseline - line.text_ascent,
                    line.text_ascent + line.text_descent,
                )
            } else {
                self.caret_amid(height)
            };
            self.items.extend(line_items(line, left, self.y + baseline));
            self.lines.push(ViewLine {
                top: self.y,
                height,
                stops,
                is_block: false,
                constructs,
                caret,
            });
            self.y += height;
        }
        self.trailing_stops(pieces);
    }

    /// Stops for the spaces that end `pieces`, just set, after the stop
    /// before them on the last line: the page sets no space at a paragraph's
    /// end, yet a cursor typing one moves on.
    fn trailing_stops(&mut self, pieces: &Pieces) {
        if let Some((range, look)) = &pieces.trailing {
            let space = self.setter.space_width(look);
            let text = self.text;
            if let Some(line) = self.lines.last_mut() {
                let before = line
                    .stops
                    .iter()
                    .find(|stop| stop.offset == range.start)
                    .map(|stop| stop.x);
                if let Some(x) = before {
                    let ends = text[range.clone()]
                        .char_indices()
                        .map(|(at, character)| range.start + at + character.len_utf8());
                    let mut pen = x;
                    for offset in ends {
                        pen += space;
                        line.stops.push(Stop { x: pen, offset });
                    }
                }
            }
        }
    }

    /// The stops of a set line, matching its runs to the text pieces and
    /// its math to the math pieces, in order, from where `reached` says the
    /// lines before it stopped. What is drawn in place of its source goes
    /// into `constructs` too.
    fn stops_of(
        line: &SetLine,
        left: f32,
        pieces: &Pieces,
        reached: &mut Reached,
        constructs: &mut Vec<Construct>,
    ) -> Vec<Stop> {
        let mut stops = Vec::new();
        for placed in &line.runs {
            let run = &placed.run;
            let current = pieces.texts.get(reached.text);
            let matches =
                current.is_some_and(|(piece, _)| piece[reached.consumed..].starts_with(&*run.text));
            if let (Some((piece, origin)), true) = (current, matches) {
                let x = left + placed.x;
                match origin {
                    Origin::Verbatim(start) => {
                        let base = start + reached.consumed;
                        let mut pen = x;
                        for glyph in run.glyphs.iter() {
                            stops.push(Stop {
                                x: pen,
                                offset: base + glyph.text_range.start,
                            });
                            pen += glyph.advance * run.size;
                        }
                        stops.push(Stop {
                            x: pen,
                            offset: base + run.text.len(),
                        });
                    }
                    Origin::Drawn(offset) => {
                        stops.push(Stop {
                            x: x + run.width(),
                            offset: *offset,
                        });
                    }
                    Origin::Atom(span) => {
                        constructs.push(Construct {
                            left: x,
                            right: x + run.width(),
                            offset: span.start,
                        });
                        stops.push(Stop {
                            x,
                            offset: span.start,
                        });
                        stops.push(Stop {
                            x: x + run.width(),
                            offset: span.end,
                        });
                    }
                }
                reached.consumed += run.text.len();
                if reached.consumed >= piece.len() {
                    reached.text += 1;
                    reached.consumed = 0;
                }
            }
        }
        for (x, set) in &line.boxes {
            if let Some(span) = pieces.maths.get(reached.math) {
                constructs.push(Construct {
                    left: left + x,
                    right: left + x + set.width,
                    offset: span.start,
                });
                stops.push(Stop {
                    x: left + x,
                    offset: span.start,
                });
                stops.push(Stop {
                    x: left + x + set.width,
                    offset: span.end,
                });
            }
            reached.math += 1;
        }

        stops
    }

    /// A cursor's place on a line `height` tall with no text to size it:
    /// as tall as a line of body text's letters, in its middle.
    fn caret_amid(&self, height: f32) -> (f32, f32) {
        let tall = (CARET_EMS * self.style.text.size).min(height);

        (0.5 * (height - tall), tall)
    }

    /// A line holding nothing, `height` tall, a cursor at `offset` standing
    /// at `left`.
    fn empty_line(&mut self, left: f32, height: f32, offset: usize) {
        let caret = self.caret_amid(height);
        self.lines.push(ViewLine {
            top: self.y,
            height,
            stops: vec![Stop { x: left, offset }],
            is_block: false,
            constructs: Vec::new(),
            caret,
        });
        self.y += height;
    }

    /// Every line of the text set as plain text, colored by `language`.
    fn plain_lines(&mut self, language: Language) {
        let look = TextLook {
            font: self.style.code.font.clone(),
            size: self.style.text.size * self.style.source_scale,
            color: self.style.text.color,
            rise: 0.0,
            link: None,
        };
        let line_height = self.style.code.block_line_height;
        let syntax = self.style.syntax;
        let lines: Vec<text::Line> = text::lines(self.text).collect();
        for line in lines {
            let written = line.text(self.text);
            let indent = written.len() - written.trim_start().len();
            let mut pieces = Pieces::default();
            let mut at = line.from + indent;
            for (piece, token) in language.tokens(&written[indent..]) {
                let colored = TextLook {
                    color: token_color(token, look.color, &syntax),
                    ..look.clone()
                };
                self.source_text(at, at + piece.len(), &colored, &mut pieces);
                at += piece.len();
            }
            let shift = 0.5 * look.size * f32::from(u16::try_from(indent).unwrap_or(u16::MAX));
            if pieces.list.is_empty() {
                self.empty_line(0.0, look.size * line_height, line.to);
            } else {
                let start = Stop {
                    x: 0.0,
                    offset: line.from,
                };
                self.set(
                    &pieces,
                    shift,
                    self.width - shift,
                    Align::Left,
                    line_height,
                    vec![start],
                );
            }
        }
    }

    /// Each source line of `span` set as written, in the source look; with
    /// `flows`, as for a directive's caption, a run of lines of prose is set
    /// as one paragraph wrapped to the width, its fence lines kept apart.
    fn source_lines(&mut self, span: Span, left: f32, width: f32, flows: bool) {
        let look = self.source_look(self.style.code.block_size);
        let size = look.size;
        let line_height = self.style.code.block_line_height;
        let lines: Vec<text::Line> = text::lines(self.text)
            .filter(|line| line.to >= span.start && line.from <= span.end)
            .collect();
        // Each piece to set: a line alone, or a run of prose lines joined,
        // from the first's start to the last's end.
        let is_prose = |line: &text::Line| {
            let trimmed = line.text(self.text).trim();
            flows && !trimmed.is_empty() && !trimmed.starts_with(":::")
        };
        let mut runs: Vec<text::Line> = Vec::new();
        for line in lines {
            let joins = is_prose(&line) && runs.last().is_some_and(&is_prose);
            match runs.last_mut().filter(|_| joins) {
                Some(last) => last.to = line.to,
                None => runs.push(line),
            }
        }
        for line in runs {
            let indent = line.text(self.text).len() - line.text(self.text).trim_start().len();
            let mut pieces = Pieces::default();
            self.source_text(line.from + indent, line.to, &look, &mut pieces);
            let shift = left + 0.5 * size * f32::from(u16::try_from(indent).unwrap_or(u16::MAX));
            if pieces.list.is_empty() {
                self.empty_line(left, size * line_height, line.to);
            } else {
                let start = Stop {
                    x: left,
                    offset: line.from,
                };
                self.set(
                    &pieces,
                    shift,
                    width - (shift - left),
                    Align::Left,
                    line_height,
                    vec![start],
                );
            }
        }
    }

    // ========================================================================
    // Blocks
    // ========================================================================

    /// A block the document sets whole, drawn as it prints and stepped
    /// over by the cursor in one step: false when the note has no setting
    /// or the document holds no block where this one begins.
    fn printed_block(&mut self, node: &SyntaxNode, left: f32, width: f32) -> bool {
        let span = node.span;
        let found = self.setting.and_then(|setting| {
            let entry = setting.document.notes.get(setting.index)?;
            let block = entry
                .note
                .each_block()
                .into_iter()
                .find(|block| block.span.start == span.start)?;
            Some((setting, entry, block))
        });
        if let Some((setting, entry, block)) = found {
            self.ask(Query::Printed(span.start, span.end));
            ask_citations(self, node);
            let path = setting.project.root.join(&entry.place.relative);
            let directory = path.parent().unwrap_or(&setting.project.root);
            let mut flow = Flow::new(
                self.style,
                self.setter.book,
                self.setter.kept,
                setting.project,
                setting.document,
            );
            let (items, height) = flow.block_alone(block, entry, directory, width);
            self.items
                .extend(items.into_iter().map(|item| item.moved(left, self.y)));
            self.lines.push(ViewLine {
                top: self.y,
                height,
                is_block: true,
                constructs: Vec::new(),
                caret: self.caret_amid(height),
                stops: vec![
                    Stop {
                        x: left,
                        offset: span.start,
                    },
                    Stop {
                        x: left + width,
                        offset: span.end,
                    },
                ],
            });
            self.y += height;
        }

        found.is_some()
    }

    /// A block: as the document prints it when it is set whole and shown
    /// rendered, else as the editor sets it.
    /// The image a paragraph holds when it holds nothing else: its one
    /// child, with only whitespace around it.
    fn lone_image<'node>(&self, node: &'node SyntaxNode) -> Option<&'node SyntaxNode> {
        let image = match node.children.as_slice() {
            [child] if matches!(child.kind, SyntaxKind::Image | SyntaxKind::Embed) => {
                let before = text::slice(self.text, node.span.start, child.span.start);
                let after = text::slice(self.text, child.span.end, node.span.end);
                (before.trim().is_empty() && after.trim().is_empty()).then_some(child)
            }
            _ => None,
        };

        image
    }

    fn block(&mut self, node: &SyntaxNode, left: f32, width: f32) {
        let is_whole = matches!(
            node.kind,
            SyntaxKind::BlockMath
                | SyntaxKind::Directive
                | SyntaxKind::Table
                | SyntaxKind::FencedCode
                | SyntaxKind::IndentedCode
        ) && self.preview.look_at(node.kind, node.span.start)
            == Some(Look::Rendered);
        // An image alone in its paragraph is drawn as it prints.
        let lone_image = (node.kind == SyntaxKind::Paragraph)
            .then(|| self.lone_image(node))
            .flatten();
        let is_whole = is_whole
            || lone_image.is_some_and(|image| {
                self.preview.look_at(image.kind, image.span.start) == Some(Look::Rendered)
            });
        let is_printed = is_whole && self.printed_block(node, left, width);
        if !is_printed {
            self.editor_block(node, left, width);
        }
    }

    fn editor_block(&mut self, node: &SyntaxNode, left: f32, width: f32) {
        let span = node.span;
        match node.kind {
            SyntaxKind::Paragraph if self.hangs && Self::label_of(node).is_some() => {
                self.entry(node, left, width);
            }
            SyntaxKind::Paragraph => {
                let mut pieces = Pieces::default();
                let look = self.body_look();
                self.inline(node, &look, &mut pieces);
                self.set(
                    &pieces,
                    left,
                    width,
                    self.style.text.align,
                    self.style.text.line_height,
                    Vec::new(),
                );
            }
            SyntaxKind::AtxHeading(level) | SyntaxKind::SetextHeading(level) => {
                let level = usize::from(level.clamp(1, 6));
                let headings = &self.style.headings;
                let look = TextLook {
                    font: headings.levels[level - 1].font.clone(),
                    size: headings.levels[level - 1].size,
                    color: headings.color,
                    rise: 0.0,
                    link: None,
                };
                let (align, line_height) = (headings.levels[level - 1].align, headings.line_height);
                let (before, after) = (headings.space_before, headings.space_after);
                self.y += before;
                let mut pieces = Pieces::default();
                self.heading_text(node, &look, &mut pieces);
                self.set(&pieces, left, width, align, line_height, Vec::new());
                self.y += after;
            }
            SyntaxKind::BlockMath
                if self.preview.look_at(node.kind, span.start) == Some(Look::Rendered) =>
            {
                self.display(node, left, width);
            }
            SyntaxKind::BulletList | SyntaxKind::OrderedList => {
                for item in node.children_of(SyntaxKind::ListItem) {
                    self.list_item(item, left, width);
                }
            }
            SyntaxKind::Blockquote => {
                let indent = self.style.list_indent;
                let was = self.in_quote;
                self.in_quote = true;
                for child in node.children.iter().filter(|child| !child.kind.is_mark()) {
                    self.block(child, left + indent, width - indent);
                }
                self.in_quote = was;
            }
            SyntaxKind::Rule
                if self.preview.look_at(node.kind, span.start) == Some(Look::Rendered) =>
            {
                let height = self.style.text.size * self.style.text.line_height;
                let middle = self.y + 0.5 * height;
                self.items.push(Item::Rule {
                    from: (left, middle),
                    to: (left + width, middle),
                    style: RuleStyle {
                        width: 0.5,
                        color: SOURCE,
                    },
                });
                self.lines.push(ViewLine {
                    top: self.y,
                    height,
                    is_block: true,
                    constructs: Vec::new(),
                    caret: self.caret_amid(height),
                    stops: vec![
                        Stop {
                            x: left,
                            offset: span.start,
                        },
                        Stop {
                            x: left + width,
                            offset: span.end,
                        },
                    ],
                });
                self.y += height;
            }
            SyntaxKind::FootnoteDefinition
                if self.preview.look_at(node.kind, span.start) == Some(Look::Rendered) =>
            {
                self.footnote(node, left, width);
            }
            _ => self.source_lines(span, left, width, node.kind == SyntaxKind::Directive),
        }
    }

    /// A footnote's definition as the foot of a page prints it: its number
    /// raised, standing for its label, and its text at the footnotes'
    /// size, the text edited in place.
    fn footnote(&mut self, node: &SyntaxNode, left: f32, width: f32) {
        let look = TextLook {
            size: self.style.footnote_size,
            ..self.body_look()
        };
        let mut pieces = Pieces::default();
        let label = node.child(SyntaxKind::ReferenceMark);
        let mut position = node.span.start;
        let body = label.map_or(position, |label| label.span.end);
        if let Some(label) = label {
            let (number, mark) = self.footnote_mark(label, &look);
            pieces.text(&number, &mark, Origin::Atom(label.span));
            pieces.space();
            position = label.span.end;
        }
        for child in node
            .children
            .iter()
            .filter(|child| child.span.start >= body)
        {
            self.source_text(position, child.span.start, &look, &mut pieces);
            self.inline_node(child, &look, &mut pieces);
            position = child.span.end.max(position);
        }
        self.source_text(position, node.span.end, &look, &mut pieces);
        let line_height = self.style.footnote_line_height;
        self.set(
            &pieces,
            left,
            width,
            self.style.text.align,
            line_height,
            Vec::new(),
        );
    }

    /// A display equation, set centered and numbered by nothing yet; the
    /// cursor stands at its two ends.
    fn display(&mut self, node: &SyntaxNode, left: f32, width: f32) {
        let span = node.span;
        let marks: Vec<&SyntaxNode> = node.children_of(SyntaxKind::MathMark).collect();
        let inner_from = marks.first().map_or(span.start, |mark| mark.span.end);
        let inner_to = marks.get(1).map_or(span.end, |mark| mark.span.start);
        let tex = text::slice(self.text, inner_from, inner_to).trim();
        let spacing = self.style.math.spacing;
        let (set, _) = set_math(
            &mut self.setter,
            self.style,
            self.fonts,
            tex,
            self.style.math.display_size,
            true,
        );
        let x = left + 0.5 * (width - set.width).max(0.0);
        let height = spacing + set.ascent + set.descent + spacing;
        let baseline = self.y + spacing + set.ascent;
        self.items.extend(set.page_items(x, baseline));
        self.lines.push(ViewLine {
            top: self.y,
            height,
            is_block: true,
            constructs: Vec::new(),
            caret: self.caret_amid(height),
            stops: vec![
                Stop {
                    x: left,
                    offset: span.start,
                },
                Stop {
                    x: left + width,
                    offset: span.end,
                },
            ],
        });
        self.y += height;
    }

    /// A list item: its mark at `left` on the first line, a bullet when
    /// rendered, and its content indented beside it.
    fn list_item(&mut self, item: &SyntaxNode, left: f32, width: f32) {
        let indent = self.style.list_indent;
        let mark = item.child(SyntaxKind::ListMark);
        let mut marker = Pieces::default();
        if let Some(mark) = mark {
            let rendered =
                self.preview.look_at(SyntaxKind::ListMark, mark.span.start) == Some(Look::Rendered);
            let look = self.body_look();
            if rendered {
                marker.text("•", &look, Origin::Atom(mark.span));
            } else {
                let source = Self::marks_look(&look);
                self.source_text(mark.span.start, mark.span.end, &source, &mut marker);
            }
        }
        let first_line = self.lines.len();
        let first_top = self.y;
        let content: Vec<&SyntaxNode> = item
            .children
            .iter()
            .filter(|child| child.kind != SyntaxKind::ListMark)
            .collect();
        if content.is_empty() {
            let end = item.span.end;
            self.empty_line(
                left + indent,
                self.style.text.size * self.style.text.line_height,
                end,
            );
        }
        for child in content {
            self.block(child, left + indent, width - indent);
        }
        // The mark is set alone and placed on the first line's baseline.
        let lines = self.setter.set(&marker.list, indent, 0.0, Align::Left);
        if let Some(line) = lines
            .into_iter()
            .next()
            .filter(|_| self.lines.len() > first_line)
        {
            let (_, baseline) = line_box(&line, self.style.text.line_height);
            let stops = Self::stops_of(
                &line,
                left,
                &marker,
                &mut Reached::default(),
                &mut Vec::new(),
            );
            self.items
                .extend(line_items(line, left, first_top + baseline));
            if let Some(view_line) = self.lines.get_mut(first_line) {
                view_line.stops.splice(0..0, stops);
            }
        }
    }

    /// The bold label a paragraph opens with, as an entry of a list of
    /// references does.
    fn label_of(paragraph: &SyntaxNode) -> Option<&SyntaxNode> {
        let label = paragraph
            .children
            .first()
            .filter(|_| paragraph.kind == SyntaxKind::Paragraph)
            .filter(|first| {
                first.kind == SyntaxKind::Strong && first.span.start == paragraph.span.start
            });

        label
    }

    /// The paragraph's label, `label`, set alone.
    fn label_line(&mut self, paragraph: &SyntaxNode, label: &SyntaxNode) -> SetLine {
        let mut pieces = Pieces::default();
        let look = self.body_look();
        self.inline_between(
            paragraph,
            label.span.start,
            label.span.end,
            &look,
            &mut pieces,
        );
        let line = self
            .setter
            .set(&pieces.list, f32::MAX, 0.0, Align::Left)
            .into_iter()
            .next();

        line.unwrap_or_default()
    }

    /// An entry of a list of references: its text set from `left` past the
    /// labels' column, and its label right-aligned in that column on the
    /// first line's baseline.
    fn entry(&mut self, paragraph: &SyntaxNode, left: f32, width: f32) {
        let label = Self::label_of(paragraph).map(|label| label.span);
        let mut label_pieces = Pieces::default();
        let mut text = Pieces::default();
        let look = self.body_look();
        if let Some(label) = label {
            let after = &self.text[label.end..paragraph.span.end];
            let gap = after.len() - after.trim_start().len();
            self.inline_between(paragraph, label.start, label.end, &look, &mut label_pieces);
            self.inline_between(
                paragraph,
                label.end + gap,
                paragraph.span.end,
                &look,
                &mut text,
            );
        }
        let (first_line, first_top) = (self.lines.len(), self.y);
        let hang = self.hang.min(width);
        self.set(
            &text,
            left + hang,
            width - hang,
            self.style.text.align,
            self.style.text.line_height,
            Vec::new(),
        );
        let gap = LABEL_GAP * self.style.text.size;
        let lines = self
            .setter
            .set(&label_pieces.list, f32::MAX, 0.0, Align::Left);
        if let Some(line) = lines
            .into_iter()
            .next()
            .filter(|_| self.lines.len() > first_line)
        {
            let (_, baseline) = line_box(&line, self.style.text.line_height);
            let at = left + (hang - gap - line.width).max(0.0);
            let stops = Self::stops_of(
                &line,
                at,
                &label_pieces,
                &mut Reached::default(),
                &mut Vec::new(),
            );
            self.items
                .extend(line_items(line, at, first_top + baseline));
            if let Some(view_line) = self.lines.get_mut(first_line) {
                view_line.stops.splice(0..0, stops);
            }
        }
    }

    // ========================================================================
    // The note
    // ========================================================================

    /// Sets the note's blocks in source order, with the blank lines between
    /// them, collapsed or not as the preview says.
    /// What a block's layout is kept under: its source, its first line's
    /// indent, and how the preview shows what is in it, with positions
    /// counted from its start. The marks the preview hides follow from
    /// these, but for a quote's, which the editor never draws.
    fn block_key(&self, span: Span, indent: f32) -> String {
        let (from, to) = (span.start, span.end);
        let mut key = format!("{}|{}|", indent.to_bits(), &self.text[from..to]);
        let shown = &self.preview.shown;
        let first = shown.partition_point(|shown| shown.span.start < from);
        for shown in shown[first..]
            .iter()
            .take_while(|shown| shown.span.start < to)
        {
            let _ = write!(
                key,
                "{:?}{:?}{}-{};",
                shown.kind,
                shown.look,
                shown.span.start - from,
                shown.span.end.saturating_sub(from)
            );
        }

        key
    }

    fn note(&mut self, tree: &SyntaxNode) {
        if self.hangs {
            let widest = tree
                .children
                .iter()
                .filter_map(|block| Self::label_of(block).map(|label| (block, label)))
                .map(|(block, label)| self.label_line(block, label).width)
                .fold(0.0, f32::max);
            self.hang = widest + LABEL_GAP * self.style.text.size;
        }
        let mut blocks = tree.children.iter().peekable();
        let blank_lines: Vec<text::Line> = text::lines(self.text)
            .filter(|line| line.is_blank(self.text))
            .filter(|line| {
                !tree
                    .children
                    .iter()
                    .any(|block| block.span.start <= line.from && line.from < block.span.end)
            })
            .collect();
        let width = self.width;
        let mut indents = false;
        for (n, line) in blank_lines.iter().enumerate() {
            while let Some(block) = blocks.next_if(|block| block.span.start < line.from) {
                indents = self.top_block(block, width, indents);
            }
            // What is typed on a blank line just below another begins a
            // paragraph, so the cursor waits where its first letter will stand.
            let after_blank =
                n > 0 && text::line_ends(self.text, line.from - 1).0 == blank_lines[n - 1].from;
            let left = if after_blank && indents {
                self.style.text.paragraph_indent
            } else {
                0.0
            };
            let collapsed = self.preview.collapsed.contains(&line.from);
            let height = if collapsed {
                self.style.text.paragraph_spacing
            } else {
                self.style.text.size * self.style.text.line_height
            };
            self.empty_line(left, height, line.from);
        }
        // An empty note is one blank line, so it too has a line for the
        // cursor.
        for block in blocks {
            indents = self.top_block(block, width, indents);
        }
    }

    /// Sets one of the note's blocks, a paragraph indented when `indents`,
    /// and says whether the block after it is: after a paragraph, and after a
    /// heading when the profile indents there too, as the page does.
    fn top_block(&mut self, block: &SyntaxNode, width: f32, indents: bool) -> bool {
        let is_paragraph = block.kind == SyntaxKind::Paragraph && self.lone_image(block).is_none();
        if is_paragraph && indents && !self.hangs {
            self.first_indent = self.style.text.paragraph_indent;
        }
        // An entry set beside its label moves with the widest label.
        let key = self.block_key(block.span, self.first_indent - self.hang);
        let start = block.span.start;
        let reusable = self.kept.blocks.remove(&key).filter(|kept| {
            kept.asked
                .iter()
                .all(|(query, answer)| self.answer(&query.moved(start.cast_signed())) == *answer)
        });
        // Every block is set with its top at zero and moved down into place,
        // whether set now or kept, so a kept block lands exactly where one
        // set afresh would.
        let top = self.y;
        let kept = reusable.unwrap_or_else(|| {
            let (first_item, first_line) = (self.items.len(), self.lines.len());
            self.asked.borrow_mut().clear();
            self.y = 0.0;
            self.block(block, 0.0, width);
            let back = -start.cast_signed();
            KeptBlock {
                items: self.items.drain(first_item..).collect(),
                lines: self
                    .lines
                    .drain(first_line..)
                    .map(|line| line.moved(0.0, back))
                    .collect(),
                height: self.y,
                asked: self
                    .asked
                    .take()
                    .into_iter()
                    .map(|(query, answer)| (query.moved(back), answer))
                    .collect(),
                used: 0,
            }
        });
        self.items
            .extend(kept.items.iter().map(|item| item.clone().moved(0.0, top)));
        self.lines.extend(
            kept.lines
                .iter()
                .map(|line| line.moved(top, start.cast_signed())),
        );
        self.y = top + kept.height;
        self.kept.blocks.insert(
            key,
            KeptBlock {
                used: self.kept.layouts,
                ..kept
            },
        );
        self.first_indent = 0.0;
        let next = match block.kind {
            SyntaxKind::AtxHeading(_) | SyntaxKind::SetextHeading(_) => {
                self.style.text.indent_after_heading
            }
            _ => is_paragraph,
        };

        next
    }
}

/// Asks what each citation within `node` prints, as a block printed whole
/// prints them.
fn ask_citations(builder: &Builder, node: &SyntaxNode) {
    for child in &node.children {
        if child.kind == SyntaxKind::Citation {
            builder.citation(child.span);
        }
        ask_citations(builder, child);
    }
}

/// A footnote's label from its mark, `[^label]` or `[^label]:`.
fn footnote_label(mark: &str) -> &str {
    mark.trim()
        .trim_end_matches(':')
        .trim_start_matches("[^")
        .trim_end_matches(']')
}

/// The number each footnote prints with: the document's, as `setting` gives it, or the
/// note's own when it stands alone, numbered as the document numbers them.
fn footnote_numbers(
    text: &str,
    tree: &SyntaxNode,
    setting: Option<&Setting>,
) -> BTreeMap<String, usize> {
    setting.map_or_else(
        || number_footnotes([&read_parsed_note(text, tree)]),
        |setting| setting.document.footnote_numbers.clone(),
    )
}

impl Editor {
    /// The note laid out in `style` for editing, with fonts from `book`.
    pub fn lay_out(&self, style: &Style, book: &mut FontBook) -> NoteView {
        self.lay_out_in(style, book, &mut Kept::default(), None, measure(style))
    }

    /// The text laid out as plain text `width` wide, line by line in the
    /// code font at the size of the body, each piece colored by its kind
    /// in `language`, a long line wrapping and its indent kept.
    #[must_use]
    pub fn lay_out_plain(
        &self,
        style: &Style,
        book: &mut FontBook,
        kept: &mut Kept,
        width: f32,
        language: Language,
    ) -> NoteView {
        let fonts = MathFonts::of(style, book);
        let mut builder = Builder {
            text: self.text(),
            preview: Preview::default(),
            style,
            setter: Setter {
                book,
                kept,
                hyphenates: false,
            },
            fonts,
            width,
            y: 0.0,
            items: Vec::new(),
            lines: Vec::new(),
            in_quote: false,
            setting: None,
            footnotes: BTreeMap::new(),
            first_indent: 0.0,
            hangs: false,
            hang: 0.0,
            kept: &mut KeptBlocks::default(),
            asked: RefCell::new(Vec::new()),
        };
        builder.plain_lines(language);

        NoteView {
            items: builder.items,
            lines: builder.lines,
            width,
            height: builder.y,
        }
    }

    /// The note laid out in `style` for editing, `width` wide, among its
    /// project when `setting` gives it, so what the document sets whole is
    /// drawn as it prints.
    pub fn lay_out_in(
        &self,
        style: &Style,
        book: &mut FontBook,
        kept: &mut Kept,
        setting: Option<&Setting>,
        width: f32,
    ) -> NoteView {
        self.lay_out_kept(
            style,
            book,
            kept,
            setting,
            width,
            &mut KeptBlocks::default(),
        )
    }

    /// The note laid out as [`Editor::lay_out_in`] lays it out, each block
    /// unchanged since the layout `kept` holds moved into place rather than
    /// set again.
    pub fn lay_out_kept(
        &self,
        style: &Style,
        book: &mut FontBook,
        kept: &mut Kept,
        setting: Option<&Setting>,
        width: f32,
        blocks: &mut KeptBlocks,
    ) -> NoteView {
        self.lay_out_with(style, (book, kept), setting, width, blocks, false)
    }

    /// A list of references laid out as [`Editor::lay_out_kept`] lays out
    /// a note, each paragraph that opens with a bold label set as an entry:
    /// the labels right-aligned in a column as wide as the widest, and each
    /// entry's lines beginning beside it, where its first line's text
    /// begins. No entry is indented as a paragraph after another.
    pub fn lay_out_references_kept(
        &self,
        style: &Style,
        book: &mut FontBook,
        kept: &mut Kept,
        width: f32,
        blocks: &mut KeptBlocks,
    ) -> NoteView {
        self.lay_out_with(style, (book, kept), None, width, blocks, true)
    }

    fn lay_out_with(
        &self,
        style: &Style,
        (book, set): (&mut FontBook, &mut Kept),
        setting: Option<&Setting>,
        width: f32,
        kept: &mut KeptBlocks,
        hangs: bool,
    ) -> NoteView {
        let laid_out_in = (style, width.to_bits(), setting.is_some());
        let is_same = kept
            .laid_out_in
            .as_ref()
            .is_some_and(|(was, bits, among)| (was, *bits, *among) == laid_out_in);
        if !is_same {
            kept.blocks.clear();
            kept.laid_out_in = Some((style.clone(), laid_out_in.1, laid_out_in.2));
        }
        kept.layouts += 1;
        let fonts = MathFonts::of(style, book);
        let mut builder = Builder {
            text: self.text(),
            preview: self.preview(),
            style,
            setter: Setter {
                book,
                kept: set,
                // A word broken at a hyphen the source does not hold would
                // leave the cursor nowhere to stand.
                hyphenates: false,
            },
            fonts,
            width,
            y: 0.0,
            items: Vec::new(),
            lines: Vec::new(),
            in_quote: false,
            setting,
            footnotes: footnote_numbers(self.text(), self.tree(), setting),
            first_indent: 0.0,
            hangs,
            hang: 0.0,
            kept,
            asked: RefCell::new(Vec::new()),
        };
        builder.note(self.tree());
        // A block shown a moment ago, as one the cursor has just left, is
        // kept a layout longer; any older is let go.
        let layouts = builder.kept.layouts;
        builder
            .kept
            .blocks
            .retain(|_, block| block.used + 1 >= layouts);

        NoteView {
            items: builder.items,
            lines: builder.lines,
            width,
            height: builder.y,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::layout::pages::Item;
    use crate::editor::testing::editor_at;
    use crate::project::profile::Profile;

    /// The default style, as a project with an empty profile has it.
    fn style() -> Style {
        let root = tempfile::tempdir().expect("a temporary directory");
        let anchor = root.path().join(".beresta/profiles");
        std::fs::create_dir_all(&anchor).expect("the anchor is made");
        std::fs::write(anchor.join("article.toml"), "").expect("the profile is written");
        let mut issues = Vec::new();
        let profile = Profile::resolve(root.path(), None, &mut issues).expect("it resolves");

        Style::from_profile(&profile).0
    }

    fn view(text: &str, cursor: usize) -> NoteView {
        let editor = editor_at(text, cursor);
        let mut book = FontBook::new();

        editor.lay_out(&style(), &mut book)
    }

    #[test]
    fn a_revealed_caption_flows_in_the_column_however_its_source_breaks() {
        // Written a few words to a source line, as a narrow wrap leaves it.
        let caption = "One block of a link taken alone, the directions at each end drawn as a \
            circle standing at its point, and the state of the two ends drawn as threads \
            joining each direction at $x$ to the direction at $y$ it is paired with, \
            ***Left*** and ***Right***. The bottom of each circle is the reference at that end."
            .split(' ')
            .collect::<Vec<_>>()
            .chunks(4)
            .map(|words| words.join(" "))
            .collect::<Vec<_>>()
            .join("\n");
        let text = format!("Text.\n\n::: figure a.png\n\n{caption}\n\n:::{{width = 0.5}}\n\nMore.");
        let start = text.find("One").expect("the caption");
        let shown = view(&text, start);
        let right = shown.width;
        let caption_lines: Vec<&ViewLine> = shown
            .lines
            .iter()
            .filter(|line| {
                line.stops
                    .iter()
                    .any(|stop| (start..start + caption.len()).contains(&stop.offset))
            })
            .collect();
        let widest = caption_lines
            .iter()
            .flat_map(|line| line.stops.iter().map(|stop| stop.x))
            .fold(0.0, f32::max);
        assert!(widest <= right + 0.01, "{widest} past {right}");
        // In the code font, scaled down to sit with the text.
        let style = style();
        let sizes: Vec<f32> = shown
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Text { run, .. } if run.text.contains("circle") => Some(run.size),
                _ => None,
            })
            .collect();
        let scaled = style.code.block_size * style.source_scale;
        assert!(style.source_scale < 1.0);
        assert!(
            !sizes.is_empty() && sizes.iter().all(|size| (size - scaled).abs() < 1e-4),
            "{sizes:?}"
        );
        // Its source lines are set as one paragraph, filling each line.
        let source_lines = caption.lines().count();
        assert!(
            caption_lines.len() < source_lines / 2,
            "{} set lines for {source_lines} source lines",
            caption_lines.len()
        );
    }

    #[test]
    fn a_block_shown_alone_numbers_its_footnotes_as_the_document_does() {
        let root = tempfile::tempdir().expect("a folder");
        std::fs::create_dir_all(root.path().join(".beresta")).expect("made");
        std::fs::write(
            root.path().join("+document.toml"),
            "[document]\ntitle = \"Notes\"\n",
        )
        .expect("written");
        std::fs::write(
            root.path().join("1. One.md"),
            "# One\n\nFirst[^y].\n\n[^y]: Why.\n",
        )
        .expect("written");
        let two = "# Two\n\n::: figure a.png\n\nA caption[^x].\n\n:::\n\n[^x]: Ex.\n";
        std::fs::write(root.path().join("2. Two.md"), two).expect("written");
        let project = Project::open(root.path(), None).expect("the project opens");
        let document = Document::read(&project).expect("it reads");
        let style = Style::from_profile(&project.profile).0;
        let start = two.find("::: figure").expect("the figure");
        let shown = NoteView::printed(
            &style,
            &mut FontBook::new(),
            &mut Kept::default(),
            &project,
            &document,
            (1, start),
            300.0,
        )
        .expect("the figure is shown");
        let marks: Vec<&str> = shown
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Text { run, .. }
                    if !run.text.trim().is_empty()
                        && run.text.trim().chars().all(|c| c.is_ascii_digit()) =>
                {
                    Some(run.text.trim())
                }
                _ => None,
            })
            .collect();
        assert_eq!(marks, ["2"], "the second footnote of the document");
    }

    #[test]
    fn a_figure_is_set_from_the_image_measured_as_the_document_was_read() {
        let root = tempfile::tempdir().expect("a folder");
        std::fs::create_dir_all(root.path().join(".beresta")).expect("made");
        std::fs::create_dir_all(root.path().join("+figures")).expect("made");
        std::fs::write(
            root.path().join("+figures/a.svg"),
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100"/>"#,
        )
        .expect("written");
        let note = "# Figures\n\n::: figure a.svg\n\nA caption.\n\n:::\n";
        std::fs::write(root.path().join("Figures.md"), note).expect("written");
        let project = Project::open(root.path(), None).expect("the project opens");
        let mut document = Document::read(&project).expect("it reads");
        // Laying out reads no file: the image measured as the document was read is set.
        std::fs::remove_file(root.path().join("+figures/a.svg")).expect("removed");
        let style = Style::from_profile(&project.profile).0;
        let start = note.find("::: figure").expect("the figure");
        let shown = NoteView::printed(
            &style,
            &mut FontBook::new(),
            &mut Kept::default(),
            &project,
            &document,
            (0, start),
            300.0,
        )
        .expect("the figure is shown");
        let sizes: Vec<(f32, f32)> = shown
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Image { size, .. } => Some(*size),
                _ => None,
            })
            .collect();
        assert_eq!(sizes.len(), 1, "the figure's image is set");
        assert!((sizes[0].0 - 2.0 * sizes[0].1).abs() < 0.01, "{sizes:?}");
        // Measured again, as when a file the note shows changes, the image is gone.
        document.measure_images_again();
        let shown = NoteView::printed(
            &style,
            &mut FontBook::new(),
            &mut Kept::default(),
            &project,
            &document,
            (0, start),
            300.0,
        )
        .expect("the figure is shown");
        assert!(
            !shown
                .items
                .iter()
                .any(|item| matches!(item, Item::Image { .. })),
            "the image is no longer there"
        );
    }

    #[test]
    fn code_is_set_in_the_colors_of_its_kinds_and_wraps_a_long_line() {
        let style = style();
        let mut book = FontBook::new();
        let long = format!("\"{}\"", ["word"; 40].join(" "));
        let lines = vec![
            crate::editor::highlight::toml("year = 1993"),
            crate::editor::highlight::toml(&long),
        ];
        let set = NoteView::code(&lines, &style, &mut book, &mut Kept::default(), 300.0);
        let color_of = |text: &str| {
            set.items.iter().find_map(|item| match item {
                Item::Text { run, .. } if &*run.text == text => Some(run.color),
                _ => None,
            })
        };
        assert_eq!(color_of("year"), Some(style.syntax.function));
        assert_eq!(color_of("1993"), Some(style.syntax.number));
        assert_eq!(color_of("="), Some(style.syntax.operator));
        assert_eq!(color_of("word"), Some(style.syntax.string));
        let rows: Vec<f32> = set
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Text { origin, .. } => Some(origin.1),
                _ => None,
            })
            .fold(Vec::new(), |mut rows, y| {
                if !rows.iter().any(|row: &f32| (row - y).abs() < 0.01) {
                    rows.push(y);
                }
                rows
            });
        assert!(rows.len() > 2, "the long line wraps: {} rows", rows.len());
        let right = set
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Text { origin, run } => Some(origin.0 + run.width()),
                _ => None,
            })
            .fold(0.0, f32::max);
        assert!(right <= 300.0 + 0.01, "{right}");
    }

    #[test]
    fn a_cursor_is_as_tall_as_the_letters_whatever_its_line_holds() {
        let text = "Plain words, and $\\dfrac{\\sum_n a_n}{\\prod_m b_m}$ beside them.\n\n$$\nx = 1\n$$\n\nEnd.";
        let size = style().text.size;
        let shown = view(text, text.len());
        let plain = shown.caret(2).expect("a caret in the words");
        let line = shown
            .lines
            .iter()
            .find(|line| line.stops.iter().any(|stop| stop.offset == 2))
            .expect("its line");
        assert!(
            line.height > 2.0 * size,
            "the fraction makes the line tall: {}",
            line.height
        );
        assert!(
            (0.9 * size..1.3 * size).contains(&plain.height),
            "the cursor is the letters' height: {}",
            plain.height
        );
        assert!(plain.top >= line.top && plain.top + plain.height <= line.top + line.height);
        let display = shown
            .caret(text.find("$$").expect("a display"))
            .expect("a caret before the display");
        assert!(
            (display.height - CARET_EMS * size).abs() < 0.01,
            "before a display, the size of a line's letters: {}",
            display.height
        );
    }

    #[test]
    fn a_click_anywhere_on_a_drawn_display_enters_it_at_its_start() {
        let text = "Text.\n\n$$\nx = 1\n$$\n\nMore.";
        let shown = view(text, text.len());
        let display = shown
            .lines
            .iter()
            .find(|line| line.is_block)
            .expect("the display is drawn whole");
        let start = text.find("$$").expect("there");
        let middle = display.top + 0.5 * display.height;
        assert_eq!(shown.hit(1000.0, middle), start);
        assert_eq!(shown.hit(0.0, middle), start);
    }

    fn offsets(view: &NoteView) -> Vec<usize> {
        view.lines
            .iter()
            .flat_map(|line| line.stops.iter().map(|stop| stop.offset))
            .collect()
    }

    fn x(view: &NoteView, offset: usize) -> f32 {
        view.caret(offset).map_or(f32::NAN, |caret| caret.x)
    }

    #[test]
    fn every_position_of_plain_text_is_a_stop_a_click_finds_again() {
        let text = "one two three";
        let view = view(text, 0);
        for offset in 0..=text.len() {
            let caret = view.caret(offset).expect("a caret");
            assert_eq!(view.hit(caret.x, caret.top + 0.5 * caret.height), offset);
        }
        assert!(x(&view, 0) < x(&view, 3) && x(&view, 3) < x(&view, 4));
    }

    #[test]
    fn hidden_marks_hold_no_stops_until_the_cursor_reveals_them() {
        let away = view("**bold** x", 10);
        assert!(!offsets(&away).contains(&1));
        assert_eq!(x(&away, 0), x(&away, 2));
        let near = view("**bold** x", 0);
        assert!(offsets(&near).contains(&1));
        assert!(x(&near, 0) < x(&near, 2));
    }

    #[test]
    fn rendered_math_is_one_step_and_revealed_math_is_text() {
        let away = view("a $x$ b", 7);
        assert!(offsets(&away).contains(&2) && offsets(&away).contains(&5));
        assert!(!offsets(&away).contains(&3));
        let near = view("a $x$ b", 3);
        assert!(offsets(&near).contains(&3));
    }

    #[test]
    fn a_long_paragraph_wraps_onto_lines_below() {
        let text = "word ".repeat(120);
        let view = view(text.trim_end(), 0);
        assert!(view.lines.len() > 3);
        let first = view.caret(0).expect("a caret");
        let last = view.caret(text.trim_end().len()).expect("a caret");
        assert!(last.top > first.top);
        assert!(view.height >= last.top + last.height);
    }

    #[test]
    fn a_blank_line_collapses_unless_the_cursor_is_on_it() {
        let style = style();
        let collapsed = view("one\n\ntwo", 9);
        let blank = collapsed
            .lines
            .iter()
            .find(|line| line.stops[0].offset == 4)
            .expect("the blank line");
        assert!((blank.height - style.text.paragraph_spacing).abs() < 1e-3);
        let open = view("one\n\ntwo", 4);
        let blank = open
            .lines
            .iter()
            .find(|line| line.stops[0].offset == 4)
            .expect("the blank line");
        assert!((blank.height - style.text.size * style.text.line_height).abs() < 1e-3);
    }

    #[test]
    fn a_rendered_display_is_one_line_with_a_stop_at_each_end() {
        let mut editor = editor_at("$$\nx^2\n$$", 0);
        editor.set_has_cursor(false);
        let view = editor.lay_out(&style(), &mut FontBook::new());
        assert_eq!(view.lines.len(), 1);
        assert_eq!(offsets(&view), [0, 9]);
        assert_ne!(view.items.len(), 0);
        let editing = self::view("$$\nx^2\n$$", 4);
        assert_eq!(editing.lines.len(), 3);
    }

    #[test]
    fn a_bullet_stands_for_its_mark_and_the_text_is_indented() {
        let style = style();
        let view = view("- one\n\nx", 8);
        assert_eq!(view.lines[0].stops[0], Stop { x: 0.0, offset: 0 });
        // The bullet is one step, ending where its mark ends.
        assert!(x(&view, 1) > 0.0 && x(&view, 1) < x(&view, 2));
        assert!((x(&view, 2) - style.list_indent).abs() < 1e-3);
    }

    #[test]
    fn a_page_of_two_columns_is_edited_as_one_wide_column_unless_the_printed_one_is_asked_for() {
        let mut two = style();
        two.page.columns = 2;
        let one = style();
        assert!((measure(&two) - measure(&one)).abs() < 1e-3);
        two.printed_columns = true;
        let printed = 0.5 * (measure(&one) - two.page.column_gap);
        assert!((measure(&two) - printed).abs() < 1e-3);
    }

    #[test]
    fn a_paragraph_after_a_paragraph_is_indented_as_the_page_indents_it() {
        let mut indented = style();
        indented.text.paragraph_indent = 20.0;
        let text = "# Title\n\nFirst one.\n\nSecond one.\n\n- an item\n\nThird one.\n";
        let view = editor_at(text, 0).lay_out(&indented, &mut FontBook::new());
        let at = |word: &str| x(&view, text.find(word).expect("the word"));
        assert!(at("First").abs() < 1e-3, "not after a heading");
        assert!((at("Second") - 20.0).abs() < 1e-3, "after a paragraph");
        assert!(at("Third").abs() < 1e-3, "not after a list");
        indented.text.indent_after_heading = true;
        let view = editor_at(text, 0).lay_out(&indented, &mut FontBook::new());
        let first = text.find("First").expect("the word");
        assert!(
            (x(&view, first) - 20.0).abs() < 1e-3,
            "after a heading when asked"
        );
        let mut flush = style();
        flush.text.paragraph_indent = 0.0;
        let plain = editor_at(text, 0).lay_out(&flush, &mut FontBook::new());
        assert!(x(&plain, text.find("Second").expect("the word")).abs() < 1e-3);
    }

    #[test]
    fn a_list_of_references_hangs_each_entry_beside_its_label() {
        let mut indented = style();
        indented.text.paragraph_indent = 20.0;
        let long = "words that run on ".repeat(12);
        let text =
            format!("## References\n\n**[1]** First {long}end.\n\n**[10]** Second {long}end.\n");
        let caret = |view: &NoteView, word: &str| {
            let at = text.find(word).expect("the word");
            view.caret(at).expect("a caret")
        };
        let mut kept = KeptBlocks::default();
        // The first entry alone, its label narrower, laid out a moment
        // before; a wider label moves it when the blocks are kept.
        let alone = format!("## References\n\n**[1]** First {long}end.\n");
        drop(Editor::new(&alone).lay_out_references_kept(
            &indented,
            &mut FontBook::new(),
            &mut Kept::default(),
            300.0,
            &mut kept,
        ));
        let view = Editor::new(&text).lay_out_references_kept(
            &indented,
            &mut FontBook::new(),
            &mut Kept::default(),
            300.0,
            &mut kept,
        );
        let (first, second) = (caret(&view, "First"), caret(&view, "Second"));
        assert!(first.x > 0.0, "the text stands past the labels");
        assert!(
            (first.x - second.x).abs() < 1e-3,
            "no entry is indented as a paragraph after another"
        );
        let start = text.find("Second").expect("the entry");
        let carets: Vec<_> = text[start..]
            .match_indices("words")
            .filter_map(|(at, _)| view.caret(start + at))
            .collect();
        assert!(
            carets.iter().any(|caret| caret.top > second.top),
            "the entry wraps"
        );
        let leftmost = carets.iter().map(|caret| caret.x).fold(f32::MAX, f32::min);
        assert!(
            (leftmost - second.x).abs() < 1e-3,
            "its lines begin where its text begins, not under the label: {leftmost} {}",
            second.x
        );
        let label = |n: usize| {
            view.items
                .iter()
                .filter_map(|item| match item {
                    Item::Text { origin, .. } => Some(*origin),
                    _ => None,
                })
                .filter(|origin| origin.0 < first.x && origin.1 > first.top)
                .nth(n)
                .map_or(f32::NAN, |origin| origin.0)
        };
        assert!(
            label(0) > label(1),
            "the labels are right-aligned: {} {}",
            label(0),
            label(1)
        );
        let plain = Editor::new(&text).lay_out_in(
            &indented,
            &mut FontBook::new(),
            &mut Kept::default(),
            None,
            300.0,
        );
        assert!(
            caret(&plain, "Second").x > caret(&plain, "First").x,
            "a note's paragraphs indent as before"
        );
    }

    #[test]
    fn a_blank_line_where_a_paragraph_would_begin_holds_the_cursor_at_its_indent() {
        let mut indented = style();
        indented.text.paragraph_indent = 20.0;
        let caret_x = |text: &str| {
            editor_at(text, text.len())
                .lay_out(&indented, &mut FontBook::new())
                .caret(text.len())
                .expect("a caret")
                .x
        };
        // One return continues the paragraph; the second begins the next.
        assert!(caret_x("First one.\n").abs() < 1e-3);
        assert!(caret_x("First one.\n\nSecond.\n").abs() < 1e-3);
        assert!((caret_x("First one.\n\n") - 20.0).abs() < 1e-3);
        assert!((caret_x("First one.\n\n\n") - 20.0).abs() < 1e-3);
        // After a list or with fenced code between, no paragraph is indented.
        assert!(caret_x("- an item\n\n").abs() < 1e-3);
        assert!(caret_x("First one.\n\n```\ncode\n```\n\n").abs() < 1e-3);
    }

    #[test]
    fn a_space_typed_at_the_end_of_a_paragraph_moves_the_cursor_on() {
        let word = view("Hello", 5).caret(5).expect("a caret").x;
        let one = view("Hello ", 6).caret(6).expect("a caret").x;
        let two = view("Hello  ", 7).caret(7).expect("a caret").x;
        assert!(one > word);
        assert!(
            (two - one - (one - word)).abs() < 1e-3,
            "each space as wide"
        );
        // Spaces within the paragraph are not its end: the word after them
        // holds the cursor, once.
        let within = view("Hello world", 6);
        assert_eq!(
            offsets(&within)
                .iter()
                .filter(|offset| **offset == 6)
                .count(),
            1
        );
        let math = view("a $x$", 0);
        assert_eq!(
            offsets(&math).iter().filter(|offset| **offset == 2).count(),
            1
        );
    }

    #[test]
    fn heading_marks_hide_and_the_title_starts_at_the_left() {
        let view = view("# Title\n\nx", 10);
        assert!(!offsets(&view).contains(&0));
        assert!(x(&view, 2).abs() < 1e-3);
    }

    #[test]
    fn a_selection_is_shown_on_each_line_it_covers() {
        let text = "one two three";
        let view = view(text, 0);
        let shown = view.selection(4, 7);
        assert_eq!(shown.len(), 1);
        assert!((shown[0].0 - x(&view, 4)).abs() < 1e-3);
        assert!((shown[0].2 - (x(&view, 7) - x(&view, 4))).abs() < 1e-3);
    }

    #[test]
    fn a_selection_within_a_window_is_the_part_of_it_on_the_lines_the_window_shows() {
        let text = "A line of words to select across.\n\n".repeat(40);
        let view = view(&text, 0);
        let whole = view.selection(5, text.len() - 5);
        let shown = 200.0..400.0;
        let within = view.selection_within(5, text.len() - 5, &shown);
        let reaching: Vec<_> = whole
            .iter()
            .copied()
            .filter(|(_, top, _, height)| top + height >= shown.start && *top <= shown.end)
            .collect();
        assert!(!within.is_empty() && within.len() < whole.len() / 2);
        assert_eq!(within, reaching);
    }

    #[test]
    fn vertical_motion_goes_by_the_lines_a_paragraph_wraps_into() {
        let text = "word ".repeat(120);
        let text = text.trim_end();
        let view = view(text, 0);
        let start = view.caret(7).expect("a caret");
        let below = view.vertical(7, true, start.x).expect("a line below");
        let caret = view.caret(below).expect("a caret");
        assert!(caret.top > start.top);
        assert!((caret.x - start.x).abs() < 20.0);
        assert_eq!(view.vertical(below, false, start.x), Some(7));
        let third = view.vertical(below, true, start.x).expect("a third line");
        assert_eq!(view.vertical(third, false, start.x), Some(below));
        assert_eq!(view.vertical(7, false, start.x), None);
        assert_eq!(view.vertical(text.len(), true, 0.0), None);
    }

    #[test]
    fn vertical_motion_steps_onto_a_blank_line_between_paragraphs() {
        let view = view("one\n\ntwo", 0);
        assert_eq!(view.vertical(1, true, x(&view, 1)), Some(4));
        assert_eq!(view.vertical(4, true, 0.0), Some(5));
    }

    /// The note `text`, with the cursor at `cursor`, laid out among a
    /// project of its own whose profile numbers equations.
    fn view_among(text: &str, cursor: Option<usize>) -> NoteView {
        view_among_with(text, cursor, &[])
    }

    /// As `view_among`, with `files` written into the project first.
    fn view_among_with(text: &str, cursor: Option<usize>, files: &[(&str, &str)]) -> NoteView {
        let root = tempfile::tempdir().expect("a temporary directory");
        std::fs::create_dir_all(root.path().join(".beresta/profiles")).expect("the anchor is made");
        std::fs::write(
            root.path().join(".beresta/profiles/article.toml"),
            "[equations]\nnumbered = true\n",
        )
        .expect("the profile is written");
        // The files come after, so one may be a profile of the test's own.
        for (name, contents) in files {
            let path = root.path().join(name);
            if let Some(folder) = path.parent() {
                std::fs::create_dir_all(folder).expect("the folder is made");
            }
            std::fs::write(path, contents).expect("the file is written");
        }
        std::fs::write(root.path().join("Note.md"), text).expect("the note is written");
        let project = Project::open(root.path(), None).expect("the project opens");
        let document = Document::read(&project).expect("it reads");
        let setting = Setting {
            project: &project,
            document: &document,
            // The note is the one whose source is its text.
            index: document
                .notes
                .iter()
                .position(|note| note.source == text)
                .unwrap_or(0),
        };
        let mut editor = Editor::new(text);
        if let Some(cursor) = cursor {
            editor.select(cursor, cursor);
            editor.set_has_cursor(true);
        }

        editor.lay_out_in(
            &style(),
            &mut FontBook::new(),
            &mut Kept::default(),
            Some(&setting),
            measure(&style()),
        )
    }

    /// Edits `text` among the project at `root` here and there, moving the
    /// cursor, typing, and taking back, and finds each layout from kept
    /// blocks the same as one set afresh.
    fn kept_layouts_match_fresh_ones(root: &std::path::Path, name: &str, step: usize) {
        let project = Project::open(root, None).expect("the project opens");
        let mut document = Document::read(&project).expect("it reads");
        let index = document
            .notes
            .iter()
            .position(|note| note.place.relative.to_string_lossy().ends_with(name))
            .expect("the note is in the document");
        let style = Style::from_profile(&project.profile).0;
        let width = measure(&style);
        let mut book = FontBook::new();
        let mut kept = KeptBlocks::default();
        let mut set = Kept::default();
        let mut editor = Editor::new(&document.notes[index].source.clone());
        editor.set_has_cursor(true);
        let mut compare = |editor: &Editor, document: &Document, what: &str| {
            let setting = Setting {
                project: &project,
                document,
                index,
            };
            let fresh = editor.lay_out_in(
                &style,
                &mut book,
                &mut Kept::default(),
                Some(&setting),
                width,
            );
            let reused = editor.lay_out_kept(
                &style,
                &mut book,
                &mut set,
                Some(&setting),
                width,
                &mut kept,
            );
            if fresh != reused {
                tell_difference(&fresh, &reused);
            }
            assert!(fresh == reused, "{name}: {what}");
        };
        let length = editor.text().len();
        let mut position = 0;
        while position < length {
            while !editor.text().is_char_boundary(position) {
                position += 1;
            }
            editor.select(position, position);
            compare(&editor, &document, &format!("the cursor at {position}"));
            editor.replace(position, position, "x");
            document.take_source(index, editor.text());
            compare(&editor, &document, &format!("x typed at {position}"));
            editor.replace(position, position + 1, "");
            document.take_source(index, editor.text());
            compare(&editor, &document, &format!("x taken back at {position}"));
            position += step;
        }
        // A new paragraph and a heading change what follows them: the
        // indent of the next paragraph, the numbers of later headings.
        for (part, typed) in [
            (3, "\n\n## A New Heading\n\n"),
            (2, "\n\nA new paragraph.\n\n"),
        ] {
            let at = (length / part..length)
                .find(|at| editor.text().is_char_boundary(*at))
                .unwrap_or(length);
            let at = editor.text()[at..]
                .find("\n\n")
                .map_or(length, |found| at + found);
            editor.replace(at, at, typed);
            document.take_source(index, editor.text());
            compare(&editor, &document, &format!("{typed:?} at {at}"));
            editor.select(0, 0);
            compare(&editor, &document, "the cursor at the start");
        }
        // A paragraph after a display comes to follow a paragraph, and is
        // indented, its text unchanged.
        if let Some(found) = editor.text().find("$$\n\n") {
            let at = found + 2;
            editor.replace(at, at, "\n\nA paragraph between.");
            document.take_source(index, editor.text());
            compare(&editor, &document, "a paragraph after a display");
        }
        // The column narrows, and every block is set again.
        let setting = Setting {
            project: &project,
            document: &document,
            index,
        };
        let narrow = 0.5 * width;
        let fresh = editor.lay_out_in(
            &style,
            &mut book,
            &mut Kept::default(),
            Some(&setting),
            narrow,
        );
        let reused = editor.lay_out_kept(
            &style,
            &mut book,
            &mut set,
            Some(&setting),
            narrow,
            &mut kept,
        );
        assert!(fresh == reused, "{name}: a narrower column");
    }

    /// Says where a fresh layout and a kept one first differ.
    fn tell_difference(fresh: &NoteView, reused: &NoteView) {
        let first_item = fresh
            .items
            .iter()
            .zip(&reused.items)
            .position(|(a, b)| a != b);
        let first_line = fresh
            .lines
            .iter()
            .zip(&reused.lines)
            .position(|(a, b)| a != b);
        eprintln!(
            "items {} {} first {first_item:?}; lines {} {} first {first_line:?}; height {} {}",
            fresh.items.len(),
            reused.items.len(),
            fresh.lines.len(),
            reused.lines.len(),
            fresh.height,
            reused.height
        );
        if let Some(n) = first_line {
            eprintln!("FRESH {:?}\nKEPT  {:?}", fresh.lines[n], reused.lines[n]);
        }
        if let Some(n) = first_item {
            eprintln!("FRESH {:?}\nKEPT  {:?}", fresh.items[n], reused.items[n]);
        }
    }

    #[test]
    fn a_layout_of_kept_blocks_is_the_layout_set_afresh() {
        let sample =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/projects/pendulum");
        for name in ["2. Small Oscillations.md", "b. A Gallery of Notation.md"] {
            kept_layouts_match_fresh_ones(&sample, name, 89);
        }
        let root = tempfile::tempdir().expect("a temporary directory");
        let library = "[[papers]]\nhandle = \"page-1993\"\ntitle = \"Information\"\nauthors = \"Don N. Page\"\nyear = 1993\n\n[[papers]]\nhandle = \"wilson-1974\"\ntitle = \"Confinement\"\nauthors = \"Kenneth Wilson\"\nyear = 1974\n";
        let files = [
            (
                ".beresta/profiles/article.toml",
                "[typography]\nparagraph_indent = \"1.5em\"\n[equations]\nnumbered = true\n[bibliography]\ncitation_style = \"numbered\"\n",
            ),
            (
                "+document.toml",
                "[document]\nreferences = \"+library.toml\"\n",
            ),
            ("+library.toml", library),
            (
                "1. First.md",
                "# First\n\nA word [@wilson-1974] here.\n\n## Before\n\nText.\n",
            ),
            (
                "2. Note.md",
                "# The Note\n\nA paragraph citing [@page-1993] and [@wilson-1974], with a note[^a].\n\nA second paragraph, indented, with $x^2$ and **bold *and italic*** text.\n\n## A Section\n\n$$\nE = m c^2\n$$\n\nAfter the display.\n\n> A quote\n> of two lines.\n\n- one\n- two [@page-1993]\n\n| a | b |\n| - | - |\n| 1 | 2 |\n\n```\ncode\n```\n\n### Deeper\n\nThe end[^b].\n\n[^a]: The first note.\n\n[^b]: The second.\n",
            ),
        ];
        for (name, contents) in files {
            let path = root.path().join(name);
            std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder is made");
            std::fs::write(path, contents).expect("the file is written");
        }
        kept_layouts_match_fresh_ones(root.path(), "2. Note.md", 3);
    }

    fn texts(view: &NoteView) -> String {
        view.items
            .iter()
            .filter_map(|item| match item {
                Item::Text { run, .. } => Some(&*run.text),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn among_its_project_a_display_equation_is_numbered() {
        let view = view_among("$$\nx = 1\n$$\n", None);
        assert!(texts(&view).contains("(1)"), "{}", texts(&view));
        // The equation is one step for the cursor, then the empty last line.
        assert_eq!(offsets(&view), [0, 11, 12]);
        let alone = self::view("$$\nx = 1\n$$\n", 20);
        assert!(!texts(&alone).contains("(1)"));
    }

    #[test]
    fn an_image_alone_in_its_paragraph_is_drawn_until_the_cursor_enters_it() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"/>"#;
        let files = [("+figures/band.svg", svg)];
        let has_image = |view: &NoteView| {
            view.items
                .iter()
                .any(|item| matches!(item, Item::Image { .. }))
        };
        for text in [
            "Text.\n\n![[band.svg]]\n\nMore.\n",
            "Text.\n\n![A band](band.svg)\n\nMore.\n",
        ] {
            let drawn = view_among_with(text, None, &files);
            assert!(has_image(&drawn), "{text}");
            assert!(!texts(&drawn).contains("band"), "{}", texts(&drawn));
            let start = text.find('!').expect("there");
            let editing = view_among_with(text, Some(start + 3), &files);
            assert!(!has_image(&editing) && texts(&editing).contains("band.svg"));
        }
        let among_words = view_among_with("See ![[band.svg]] here.\n", None, &files);
        assert!(!has_image(&among_words));
    }

    #[test]
    fn a_click_anywhere_on_a_drawn_citation_or_math_enters_it_at_its_start() {
        let text = "$$\nx = 1\n$$\n{#one}\n\nSee [@eq:one] and $a + b + c$ here.\n";
        let drawn = view_among(text, None);
        let line = drawn
            .lines
            .iter()
            .find(|line| line.constructs.len() == 2)
            .expect("the line with the citation and the math");
        let middle = line.top + 0.5 * line.height;
        for (construct, source) in line.constructs.iter().zip(["[@eq:one]", "$a + b"]) {
            let start = text.find(source).expect("there");
            let near_end = construct.right - 0.5;
            assert_eq!(drawn.hit(construct.left + 0.5, middle), start);
            assert_eq!(drawn.hit(near_end, middle), start, "{source}");
        }
    }

    #[test]
    fn a_reference_prints_what_it_names_until_the_cursor_enters_it() {
        let text = "$$\nx = 1\n$$\n{#one}\n\nSee [@eq:one] here.\n";
        let cited = text.find("[@").expect("the citation");
        let drawn = view_among(text, None);
        assert!(!texts(&drawn).contains("@eq"), "{}", texts(&drawn));
        assert_eq!(texts(&drawn).matches("(1)").count(), 2, "{}", texts(&drawn));
        let stops = offsets(&drawn);
        assert!(stops.contains(&cited) && stops.contains(&(cited + "[@eq:one]".len())));
        assert!(!stops.contains(&(cited + 3)));
        let editing = view_among(text, Some(cited + 3));
        assert!(texts(&editing).contains("@eq:one"));
        let opening = view_among("$$\nx = 1\n$$\n{#one}\n\n[@eq:one] opens it.\n", Some(38));
        assert!(!texts(&opening).contains("@eq"), "{}", texts(&opening));
    }

    #[test]
    fn a_table_is_drawn_whole_and_shown_as_source_while_the_cursor_is_in_it() {
        let table = "| a | b |\n|---|---|\n| 1 | 2 |\n";
        let drawn = view_among(table, None);
        assert_eq!(drawn.lines.len(), 2);
        assert_eq!(offsets(&drawn), [0, table.len() - 1, table.len()]);
        assert!(texts(&drawn).contains('a') && !texts(&drawn).contains('|'));
        let editing = view_among(table, Some(3));
        assert!(editing.lines.len() >= 3);
        assert!(texts(&editing).contains('|'));
    }

    #[test]
    fn an_empty_note_has_a_line_for_the_cursor() {
        let view = view("", 0);
        assert_eq!(view.lines.len(), 1);
        assert!(view.caret(0).is_some());
    }

    #[test]
    fn a_heading_shows_the_number_its_profile_gives_it_and_the_cursor_steps_over_it() {
        let text = "# Title\n\n## First\n\n## Second\n\nText.\n";
        let profile = "[typography.headings]\nsection_numbered = true\n\
            section_number_style = \"upper-roman\"\nnumber_suffix_text = \". \"\n";
        let files = [(".beresta/profiles/article.toml", profile)];
        let drawn = view_among_with(text, None, &files);
        let shown = texts(&drawn);
        assert!(shown.contains("I.First"), "{shown}");
        assert!(shown.contains("II.Second"), "{shown}");
        let second = text.find("Second").expect("the heading");
        let stops = offsets(&drawn);
        assert!(
            !stops
                .iter()
                .any(|stop| *stop > second - 4 && *stop < second)
        );
        let number = drawn
            .items
            .iter()
            .find_map(|item| match item {
                Item::Text { origin, run } if &*run.text == "II." => Some(origin.0 + run.width()),
                _ => None,
            })
            .expect("the number is drawn");
        assert!(
            x(&drawn, second) >= number - 1e-3,
            "the cursor stands after it"
        );
        let editing = view_among_with(text, Some(second + 2), &files);
        let shown = texts(&editing);
        assert!(shown.contains("##II.Second"), "{shown}");
        let plain = view_among_with(text, None, &[]);
        assert!(
            !texts(&plain).contains("I."),
            "a profile that does not number"
        );
    }

    #[test]
    fn a_footnote_prints_its_number_counted_through_the_document_until_the_cursor_enters_it() {
        let earlier = "An aside[^x], another[^y].\n\n[^x]: X.\n\n[^y]: Y.\n";
        let text = "A claim[^a], an earlier one[^y], a third[^b].\n\n[^a]: First, with $x$.\n";
        let files = [("1. Earlier.md", earlier)];
        let drawn = view_among_with(text, None, &files);
        let shown = texts(&drawn);
        assert!(shown.contains("claim3"), "{shown}");
        assert!(shown.contains("one2"), "{shown}");
        assert!(shown.contains("third4"), "{shown}");
        assert!(shown.contains("3First"), "{shown}");
        assert!(!shown.contains("[^"), "{shown}");
        let runs = |view: &NoteView| -> Vec<(f32, f32, String)> {
            view.items
                .iter()
                .filter_map(|item| match item {
                    Item::Text { origin, run } => Some((origin.1, run.size, run.text.to_string())),
                    _ => None,
                })
                .collect()
        };
        let foot = runs(&drawn)
            .iter()
            .find(|(_, _, text)| text.contains("First"))
            .map(|(y, _, _)| *y)
            .expect("the footnote's text");
        let largest = runs(&drawn)
            .iter()
            .filter(|(y, _, _)| (y - foot).abs() < 1.0)
            .map(|(_, size, _)| *size)
            .fold(0.0, f32::max);
        assert!(
            largest < style().text.size,
            "the footnote's math is set small too"
        );
        let mark = text.find("[^a]").expect("the mark");
        let stops = offsets(&drawn);
        assert!(stops.contains(&mark) && stops.contains(&(mark + 4)));
        assert!(!stops.contains(&(mark + 2)), "the mark is one step");
        let editing = view_among_with(text, Some(mark + 2), &files);
        assert!(texts(&editing).contains("[^a]"));
        let definition = text.find("[^a]:").expect("the definition");
        let defining = view_among_with(text, Some(definition + 2), &files);
        assert!(texts(&defining).contains("[^a]:"), "{}", texts(&defining));
        let inside = view_among_with(text, Some(definition + 8), &files);
        assert!(
            texts(&inside).contains("3First"),
            "the text is edited beside its number"
        );
    }
}
