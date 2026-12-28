//! Typing, and what the clipboard puts in or takes out. Typed text goes
//! through rules that pair and wrap before it is inserted: `\begin{name}`
//! closes itself, `\left(` adds its `\right)`, `$` pairs and widens to
//! `$$`, a mark's character typed over a selection wraps it, and brackets
//! close themselves.

use crate::editor::change::{Change, ChangeSet};
use crate::editor::commands::open_environments;
use crate::editor::formatting::is_url;
use crate::editor::history::EditKind;
use crate::editor::selection::{Range, Selection};
use crate::editor::text::{self, Line};
use crate::editor::{Editor, Transaction};

/// The brackets that close themselves.
pub(crate) const BRACKETS: [(char, char); 4] = [('(', ')'), ('[', ']'), ('{', '}'), ('$', '$')];

/// Characters before which an opening bracket gets its closer.
const CLOSE_BEFORE: &str = ")]}:;>";

/// Characters that wrap a selection when typed over it.
const WRAPPING: [&str; 4] = ["*", "_", "`", "~"];

/// The delimiters `\left` pairs with a `\right`: `\left(` adds `\right)`.
const RIGHT_OF: [(&str, &str); 3] = [("(", ")"), ("[", "]"), ("|", "|")];

impl Editor {
    /// Types `typed` at the selection.
    pub fn input(&mut self, typed: &str) {
        let handled = !self.is_plain
            && (self.close_environment(typed)
                || self.close_delimiter(typed)
                || self.type_dollar(typed)
                || self.wrap_on_type(typed)
                || self.close_bracket(typed));
        if !handled {
            self.insert_text(typed, EditKind::Type);
        }
    }

    /// Replaces each range with `inserted`, the cursor after it.
    pub(crate) fn insert_text(&mut self, inserted: &str, kind: EditKind) {
        let transaction = self.change_by_range(kind, |_, range| {
            (
                vec![Change::replace(range.from(), range.to(), inserted)],
                Range::cursor(range.from() + inserted.len()),
            )
        });
        self.dispatch(transaction);
    }

    fn single_cursor(&self) -> Option<usize> {
        let range = self.selection.main();

        (self.selection.is_single() && range.is_empty()).then_some(range.head)
    }

    /// The `}` that completes `\begin{name}` adds `\end{name}`, unless the
    /// environment is already closed before the display block ends. A
    /// `\begin` that starts its line gets its `\end` on a line of its own,
    /// with a blank row between for the cursor.
    fn close_environment(&mut self, typed: &str) -> bool {
        let opened = self
            .single_cursor()
            .filter(|_| typed == "}")
            .and_then(|head| {
                let line = text::line_at(&self.text, head);
                let before = &self.text[line.from..head];
                let at = before.rfind("\\begin{")?;
                let name = &before[at + 7..];
                let is_name = !name.is_empty()
                    && name
                        .trim_end_matches('*')
                        .chars()
                        .all(|c| c.is_ascii_alphabetic())
                    && name.matches('*').count() <= 1;
                is_name.then(|| (head, line, at, name.to_owned()))
            });
        let action = opened.and_then(|(head, line, at, name)| {
            let over = usize::from(self.slice(head, head + 1) == "}");
            let rest = self.slice(head + over, head + over + 4000);
            let block_rest = rest.find("$$").map_or(rest, |end| &rest[..end]);
            let closed = open_environments(&format!("\\begin{{{name}}}{block_rest}")).is_empty();
            (!closed).then(|| {
                let before = &self.text[line.from..head];
                let own_line = before[..at].trim().is_empty();
                let indent: String = before
                    .chars()
                    .take_while(|c| *c == ' ' || *c == '\t')
                    .collect();
                let insert = if own_line {
                    format!("}}\n{indent}\n{indent}\\end{{{name}}}")
                } else {
                    format!("}}\\end{{{name}}}")
                };
                let cursor = head + if own_line { 2 + indent.len() } else { 1 };
                (Change::replace(head, head + over, &insert), cursor)
            })
        });
        let handled = action.is_some();
        if let Some((change, cursor)) = action {
            self.dispatch(Transaction {
                changes: ChangeSet::one(change),
                selection: Some(Selection::cursor(cursor)),
                kind: EditKind::Type,
            });
        }

        handled
    }

