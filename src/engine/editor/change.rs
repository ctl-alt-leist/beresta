//! Changes to the text, and how positions move through them.

/// One replacement: the text between `from` and `to` becomes `insert`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    /// Where the replaced text starts.
    pub from: usize,
    /// Where it ends.
    pub to: usize,
    /// What takes its place.
    pub insert: String,
}

impl Change {
    /// `insert` put in at `at`.
    #[must_use]
    pub fn insert(at: usize, insert: &str) -> Self {
        Self {
            from: at,
            to: at,
            insert: insert.to_owned(),
        }
    }

    /// The text from `from` to `to` removed.
    #[must_use]
    pub fn delete(from: usize, to: usize) -> Self {
        Self {
            from,
            to,
            insert: String::new(),
        }
    }

    /// The text from `from` to `to` replaced by `insert`.
    #[must_use]
    pub fn replace(from: usize, to: usize, insert: &str) -> Self {
        Self {
            from,
            to,
            insert: insert.to_owned(),
        }
    }
}

/// Which way a position at the edge of a change goes: before what is
/// inserted there, or after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// It stays before the inserted text.
    Before,
    /// It moves past the inserted text.
    After,
}

/// Changes made at once, each against the text before any of them, in
/// order and not overlapping.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChangeSet {
    changes: Vec<Change>,
}

impl ChangeSet {
    /// The changes, put in order; changes that do nothing are dropped.
    #[must_use]
    pub fn new(mut changes: Vec<Change>) -> Self {
        changes.retain(|change| change.from != change.to || !change.insert.is_empty());
        changes.sort_by_key(|change| (change.from, change.to));

        Self { changes }
    }

    /// One change.
    #[must_use]
    pub fn one(change: Change) -> Self {
        Self::new(vec![change])
    }

    /// Whether it changes nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    /// The changes, in order.
    #[must_use]
    pub fn changes(&self) -> &[Change] {
        &self.changes
    }

    /// The text after the changes.
    #[must_use]
    pub fn apply(&self, text: &str) -> String {
        let mut result = String::with_capacity(text.len());
        let mut position = 0;
        for change in &self.changes {
            result.push_str(&text[position..change.from]);
            result.push_str(&change.insert);
            position = change.to;
        }
        result.push_str(&text[position..]);

        result
    }

    /// Where `position` lands after the changes. A position inside replaced
    /// text goes to the replacement's start or end, by `side`.
    #[must_use]
    pub fn map(&self, position: usize, side: Side) -> usize {
        let mut shift: isize = 0;
        let mut landed = None;
        for change in self
            .changes
            .iter()
            .take_while(|change| change.from <= position)
        {
            let deleted = change.to - change.from;
            let inserted = change.insert.len();
            let start = change.from.saturating_add_signed(shift);
            if landed.is_none() && position <= change.to {
                let is_insertion = change.from == change.to;
                landed = Some(if position == change.from && !is_insertion {
                    start
                } else if position == change.to && !is_insertion {
                    start + inserted
                } else {
                    match side {
                        Side::Before => start,
                        Side::After => start + inserted,
                    }
                });
            }
            shift += isize::try_from(inserted).unwrap_or(0) - isize::try_from(deleted).unwrap_or(0);
        }

        landed.unwrap_or_else(|| position.saturating_add_signed(shift))
    }

    /// The changes that undo these, given the text they were made to.
    #[must_use]
    pub fn invert(&self, text: &str) -> Self {
        let mut shift: isize = 0;
        let mut inverse = Vec::with_capacity(self.changes.len());
        for change in &self.changes {
            let from = change.from.saturating_add_signed(shift);
            inverse.push(Change::replace(
                from,
                from + change.insert.len(),
                &text[change.from..change.to],
            ));
            shift += isize::try_from(change.insert.len()).unwrap_or(0)
                - isize::try_from(change.to - change.from).unwrap_or(0);
        }

        Self { changes: inverse }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_apply_against_the_text_before_them() {
        let set = ChangeSet::new(vec![Change::insert(8, "**"), Change::insert(4, "**")]);

        assert_eq!(set.apply("one word here"), "one **word** here");
    }

    #[test]
    fn positions_move_with_the_changes_around_them() {
        let set = ChangeSet::new(vec![Change::insert(4, "**"), Change::insert(8, "**")]);

        assert_eq!(set.map(2, Side::After), 2);
        assert_eq!(set.map(4, Side::Before), 4);
        assert_eq!(set.map(4, Side::After), 6);
        assert_eq!(set.map(6, Side::After), 8);
        assert_eq!(set.map(8, Side::Before), 10);
        assert_eq!(set.map(13, Side::After), 17);
    }

    #[test]
    fn a_position_in_deleted_text_goes_to_its_edge() {
        let set = ChangeSet::one(Change::replace(2, 6, "xy"));

        assert_eq!(set.map(4, Side::Before), 2);
        assert_eq!(set.map(4, Side::After), 4);
        assert_eq!(set.map(6, Side::Before), 4);
        assert_eq!(set.map(8, Side::After), 6);
    }

    #[test]
    fn the_inverse_restores_the_text() {
        let text = "one word here";
        let set = ChangeSet::new(vec![Change::replace(0, 3, "two"), Change::delete(8, 13)]);
        let changed = set.apply(text);

        assert_eq!(changed, "two word");
        assert_eq!(set.invert(text).apply(&changed), text);
    }
}
