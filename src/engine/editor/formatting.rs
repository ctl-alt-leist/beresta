//! Formatting: marks on text (bold, italic, strikethrough, code, inline
//! math), links, display equations, and the kind of a line (heading, list
//! item, quote). A mark toggles: inside one the command removes it, and
//! otherwise it wraps the selection, or the word at the cursor.

use crate::document::format::syntax::{SyntaxKind, SyntaxNode};
use crate::editor::change::{Change, ChangeSet, Side};
use crate::editor::history::EditKind;
use crate::editor::selection::{Range, Selection};
use crate::editor::text::{self, Line};
use crate::editor::{Editor, Transaction};

/// A mark written on each side of the text it marks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// `**bold**`.
    Bold,
    /// `*italic*`.
    Italic,
    /// `~~struck~~`.
    Strike,
    /// `` `code` ``.
    Code,
    /// `$math$`.
    Math,
}

impl Mark {
    fn kind(self) -> SyntaxKind {
        match self {
            Self::Bold => SyntaxKind::Strong,
            Self::Italic => SyntaxKind::Emphasis,
            Self::Strike => SyntaxKind::Strikethrough,
            Self::Code => SyntaxKind::InlineCode,
            Self::Math => SyntaxKind::InlineMath,
        }
    }

    fn marker(self) -> &'static str {
        match self {
            Self::Bold => "**",
            Self::Italic => "*",
            Self::Strike => "~~",
            Self::Code => "`",
            Self::Math => "$",
        }
    }
}

/// The innermost node of `kind` holding all of `range`, its edges included.
pub(crate) fn enclosing(tree: &SyntaxNode, range: Range, kind: SyntaxKind) -> Option<&SyntaxNode> {
    let holds = |node: &SyntaxNode| node.span.start <= range.from() && node.span.end >= range.to();
    let mut found = None;
    let mut node = Some(tree);
    while let Some(current) = node {
        if current.kind == kind && holds(current) {
            found = Some(current);
        }
        node = current.children.iter().find(|child| holds(child));
    }

    found
}

/// The changes that take the marks off `node`: its first and last children,
/// when they are its delimiters.
fn unmark(node: &SyntaxNode) -> Vec<Change> {
    let mut changes = Vec::new();
    let first = node.children.first();
    let last = node.children.last();
    if let Some(first) =
        first.filter(|first| first.span.start == node.span.start && first.kind.is_mark())
    {
        changes.push(Change::delete(first.span.start, first.span.end));
    }
    if let Some(last) = last.filter(|last| {
        node.children.len() > 1 && last.span.end == node.span.end && last.kind.is_mark()
    }) {
        changes.push(Change::delete(last.span.start, last.span.end));
    }

    changes
}

impl Editor {
    /// Toggles `mark` on each range.
    pub(crate) fn toggle_mark(&mut self, mark: Mark) {
        let marker = mark.marker();
        let width = marker.len();
        let transaction = self.change_by_range(EditKind::Other, |editor, range| {
            let node = enclosing(editor.tree(), range, mark.kind());
            let word = if range.is_empty() {
                text::word_at(editor.text(), range.head)
            } else {
                None
            };
            let bare_pair = range.is_empty()
                && text::before(editor.text(), range.from(), width) == marker
                && editor.slice(range.to(), range.to() + width) == marker;
            if let Some(node) = node {
                let changes = unmark(node);
                let set = ChangeSet::new(changes.clone());
                let mapped = Range::new(
                    set.map(range.anchor, Side::Before),
                    set.map(range.head, Side::Before),
                );
                (changes, mapped)
            } else if bare_pair {
                (
                    vec![
                        Change::delete(range.from() - width, range.from()),
                        Change::delete(range.to(), range.to() + width),
                    ],
                    Range::cursor(range.from() - width),
                )
            } else {
                let (from, to) =
                    word.map_or((range.from(), range.to()), |word| (word.start, word.end));
                let moved = Range::new(range.anchor + width, range.head + width);
                (
                    vec![Change::insert(from, marker), Change::insert(to, marker)],
                    moved,
                )
            }
        });
        self.dispatch(transaction);
    }

