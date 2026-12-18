//! Live preview: which constructs show rendered and which as source, and
//! which markup is hidden. The rule is the same for every construct: if no
//! selection range touches it, it shows rendered; if one does, its source
//! shows. Block constructs go by whole lines, so a cursor anywhere on a
//! display block's lines reveals all of it. With the cursor put down
//! nothing is touched and the note reads fully rendered, and while a
//! pointer button is held the preview stays as it was, so the text under
//! the pointer does not shift mid-gesture.

use std::ops::Range;

use crate::document::format::syntax::{SyntaxKind, SyntaxNode};
use crate::editor::Editor;
use crate::editor::text;

/// How a construct shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// Drawn as the document would print it.
    Rendered,
    /// Its source shows, for editing.
    Source,
}

/// A construct and how it shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    /// What it is.
    pub kind: SyntaxKind,
    /// Where it is.
    pub span: Range<usize>,
    /// How it shows.
    pub look: Look,
}

/// What the preview draws: each construct the rule decides, the markup
/// hidden around rendered text, and the blank lines between blocks that
/// collapse to the paragraph spacing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preview {
    /// The constructs, in source order.
    pub shown: Vec<Shown>,
    /// Source hidden from view: marks around rendered text, in source
    /// order, none overlapping.
    pub hidden: Vec<Range<usize>>,
    /// Where each collapsed blank line starts.
    pub collapsed: Vec<usize>,
}

impl Preview {
    /// How the construct of `kind` starting at `start` shows, if it is one.
    #[must_use]
    pub fn look_at(&self, kind: SyntaxKind, start: usize) -> Option<Look> {
        self.shown
            .iter()
            .find(|shown| shown.kind == kind && shown.span.start == start)
            .map(|shown| shown.look)
    }

    /// The hidden range `position` is in, if it is hidden.
    #[must_use]
    pub fn hidden_at(&self, position: usize) -> Option<&Range<usize>> {
        let after = self.hidden.partition_point(|range| range.start <= position);

        after
            .checked_sub(1)
            .and_then(|n| self.hidden.get(n))
            .filter(|range| position < range.end)
    }

    /// Whether the text from `from` to `to` is hidden.
    #[must_use]
    pub fn is_hidden(&self, from: usize, to: usize) -> bool {
        self.hidden
            .iter()
            .any(|range| range.start <= from && range.end >= to)
    }
}

struct Builder<'a> {
    editor: &'a Editor,
    preview: Preview,
}