    /// `\left(` adds its `\right)`, and likewise `[`, `|`, and `\{`.
    fn close_delimiter(&mut self, typed: &str) -> bool {
        let insert = self.single_cursor().and_then(|head| {
            let before = text::slice(&self.text, head.saturating_sub(6), head);
            if typed == "{" && before.ends_with("\\left\\") {
                Some((head, "{\\right\\}".to_owned()))
            } else if before.ends_with("\\left") {
                RIGHT_OF
                    .iter()
                    .find(|(open, _)| *open == typed)
                    .map(|(open, close)| (head, format!("{open}\\right{close}")))
            } else {
                None
            }
        });
        let handled = insert.is_some();
        if let Some((head, insert)) = insert {
            self.dispatch(Transaction {
                changes: ChangeSet::one(Change::insert(head, &insert)),
                selection: Some(Selection::cursor(head + 1)),
                kind: EditKind::Type,
            });
        }

        handled
    }

    /// `$` over a selection wraps it as inline math, and `$` in the middle
    /// of a paired `$|$` widens it to `$$|$$`. At the start of an empty line
    /// a first `$` stays single, since a line reading `$$` opens a display
    /// block that would leave the rest of the note unclosed for a
    /// keystroke; a second one there completes the pair `$$|$$` at once.
    fn type_dollar(&mut self, typed: &str) -> bool {
        let range = self.selection.main();
        let head = range.head;
        let line = text::line_at(&self.text, head);
        let action: Option<(Vec<Change>, Range)> = if typed != "$" {
            None
        } else if !range.is_empty() && self.selection.is_single() {
            Some((
                vec![
                    Change::insert(range.from(), "$"),
                    Change::insert(range.to(), "$"),
                ],
                Range::new(range.anchor + 1, range.head + 1),
            ))
        } else if self.single_cursor().is_none() {
            None
        } else if line.is_blank(&self.text) {
            Some((vec![Change::insert(head, "$")], Range::cursor(head + 1)))
        } else if is_single_dollar_line(&self.text, line, head) {
            Some((vec![Change::insert(head, "$$$")], Range::cursor(head + 1)))
        } else if self.slice(head.saturating_sub(1), head + 1) == "$$"
            && text::before(&self.text, head.saturating_sub(1), 1) != "$"
        {
            Some((vec![Change::insert(head, "$$")], Range::cursor(head + 1)))
        } else {
            None
        };
        let handled = action.is_some();
        if let Some((changes, range)) = action {
            self.dispatch(Transaction {
                changes: ChangeSet::new(changes),
                selection: Some(Selection::single(range)),
                kind: EditKind::Type,
            });
        }

        handled
    }

    /// A mark's character typed over a selection wraps the selection in it
    /// instead of replacing it; typed twice, `*` makes bold.
    fn wrap_on_type(&mut self, typed: &str) -> bool {
        let wraps = WRAPPING.contains(&typed)
            && self
                .selection
                .ranges()
                .iter()
                .any(|range| !range.is_empty());
        if wraps {
            let transaction = self.change_by_range(EditKind::Other, |_, range| {
                if range.is_empty() {
                    (
                        vec![Change::insert(range.from(), typed)],
                        Range::cursor(range.from() + 1),
                    )
                } else {
                    (
                        vec![
                            Change::insert(range.from(), typed),
                            Change::insert(range.to(), typed),
                        ],
                        Range::new(range.anchor + 1, range.head + 1),
                    )
                }
            });
            self.dispatch(transaction);
        }

        wraps
    }