    /// Makes a link of each range: selected words become its text, with the
    /// cursor where the address goes; a selected address becomes its
    /// address, with the cursor where the text goes.
    pub(crate) fn insert_link(&mut self) {
        let transaction = self.change_by_range(EditKind::Other, |editor, range| {
            let selected = editor.slice(range.from(), range.to());
            let (insert, cursor) = if is_url(selected.trim()) {
                (format!("[]({})", selected.trim()), range.from() + 1)
            } else {
                (format!("[{selected}]()"), range.from() + selected.len() + 3)
            };
            (
                vec![Change::replace(range.from(), range.to(), &insert)],
                Range::cursor(cursor),
            )
        });
        self.dispatch(transaction);
    }

    /// Makes a display equation of the selection, or of the inline math at
    /// the cursor, or an empty one; the paragraph is split around it so the
    /// equation stands as its own block, with a blank line on each side.
    pub(crate) fn insert_display_math(&mut self) {
        let range = self.selection().main();
        let inline = enclosing(self.tree(), range, SyntaxKind::InlineMath).map(|node| node.span);
        let (from, to) = inline.map_or((range.from(), range.to()), |span| (span.start, span.end));
        let tex = if inline.is_some() {
            self.slice(from + 1, to - 1)
        } else {
            self.slice(from, to)
        };
        let first = text::line_at(self.text(), from);
        let last = text::line_at(self.text(), to);
        let before = self.slice(first.from, from).trim_end();
        let after = self.slice(to, last.to).trim_start();
        let neighbor = |number: usize| {
            text::line(self.text(), number).map_or("", |line| line.text(self.text()))
        };
        let line_above = if first.number > 1 {
            neighbor(first.number - 1)
        } else {
            ""
        };
        let line_below = neighbor(last.number + 1);

        let mut head: Vec<&str> = Vec::new();
        if !is_blank(before) {
            head.extend([before, ""]);
        } else if !is_blank(line_above) {
            head.push("");
        }
        let body = tex.trim();
        let mut tail: Vec<&str> = Vec::new();
        if !is_blank(after) {
            tail.extend(["", after]);
        } else if !is_blank(line_below) {
            tail.push("");
        }
        let prefix = [head.as_slice(), &["$$", ""]].concat().join("\n");
        let insert = [head.as_slice(), &["$$", body, "$$"], tail.as_slice()]
            .concat()
            .join("\n");
        let cursor = first.from + prefix.len() + body.len();
        self.dispatch(Transaction {
            changes: ChangeSet::one(Change::replace(first.from, last.to, &insert)),
            selection: Some(Selection::cursor(cursor)),
            kind: EditKind::Other,
        });
    }

    /// The lines the selection touches, each once, in order. A range ending
    /// at the start of a line does not take that line.
    fn selected_lines(&self) -> Vec<Line> {
        let mut numbers: Vec<usize> = self
            .selection()
            .ranges()
            .iter()
            .flat_map(|range| {
                let first = text::line_at(self.text(), range.from());
                let last = text::line_at(self.text(), range.to());
                let end = if range.to() > range.from() && last.from == range.to() {
                    last.number - 1
                } else {
                    last.number
                };
                first.number..=end.max(first.number)
            })
            .collect();
        numbers.dedup();

        numbers
            .into_iter()
            .filter_map(|number| text::line(self.text(), number))
            .collect()
    }

