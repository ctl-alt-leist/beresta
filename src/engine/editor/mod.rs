//! The editor: text, selection, undo, input, and the live-preview rules,
//! as state that can be driven and tested without a window. See
//! `docs/2. Developer Guide/7. Editor.md`.
//!
//! [`Editor`] holds one note's text, its selection, its history, and its
//! syntax tree. Every edit goes through [`Editor::dispatch`], which maps the
//! selection through the changes, records them for undo, and parses the
//! text again; typing ([`Editor::input`]) and the commands
//! ([`Editor::run`]) decide what the edit is. The window draws the state and
//! feeds it keys; [`preview`] says what is drawn rendered and what as source.

pub mod asides;
pub(crate) mod change;
mod commands;
pub mod completion;
pub mod follow;
mod formatting;
pub mod highlight;
pub(crate) mod history;
mod input;
pub mod jumps;
pub mod outline;
pub(crate) mod preview;
pub(crate) mod selection;
pub mod spelling;
pub mod text;
pub mod view;
pub mod vocabulary;

use std::time::Instant;

use crate::document::format::parse;
use crate::document::format::syntax::SyntaxNode;
use change::{Change, ChangeSet};
use history::{EditKind, History, Step};
use selection::{Range, Selection};

pub use commands::{Command, Keyboard, Unit};

/// An edit: changes to the text, the selection after them, and its kind.
#[derive(Clone, Debug)]
pub struct Transaction {
    /// The changes, against the text before them.
    pub changes: ChangeSet,
    /// The selection after the changes; none to map the current one.
    pub selection: Option<Selection>,
    /// How undo groups it.
    pub kind: EditKind,
}

impl Transaction {
    /// Only a new selection.
    #[must_use]
    pub fn select(selection: Selection) -> Self {
        Self {
            changes: ChangeSet::default(),
            selection: Some(selection),
            kind: EditKind::Other,
        }
    }
}

/// One note being edited.
pub struct Editor {
    text: String,
    selection: Selection,
    history: History,
    tree: SyntaxNode,
    has_cursor: bool,
    pointer_down: bool,
    started: Instant,
    clock: Option<u64>,
    /// The selection the preview reveals by: the selection, except that it
    /// stays as it was while a pointer button is held.
    shown: Selection,
    /// The column vertical motion keeps, in characters, through a run of
    /// vertical moves.
    goal_column: Option<usize>,
    /// Where closing brackets added for an opening one are, so typing the
    /// closer steps over them.
    closers: Vec<usize>,
    /// Whether it edits plain text rather than a note: what is typed goes
    /// in as typed, and the keys that write Markdown do nothing.
    is_plain: bool,
}