impl Builder<'_> {
    fn text(&self) -> &str {
        self.editor.text()
    }

    /// Whether a selection range touches the text, with the cursor up.
    fn touches(&self, from: usize, to: usize) -> bool {
        self.editor.has_cursor() && self.editor.shown.touches(from, to)
    }

    /// Whether a selection range touches the lines the text is on.
    fn touches_lines(&self, from: usize, to: usize) -> bool {
        let first = text::line_ends(self.text(), from).0;
        let last = text::line_ends(self.text(), to).1;

        self.touches(first, last)
    }

    fn show(&mut self, node: &SyntaxNode, rendered: bool) {
        self.preview.shown.push(Shown {
            kind: node.kind,
            span: node.span.range(),
            look: if rendered {
                Look::Rendered
            } else {
                Look::Source
            },
        });
    }

    fn hide(&mut self, from: usize, to: usize) {
        if to > from {
            self.preview.hidden.push(from..to);
        }
    }

    /// Hides from `from` to `to` and the spaces after it on its line, as
    /// after `#` or `>`.
    fn hide_with_trailing_space(&mut self, from: usize, to: usize) {
        let line_end = text::line_ends(self.text(), to).1;
        let spaces = self.text()[to..line_end]
            .bytes()
            .take_while(|byte| *byte == b' ')
            .count();
        self.hide(from, to + spaces);
    }

    /// Visits `node`, then its children unless the node took them.
    fn visit(&mut self, node: &SyntaxNode, parent: Option<SyntaxKind>) {
        let descend = match node.kind {
            SyntaxKind::Emphasis
            | SyntaxKind::Strong
            | SyntaxKind::Strikethrough
            | SyntaxKind::InlineCode
            | SyntaxKind::InlineMath
            | SyntaxKind::Link
            | SyntaxKind::Image
            | SyntaxKind::Citation
            | SyntaxKind::FootnoteReference
            | SyntaxKind::Embed
            | SyntaxKind::Autolink
            | SyntaxKind::WikiLink
            | SyntaxKind::Escape => self.inline(node),
            _ => self.block(node, parent),
        };
        if descend {
            for child in &node.children {
                self.visit(child, Some(node.kind));
            }
        }
    }

    /// Decides a block construct, or a block's mark; true to visit its
    /// children.
    fn block(&mut self, node: &SyntaxNode, parent: Option<SyntaxKind>) -> bool {
        let span = node.span;

        match node.kind {
            SyntaxKind::AtxHeading(_) | SyntaxKind::SetextHeading(_) => {
                let rendered = !self.touches_lines(span.start, span.end);
                self.show(node, rendered);
                if rendered {
                    for mark in node.children_of(SyntaxKind::HeadingMark) {
                        self.hide_with_trailing_space(mark.span.start, mark.span.end);
                    }
                }
                true
            }
            SyntaxKind::BlockMath => {
                let marks: Vec<&SyntaxNode> = node.children_of(SyntaxKind::MathMark).collect();
                let inner_from = marks.first().map_or(span.start, |mark| mark.span.end);
                let inner_to = marks.get(1).map_or(span.end, |mark| mark.span.start);
                let has_math = !text::slice(self.text(), inner_from, inner_to)
                    .trim()
                    .is_empty();
                let rendered = has_math && !self.touches_lines(span.start, span.end);
                self.show(node, rendered);
                false
            }
            SyntaxKind::UnclosedBlockMath | SyntaxKind::UnclosedDirective => {
                self.show(node, false);
                false
            }
            SyntaxKind::QuoteMark => {
                if !self.touches_lines(span.start, span.end) {
                    self.hide_with_trailing_space(span.start, span.end);
                }
                false
            }
            SyntaxKind::ListMark => {
                let is_bullet = parent == Some(SyntaxKind::BulletList);
                let rendered = is_bullet && !self.touches(span.start, span.end + 1);
                self.show(node, rendered);
                false
            }
            SyntaxKind::ListItem => {
                // An item's mark shows by the kind of list the item is in.
                for child in &node.children {
                    let context = if child.kind == SyntaxKind::ListMark {
                        parent
                    } else {
                        Some(node.kind)
                    };
                    self.visit(child, context);
                }
                false
            }
            SyntaxKind::FencedCode
            | SyntaxKind::IndentedCode
            | SyntaxKind::Rule
            | SyntaxKind::HtmlBlock
            | SyntaxKind::Table
            | SyntaxKind::Directive
            | SyntaxKind::DirectiveLine => {
                let rendered = !self.touches_lines(span.start, span.end);
                self.show(node, rendered);
                false
            }
            SyntaxKind::FootnoteDefinition => {
                let label = node
                    .child(SyntaxKind::ReferenceMark)
                    .map_or(span.start..span.start, |mark| mark.span.range());
                let rendered = !self.touches(label.start, label.end);
                self.show(node, rendered);
                true
            }
            _ => true,
        }
    }

    /// Decides an inline construct; true to visit its children.
    fn inline(&mut self, node: &SyntaxNode) -> bool {
        let span = node.span;

        match node.kind {
            SyntaxKind::Emphasis
            | SyntaxKind::Strong
            | SyntaxKind::Strikethrough
            | SyntaxKind::InlineCode => {
                let rendered = !self.touches(span.start, span.end);
                self.show(node, rendered);
                if rendered {
                    for mark in node.children.iter().filter(|child| child.kind.is_mark()) {
                        self.hide(mark.span.start, mark.span.end);
                    }
                }
                true
            }
            SyntaxKind::InlineMath => {
                let width = node
                    .child(SyntaxKind::MathMark)
                    .map_or(1, |mark| mark.span.end - mark.span.start);
                let tex = text::slice(
                    self.text(),
                    span.start + width,
                    span.end.saturating_sub(width),
                );
                let rendered = !self.touches(span.start, span.end) && !tex.trim().is_empty();
                self.show(node, rendered);
                false
            }
            SyntaxKind::Link => {
                let marks: Vec<&SyntaxNode> = node.children_of(SyntaxKind::LinkMark).collect();
                let rendered = marks.len() >= 2 && !self.touches(span.start, span.end);
                self.show(node, rendered);
                if rendered {
                    self.hide(marks[0].span.start, marks[0].span.end);
                    self.hide(marks[1].span.start, span.end);
                }
                rendered
            }
            SyntaxKind::Image
            | SyntaxKind::Citation
            | SyntaxKind::FootnoteReference
            | SyntaxKind::Embed
            | SyntaxKind::Autolink => {
                let rendered = !self.touches(span.start, span.end);
                self.show(node, rendered);
                false
            }
            SyntaxKind::WikiLink => {
                let marks: Vec<&SyntaxNode> = node.children_of(SyntaxKind::ReferenceMark).collect();
                let rendered = marks.len() == 2 && !self.touches(span.start, span.end);
                self.show(node, rendered);
                if rendered {
                    let inner = &self.text()[marks[0].span.end..marks[1].span.start];
                    let shown_from = inner
                        .find('|')
                        .map_or(marks[0].span.end, |bar| marks[0].span.end + bar + 1);
                    self.hide(marks[0].span.start, shown_from);
                    self.hide(marks[1].span.start, marks[1].span.end);
                }
                false
            }
            SyntaxKind::Escape => {
                let rendered = !self.touches(span.start, span.end);
                self.show(node, rendered);
                if rendered {
                    self.hide(span.start, span.start + 1);
                }
                false
            }
            _ => true,
        }
    }

    /// Blank lines between top-level blocks collapse to the paragraph
    /// spacing; one under the cursor regains its full height.
    fn collapse_blank_lines(&mut self) {
        let text = self.text();
        let tree = self.editor.tree();
        let count = text::line_count(text);
        let collapsed: Vec<usize> = text::lines(text)
            .filter(|line| line.from == line.to && line.number > 1 && line.number < count)
            .filter(|line| !self.touches(line.from, line.to))
            .filter(|line| {
                !tree
                    .children
                    .iter()
                    .any(|block| block.span.start < line.from && line.from < block.span.end)
            })
            .map(|line| line.from)
            .collect();
        self.preview.collapsed = collapsed;
    }
}

