//! Jumps: the cursor sent to the next or the last landmark of a kind, a
//! word, a paragraph, a display equation, or a heading of a level or above.

use crate::document::format::syntax::{SyntaxKind, SyntaxNode};
use crate::editor::selection::Selection;
use crate::editor::text;
use crate::editor::{Editor, Transaction};

/// What a jump goes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landmark {
    /// The start of a word.
    Word,
    /// The first line of a paragraph or any other block.
    Paragraph,
    /// The start of a display equation.
    Equation,
    /// The start of a heading of this level or above, `1` the highest.
    Heading(u8),
}

impl Editor {
    /// Sends the cursor to the next `landmark` after it, or with `forward`
    /// false the last before it; false when there is none, and the cursor
    /// stays.
    pub(crate) fn jump(&mut self, landmark: Landmark, forward: bool) -> bool {
        let head = self.selection.main().head;
        let places = landmarks(&self.text, &self.tree, landmark);
        let target = if forward {
            places.into_iter().find(|place| *place > head)
        } else {
            places.into_iter().rev().find(|place| *place < head)
        };
        if let Some(place) = target {
            self.set_has_cursor(true);
            self.dispatch(Transaction::select(Selection::cursor(place)));
        }

        target.is_some()
    }
}

/// Where the landmarks of a kind begin in `source`, in order.
fn landmarks(source: &str, tree: &SyntaxNode, landmark: Landmark) -> Vec<usize> {
    match landmark {
        Landmark::Word => word_starts(source),
        Landmark::Paragraph => paragraph_starts(source),
        Landmark::Equation => {
            let mut starts = Vec::new();
            collect(tree, &mut starts, &|kind| kind == SyntaxKind::BlockMath);
            starts
        }
        Landmark::Heading(level) => {
            let mut starts = Vec::new();
            collect(tree, &mut starts, &|kind| match kind {
                SyntaxKind::AtxHeading(own) | SyntaxKind::SetextHeading(own) => own <= level,
                _ => false,
            });
            starts
        }
    }
}

/// Where each word begins: a word character after anything else.
fn word_starts(source: &str) -> Vec<usize> {
    let mut previous_is_word = false;
    source
        .char_indices()
        .filter_map(|(at, character)| {
            let is_word = text::is_word_char(character);
            let starts = is_word && !previous_is_word;
            previous_is_word = is_word;
            starts.then_some(at)
        })
        .collect()
}

/// Where each paragraph begins: a line with text after a blank line, or
/// the first such line of the note.
pub(crate) fn paragraph_starts(source: &str) -> Vec<usize> {
    let mut after_blank = true;
    text::lines(source)
        .filter_map(|line| {
            let is_blank = line.text(source).trim().is_empty();
            let starts = !is_blank && after_blank;
            after_blank = is_blank;
            starts.then_some(line.from)
        })
        .collect()
}

/// Gathers the starts of the nodes under `node` whose kind `wanted`
/// accepts, in order.
fn collect(node: &SyntaxNode, into: &mut Vec<usize>, wanted: &dyn Fn(SyntaxKind) -> bool) {
    if wanted(node.kind) {
        into.push(node.span.start);
    }
    for child in &node.children {
        collect(child, into, wanted);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::testing::{editor, marked};
    use crate::editor::{Command, Keyboard};

    fn jumped(text: &str, landmark: Landmark, forward: bool) -> String {
        let mut editor = editor(text);
        editor.run(Command::Jump { landmark, forward });
        marked(&editor)
    }

    #[test]
    fn a_jump_goes_to_the_next_or_the_last_word() {
        assert_eq!(
            jumped("one t|wo, three", Landmark::Word, true),
            "one two, |three"
        );
        assert_eq!(
            jumped("one t|wo, three", Landmark::Word, false),
            "one |two, three"
        );
        assert_eq!(jumped("one two|", Landmark::Word, true), "one two|");
    }

    #[test]
    fn a_jump_goes_to_the_next_or_the_last_paragraph() {
        let text = "First\nstill |first.\n\nSecond.\n\n\nThird.";
        assert_eq!(
            jumped(text, Landmark::Paragraph, true),
            "First\nstill first.\n\n|Second.\n\n\nThird."
        );
        assert_eq!(
            jumped(text, Landmark::Paragraph, false),
            "|First\nstill first.\n\nSecond.\n\n\nThird."
        );
    }

    #[test]
    fn a_jump_goes_to_display_equations_and_passes_inline_math() {
        let text = "A |$x$ here.\n\n$$\ny = 1\n$$\n\nThen $z$.\n\n$$\nw\n$$";
        assert_eq!(
            jumped(text, Landmark::Equation, true),
            "A $x$ here.\n\n|$$\ny = 1\n$$\n\nThen $z$.\n\n$$\nw\n$$"
        );
        let mut twice = editor(text);
        for _ in 0..2 {
            twice.run(Command::Jump {
                landmark: Landmark::Equation,
                forward: true,
            });
        }
        assert!(marked(&twice).ends_with("|$$\nw\n$$"), "{}", marked(&twice));
    }

    #[test]
    fn a_heading_jump_stops_at_its_level_and_above() {
        let text = "# One\n\n|Text.\n\n### Deep\n\n## Two\n\n# Three";
        assert_eq!(
            jumped(text, Landmark::Heading(2), true),
            "# One\n\nText.\n\n### Deep\n\n|## Two\n\n# Three"
        );
        assert_eq!(
            jumped(text, Landmark::Heading(3), true),
            "# One\n\nText.\n\n|### Deep\n\n## Two\n\n# Three"
        );
        assert_eq!(
            jumped(text, Landmark::Heading(1), false),
            "|# One\n\nText.\n\n### Deep\n\n## Two\n\n# Three"
        );
    }

    #[test]
    fn the_jump_keys_go_forward_and_with_shift_back() {
        assert_eq!(
            Command::for_jump("w", false, Keyboard::Apple),
            Some(Command::Jump {
                landmark: Landmark::Word,
                forward: true
            })
        );
        assert_eq!(
            Command::for_jump("P", true, Keyboard::Apple),
            Some(Command::Jump {
                landmark: Landmark::Paragraph,
                forward: false
            })
        );
        assert_eq!(
            Command::for_jump("3", false, Keyboard::Apple),
            Some(Command::Jump {
                landmark: Landmark::Heading(3),
                forward: true
            })
        );
        assert_eq!(Command::for_jump("#", true, Keyboard::Apple), None);
        assert_eq!(Command::for_jump("7", false, Keyboard::Apple), None);
    }

    #[test]
    fn a_pc_jumps_by_equation_and_heading_and_moves_by_word_and_paragraph_otherwise() {
        assert_eq!(Command::for_jump("w", false, Keyboard::Pc), None);
        assert_eq!(Command::for_jump("p", true, Keyboard::Pc), None);
        assert_eq!(
            Command::for_jump("m", true, Keyboard::Pc),
            Some(Command::Jump {
                landmark: Landmark::Equation,
                forward: false
            })
        );
        assert_eq!(
            Command::for_jump("2", false, Keyboard::Pc),
            Some(Command::Jump {
                landmark: Landmark::Heading(2),
                forward: true
            })
        );
    }
}