    /// An opening bracket gets its closer when what follows is space or
    /// closing punctuation, and wraps a selection; a closer typed against
    /// one that was added for it steps over it.
    fn close_bracket(&mut self, typed: &str) -> bool {
        let mut characters = typed.chars();
        let character = characters.next().filter(|_| characters.next().is_none());
        let pair = character.and_then(|c| {
            BRACKETS
                .iter()
                .find(|(open, close)| *open == c || *close == c)
        });
        let ranges = self.selection.ranges().to_vec();
        let next = |position: usize| self.text[position..].chars().next();
        let previous = |position: usize| self.text[..position].chars().next_back();
        let steps_over = pair.is_some_and(|(_, close)| {
            Some(*close) == character
                && ranges.iter().all(|range| {
                    range.is_empty()
                        && next(range.head) == Some(*close)
                        && self.closers.contains(&range.head)
                })
        });
        let opens = pair
            .filter(|(open, _)| Some(*open) == character)
            .is_some_and(|(open, close)| {
                ranges.iter().all(|range| {
                    let after = next(range.head);
                    let fits = if open == close {
                        after.is_none_or(|c| !text::is_word_char(c))
                            && previous(range.head).is_none_or(|c| !text::is_word_char(c))
                    } else {
                        after.is_none_or(|c| c.is_whitespace() || CLOSE_BEFORE.contains(c))
                    };
                    !range.is_empty() || fits
                })
            });
        if steps_over {
            let moved = ranges
                .iter()
                .map(|range| Range::cursor(range.head + 1))
                .collect();
            self.dispatch(Transaction::select(Selection::new(
                moved,
                self.selection.main_index(),
            )));
        } else if let Some((open, close)) = pair.filter(|_| opens) {
            let (open, close) = (open.to_string(), close.to_string());
            let transaction = self.change_by_range(EditKind::Type, |_, range| {
                if range.is_empty() {
                    (
                        vec![Change::insert(range.head, &format!("{open}{close}"))],
                        Range::cursor(range.head + open.len()),
                    )
                } else {
                    (
                        vec![
                            Change::insert(range.from(), &open),
                            Change::insert(range.to(), &close),
                        ],
                        Range::new(range.anchor + open.len(), range.head + open.len()),
                    )
                }
            });
            self.dispatch(transaction);
            let added: Vec<usize> = self
                .selection
                .ranges()
                .iter()
                .filter(|range| range.is_empty())
                .map(|range| range.head)
                .collect();
            self.closers.extend(added);
        }

        steps_over || opens
    }

    // ========================================================================
    // The clipboard
    // ========================================================================

    /// What copying takes: the source of each selected range, joined by
    /// line breaks, or with nothing selected the lines the cursors are on.
    #[must_use]
    pub fn copy(&self) -> String {
        let ranges = self.selection.ranges();
        if ranges.iter().all(|range| range.is_empty()) {
            let mut lines: Vec<&str> = ranges
                .iter()
                .map(|range| text::line_at(&self.text, range.head).text(&self.text))
                .collect();
            lines.dedup();
            lines.iter().flat_map(|line| [*line, "\n"]).collect()
        } else {
            ranges
                .iter()
                .filter(|range| !range.is_empty())
                .map(|range| self.slice(range.from(), range.to()))
                .collect::<Vec<_>>()
                .join("\n")
        }
    }

    /// Copies, then deletes what was copied; returns what was copied.
    pub fn cut(&mut self) -> String {
        let copied = self.copy();
        let lines = self.selection.ranges().iter().all(|range| range.is_empty());
        let transaction = self.change_by_range(EditKind::Other, |editor, range| {
            let (from, to) = if lines {
                let line = text::line_at(editor.text(), range.head);
                (line.from, (line.to + 1).min(editor.text().len()))
            } else {
                (range.from(), range.to())
            };
            (vec![Change::delete(from, to)], Range::cursor(from))
        });
        self.dispatch(transaction);

        copied
    }

    /// Pastes `pasted`. An address pasted over selected words makes them a
    /// link to it; anything else is inserted as it is, its lines ending in
    /// LF as a note's do.
    pub fn paste(&mut self, pasted: &str) {
        // Windows's clipboard ends lines in CR LF; a note's text is held in
        // the one form a file is read in.
        let pasted =
            crate::files::canonical_text(pasted.as_bytes()).unwrap_or_else(|| pasted.to_owned());
        let pasted = pasted.as_str();
        let address = pasted.trim();
        let over_words =
            self.selection.ranges().iter().any(|range| {
                !range.is_empty() && !is_url(self.slice(range.from(), range.to()).trim())
            });
        if over_words && is_url(address) {
            let transaction = self.change_by_range(EditKind::Other, |editor, range| {
                let words = editor.slice(range.from(), range.to());
                let insert = if range.is_empty() {
                    address.to_owned()
                } else {
                    format!("[{words}]({address})")
                };
                (
                    vec![Change::replace(range.from(), range.to(), &insert)],
                    Range::cursor(range.from() + insert.len()),
                )
            });
            self.dispatch(transaction);
        } else {
            self.insert_text(pasted, EditKind::Other);
        }
    }