impl Editor {
    /// What the preview draws for the current state.
    #[must_use]
    pub fn preview(&self) -> Preview {
        let mut builder = Builder {
            editor: self,
            preview: Preview::default(),
        };
        builder.visit(self.tree(), None);
        builder.collapse_blank_lines();
        // Sorted and joined where they overlap, so the view finds the range
        // a position is in by halving, not by reading them all.
        builder.preview.hidden = joined(std::mem::take(&mut builder.preview.hidden));

        builder.preview
    }
}

/// `ranges` in order of their starts, those that overlap or touch joined.
pub(crate) fn joined(mut ranges: Vec<Range<usize>>) -> Vec<Range<usize>> {
    ranges.sort_by_key(|range| range.start);
    let mut joined: Vec<Range<usize>> = Vec::with_capacity(ranges.len());
    for range in ranges {
        match joined.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => joined.push(range),
        }
    }

    joined
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::testing::{editor, editor_at};

    fn look(start: &str, kind: SyntaxKind, at: usize) -> Option<Look> {
        editor(start).preview().look_at(kind, at)
    }

    #[test]
    fn hidden_ranges_are_sorted_and_joined_where_they_meet() {
        assert_eq!(
            joined(vec![9..12, 0..2, 4..8, 5..6, 2..3]),
            [0..3, 4..8, 9..12]
        );
    }

    #[test]
    fn the_hidden_ranges_are_in_order_and_a_position_finds_its_own() {
        let preview = editor("|x\n\n**a** $y$ *b* and **c *d* e** ~~*f* g~~").preview();
        let starts: Vec<usize> = preview.hidden.iter().map(|range| range.start).collect();
        let mut sorted = starts.clone();
        sorted.sort_unstable();
        assert_eq!(starts, sorted);
        assert!(
            preview
                .hidden
                .windows(2)
                .all(|pair| pair[0].end < pair[1].start)
        );
        for position in 0..60 {
            let found = preview.hidden_at(position);
            let any = preview
                .hidden
                .iter()
                .find(|range| range.start <= position && position < range.end);
            assert_eq!(found, any, "at {position}");
        }
        let text = "x\n\n**a** $y$ *b* and **c *d* e** ~~*f* g~~";
        for mark in ["**a", "*b", "*d", "d*", "*f", "f*"] {
            let at = text.find(mark).expect("the mark") + mark.find('*').expect("a star");
            assert!(preview.hidden_at(at).is_some(), "{mark} is hidden");
        }
        assert!(
            preview.hidden_at(text.find("d*").expect("d")).is_none(),
            "d is shown"
        );
    }

    #[test]
    fn inline_math_renders_away_from_the_cursor_and_shows_source_at_it() {
        assert_eq!(
            look("|a $x$ b", SyntaxKind::InlineMath, 2),
            Some(Look::Rendered)
        );
        assert_eq!(
            look("a $x|$ b", SyntaxKind::InlineMath, 2),
            Some(Look::Source)
        );
        assert_eq!(
            look("a |$x$ b", SyntaxKind::InlineMath, 2),
            Some(Look::Source)
        );
        assert_eq!(
            look("a $x$| b", SyntaxKind::InlineMath, 2),
            Some(Look::Source)
        );
    }

    #[test]
    fn a_display_block_shows_source_from_any_of_its_lines() {
        let text = "para|graph\n\n$$\nE = mc^2\n$$";
        assert_eq!(look(text, SyntaxKind::BlockMath, 11), Some(Look::Rendered));
        assert_eq!(
            look("paragraph\n\n$$|\nE = mc^2\n$$", SyntaxKind::BlockMath, 11),
            Some(Look::Source)
        );
        assert_eq!(
            look("|paragraph\n\n$$\n\n$$", SyntaxKind::BlockMath, 11),
            Some(Look::Source)
        );
    }

    #[test]
    fn heading_marks_hide_away_from_the_cursor() {
        let away = editor("## Title\n\n|text").preview();
        assert!(away.is_hidden(0, 3));
        let near = editor("## Ti|tle\n\ntext").preview();
        assert!(!near.is_hidden(0, 2));
    }

    #[test]
    fn emphasis_marks_hide_away_from_the_cursor() {
        let away = editor("|a **b** c").preview();
        assert!(away.is_hidden(2, 4) && away.is_hidden(5, 7));
        let near = editor("a **b|** c").preview();
        assert!(!near.is_hidden(2, 4));
    }

    #[test]
    fn links_show_only_their_text_until_touched() {
        let text = "see [the paper](https://a.org) now";
        let away = editor_at(text, 0).preview();
        assert!(away.is_hidden(4, 5));
        assert!(away.is_hidden(14, 30));
        assert!(!away.is_hidden(5, 14));
        let near = editor_at(text, 10).preview();
        assert!(!near.is_hidden(4, 5));
    }

    #[test]
    fn a_wikilink_shows_its_alias() {
        let away = editor_at("[[Note|shown]] x", 16).preview();
        assert!(away.is_hidden(0, 7));
        assert!(!away.is_hidden(7, 12));
        assert!(away.is_hidden(12, 14));
    }

    #[test]
    fn bullets_render_and_numbers_stay_source() {
        assert_eq!(
            look("- one\n\n|x", SyntaxKind::ListMark, 0),
            Some(Look::Rendered)
        );
        assert_eq!(look("-| one", SyntaxKind::ListMark, 0), Some(Look::Source));
        assert_eq!(
            look("1. one\n\n|x", SyntaxKind::ListMark, 0),
            Some(Look::Source)
        );
    }

    #[test]
    fn citations_and_escapes_render_away_from_the_cursor() {
        let cited = editor_at("a [@key] b", 0).preview();
        assert_eq!(cited.look_at(SyntaxKind::Citation, 2), Some(Look::Rendered));
        let touched = editor_at("a [@key] b", 4).preview();
        assert_eq!(touched.look_at(SyntaxKind::Citation, 2), Some(Look::Source));
        let escaped = editor("|cost \\$5").preview();
        assert!(escaped.is_hidden(5, 6));
    }

    #[test]
    fn with_the_cursor_down_everything_renders() {
        let mut editor = editor("a $x|$ b");
        editor.set_has_cursor(false);
        assert_eq!(
            editor.preview().look_at(SyntaxKind::InlineMath, 2),
            Some(Look::Rendered)
        );
    }

    #[test]
    fn a_held_pointer_freezes_the_preview_until_release() {
        let mut editor = editor("|a $x$ b");
        editor.set_pointer_down(true);
        editor.select(3, 3);
        assert_eq!(
            editor.preview().look_at(SyntaxKind::InlineMath, 2),
            Some(Look::Rendered)
        );
        editor.set_pointer_down(false);
        assert_eq!(
            editor.preview().look_at(SyntaxKind::InlineMath, 2),
            Some(Look::Source)
        );
    }

    #[test]
    fn blank_lines_between_blocks_collapse_except_under_the_cursor() {
        let preview = editor("one\n\ntwo\n\n|\nthree").preview();
        assert_eq!(preview.collapsed, [4, 9]);
    }
}
