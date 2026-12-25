//! The document model: what a note says, apart from how it is written or shown.
//!
//! Notes lower to typed blocks and inlines that keep their source spans; the
//! resolution numbers sections, equations, and figures through the project
//! and resolves references and citations.

pub(crate) mod document;
pub(crate) mod lower;
pub(crate) mod numbering;

use crate::document::format::directives::Fence;
use crate::document::format::settings::Settings;
use crate::document::format::syntax::Span;

pub use document::{CitationStyle, Document, DocumentNote};
pub use lower::{read_note, read_parsed_note};

/// A note's model: its blocks, in order.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    /// The blocks at the top of the note.
    pub blocks: Vec<Block>,
}

impl Note {
    /// Every block of the note in reading order, containers before their contents.
    #[must_use]
    pub fn each_block(&self) -> Vec<&Block> {
        let mut blocks = Vec::new();
        collect_blocks(&self.blocks, &mut blocks);

        blocks
    }
}

fn collect_blocks<'a>(blocks: &'a [Block], into: &mut Vec<&'a Block>) {
    for block in blocks {
        into.push(block);
        match &block.kind {
            BlockKind::Quote { blocks } => collect_blocks(blocks, into),
            BlockKind::List { items, .. } => {
                for item in items {
                    collect_blocks(item, into);
                }
            }
            _ => {}
        }
    }
}

/// A block and where it is written.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    /// Where the block is in the note.
    pub span: Span,
    /// What it is.
    pub kind: BlockKind,
}

/// How a table column is aligned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alignment {
    /// As the text runs.
    Default,
    /// To the left.
    Left,
    /// Centered.
    Center,
    /// To the right.
    Right,
}

/// What a block is.
#[derive(Clone, Debug, PartialEq)]
pub enum BlockKind {
    /// A heading at its level in the note, 1 to 6.
    Heading {
        /// The level as written; the project moves it down by the note's place.
        level: u8,
        /// Its text.
        content: Vec<Inline>,
    },
    /// A paragraph.
    Paragraph {
        /// Its text.
        content: Vec<Inline>,
    },
    /// A display equation: a `$$` block opening a line at the top of the note.
    Equation {
        /// The TeX of each `$$…$$` in the block, usually one.
        equations: Vec<String>,
        /// Its handle and settings.
        settings: Settings,
    },
    /// Displayed math inside a container, which takes no number nor settings.
    DisplayMath {
        /// The TeX of each `$$…$$` in the block.
        equations: Vec<String>,
    },
    /// A `::: figure` directive.
    Figure {
        /// The image the figure shows, as written.
        image: String,
        /// The caption, read as inline text.
        caption: Vec<Inline>,
        /// The body as written, which the caption is read from.
        body: String,
        /// Its handle and settings.
        settings: Settings,
    },
    /// Any other directive.
    Directive {
        /// `:::` or `::`.
        fence: Fence,
        /// Its kind word.
        name: String,
        /// The rest of its opening line.
        argument: String,
        /// Its handle and settings.
        settings: Settings,
        /// The text of its body, for its kind to read.
        body: String,
    },
    /// A list.
    List {
        /// Whether it is numbered.
        ordered: bool,
        /// The number of its first item.
        start: u32,
        /// The blocks of each item.
        items: Vec<Vec<Block>>,
    },
    /// A blockquote.
    Quote {
        /// The blocks it holds.
        blocks: Vec<Block>,
    },
    /// Code, fenced or indented.
    Code {
        /// The language named after the fence, or empty.
        language: String,
        /// The code.
        text: String,
    },
    /// A table.
    Table {
        /// Each column's alignment.
        alignments: Vec<Alignment>,
        /// The header row's cells.
        header: Vec<Vec<Inline>>,
        /// The body rows' cells.
        rows: Vec<Vec<Vec<Inline>>>,
    },
    /// A footnote's definition.
    Footnote {
        /// Its label.
        label: String,
        /// Its text.
        content: Vec<Inline>,
    },
    /// A thematic break.
    Rule,
    /// Raw HTML.
    Html {
        /// The HTML.
        html: String,
    },
    /// A `$$` or `:::` block that never closes: its text, shown as written.
    Unclosed {
        /// The block's text.
        text: String,
    },
}