    /// Inserts a `::: figure` block for each name, at the blank line holding
    /// `position` or after the paragraph holding it, set off by blank
    /// lines; the cursor goes to the first caption. Saving the images the
    /// names refer to is the host's.
    pub fn insert_figures(&mut self, names: &[&str], position: usize) {
        let at = block_point(&self.text, position);
        let line = text::line_at(&self.text, at);
        let filled = |number: usize| {
            number >= 1
                && text::line(&self.text, number).is_some_and(|line| !line.is_blank(&self.text))
        };
        let on_blank = !filled(line.number);
        let lead = if !on_blank {
            "\n\n"
        } else if filled(line.number - 1) {
            "\n"
        } else {
            ""
        };
        let tail = if on_blank && filled(line.number + 1) {
            "\n"
        } else {
            ""
        };
        let blocks: Vec<String> = names
            .iter()
            .map(|name| format!("::: figure {name}\n\n\n\n:::"))
            .collect();
        let insert = format!("{lead}{}{tail}", blocks.join("\n\n"));
        let from = if on_blank { line.from } else { at };
        let to = if on_blank { line.to } else { at };
        let first = names.first().copied().unwrap_or_default();
        let caption = from + lead.len() + format!("::: figure {first}\n\n").len();
        if !names.is_empty() {
            self.dispatch(Transaction {
                changes: ChangeSet::one(Change::replace(from, to, &insert)),
                selection: Some(Selection::cursor(caption)),
                kind: EditKind::Other,
            });
        }
    }
}

/// Whether the cursor sits right after a lone `$` that is its line's only
/// content.
fn is_single_dollar_line(text: &str, line: Line, head: usize) -> bool {
    line.text(text).trim() == "$"
        && text::before(text, head, 1) == "$"
        && text[head..line.to].trim().is_empty()
}

/// Where a block goes for `position`: the position itself on a blank line,
/// or the end of the paragraph holding it.
fn block_point(text: &str, position: usize) -> usize {
    let mut line = text::line_at(text, position);
    while !line.is_blank(text)
        && text::line(text, line.number + 1).is_some_and(|next| !next.is_blank(text))
    {
        line = text::line(text, line.number + 1).unwrap_or(line);
    }

    if line.is_blank(text) {
        line.from
    } else {
        line.to
    }
}

#[cfg(test)]
mod tests {
    use crate::editor::Command;
    use crate::editor::testing::{editor, marked, type_keys};

    fn typed(start: &str, keys: &str) -> String {
        let mut editor = editor(start);
        type_keys(&mut editor, keys);

        marked(&editor)
    }

    #[test]
    fn dollars_pair_and_the_closer_is_stepped_over() {
        assert_eq!(typed("Then |", "$x^2"), "Then $x^2|$");
        assert_eq!(typed("Then |", "$x^2$ works."), "Then $x^2$ works.|");
    }

    #[test]
    fn a_dollar_starting_a_line_stays_single() {
        assert_eq!(typed("a\n|\nb", "$"), "a\n$|\nb");
        assert_eq!(typed("a\n|\nb", "$x$ starts"), "a\n$x$ starts|\nb");
    }

    #[test]
    fn two_dollars_on_an_empty_line_open_a_display_and_enter_opens_it() {
        let mut editor = editor("|");
        type_keys(&mut editor, "$$");
        assert_eq!(marked(&editor), "$$|$$");
        editor.run(Command::Enter);
        type_keys(&mut editor, "y = mx + b");
        assert_eq!(marked(&editor), "$$\ny = mx + b|\n$$");
    }

    #[test]
    fn a_dollar_inside_a_pair_widens_it() {
        assert_eq!(typed("a |", "$$"), "a $$|$$");
    }

    #[test]
    fn a_dollar_over_a_selection_wraps_it() {
        assert_eq!(typed("so [x] here", "$"), "so $[x]$ here");
    }

    #[test]
    fn environments_close_themselves_and_rows_end_in_double_breaks() {
        let mut editor = editor("$$\n|\n$$");
        type_keys(&mut editor, "\\begin{aligned}");
        assert_eq!(
            marked(&editor),
            "$$\n\\begin{aligned}\n|\n\\end{aligned}\n$$"
        );
        type_keys(&mut editor, "a &= b");
        editor.run(Command::Enter);
        type_keys(&mut editor, "&= c");
        assert_eq!(
            editor.text(),
            "$$\n\\begin{aligned}\na &= b \\\\ \\\\\n&= c\n\\end{aligned}\n$$"
        );
    }

