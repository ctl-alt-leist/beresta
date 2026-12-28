//! The commands keys run: formatting, motion, deletion, line breaks,
//! indentation, and undo. [`Editor::run`] runs one and says whether it did
//! anything, so a host can let an unhandled key fall through.

use crate::document::format::syntax::{SyntaxKind, SyntaxNode};
use crate::editor::change::{Change, ChangeSet};
use crate::editor::formatting::{Mark, is_blank, list_item};
use crate::editor::history::EditKind;
use crate::editor::jumps::{Landmark, paragraph_starts};
use crate::editor::selection::{Range, Selection};
use crate::editor::text;
use crate::editor::{Editor, Transaction};

/// The indentation one press of Tab adds.
pub const INDENT: &str = "    ";

/// How far a motion or a deletion goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    /// One character.
    Character,
    /// One word, or one run of punctuation.
    Word,
    /// To the start or end of the line.
    LineEdge,
    /// One line up or down.
    Line,
    /// To the start or end of the note.
    Document,
    /// To the start of the next paragraph, or of this one or the last.
    Paragraph,
}

/// Whose keyboard conventions the keys follow: Apple's, where ⌘ commands,
/// ⌥ moves by word, and ⌃ jumps; or a PC's, Windows's and Linux's, where
/// Control commands and moves by word and paragraph, as Word and the
/// system's own text fields do, and Alt jumps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keyboard {
    /// A Mac's or an iPad's.
    Apple,
    /// Windows's or Linux's.
    Pc,
}

impl Keyboard {
    /// The keyboard of the system this is built for.
    pub const THIS: Self = if cfg!(any(target_os = "macos", target_os = "ios")) {
        Self::Apple
    } else {
        Self::Pc
    };
}

/// What a key does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// ⌘B: toggles bold.
    Bold,
    /// ⌘I: toggles italic.
    Italic,
    /// ⌘⇧X: toggles strikethrough.
    Strike,
    /// ⌘⇧C: toggles inline code.
    Code,
    /// ⌘M: toggles inline math.
    Math,
    /// ⌘⇧M: makes a display equation.
    DisplayMath,
    /// ⌘K: makes a link.
    Link,
    /// Format ▸ Line ▸ Bulleted List: toggles a bulleted list.
    BulletList,
    /// Format ▸ Line ▸ Numbered List: toggles a numbered list.
    NumberedList,
    /// ⌘⇧.: toggles a quote.
    Quote,
    /// ⌘0 to ⌘6: sets a heading level, 0 for a paragraph.
    Heading(u8),
    /// Moves the cursor, or with `extend` the selection's head.
    Move {
        /// How far.
        unit: Unit,
        /// Toward the end of the note.
        forward: bool,
        /// Keeps the anchor, extending the selection.
        extend: bool,
    },
    /// ⌘A: selects the whole note.
    SelectAll,
    /// Backspace.
    Backspace,
    /// Delete.
    Delete,
    /// Deletes by a unit backward or forward, as ⌥Backspace deletes a word.
    DeleteBy {
        /// How far.
        unit: Unit,
        /// Toward the end of the note.
        forward: bool,
    },
    /// Enter.
    Enter,
    /// Tab: indents the selected lines.
    Indent,
    /// ⇧Tab: takes one indentation off the selected lines.
    Outdent,
    /// ⌘Z.
    Undo,
    /// ⌘⇧Z.
    Redo,
    /// Escape: puts the cursor down, so the note reads fully rendered.
    PutCursorDown,
    /// ⌃ and a letter or a digit: sends the cursor to the next landmark of
    /// a kind, or with ⇧ the last.
    Jump {
        /// What it goes to.
        landmark: Landmark,
        /// Toward the end of the note.
        forward: bool,
    },
}

impl Command {
    /// The jump a key makes, given its name and whether ⇧ is held, which
    /// sends it back: `m` a display equation, a digit from `1` to `6` a
    /// heading of that level or above, and on Apple's keyboards `w` a word
    /// and `p` a paragraph, which a PC's Control and the arrows move by.
    #[must_use]
    pub fn for_jump(key: &str, shift: bool, keyboard: Keyboard) -> Option<Self> {
        let is_apple = keyboard == Keyboard::Apple;
        let landmark = match key.to_lowercase().as_str() {
            "w" if is_apple => Some(Landmark::Word),
            "p" if is_apple => Some(Landmark::Paragraph),
            "w" | "p" => None,
            "m" => Some(Landmark::Equation),
            // ⇧ with a digit reports the symbol above it on most layouts,
            // so the digit is read from the key's own name when it can be.
            digit => digit
                .parse::<u8>()
                .ok()
                .filter(|level| (1..=6).contains(level))
                .map(Landmark::Heading),
        };

        landmark.map(|landmark| Self::Jump {
            landmark,
            forward: !shift,
        })
    }

