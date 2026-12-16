//! The selection: one or more ranges, each with an anchor that stays put and
//! a head that moves.

use crate::editor::change::{ChangeSet, Side};

/// A selected range, or a cursor when anchor and head meet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range {
    /// Where the selection began.
    pub anchor: usize,
    /// Where it ends, and where the cursor is.
    pub head: usize,
}

impl Range {
    /// A range from `anchor` to `head`.
    #[must_use]
    pub fn new(anchor: usize, head: usize) -> Self {
        Self { anchor, head }
    }

    /// A cursor at `position`.
    #[must_use]
    pub fn cursor(position: usize) -> Self {
        Self::new(position, position)
    }

    /// Its start.
    #[must_use]
    pub fn from(self) -> usize {
        self.anchor.min(self.head)
    }

    /// Its end.
    #[must_use]
    pub fn to(self) -> usize {
        self.anchor.max(self.head)
    }

    /// Whether it is a cursor.
    #[must_use]
    pub fn is_empty(self) -> bool {
        self.anchor == self.head
    }

    /// The range after `changes`. A cursor goes after text inserted at it,
    /// as typing leaves it; a range keeps what it selected.
    #[must_use]
    pub fn map(self, changes: &ChangeSet) -> Self {
        if self.is_empty() {
            Self::cursor(changes.map(self.head, Side::After))
        } else {
            let (from_side, to_side) = (Side::After, Side::Before);
            let from = changes.map(self.from(), from_side);
            let to = changes.map(self.to(), to_side).max(from);
            if self.anchor <= self.head {
                Self::new(from, to)
            } else {
                Self::new(to, from)
            }
        }
    }
}

/// The selection: its ranges in order, none overlapping, and which is the
/// main one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    ranges: Vec<Range>,
    main: usize,
}

impl Selection {
    /// One range.
    #[must_use]
    pub fn single(range: Range) -> Self {
        Self {
            ranges: vec![range],
            main: 0,
        }
    }

    /// A cursor at `position`.
    #[must_use]
    pub fn cursor(position: usize) -> Self {
        Self::single(Range::cursor(position))
    }

    /// Several ranges, the one at `main` the main one; they are sorted and
    /// ranges that overlap are joined.
    #[must_use]
    pub fn new(ranges: Vec<Range>, main: usize) -> Self {
        let main_range = ranges.get(main).copied();
        let mut sorted = ranges;
        sorted.sort_by_key(|range| (range.from(), range.to()));
        let mut joined: Vec<Range> = Vec::with_capacity(sorted.len());
        for range in sorted {
            match joined.last_mut() {
                Some(last) if range.from() < last.to() || range == *last => {
                    let to = last.to().max(range.to());
                    *last = Range::new(last.from(), to);
                }
                _ => joined.push(range),
            }
        }
        let main = main_range
            .and_then(|main| {
                joined
                    .iter()
                    .position(|range| range.from() <= main.from() && range.to() >= main.to())
            })
            .unwrap_or(0);

        Self {
            ranges: joined,
            main,
        }
    }

    /// The ranges, in order.
    #[must_use]
    pub fn ranges(&self) -> &[Range] {
        &self.ranges
    }

    /// The main range.
    #[must_use]
    pub fn main(&self) -> Range {
        self.ranges[self.main]
    }

    /// The index of the main range.
    #[must_use]
    pub fn main_index(&self) -> usize {
        self.main
    }

    /// Whether it is a single range.
    #[must_use]
    pub fn is_single(&self) -> bool {
        self.ranges.len() == 1
    }

    /// The selection after `changes`.
    #[must_use]
    pub fn map(&self, changes: &ChangeSet) -> Self {
        Self::new(
            self.ranges.iter().map(|range| range.map(changes)).collect(),
            self.main,
        )
    }

    /// The selection with every position kept within `length`.
    #[must_use]
    pub fn clamped(&self, length: usize) -> Self {
        Self::new(
            self.ranges
                .iter()
                .map(|range| Range::new(range.anchor.min(length), range.head.min(length)))
                .collect(),
            self.main,
        )
    }

    /// Whether any range touches the text from `from` to `to`, its edges
    /// included.
    #[must_use]
    pub fn touches(&self, from: usize, to: usize) -> bool {
        self.ranges
            .iter()
            .any(|range| range.from() <= to && range.to() >= from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::change::Change;

    #[test]
    fn a_cursor_follows_what_is_typed_at_it() {
        let typed = ChangeSet::one(Change::insert(3, "ab"));

        assert_eq!(Range::cursor(3).map(&typed), Range::cursor(5));
    }

    #[test]
    fn a_range_keeps_what_it_selected() {
        let wrapped = ChangeSet::new(vec![Change::insert(4, "*"), Change::insert(8, "*")]);

        assert_eq!(Range::new(4, 8).map(&wrapped), Range::new(5, 9));
        assert_eq!(Range::new(8, 4).map(&wrapped), Range::new(9, 5));
    }

    #[test]
    fn overlapping_ranges_join_and_the_main_one_is_kept() {
        let selection = Selection::new(
            vec![Range::cursor(10), Range::new(1, 4), Range::new(3, 6)],
            0,
        );

        assert_eq!(selection.ranges(), [Range::new(1, 6), Range::cursor(10)]);
        assert_eq!(selection.main(), Range::cursor(10));
    }
}
