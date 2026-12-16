//! Undo and redo. Edits are kept in groups: a run of typing, or of deleting,
//! made quickly and each where the last left the cursor, is one group, so
//! undo takes back a word or a phrase rather than a letter.

use crate::editor::change::ChangeSet;
use crate::editor::selection::Selection;

/// How long a pause, in milliseconds, ends a group of typing.
pub const GROUP_PAUSE: u64 = 500;

/// What kind of edit a change is, which decides how undo groups it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKind {
    /// Typing.
    Type,
    /// Deleting with Backspace or Delete.
    Delete,
    /// A formatting command, a paste, or any other edit: a group alone.
    Other,
}

/// One edit: its changes and the changes that undo them.
#[derive(Clone, Debug)]
pub struct Step {
    /// The changes made.
    pub changes: ChangeSet,
    /// The changes that take them back.
    pub inverse: ChangeSet,
}

/// Edits undone together.
#[derive(Clone, Debug)]
pub struct Group {
    /// The edits, in the order they were made.
    pub steps: Vec<Step>,
    /// The selection before the first.
    pub before: Selection,
    /// The selection after the last.
    pub after: Selection,
    kind: EditKind,
    time: u64,
}

/// What can be undone and redone.
#[derive(Clone, Debug, Default)]
pub struct History {
    done: Vec<Group>,
    undone: Vec<Group>,
}

impl History {
    /// Records an edit made at `time`, in milliseconds, joining the last
    /// group when it continues it.
    pub fn record(
        &mut self,
        step: Step,
        before: &Selection,
        after: &Selection,
        kind: EditKind,
        time: u64,
    ) {
        let joins = self.done.last().is_some_and(|last| {
            last.kind == kind
                && kind != EditKind::Other
                && time.saturating_sub(last.time) < GROUP_PAUSE
        });
        match self.done.last_mut() {
            Some(last) if joins => {
                last.steps.push(step);
                last.after = after.clone();
                last.time = time;
            }
            _ => self.done.push(Group {
                steps: vec![step],
                before: before.clone(),
                after: after.clone(),
                kind,
                time,
            }),
        }
        self.undone.clear();
    }

    /// The kind of the last edit made, if any.
    #[must_use]
    pub fn last_kind(&self) -> Option<EditKind> {
        self.done.last().map(|group| group.kind)
    }

    /// Ends the current group, so the next edit begins another.
    pub fn close_group(&mut self) {
        if let Some(last) = self.done.last_mut() {
            last.kind = EditKind::Other;
        }
    }

    /// The group to undo, moved to the redo list.
    pub fn undo(&mut self) -> Option<Group> {
        let group = self.done.pop();
        if let Some(group) = &group {
            self.undone.push(group.clone());
        }

        group
    }

    /// The group to redo, moved back to the undo list.
    pub fn redo(&mut self) -> Option<Group> {
        let group = self.undone.pop();
        if let Some(group) = &group {
            let mut closed = group.clone();
            closed.kind = EditKind::Other;
            self.done.push(closed);
        }

        group
    }
}