    /// The command a key runs, given its name as the window reports it
    /// (`"b"`, `"Enter"`, `"ArrowLeft"`, …), the modifiers held, and whose
    /// conventions the keys follow. `alt` is ⌥ and `command` is ⌘ on a
    /// Mac, Control elsewhere.
    #[must_use]
    pub fn for_key(
        key: &str,
        command: bool,
        shift: bool,
        alt: bool,
        keyboard: Keyboard,
    ) -> Option<Self> {
        let is_apple = keyboard == Keyboard::Apple;
        let moving = |unit, forward| {
            Some(Self::Move {
                unit,
                forward,
                extend: shift,
            })
        };
        // ⌘ goes to the line's edge on a Mac; Control goes by word on a PC,
        // where Home and End take the line's edge.
        let across = if command && is_apple {
            Unit::LineEdge
        } else if command || alt {
            Unit::Word
        } else {
            Unit::Character
        };
        let deleting = across;
        // Up and down with ⌘ go to the note's ends on a Mac; a PC's Control
        // goes by paragraph, and takes the note's ends with Home and End.
        let upright = if is_apple {
            Unit::Document
        } else {
            Unit::Paragraph
        };
        let edge = if command && !is_apple {
            Unit::Document
        } else {
            Unit::LineEdge
        };

        match (key, command) {
            ("b", true) => Some(Self::Bold),
            ("i", true) => Some(Self::Italic),
            ("x" | "X", true) if shift => Some(Self::Strike),
            ("c" | "C", true) if shift => Some(Self::Code),
            ("m" | "M", true) if shift => Some(Self::DisplayMath),
            ("m", true) => Some(Self::Math),
            ("k", true) => Some(Self::Link),
            ("." | ">", true) if shift => Some(Self::Quote),
            ("0" | "1" | "2" | "3" | "4" | "5" | "6", true) => key.parse().ok().map(Self::Heading),
            ("a", true) => Some(Self::SelectAll),
            ("z" | "Z", true) if shift => Some(Self::Redo),
            ("z", true) => Some(Self::Undo),
            ("y", true) if !is_apple => Some(Self::Redo),
            ("ArrowLeft", _) => moving(across, false),
            ("ArrowRight", _) => moving(across, true),
            ("ArrowUp", true) => moving(upright, false),
            ("ArrowDown", true) => moving(upright, true),
            ("ArrowUp", false) => moving(Unit::Line, false),
            ("ArrowDown", false) => moving(Unit::Line, true),
            ("Home", _) => moving(edge, false),
            ("End", _) => moving(edge, true),
            ("Backspace", _) if deleting == Unit::Character => Some(Self::Backspace),
            ("Backspace", _) => Some(Self::DeleteBy {
                unit: deleting,
                forward: false,
            }),
            ("Delete", _) if deleting == Unit::Character => Some(Self::Delete),
            ("Delete", _) => Some(Self::DeleteBy {
                unit: deleting,
                forward: true,
            }),
            ("Enter", false) => Some(Self::Enter),
            ("Tab", false) if shift => Some(Self::Outdent),
            ("Tab", false) => Some(Self::Indent),
            ("Escape", false) => Some(Self::PutCursorDown),
            _ => None,
        }
    }
}

/// Where `position` goes by a paragraph: the next paragraph's start, or the
/// note's end; back, the start of this paragraph or of the last, or the
/// note's start.
fn paragraph_step(text: &str, position: usize, forward: bool) -> usize {
    let starts = paragraph_starts(text);
    let found = if forward {
        starts.into_iter().find(|start| *start > position)
    } else {
        starts.into_iter().rev().find(|start| *start < position)
    };

    found.unwrap_or(if forward { text.len() } else { 0 })
}