    /// Rewrites each selected line by `rewrite`, which is given every
    /// selected line's text so a command can toggle when all already have
    /// its kind. Returns whether anything changed.
    pub(crate) fn rewrite_lines(
        &mut self,
        rewrite: impl Fn(&str, &[&str], usize) -> String,
    ) -> bool {
        let lines = self.selected_lines();
        let all: Vec<&str> = lines.iter().map(|line| line.text(self.text())).collect();
        let changes: Vec<Change> = lines
            .iter()
            .enumerate()
            .filter_map(|(n, line)| narrowed(line.from, all[n], &rewrite(all[n], &all, n)))
            .collect();
        let any = !changes.is_empty();
        if any {
            let set = ChangeSet::new(changes);
            let ranges = self
                .selection()
                .ranges()
                .iter()
                .map(|range| {
                    let line = text::line_at(self.text(), range.head);
                    let at_end = range.is_empty() && range.head == line.to;
                    // A range keeps whole the lines it covered, the markup
                    // added at its start included.
                    let side = |position: usize| {
                        if position == range.from() && !range.is_empty() {
                            Side::Before
                        } else {
                            Side::After
                        }
                    };
                    let head = set.map(if at_end { line.to } else { range.head }, side(range.head));
                    if range.is_empty() {
                        Range::cursor(head)
                    } else {
                        Range::new(set.map(range.anchor, side(range.anchor)), head)
                    }
                })
                .collect();
            let selection = Selection::new(ranges, self.selection().main_index());
            self.dispatch(Transaction {
                changes: set,
                selection: Some(selection),
                kind: EditKind::Other,
            });
        }

        any
    }

    /// Makes each selected line a heading of `level`, or a paragraph when it
    /// already is one of that level, or for level 0.
    pub(crate) fn set_heading(&mut self, level: usize) -> bool {
        self.rewrite_lines(|line, _, _| {
            let current = heading_marks(line);
            let content = current.map_or(line, |(_, length)| &line[length..]);
            let same = current.is_some_and(|(marks, _)| marks == level);
            if level == 0 || same {
                content.to_owned()
            } else {
                format!("{} {content}", "#".repeat(level))
            }
        })
    }

    /// Makes the selected lines bulleted or numbered items, or plain lines
    /// when every filled line already is that kind of item. Numbers count up
    /// within each indentation.
    pub(crate) fn toggle_list(&mut self, ordered: bool) -> bool {
        self.rewrite_lines(|line, all, n| {
            let is_kind = |line: &str| {
                let marker = list_item(line).marker;
                if ordered {
                    marker.starts_with(|c: char| c.is_ascii_digit())
                } else {
                    matches!(marker, "-" | "*" | "+")
                }
            };
            let filled: Vec<&&str> = all.iter().filter(|line| !is_blank(line)).collect();
            let every = !filled.is_empty() && filled.iter().all(|line| is_kind(line));
            let item = list_item(line);
            if every {
                format!("{}{}", item.indent, item.content)
            } else if !is_blank(line) || all.len() == 1 {
                let count = all[..n]
                    .iter()
                    .filter(|earlier| {
                        !is_blank(earlier) && list_item(earlier).indent == item.indent
                    })
                    .count();
                let marker = if ordered {
                    format!("{}.", count + 1)
                } else {
                    "-".to_owned()
                };
                format!("{}{marker} {}", item.indent, item.content)
            } else {
                line.to_owned()
            }
        })
    }

    /// Quotes the selected lines, or unquotes them when all are quoted.
    pub(crate) fn toggle_quote(&mut self) -> bool {
        self.rewrite_lines(|line, all, _| {
            let every = all.iter().all(|line| line.starts_with('>'));
            if every {
                let rest = &line[1..];
                rest.strip_prefix([' ', '\t']).unwrap_or(rest).to_owned()
            } else if is_blank(line) {
                ">".to_owned()
            } else {
                format!("> {line}")
            }
        })
    }

    /// Backspace between an empty pair of marks deletes both; false when a
    /// range is not between one.
    pub(crate) fn delete_empty_pair(&mut self) -> bool {
        let widths: Vec<Option<usize>> = self
            .selection()
            .ranges()
            .iter()
            .map(|range| {
                EMPTY_PAIRS
                    .iter()
                    .find(|marker| {
                        range.is_empty()
                            && text::before(self.text(), range.from(), marker.len()) == **marker
                            && self.slice(range.from(), range.from() + marker.len()) == **marker
                    })
                    .map(|marker| marker.len())
            })
            .collect();
        let handled = widths.iter().all(Option::is_some);
        if handled {
            let mut n = 0;
            let transaction = self.change_by_range(EditKind::Delete, |_, range| {
                let width = widths[n].unwrap_or(0);
                n += 1;
                (
                    vec![Change::delete(range.from() - width, range.from() + width)],
                    Range::cursor(range.from() - width),
                )
            });
            self.dispatch(transaction);
        }

        handled
    }
}