impl Editor {
    /// An editor holding `text`, with the cursor at its start and put down,
    /// so the note opens fully rendered.
    #[must_use]
    pub fn new(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            selection: Selection::cursor(0),
            history: History::default(),
            tree: parse(text),
            has_cursor: false,
            pointer_down: false,
            started: Instant::now(),
            clock: None,
            shown: Selection::cursor(0),
            goal_column: None,
            closers: Vec::new(),
            is_plain: false,
        }
    }

    /// An editor holding plain text, a file that is not a note: typing
    /// inserts exactly what is typed, Enter starts a line at the indent of
    /// the last, and the keys that write Markdown do nothing.
    #[must_use]
    pub fn plain(text: &str) -> Self {
        Self {
            is_plain: true,
            ..Self::new(text)
        }
    }

    /// Whether it edits plain text rather than a note.
    #[must_use]
    pub fn is_plain(&self) -> bool {
        self.is_plain
    }

    /// The text.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The selection.
    #[must_use]
    pub fn selection(&self) -> &Selection {
        &self.selection
    }

    /// The text's syntax tree.
    #[must_use]
    pub fn tree(&self) -> &SyntaxNode {
        &self.tree
    }

    /// Whether the cursor is up: shown, and revealing the source it touches.
    #[must_use]
    pub fn has_cursor(&self) -> bool {
        self.has_cursor
    }

    /// Takes the cursor up or puts it down.
    pub fn set_has_cursor(&mut self, has_cursor: bool) {
        self.has_cursor = has_cursor;
    }

    /// Whether a pointer button is held, which freezes the preview.
    #[must_use]
    pub fn pointer_down(&self) -> bool {
        self.pointer_down
    }

    /// Notes a pointer button pressed or released.
    pub fn set_pointer_down(&mut self, down: bool) {
        self.pointer_down = down;
        if !down {
            self.shown = self.selection.clone();
        }
    }

    /// Sets the time, in milliseconds, that edits are stamped with from now
    /// on, in place of the clock; for tests, and for hosts with their own.
    pub fn set_time(&mut self, milliseconds: u64) {
        self.clock = Some(milliseconds);
    }

    /// Replaces the whole text, as when the file changed outside. The
    /// cursor moves with the text around it: the part that differs is
    /// found between what the two texts share at their ends, and the
    /// selection is carried through that one change. This is not undone.
    pub fn set_text(&mut self, text: &str) {
        let change = smallest_change(&self.text, text);
        self.selection = self
            .selection
            .map(&ChangeSet::one(change))
            .clamped(text.len());
        text.clone_into(&mut self.text);
        self.tree = parse(text);
        self.history = History::default();
        self.closers.clear();
        self.reveal();
    }

    /// Selects from `anchor` to `head`.
    pub fn select(&mut self, anchor: usize, head: usize) {
        let length = self.text.len();
        self.dispatch(Transaction::select(Selection::single(Range::new(
            anchor.min(length),
            head.min(length),
        ))));
    }

    /// Makes an edit.
    pub fn dispatch(&mut self, transaction: Transaction) {
        let before = self.selection.clone();
        let changes = transaction.changes;
        let explicit = transaction.selection.is_some();
        let selection = transaction
            .selection
            .unwrap_or_else(|| before.map(&changes));
        let inverse = changes.invert(&self.text);
        self.text = changes.apply(&self.text);
        self.selection = selection.clamped(self.text.len());
        self.goal_column = None;
        self.track_closers(&changes, explicit);
        self.reveal();
        if changes.is_empty() {
            self.history.close_group();
        } else {
            self.tree = parse(&self.text);
            let time = self.now();
            self.history.record(
                Step { changes, inverse },
                &before,
                &self.selection,
                transaction.kind,
                time,
            );
        }
    }

    /// Moves the added closers with the changes, dropping any no longer
    /// there, and those off the cursor's line once the selection moves.
    fn track_closers(&mut self, changes: &ChangeSet, selection_moved: bool) {
        let line = text::line_at(&self.text, self.selection.main().head);
        let text = &self.text;
        self.closers = self
            .closers
            .iter()
            .map(|position| changes.map(*position, change::Side::After))
            .filter(|position| {
                let character = text[(*position).min(text.len())..].chars().next();
                let is_closer =
                    character.is_some_and(|c| input::BRACKETS.iter().any(|(_, close)| *close == c));
                is_closer && (!selection_moved || (line.from..=line.to).contains(position))
            })
            .collect();
    }

    /// Lets the preview follow the selection, unless a pointer is held.
    fn reveal(&mut self) {
        if !self.pointer_down {
            self.shown = self.selection.clone();
        }
    }

    /// Fills the paragraph at the cursor to `width` characters after an
    /// edit, as part of that edit, so one undo takes back both. The
    /// whitespace the cursor touches is left until a later edit, so a
    /// space just typed at a line's end stays where it was typed.
    pub fn rewrap(&mut self, width: usize) {
        let range = self.selection.main();
        if self.selection.ranges().len() == 1 && range.is_empty() {
            let head = range.head;
            let changes: Vec<Change> = crate::document::format::wrap::rewraps_in_parsed(
                &self.text, &self.tree, head, width,
            )
            .into_iter()
            .filter(|rewrap| !(rewrap.range.start <= head && head <= rewrap.range.end))
            .map(|rewrap| Change::replace(rewrap.range.start, rewrap.range.end, &rewrap.text))
            .collect();
            if !changes.is_empty() {
                let kind = self.history.last_kind().unwrap_or(EditKind::Other);
                self.dispatch(Transaction {
                    changes: ChangeSet::new(changes),
                    selection: None,
                    kind,
                });
            }
        }
    }

    /// Puts `with` in place of the text from `from` to `to`, as one edit
    /// undone alone, the cursor after it.
    pub fn replace(&mut self, from: usize, to: usize, with: &str) {
        let end = from + with.len();
        self.history.close_group();
        self.dispatch(Transaction {
            changes: ChangeSet::one(Change::replace(from, to, with)),
            selection: Some(Selection::cursor(end)),
            kind: EditKind::Other,
        });
        self.history.close_group();
    }

    /// Takes back the last group of edits; false when there is none.
    pub fn undo(&mut self) -> bool {
        let group = self.history.undo();
        if let Some(group) = &group {
            for step in group.steps.iter().rev() {
                self.text = step.inverse.apply(&self.text);
            }
            self.after_history(&group.before);
        }

        group.is_some()
    }

    /// Makes again the last group undone; false when there is none.
    pub fn redo(&mut self) -> bool {
        let group = self.history.redo();
        if let Some(group) = &group {
            for step in &group.steps {
                self.text = step.changes.apply(&self.text);
            }
            self.after_history(&group.after);
        }

        group.is_some()
    }

    fn after_history(&mut self, selection: &Selection) {
        self.tree = parse(&self.text);
        self.selection = selection.clamped(self.text.len());
        self.closers.clear();
        self.reveal();
    }

    fn now(&self) -> u64 {
        self.clock.unwrap_or_else(|| {
            u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
        })
    }

    /// The text between two positions.
    fn slice(&self, from: usize, to: usize) -> &str {
        text::slice(&self.text, from, to)
    }

    /// An edit made range by range: `edit` gives, for each range, its
    /// changes against the current text and the range after them as if
    /// they were the only changes; the ranges are then placed among
    /// everyone's changes.
    fn change_by_range(
        &self,
        kind: EditKind,
        mut edit: impl FnMut(&Self, Range) -> (Vec<Change>, Range),
    ) -> Transaction {
        let edits: Vec<(Vec<Change>, Range)> = self
            .selection
            .ranges()
            .iter()
            .map(|range| edit(self, *range))
            .collect();
        let shifts: Vec<isize> = edits
            .iter()
            .map(|(changes, _)| {
                changes
                    .iter()
                    .map(|change| {
                        isize::try_from(change.insert.len()).unwrap_or(0)
                            - isize::try_from(change.to - change.from).unwrap_or(0)
                    })
                    .sum()
            })
            .collect();
        let ranges = edits
            .iter()
            .enumerate()
            .map(|(n, (_, range))| {
                let shift: isize = shifts[..n].iter().sum();
                Range::new(
                    range.anchor.saturating_add_signed(shift),
                    range.head.saturating_add_signed(shift),
                )
            })
            .collect();

        Transaction {
            changes: ChangeSet::new(edits.into_iter().flat_map(|(changes, _)| changes).collect()),
            selection: Some(Selection::new(ranges, self.selection.main_index())),
            kind,
        }
    }
}