/// An inline and where it is written.
#[derive(Clone, Debug, PartialEq)]
pub struct Inline {
    /// Where the inline is in the note.
    pub span: Span,
    /// What it is.
    pub kind: InlineKind,
}

/// What an inline is.
#[derive(Clone, Debug, PartialEq)]
pub enum InlineKind {
    /// Text.
    Text(String),
    /// Emphasized content.
    Emphasis(Vec<Inline>),
    /// Strongly emphasized content.
    Strong(Vec<Inline>),
    /// Struck-out content.
    Strike(Vec<Inline>),
    /// Code.
    Code(String),
    /// Math: TeX, and whether it is displayed (`$$` within a line).
    Math {
        /// The TeX.
        tex: String,
        /// Whether it is displayed.
        display: bool,
    },
    /// A link.
    Link {
        /// Where it goes.
        url: String,
        /// What it shows.
        content: Vec<Inline>,
    },
    /// An image, written `![alt](source)` or embedded `![[source]]`.
    Image {
        /// The image's path or address.
        source: String,
        /// Its description.
        alt: String,
    },
    /// A link to another note.
    WikiLink {
        /// The note's name.
        target: String,
        /// What it shows.
        content: Vec<Inline>,
    },
    /// Citations and references, `[@key; @eq:gauss]`.
    Cite(Vec<String>),
    /// A footnote reference.
    FootnoteReference(String),
    /// Raw HTML.
    Html(String),
    /// A line break kept in the text.
    Break,
}

/// What a reference calls a block: `eq:` and its handle, or `fig:` and its
/// handle or, without one, its image's file stem. Other blocks cannot be
/// referenced.
#[must_use]
pub fn reference_key(block: &Block) -> Option<String> {
    let key = match &block.kind {
        BlockKind::Equation { settings, .. } => settings
            .handle
            .as_ref()
            .map(|handle| format!("eq:{handle}")),
        BlockKind::Figure {
            image, settings, ..
        } => {
            let name = settings
                .handle
                .clone()
                .unwrap_or_else(|| file_stem(image).to_owned());
            Some(format!("fig:{name}"))
        }
        _ => None,
    };

    key
}

/// A path's last part without its extension: `+figures/ray-fiber.png` gives `ray-fiber`.
#[must_use]
pub fn file_stem(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    let stem = match name.rfind('.') {
        Some(dot) if dot > 0 => &name[..dot],
        _ => name,
    };

    stem
}

/// The keys of a citation's text, `@a; @eq:gauss`: bibliography keys and
/// references into the document, in order, without trailing punctuation.
#[must_use]
pub fn citation_keys(inner: &str) -> Vec<String> {
    let is_key_character =
        |character: char| character.is_alphanumeric() || "_:.#$%&+?<>~/-".contains(character);
    let keys = inner
        .split('@')
        .skip(1)
        .map(|rest| {
            let length = rest
                .find(|character: char| !is_key_character(character))
                .unwrap_or(rest.len());
            rest[..length]
                .trim_end_matches(['.', ',', ';', ':'])
                .to_owned()
        })
        .filter(|key| !key.is_empty())
        .collect();

    keys
}

/// The image a paragraph holds when it holds nothing else, as an embed
/// `![[name]]` or `![alt](name)` on a line of its own does.
#[must_use]
pub fn lone_image(content: &[Inline]) -> Option<&str> {
    let mut images = content.iter().filter(|inline| match &inline.kind {
        InlineKind::Text(text) => !text.trim().is_empty(),
        _ => true,
    });
    let first = images.next();
    let image = match (first.map(|inline| &inline.kind), images.next()) {
        (Some(InlineKind::Image { source, .. }), None) => Some(source.as_str()),
        _ => None,
    };

    image
}