/// The change that turns `old`, written at `from`, into `new`, narrowed to
/// the part that differs so positions in the rest stay where they are; none
/// when they are the same.
fn narrowed(from: usize, old: &str, new: &str) -> Option<Change> {
    let prefix: usize = old
        .chars()
        .zip(new.chars())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum();
    let suffix: usize = old[prefix..]
        .chars()
        .rev()
        .zip(new[prefix..].chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum();

    (old != new).then(|| {
        Change::replace(
            from + prefix,
            from + old.len() - suffix,
            &new[prefix..new.len() - suffix],
        )
    })
}

/// Pairs of marks that Backspace deletes together when nothing is between.
const EMPTY_PAIRS: [&str; 5] = ["**", "~~", "*", "`", "_"];

/// Whether `text` is a web or mail address.
#[must_use]
pub fn is_url(text: &str) -> bool {
    let rest = text
        .strip_prefix("https://")
        .or_else(|| text.strip_prefix("http://"))
        .or_else(|| text.strip_prefix("mailto:"));

    rest.is_some_and(|rest| !rest.is_empty() && !rest.contains(char::is_whitespace))
}

pub(crate) fn is_blank(text: &str) -> bool {
    text.trim().is_empty()
}

/// A heading's level and the length of its marks with the spaces after.
fn heading_marks(line: &str) -> Option<(usize, usize)> {
    let level = line.bytes().take_while(|byte| *byte == b'#').count();
    let spaces = line[level..]
        .bytes()
        .take_while(|byte| matches!(byte, b' ' | b'\t'))
        .count();

    ((1..=6).contains(&level) && spaces > 0).then_some((level, level + spaces))
}

/// A line read as a list item: its indentation, its marker (empty when it
/// is no item), and what follows.
pub(crate) struct ListItem<'a> {
    pub indent: &'a str,
    pub marker: &'a str,
    pub content: &'a str,
}