    #[test]
    fn an_environment_already_closed_is_not_closed_again() {
        assert_eq!(
            typed("$$\n\\begin{cases|\n\\end{cases}\n$$", "}"),
            "$$\n\\begin{cases}|\n\\end{cases}\n$$"
        );
        assert_eq!(
            typed("$x = \\begin{matrix|$", "}"),
            "$x = \\begin{matrix}|\\end{matrix}$"
        );
    }

    #[test]
    fn left_delimiters_add_their_right() {
        assert_eq!(typed("$|x$", "\\left("), "$\\left(|\\right)x$");
        assert_eq!(typed("$|$", "\\left\\{"), "$\\left\\{|\\right\\}$");
    }

    #[test]
    fn brackets_close_before_space_and_wrap_a_selection() {
        assert_eq!(typed("a |", "("), "a (|)");
        assert_eq!(typed("a |", "()"), "a ()|");
        assert_eq!(typed("a |word", "("), "a (|word");
        assert_eq!(typed("a |)", "{"), "a {|})");
        let mut wrapped = editor("a [b]");
        type_keys(&mut wrapped, "(");
        assert_eq!(wrapped.text(), "a (b)");
    }

    #[test]
    fn a_closer_not_added_for_the_bracket_is_typed() {
        let mut editor = editor("(|)");
        editor.set_has_cursor(true);
        type_keys(&mut editor, ")");
        assert_eq!(marked(&editor), "()|)");
    }

    #[test]
    fn a_closer_is_forgotten_once_the_cursor_leaves_its_line() {
        let mut editor = editor("a\n|");
        type_keys(&mut editor, "(");
        editor.select(0, 0);
        editor.select(3, 3);
        type_keys(&mut editor, ")");
        assert_eq!(marked(&editor), "a\n()|)");
    }

    #[test]
    fn mark_characters_wrap_a_selection() {
        assert_eq!(typed("one [word] here", "*"), "one *[word]* here");
        assert_eq!(typed("one [word] here", "~~"), "one ~~[word]~~ here");
    }

    #[test]
    fn typing_replaces_the_selection() {
        assert_eq!(typed("one [word] here", "x"), "one x| here");
    }

    #[test]
    fn copy_takes_the_source_and_an_empty_selection_takes_the_line() {
        let editor_with_math = editor("so [$x^2$ **b**] c");
        assert_eq!(editor_with_math.copy(), "$x^2$ **b**");
        let mut line = editor("one\ntw|o\nthree");
        assert_eq!(line.copy(), "two\n");
        assert_eq!(line.cut(), "two\n");
        assert_eq!(marked(&line), "one\n|three");
    }

    #[test]
    fn an_address_pasted_over_words_links_them() {
        let mut editor = editor("read [the paper] now");
        editor.paste("https://arxiv.org/abs/1234.5678");
        assert_eq!(
            marked(&editor),
            "read [the paper](https://arxiv.org/abs/1234.5678)| now"
        );

        let mut plain = super::super::testing::editor("read |now");
        plain.paste("https://arxiv.org");
        assert_eq!(plain.text(), "read https://arxiv.orgnow");
    }

    #[test]
    fn text_pasted_with_windows_line_breaks_breaks_its_lines_as_a_note_does() {
        let mut editor = editor("Before |after");
        editor.paste("one\r\n\r\n---\r\ntwo ");
        assert_eq!(marked(&editor), "Before one\n\n---\ntwo |after");
    }

    #[test]
    fn figures_go_after_the_paragraph_with_the_cursor_on_the_caption() {
        let mut editor = editor("A paragraph| of text.\n\nThe next.");
        let at = editor.selection().main().head;
        editor.insert_figures(&["phase-portrait.png"], at);
        assert_eq!(
            marked(&editor),
            "A paragraph of text.\n\n::: figure phase-portrait.png\n\n|\n\n:::\n\nThe next."
        );

        let mut blank = super::super::testing::editor("First.\n|\nSecond.");
        let at = blank.selection().main().head;
        blank.insert_figures(&["a.png"], at);
        assert_eq!(
            blank.text(),
            "First.\n\n::: figure a.png\n\n\n\n:::\n\nSecond."
        );
    }
}