impl Editor {
    /// Runs `command`; false when it did nothing.
    pub fn run(&mut self, command: Command) -> bool {
        let text_before = self.text.len();
        let selection_before = self.selection.clone();
        let writes_markdown = matches!(
            command,
            Command::Bold
                | Command::Italic
                | Command::Strike
                | Command::Code
                | Command::Math
                | Command::DisplayMath
                | Command::Link
                | Command::BulletList
                | Command::NumberedList
                | Command::Quote
                | Command::Heading(_)
        );
        let handled = match command {
            _ if self.is_plain && writes_markdown => false,
            Command::Backspace | Command::Enter if self.is_plain => {
                if command == Command::Enter {
                    self.new_line()
                } else {
                    self.delete_by(Unit::Character, false)
                }
            }
            Command::Bold => self.marked(Mark::Bold),
            Command::Italic => self.marked(Mark::Italic),
            Command::Strike => self.marked(Mark::Strike),
            Command::Code => self.marked(Mark::Code),
            Command::Math => self.marked(Mark::Math),
            Command::DisplayMath => {
                self.insert_display_math();
                true
            }
            Command::Link => {
                self.insert_link();
                true
            }
            Command::BulletList => self.toggle_list(false),
            Command::NumberedList => self.toggle_list(true),
            Command::Quote => self.toggle_quote(),
            Command::Heading(level) => self.set_heading(usize::from(level)),
            Command::Move {
                unit,
                forward,
                extend,
            } => self.move_by(unit, forward, extend),
            Command::SelectAll => {
                self.select(0, self.text.len());
                true
            }
            Command::Backspace => {
                self.delete_empty_pair()
                    || self.delete_bracket_pair()
                    || self.delete_markup()
                    || self.delete_by(Unit::Character, false)
            }
            Command::Delete => self.delete_by(Unit::Character, true),
            Command::DeleteBy { unit, forward } => self.delete_by(unit, forward),
            Command::Enter => {
                self.end_row()
                    || self.open_display_block()
                    || self.open_directive_block()
                    || self.continue_markup()
                    || self.new_line()
            }
            Command::Indent => self.indent(true),
            Command::Outdent => self.indent(false),
            Command::Undo => self.undo(),
            Command::Redo => self.redo(),
            Command::Jump { landmark, forward } => self.jump(landmark, forward),
            Command::PutCursorDown => {
                let was = self.has_cursor;
                self.set_has_cursor(false);
                was
            }
        };
        let changed = self.text.len() != text_before || self.selection != selection_before;

        handled || changed
    }

    fn marked(&mut self, mark: Mark) -> bool {
        self.toggle_mark(mark);
        true
    }

    // ========================================================================
    // Motion
    // ========================================================================

    /// Where `position` goes by `unit`.
    fn step(&self, position: usize, unit: Unit, forward: bool) -> usize {
        let text = self.text();
        match (unit, forward) {
            (Unit::Character, true) => text::next_char(text, position),
            (Unit::Character, false) => text::previous_char(text, position),
            (Unit::Word, _) => text::word_step(text, position, forward),
            (Unit::LineEdge, true) => text::line_at(text, position).to,
            (Unit::LineEdge, false) => text::line_at(text, position).from,
            (Unit::Document, true) => text.len(),
            (Unit::Document, false) => 0,
            (Unit::Line, _) => self.vertical(position, forward),
            (Unit::Paragraph, _) => paragraph_step(text, position, forward),
        }
    }

    /// The position a line up or down from `position`, at the same column
    /// counted in characters, or at the goal column a run of vertical moves
    /// keeps; at the first or last line, the note's start or end. Motion
    /// goes by the note's lines, so it never skips one; moving by the
    /// lines a window wraps text into is the window's, which knows them.
    fn vertical(&self, position: usize, forward: bool) -> usize {
        let text = self.text();
        let line = text::line_at(text, position);
        let column = self
            .goal_column
            .unwrap_or_else(|| text[line.from..position].chars().count());
        let target = if forward {
            text::line(text, line.number + 1)
        } else {
            line.number
                .checked_sub(1)
                .and_then(|number| text::line(text, number))
        };

        target.map_or(if forward { text.len() } else { 0 }, |target| {
            target.from
                + target
                    .text(text)
                    .char_indices()
                    .nth(column)
                    .map_or(target.to - target.from, |(at, _)| at)
        })
    }

    fn move_by(&mut self, unit: Unit, forward: bool, extend: bool) -> bool {
        let handled = if self.has_cursor {
            let goal = (unit == Unit::Line).then(|| {
                let head = self.selection.main().head;
                let line = text::line_at(&self.text, head);
                self.goal_column
                    .unwrap_or_else(|| self.text[line.from..head].chars().count())
            });
            let ranges = self
                .selection
                .ranges()
                .iter()
                .map(|range| {
                    if extend {
                        Range::new(range.anchor, self.step(range.head, unit, forward))
                    } else if range.is_empty() || unit != Unit::Character {
                        let from = if range.is_empty() {
                            range.head
                        } else if forward {
                            range.to()
                        } else {
                            range.from()
                        };
                        Range::cursor(self.step(from, unit, forward))
                    } else {
                        Range::cursor(if forward { range.to() } else { range.from() })
                    }
                })
                .collect();
            let main = self.selection.main_index();
            self.dispatch(Transaction::select(Selection::new(ranges, main)));
            self.goal_column = goal;
            true
        } else {
            self.set_has_cursor(true);
            true
        };

        handled
    }

