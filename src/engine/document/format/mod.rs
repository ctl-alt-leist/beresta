//! The source format: parsing, settings groups, and directives.
//!
//! The parser keeps every character, marks included, with its span, because
//! the editor hides and reveals markup in place. The format is specified in
//! `docs/2. Developer Guide/4. Source Format.md` and pinned by `tests/conformance/`.

pub(crate) mod blocks;
pub mod directives;
pub(crate) mod inlines;
pub(crate) mod lines;
pub mod lint;
pub mod settings;
pub(crate) mod syntax;
pub mod wrap;

use crate::document::format::lines::Line;
use crate::document::format::syntax::{Span, SyntaxKind, SyntaxNode};

/// The syntax tree of a note's source.
#[must_use]
pub fn parse(source: &str) -> SyntaxNode {
    let lines = Line::split(source);
    let blocks = blocks::parse_blocks(&lines);

    SyntaxNode::with_children(SyntaxKind::Document, Span::new(0, source.len()), blocks)
}
