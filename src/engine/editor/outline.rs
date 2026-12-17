//! A note's outline: its headings, in order, each with its level and where
//! it is written.

use crate::document::format::syntax::{SyntaxKind, SyntaxNode};

/// A heading of a note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heading {
    /// Its level, 1 for `#`.
    pub level: u8,
    /// Its title, as written, without its marks.
    pub title: String,
    /// Where it begins in the note.
    pub offset: usize,
}

/// The headings of `text`, whose syntax tree is `tree`, in order.
#[must_use]
pub fn headings(text: &str, tree: &SyntaxNode) -> Vec<Heading> {
    let mut found = Vec::new();
    collect(text, tree, &mut found);

    found
}

/// The heading among `headings` the source position `offset` falls under:
/// the last to begin at or before it.
#[must_use]
pub fn current(headings: &[Heading], offset: usize) -> Option<usize> {
    headings
        .iter()
        .rposition(|heading| heading.offset <= offset)
}

fn collect(text: &str, node: &SyntaxNode, found: &mut Vec<Heading>) {
    match node.kind {
        SyntaxKind::AtxHeading(level) | SyntaxKind::SetextHeading(level) => {
            let written = text.get(node.span.range()).unwrap_or_default();
            // A setext heading's underline is its second line.
            let line = written.lines().next().unwrap_or_default();
            let title = line
                .trim()
                .trim_start_matches('#')
                .trim_end_matches('#')
                .trim();
            found.push(Heading {
                level,
                title: title.to_owned(),
                offset: node.span.start,
            });
        }
        _ => {
            for child in &node.children {
                collect(text, child, found);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::format::parse;

    #[test]
    fn a_note_is_outlined_by_its_headings_and_the_cursor_falls_under_one() {
        let text = "Before.\n\n# The Field #\n\nWords.\n\n## Its $A$\n\n> # Not quoted away\n\n\
                    Under\n-----\n";
        let outline = headings(text, &parse(text));
        let titles: Vec<(u8, &str)> = outline
            .iter()
            .map(|heading| (heading.level, heading.title.as_str()))
            .collect();
        assert_eq!(
            titles,
            [
                (1, "The Field"),
                (2, "Its $A$"),
                (1, "Not quoted away"),
                (2, "Under")
            ]
        );
        assert_eq!(outline[1].offset, text.find("## Its").expect("it"));
        assert_eq!(current(&outline, 0), None);
        assert_eq!(current(&outline, text.find("Words").expect("it")), Some(0));
        assert_eq!(current(&outline, outline[1].offset), Some(1));
        assert_eq!(current(&outline, text.len()), Some(3));
    }
}