    // ========================================================================
    // Deletion
    // ========================================================================

    /// Deletes each selection, or from each cursor by `unit`. Backspace in
    /// the indentation before a line's text deletes back to the previous
    /// indentation stop.
    fn delete_by(&mut self, unit: Unit, forward: bool) -> bool {
        let transaction = self.change_by_range(EditKind::Delete, |editor, range| {
            let (from, to) = if range.is_empty() {
                let line = text::line_at(editor.text(), range.head);
                let leading = &editor.text()[line.from..range.head];
                let in_indent = !forward
                    && unit == Unit::Character
                    && !leading.is_empty()
                    && leading.bytes().all(|byte| byte == b' ');
                let target = if in_indent {
                    let width = leading.len() % INDENT.len();
                    range.head - if width == 0 { INDENT.len() } else { width }
                } else {
                    editor.step(range.head, unit, forward)
                };
                (target.min(range.head), target.max(range.head))
            } else {
                (range.from(), range.to())
            };
            (vec![Change::delete(from, to)], Range::cursor(from))
        });
        let changed = !transaction.changes.is_empty();
        self.dispatch(transaction);

        changed
    }

    /// Backspace between an opening bracket and its closer deletes both.
    fn delete_bracket_pair(&mut self) -> bool {
        let pair_at = |editor: &Self, range: Range| {
            let before = text::before(editor.text(), range.head, 1);
            let after = editor.slice(range.head, range.head + 1);
            range.is_empty()
                && crate::editor::input::BRACKETS
                    .iter()
                    .any(|(open, close)| before == open.to_string() && after == close.to_string())
        };
        let handled = self
            .selection
            .ranges()
            .iter()
            .all(|range| pair_at(self, *range));
        if handled {
            let transaction = self.change_by_range(EditKind::Delete, |_, range| {
                (
                    vec![Change::delete(range.head - 1, range.head + 1)],
                    Range::cursor(range.head - 1),
                )
            });
            self.dispatch(transaction);
        }

        handled
    }

    /// Backspace right after a list item's marker or a quote's `>` deletes
    /// the markup, leaving the text and its indentation.
    fn delete_markup(&mut self) -> bool {
        let range = self.selection.main();
        let line = text::line_at(&self.text, range.head);
        let line_text = line.text(&self.text);
        let item = list_item(line_text);
        let item_end = line_text.len() - item.content.len();
        let quote_end = line_text
            .strip_prefix('>')
            .map(|rest| line_text.len() - rest.strip_prefix(' ').unwrap_or(rest).len());
        let markup = if !item.marker.is_empty() && range.head == line.from + item_end {
            Some((line.from + item.indent.len(), line.from + item_end))
        } else {
            quote_end
                .filter(|end| range.head == line.from + end)
                .map(|end| (line.from, line.from + end))
        };
        let handled = self.selection.is_single() && range.is_empty() && markup.is_some();
        if let Some((from, to)) = markup.filter(|_| handled) {
            self.dispatch(Transaction {
                changes: ChangeSet::one(Change::delete(from, to)),
                selection: Some(Selection::cursor(from)),
                kind: EditKind::Delete,
            });
        }

        handled
    }

    // ========================================================================
    // Line breaks
    // ========================================================================

    /// A line break at each range, the new line indented as the old one.
    fn new_line(&mut self) -> bool {
        let transaction = self.change_by_range(EditKind::Other, |editor, range| {
            let line = text::line_at(editor.text(), range.from());
            let indent: String = line
                .text(editor.text())
                .chars()
                .take_while(|c| *c == ' ' || *c == '\t')
                .collect();
            let indent = &indent[..indent.len().min(range.from() - line.from)];
            let insert = format!("\n{indent}");
            let cursor = range.from() + insert.len();
            (
                vec![Change::replace(range.from(), range.to(), &insert)],
                Range::cursor(cursor),
            )
        });
        self.dispatch(transaction);

        true
    }