pub(crate) fn list_item(line: &str) -> ListItem<'_> {
    let indent_length = line
        .bytes()
        .take_while(|byte| matches!(byte, b' ' | b'\t'))
        .count();
    let rest = &line[indent_length..];
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let marker_length = if rest.starts_with(['-', '*', '+']) {
        1
    } else if digits > 0 && rest[digits..].starts_with(['.', ')']) {
        digits + 1
    } else {
        0
    };
    let spaces = rest[marker_length..]
        .bytes()
        .take_while(|byte| matches!(byte, b' ' | b'\t'))
        .count();
    let is_item = marker_length > 0 && spaces > 0;
    let indent = &line[..indent_length];

    if is_item {
        ListItem {
            indent,
            marker: &rest[..marker_length],
            content: &rest[marker_length + spaces..],
        }
    } else {
        ListItem {
            indent,
            marker: "",
            content: rest,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::editor::Command;
    use crate::editor::testing::{editor, marked, type_keys};

    fn after(start: &str, command: Command) -> String {
        let mut editor = editor(start);
        editor.run(command);

        marked(&editor)
    }

    #[test]
    fn bold_toggles_the_word_at_the_cursor() {
        let mut editor = editor("one wo|rd here");
        editor.run(Command::Bold);
        assert_eq!(marked(&editor), "one **wo|rd** here");
        editor.run(Command::Bold);
        assert_eq!(marked(&editor), "one wo|rd here");
    }

    #[test]
    fn a_mark_command_inside_a_mark_removes_it() {
        assert_eq!(
            after("one *so|me words* here", Command::Italic),
            "one so|me words here"
        );
        assert_eq!(
            after("one [word] here", Command::Strike),
            "one ~~[word]~~ here"
        );
        assert_eq!(
            after("[one word] here", Command::Italic),
            "*[one word]* here"
        );
        assert_eq!(after("a `co|de` b", Command::Code), "a co|de b");
    }

    #[test]
    fn a_mark_command_on_an_empty_pair_removes_it() {
        assert_eq!(after("a **|** b", Command::Bold), "a | b");
        assert_eq!(after("a | b", Command::Bold), "a **|** b");
    }

    #[test]
    fn math_toggles_like_a_mark() {
        let mut editor = editor("where |x is free");
        editor.run(Command::Math);
        assert_eq!(editor.text(), "where $x$ is free");
        editor.run(Command::Math);
        assert_eq!(editor.text(), "where x is free");
    }

    #[test]
    fn a_display_equation_is_set_apart_from_its_paragraph() {
        assert_eq!(
            after("so [E = mc^2] holds", Command::DisplayMath),
            "so\n\n$$\nE = mc^2|\n$$\n\nholds"
        );
        assert_eq!(
            after("the field $φ$| here", Command::DisplayMath),
            "the field\n\n$$\nφ|\n$$\n\nhere"
        );
        assert_eq!(
            after("above\n|", Command::DisplayMath),
            "above\n\n$$\n|\n$$"
        );
    }

    #[test]
    fn lists_number_within_their_indentation_and_toggle_off() {
        let mut editor = editor("[first\nsecond\nthird]");
        editor.run(Command::BulletList);
        assert_eq!(editor.text(), "- first\n- second\n- third");
        editor.run(Command::NumberedList);
        assert_eq!(editor.text(), "1. first\n2. second\n3. third");
        editor.run(Command::NumberedList);
        assert_eq!(editor.text(), "first\nsecond\nthird");

        assert_eq!(
            after("[a\n    b\n    c\nd]", Command::NumberedList),
            "[1. a\n    1. b\n    2. c\n2. d]"
        );
    }

    #[test]
    fn headings_set_and_toggle_their_level() {
        let mut editor = editor("A |Title");
        editor.run(Command::Heading(2));
        assert_eq!(marked(&editor), "## A |Title");
        editor.run(Command::Heading(3));
        assert_eq!(editor.text(), "### A Title");
        editor.run(Command::Heading(3));
        assert_eq!(editor.text(), "A Title");
        editor.run(Command::Heading(1));
        editor.run(Command::Heading(0));
        assert_eq!(editor.text(), "A Title");
    }

    #[test]
    fn quotes_toggle_and_a_cursor_at_the_end_stays_there() {
        assert_eq!(after("said so|", Command::Quote), "> said so|");
        assert_eq!(after("> said so|", Command::Quote), "said so|");
        assert_eq!(after("[a\n\nb]", Command::Quote), "[> a\n>\n> b]");
    }

    #[test]
    fn links_take_the_words_or_the_address() {
        assert_eq!(
            after("see [the paper] now", Command::Link),
            "see [the paper](|) now"
        );
        assert_eq!(
            after("see [https://arxiv.org] now", Command::Link),
            "see [|](https://arxiv.org) now"
        );
    }

    #[test]
    fn marks_apply_to_every_range() {
        let mut editor = editor("one two");
        editor.dispatch(crate::editor::Transaction::select(
            crate::editor::selection::Selection::new(
                vec![
                    crate::editor::selection::Range::cursor(1),
                    crate::editor::selection::Range::cursor(5),
                ],
                0,
            ),
        ));
        editor.run(Command::Bold);
        assert_eq!(editor.text(), "**one** **two**");
    }

    #[test]
    fn a_mark_typed_over_a_selection_wraps_it_and_backspace_takes_an_empty_pair() {
        let mut wrapped = editor("one [word] here");
        type_keys(&mut wrapped, "**");
        assert_eq!(marked(&wrapped), "one **[word]** here");

        let mut pair = editor("a **|**b");
        pair.run(Command::Backspace);
        assert_eq!(marked(&pair), "a |b");
    }

    #[test]
    fn addresses_are_told_from_words() {
        assert!(super::is_url("https://arxiv.org/abs/1234.5678"));
        assert!(super::is_url("mailto:someone@example.org"));
        assert!(!super::is_url("https://"));
        assert!(!super::is_url("the paper"));
        assert!(!super::is_url("https://a b"));
    }
}