/// The one change that turns `old` into `new`: the stretch between what
/// they share at the start and what they share at the end, kept to whole
/// characters.
fn smallest_change(old: &str, new: &str) -> Change {
    let start = old
        .char_indices()
        .zip(new.chars())
        .find(|((_, a), b)| a != b)
        .map_or(old.len().min(new.len()), |((at, _), _)| at);
    let shared_end = old[start..]
        .chars()
        .rev()
        .zip(new[start..].chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum::<usize>();

    Change::replace(
        start,
        old.len() - shared_end,
        &new[start..new.len() - shared_end],
    )
}

#[cfg(test)]
pub(crate) mod testing {
    //! Helpers for the editor's tests: a text with `|` marking the cursor,
    //! or `[` and `]` the selection.

    use super::Editor;

    /// An editor holding `marked` without its marks, the cursor up and at
    /// `|`, or the selection from `[` to `]`.
    pub fn editor(marked: &str) -> Editor {
        let text: String = marked
            .chars()
            .filter(|c| !matches!(c, '|' | '[' | ']'))
            .collect();
        let mut editor = Editor::new(&text);
        let position = |mark: char| {
            marked.find(mark).map(|at| {
                let earlier = marked[..at]
                    .chars()
                    .filter(|c| matches!(c, '|' | '[' | ']'))
                    .count();
                at - earlier
            })
        };
        match (position('|'), position('['), position(']')) {
            (Some(at), _, _) => editor.select(at, at),
            (None, Some(from), Some(to)) => editor.select(from, to),
            _ => {}
        }
        editor.set_has_cursor(true);
        editor.set_time(0);

        editor
    }

    /// An editor holding `text` as it is, the cursor up and at `position`;
    /// for texts that hold the marks themselves.
    pub fn editor_at(text: &str, position: usize) -> Editor {
        let mut editor = Editor::new(text);
        editor.select(position, position);
        editor.set_has_cursor(true);
        editor.set_time(0);

        editor
    }

    /// The editor's text with `|` at the cursor, or `[` and `]` around the
    /// main selection.
    pub fn marked(editor: &Editor) -> String {
        let range = editor.selection().main();
        let text = editor.text();
        if range.is_empty() {
            format!("{}|{}", &text[..range.head], &text[range.head..])
        } else {
            format!(
                "{}[{}]{}",
                &text[..range.from()],
                &text[range.from()..range.to()],
                &text[range.to()..]
            )
        }
    }

    /// Types `text` a key at a time.
    pub fn type_keys(editor: &mut Editor, text: &str) {
        for character in text.chars() {
            editor.input(&character.to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{editor, editor_at, marked, type_keys};
    use super::*;

    #[test]
    fn a_change_made_elsewhere_moves_the_cursor_with_its_text() {
        let mut after = editor("one two thr|ee");
        after.set_text("one, two, three");
        assert_eq!(marked(&after), "one, two, thr|ee");
        after.set_text("zero, one, two, three");
        assert_eq!(marked(&after), "zero, one, two, thr|ee");
        let mut before = editor("o|ne two");
        before.set_text("one two and more");
        assert_eq!(marked(&before), "o|ne two and more");
        let mut gone = editor("one [two] three");
        gone.set_text("one three");
        let range = gone.selection().main();
        assert_eq!((range.from(), range.to()), (4, 5));
    }

    /// Types `text` a key at a time, filling the paragraph to `width`
    /// after each key, as the app does.
    fn type_wrapping(editor: &mut Editor, text: &str, width: usize) {
        for character in text.chars() {
            editor.input(&character.to_string());
            editor.rewrap(width);
        }
    }

    #[test]
    fn typing_past_the_line_length_carries_the_word_to_the_next_line() {
        let mut typed = editor("one two|");
        type_wrapping(&mut typed, " three four", 10);
        assert_eq!(marked(&typed), "one two\nthree four|");
        type_wrapping(&mut typed, " x", 10);
        assert_eq!(marked(&typed), "one two\nthree four\nx|");
        assert!(typed.undo());
        assert_eq!(typed.text(), "one two");
    }

    #[test]
    fn a_space_typed_at_a_line_end_stays_until_the_next_word() {
        let mut typed = editor("one two|\nthree");
        type_wrapping(&mut typed, " x", 40);
        assert_eq!(marked(&typed), "one two x|\nthree");
    }

    #[test]
    fn deleting_draws_the_next_line_up() {
        let mut deleted = editor("one two\nthree| four");
        for _ in 0..5 {
            deleted.run(Command::Backspace);
            deleted.rewrap(10);
        }
        // The whitespace at the cursor waits for the next key.
        assert_eq!(marked(&deleted), "one two | four");
        type_wrapping(&mut deleted, "x", 40);
        assert_eq!(marked(&deleted), "one two x| four");
    }

    #[test]
    fn the_smallest_change_keeps_whole_characters() {
        let change = smallest_change("aφb", "aψb");
        assert_eq!(
            (change.from, change.to, change.insert.as_str()),
            (1, 3, "ψ")
        );
        let same = smallest_change("same", "same");
        assert_eq!((same.from, same.to, same.insert.as_str()), (4, 4, ""));
        let repeated = smallest_change("aa", "aaa");
        assert_eq!(
            (repeated.from, repeated.to, repeated.insert.as_str()),
            (2, 2, "a")
        );
    }

    #[test]
    fn typing_quickly_is_undone_as_one_and_a_pause_splits_it() {
        let mut editor = editor("|");
        type_keys(&mut editor, "one ");
        editor.set_time(2000);
        type_keys(&mut editor, "two");

        assert!(editor.undo());
        assert_eq!(marked(&editor), "one |");
        assert!(editor.undo());
        assert_eq!(marked(&editor), "|");
        assert!(!editor.undo());
        assert!(editor.redo());
        assert_eq!(marked(&editor), "one |");
    }

    #[test]
    fn moving_the_cursor_ends_a_group_of_typing() {
        let mut editor = editor("ab|");
        type_keys(&mut editor, "c");
        editor.select(0, 0);
        type_keys(&mut editor, "x");
        editor.undo();

        assert_eq!(editor.text(), "abc");
    }

    #[test]
    fn a_note_opens_with_the_cursor_put_down() {
        assert!(!Editor::new("# Title").has_cursor());
    }

    #[test]
    fn a_word_replaced_whole_is_undone_alone() {
        let mut editor = editor_at("The recieved word.", 18);
        type_keys(&mut editor, " More");
        editor.replace(4, 12, "received");
        assert_eq!(marked(&editor), "The received| word. More");
        editor.undo();
        assert_eq!(editor.text(), "The recieved word. More");
    }
}