    /// Enter in a list item or a quote continues it with the next marker; in
    /// an item or quote with nothing written, it ends the list or quote.
    fn continue_markup(&mut self) -> bool {
        let range = self.selection.main();
        let line = text::line_at(&self.text, range.head);
        let line_text = line.text(&self.text);
        let item = list_item(line_text);
        let item_end = line_text.len() - item.content.len();
        let is_quote = line_text.starts_with('>');
        let after_markup = range.head >= line.from + item_end.max(usize::from(is_quote));
        let applies = self.selection.is_single()
            && range.is_empty()
            && after_markup
            && (!item.marker.is_empty() || is_quote);
        if applies {
            let rest = self.text[range.head..line.to].to_owned();
            let empty = if is_quote {
                is_blank(&line_text[1..])
            } else {
                is_blank(item.content)
            };
            let (change, cursor) = if empty {
                let start = if is_quote {
                    line.from
                } else {
                    line.from + item.indent.len()
                };
                (Change::delete(start, line.to), start)
            } else if is_quote {
                let insert = "\n> ";
                (
                    Change::replace(
                        range.head,
                        line.to,
                        &format!("{insert}{}", rest.trim_start()),
                    ),
                    range.head + insert.len(),
                )
            } else {
                let marker = next_marker(item.marker);
                let insert = format!("\n{}{marker} ", item.indent);
                let cursor = range.head + insert.len();
                (
                    Change::replace(
                        range.head,
                        line.to,
                        &format!("{insert}{}", rest.trim_start()),
                    ),
                    cursor,
                )
            };
            self.dispatch(Transaction {
                changes: ChangeSet::one(change),
                selection: Some(Selection::cursor(cursor)),
                kind: EditKind::Other,
            });
        }

        applies
    }

    /// Enter between `$$|$$` opens a display block with the cursor inside.
    fn open_display_block(&mut self) -> bool {
        let range = self.selection.main();
        let line = text::line_at(&self.text, range.head);
        let before = &self.text[line.from..range.head];
        let after = &self.text[range.head..line.to];
        let applies = self.selection.is_single()
            && range.is_empty()
            && before.trim() == "$$"
            && after.trim() == "$$";
        if applies {
            let indent: String = before.chars().take_while(|c| c.is_whitespace()).collect();
            let insert = format!("$$\n{indent}\n{indent}$$");
            let start = line.from + indent.len();
            self.dispatch(Transaction {
                changes: ChangeSet::one(Change::replace(start, line.to, &insert)),
                selection: Some(Selection::cursor(start + 3 + indent.len())),
                kind: EditKind::Other,
            });
        }

        applies
    }

    /// Enter at the end of a `:::` header with no closing fence ahead opens
    /// the block: a blank line for the cursor and the closing `:::`, so a
    /// half-typed directive never swallows the rest of the note.
    fn open_directive_block(&mut self) -> bool {
        let range = self.selection.main();
        let line = text::line_at(&self.text, range.head);
        let is_header =
            range.is_empty() && range.head == line.to && is_directive_header(line.text(&self.text));
        let closed = text::lines(&self.text)
            .skip(line.number)
            .map(|next| next.text(&self.text))
            .take_while(|next| !is_directive_header(next))
            .any(|next| next.starts_with(":::") && next[3..].trim().is_empty());
        let applies = is_header && !closed;
        if applies {
            self.dispatch(Transaction {
                changes: ChangeSet::one(Change::insert(line.to, "\n\n:::")),
                selection: Some(Selection::cursor(line.to + 1)),
                kind: EditKind::Other,
            });
        }

        applies
    }

    /// Enter at the end of a row of an aligning environment ends the row
    /// with `\\ \\`, the house style, and starts the next at the same
    /// indentation.
    fn end_row(&mut self) -> bool {
        let range = self.selection.main();
        let line = text::line_at(&self.text, range.head);
        let content = line.text(&self.text).trim_end();
        let at_end = self.selection.is_single()
            && range.is_empty()
            && range.head >= line.from + content.len();
        let open = display_block_at(&self.tree, range.head)
            .filter(|_| at_end)
            .map_or_else(Vec::new, |block| {
                open_environments(&self.text[block.span.start..range.head])
            });
        let in_rows = open
            .last()
            .is_some_and(|name| ROW_ENVIRONMENTS.contains(&name.as_str()));
        let is_row =
            !content.trim().is_empty() && !content.ends_with("\\\\") && !opens_environment(content);
        let applies = in_rows && is_row;
        if applies {
            let indent: String = line
                .text(&self.text)
                .chars()
                .take_while(|c| *c == ' ' || *c == '\t')
                .collect();
            let insert = format!(" \\\\ \\\\\n{indent}");
            let from = line.from + content.len();
            self.dispatch(Transaction {
                changes: ChangeSet::one(Change::replace(from, line.to, &insert)),
                selection: Some(Selection::cursor(from + insert.len())),
                kind: EditKind::Other,
            });
        }

        applies
    }

    // ========================================================================
    // Indentation
    // ========================================================================

    fn indent(&mut self, more: bool) -> bool {
        self.rewrite_lines(|line, _, _| {
            if more {
                format!("{INDENT}{line}")
            } else {
                let spaces = line.bytes().take_while(|byte| *byte == b' ').count();
                let tab = line.starts_with('\t');
                let cut = if tab { 1 } else { spaces.min(INDENT.len()) };
                line[cut..].to_owned()
            }
        })
    }
}

/// The marker after `marker` in a list: the same bullet, or the next number.
fn next_marker(marker: &str) -> String {
    let digits = marker.trim_end_matches(['.', ')']);
    digits.parse::<u64>().map_or_else(
        |_| marker.to_owned(),
        |number| format!("{}{}", number + 1, &marker[digits.len()..]),
    )
}

/// Whether a line opens a `:::` block: `:::` and a name.
fn is_directive_header(line: &str) -> bool {
    line.strip_prefix(":::").is_some_and(|rest| {
        let name = rest.trim_start_matches([' ', '\t']);
        rest.len() > name.len() && name.starts_with(|c: char| c.is_ascii_lowercase())
    })
}

/// Environments whose rows end in `\\ \\`.
const ROW_ENVIRONMENTS: [&str; 10] = [
    "aligned",
    "align",
    "align*",
    "alignedat",
    "alignat",
    "alignat*",
    "gathered",
    "gather",
    "gather*",
    "split",
];

/// The display block holding `position`, if any.
pub(crate) fn display_block_at(tree: &SyntaxNode, position: usize) -> Option<&SyntaxNode> {
    let mut found = None;
    let mut node = Some(tree);
    while let Some(current) = node {
        if matches!(
            current.kind,
            SyntaxKind::BlockMath | SyntaxKind::UnclosedBlockMath
        ) {
            found = Some(current);
        }
        node = current
            .children
            .iter()
            .find(|child| child.span.start < position && position <= child.span.end);
    }

    found
}

/// The environments open at the end of `tex`, innermost last.
pub(crate) fn open_environments(tex: &str) -> Vec<String> {
    let mut open: Vec<String> = Vec::new();
    let mut rest = tex;
    while let Some(at) = rest.find('\\') {
        rest = &rest[at + 1..];
        let begins = rest.starts_with("begin{");
        let ends = rest.starts_with("end{");
        if begins || ends {
            let name_start = rest.find('{').unwrap_or(0) + 1;
            if let Some(length) = rest[name_start..].find('}') {
                let name = &rest[name_start..name_start + length];
                if begins {
                    open.push(name.to_owned());
                } else if open.last().is_some_and(|last| last == name) {
                    open.pop();
                }
            }
        }
    }

    open
}

/// Whether a line ends by opening an environment, `\begin{name}` with
/// perhaps one braced argument after it.
fn opens_environment(line: &str) -> bool {
    let ends_begin = |text: &str| {
        text.strip_suffix('}')
            .and_then(|rest| rest.rfind("\\begin{").map(|at| &rest[at + 7..]))
            .is_some_and(|name| !name.is_empty() && !name.contains(['{', '}']))
    };
    let without_argument = line
        .strip_suffix('}')
        .and_then(|rest| rest.rfind('{').map(|at| &line[..at]));

    ends_begin(line) || without_argument.is_some_and(ends_begin)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::testing::{editor, marked, type_keys};

    #[test]
    fn a_pc_moves_by_word_and_paragraph_with_control_and_an_apple_keyboard_by_line_and_note() {
        let key = |name, command, keyboard| Command::for_key(name, command, false, false, keyboard);
        let moving = |unit, forward| {
            Some(Command::Move {
                unit,
                forward,
                extend: false,
            })
        };
        let pc = Keyboard::Pc;
        let apple = Keyboard::Apple;
        assert_eq!(key("ArrowRight", true, pc), moving(Unit::Word, true));
        assert_eq!(key("ArrowUp", true, pc), moving(Unit::Paragraph, false));
        assert_eq!(key("Home", true, pc), moving(Unit::Document, false));
        assert_eq!(key("End", false, pc), moving(Unit::LineEdge, true));
        assert_eq!(
            key("Backspace", true, pc),
            Some(Command::DeleteBy {
                unit: Unit::Word,
                forward: false
            })
        );
        assert_eq!(key("y", true, pc), Some(Command::Redo));
        assert_eq!(key("ArrowRight", true, apple), moving(Unit::LineEdge, true));
        assert_eq!(key("ArrowUp", true, apple), moving(Unit::Document, false));
        assert_eq!(key("Home", true, apple), moving(Unit::LineEdge, false));
        assert_eq!(
            key("Backspace", true, apple),
            Some(Command::DeleteBy {
                unit: Unit::LineEdge,
                forward: false
            })
        );
        assert_eq!(key("y", true, apple), None);
    }

    #[test]
    fn the_cursor_moves_and_selects_by_paragraph() {
        let by = |forward, extend| Command::Move {
            unit: Unit::Paragraph,
            forward,
            extend,
        };
        let text = "One |two.\n\nThree.\n\nFour.";
        assert_eq!(
            after(text, &[by(true, false)]),
            "One two.\n\n|Three.\n\nFour."
        );
        assert_eq!(
            after(text, &[by(false, false)]),
            "|One two.\n\nThree.\n\nFour."
        );
        assert_eq!(
            after(text, &[by(true, false), by(true, false), by(true, false)]),
            "One two.\n\nThree.\n\nFour.|"
        );
        assert_eq!(
            after(text, &[by(true, true)]),
            "One [two.\n\n]Three.\n\nFour."
        );
    }

    fn after(start: &str, commands: &[Command]) -> String {
        let mut editor = editor(start);
        for command in commands {
            editor.run(*command);
        }

        marked(&editor)
    }

    const fn moving(unit: Unit, forward: bool) -> Command {
        Command::Move {
            unit,
            forward,
            extend: false,
        }
    }

    #[test]
    fn arrows_move_and_collapse_a_selection_to_its_side() {
        assert_eq!(after("a|bc", &[moving(Unit::Character, true)]), "ab|c");
        assert_eq!(after("a[bc]", &[moving(Unit::Character, false)]), "a|bc");
        assert_eq!(after("a[bc]", &[moving(Unit::Character, true)]), "abc|");
        assert_eq!(
            after(
                "|aφ",
                &[moving(Unit::Character, true), moving(Unit::Character, true)]
            ),
            "aφ|"
        );
        assert_eq!(
            after("one |two", &[moving(Unit::LineEdge, true)]),
            "one two|"
        );
        assert_eq!(after("one two|", &[moving(Unit::Word, false)]), "one |two");
    }

    #[test]
    fn shift_extends_from_the_anchor() {
        let extend = Command::Move {
            unit: Unit::Word,
            forward: true,
            extend: true,
        };
        assert_eq!(after("|one two", &[extend, extend]), "[one two]");
    }

    #[test]
    fn vertical_motion_keeps_its_column_across_a_short_line() {
        let down = moving(Unit::Line, true);
        assert_eq!(after("abc|d\nx\nabcdef", &[down]), "abcd\nx|\nabcdef");
        assert_eq!(after("abc|d\nx\nabcdef", &[down, down]), "abcd\nx\nabc|def");
        assert_eq!(after("ab|c", &[down]), "abc|");
        assert_eq!(after("ab|c", &[moving(Unit::Line, false)]), "|abc");
    }

    #[test]
    fn an_arrow_takes_a_put_down_cursor_up_without_moving_it() {
        let mut editor = editor("a|bc");
        editor.run(Command::PutCursorDown);
        assert!(!editor.has_cursor());
        editor.run(moving(Unit::Character, true));
        assert!(editor.has_cursor());
        assert_eq!(marked(&editor), "a|bc");
    }

    #[test]
    fn backspace_deletes_back_to_the_last_indentation_stop() {
        assert_eq!(after("ab|", &[Command::Backspace]), "a|");
        assert_eq!(after("      |x", &[Command::Backspace]), "    |x");
        assert_eq!(after("        |x", &[Command::Backspace]), "    |x");
        assert_eq!(after("a[bc]d", &[Command::Backspace]), "a|d");
        assert_eq!(
            after(
                "one two|",
                &[Command::DeleteBy {
                    unit: Unit::Word,
                    forward: false
                }]
            ),
            "one |"
        );
        assert_eq!(after("|ab", &[Command::Delete]), "|b");
    }

    #[test]
    fn backspace_after_markup_deletes_the_markup() {
        assert_eq!(after("  - |item", &[Command::Backspace]), "  |item");
        assert_eq!(after("> |said", &[Command::Backspace]), "|said");
        assert_eq!(after("(|)", &[Command::Backspace]), "|");
    }

    #[test]
    fn enter_continues_a_list_and_ends_it_on_an_empty_item() {
        assert_eq!(after("- one|", &[Command::Enter]), "- one\n- |");
        assert_eq!(after("  9. one|", &[Command::Enter]), "  9. one\n  10. |");
        assert_eq!(
            after("- one|", &[Command::Enter, Command::Enter]),
            "- one\n|"
        );
        assert_eq!(after("> said|", &[Command::Enter]), "> said\n> |");
        assert_eq!(after("> said\n> |", &[Command::Enter]), "> said\n|");
        assert_eq!(after("- one| two", &[Command::Enter]), "- one\n- |two");
    }

    #[test]
    fn enter_keeps_the_indentation() {
        assert_eq!(after("    text|", &[Command::Enter]), "    text\n    |");
        assert_eq!(after("plain|", &[Command::Enter]), "plain\n|");
    }

    #[test]
    fn enter_between_double_dollars_opens_a_display_block() {
        assert_eq!(after("$$|$$", &[Command::Enter]), "$$\n|\n$$");
    }

    #[test]
    fn enter_after_an_open_directive_header_closes_it() {
        assert_eq!(
            after("::: figure a.png|", &[Command::Enter]),
            "::: figure a.png\n|\n:::"
        );
        assert_eq!(
            after("::: figure a.png|\n\n:::", &[Command::Enter]),
            "::: figure a.png\n|\n\n:::"
        );
    }

    #[test]
    fn rows_of_an_aligned_block_end_in_double_breaks() {
        let start = "$$\n\\begin{aligned}\na &= b|\n\\end{aligned}\n$$";
        assert_eq!(
            after(start, &[Command::Enter]),
            "$$\n\\begin{aligned}\na &= b \\\\ \\\\\n|\n\\end{aligned}\n$$"
        );
        let plain = "$$\n\\begin{matrix}\na & b|\n\\end{matrix}\n$$";
        assert_eq!(
            after(plain, &[Command::Enter]),
            "$$\n\\begin{matrix}\na & b\n|\n\\end{matrix}\n$$"
        );
        let opening = "$$\n\\begin{aligned}|\n\\end{aligned}\n$$";
        assert_eq!(
            after(opening, &[Command::Enter]),
            "$$\n\\begin{aligned}\n|\n\\end{aligned}\n$$"
        );
    }

    #[test]
    fn tab_indents_the_selected_lines() {
        assert_eq!(after("[a\nb]", &[Command::Indent]), "[    a\n    b]");
        assert_eq!(after("      |a", &[Command::Outdent]), "  |a");
    }

    #[test]
    fn keys_name_their_commands() {
        assert_eq!(
            Command::for_key("b", true, false, false, Keyboard::Apple),
            Some(Command::Bold)
        );
        assert_eq!(
            Command::for_key("M", true, true, false, Keyboard::Apple),
            Some(Command::DisplayMath)
        );
        assert_eq!(
            Command::for_key("m", true, false, false, Keyboard::Apple),
            Some(Command::Math)
        );
        assert_eq!(
            Command::for_key("e", true, false, false, Keyboard::Apple),
            None,
            "the editor's"
        );
        assert_eq!(
            Command::for_key("l", true, false, false, Keyboard::Apple),
            None,
            "the library's"
        );
        assert_eq!(
            Command::for_key("2", true, false, false, Keyboard::Apple),
            Some(Command::Heading(2))
        );
        assert_eq!(
            Command::for_key("z", true, true, false, Keyboard::Apple),
            Some(Command::Redo)
        );
        assert_eq!(
            Command::for_key("Backspace", false, false, true, Keyboard::Apple),
            Some(Command::DeleteBy {
                unit: Unit::Word,
                forward: false
            })
        );
        assert_eq!(
            Command::for_key("q", false, false, false, Keyboard::Apple),
            None
        );
    }

    #[test]
    fn environments_are_read_open_and_closed() {
        assert_eq!(
            open_environments("\\begin{aligned} a \\begin{cases} b \\end{cases}"),
            ["aligned"]
        );
        assert!(opens_environment("\\begin{aligned}"));
        assert!(opens_environment("  \\begin{alignedat}{2}"));
        assert!(!opens_environment("a &= b"));
    }

    #[test]
    fn typing_then_undo_takes_back_the_run() {
        let mut editor = editor("|");
        type_keys(&mut editor, "word");
        editor.run(Command::Undo);
        assert_eq!(editor.text(), "");
    }
}
