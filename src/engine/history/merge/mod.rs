//! Merging: two states of the project that grew apart, joined against the
//! state they share. Text merges by line, and since a paragraph of a note is
//! one line, by paragraph; where both sides changed the same passage the
//! local text stays and the incoming one is recorded as a conflict, never
//! written as a second file.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use similar::{MergeResolution, TextDiff, TextMerge};

use crate::history::HistoryError;
use crate::history::store::{ObjectName, Snapshot, Store};

/// How alike a deleted file and an added one must be, as the share of their
/// lines in common, to be taken for one file moved and edited.
const MOVE_SIMILARITY: f32 = 0.6;

/// What a conflict is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictKind {
    /// Both sides changed the same passage of a text file.
    Text,
    /// Both sides changed a file that is not text.
    Binary,
    /// This side deleted a file the other side changed; it is kept.
    DeletedHere,
    /// The other side deleted a file this side changed; it is kept.
    DeletedThere,
}

/// A path whose merge kept the local version of something the other side
/// also changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conflict {
    /// The path, as the merged snapshot has it.
    pub path: String,
    /// What the two sides did.
    pub kind: ConflictKind,
    /// The other side's version, when it has one.
    pub incoming: Option<ObjectName>,
    /// The version both sides began from, when there was one.
    pub base: Option<ObjectName>,
}

/// The merge of a text file: the merged text, with the local side's
/// passages wherever the two overlap, and whether any did.
#[must_use]
pub fn merge_text(base: &str, ours: &str, theirs: &str) -> (String, bool) {
    let merge = TextMerge::from_lines(base, ours, theirs);
    let mut text = String::new();
    for region in merge.regions() {
        let (range, line) = match region.resolution() {
            MergeResolution::Unchanged => (region.base_range(), 0),
            MergeResolution::Theirs => (region.theirs_range(), 2),
            _ => (region.ours_range(), 1),
        };
        for n in range {
            let piece = match line {
                0 => merge.base_line(n),
                1 => merge.ours_line(n),
                _ => merge.theirs_line(n),
            };
            text.push_str(piece.unwrap_or(""));
        }
    }

    (text, merge.is_conflicted())
}

/// The merge of two snapshots against the one both began from, path by
/// path: a path one side changed takes that side; a text both changed is
/// merged; a file one side moved, by name or by name and contents together,
/// is followed to where it went.
///
/// # Errors
///
/// A blob that must be read to merge is not in the store.
pub fn merge_snapshots(
    store: &Store,
    base: &Snapshot,
    ours: &Snapshot,
    theirs: &Snapshot,
) -> Result<(Snapshot, Vec<Conflict>), HistoryError> {
    let our_moves = moves(store, base, ours)?;
    let their_moves = moves(store, base, theirs)?;
    let mut merged = BTreeMap::new();
    let mut conflicts = Vec::new();
    let mut placed = BTreeSet::new();

    // Each file both began from, wherever each side now keeps it.
    for (path, &blob) in &base.files {
        let our_path = our_moves.get(path).unwrap_or(path);
        let their_path = their_moves.get(path).unwrap_or(path);
        let target = if our_path == path {
            their_path
        } else {
            our_path
        };
        let sides = Sides {
            base: Some(blob),
            ours: ours.files.get(our_path).copied(),
            theirs: theirs.files.get(their_path).copied(),
        };
        placed.insert(our_path.clone());
        placed.insert(their_path.clone());
        if let Some(blob) = merge_one(store, target, sides, &mut conflicts)? {
            merged.insert(target.clone(), blob);
        }
    }

    // Files either side added.
    let added: BTreeSet<&String> = ours
        .files
        .keys()
        .chain(theirs.files.keys())
        .filter(|path| !placed.contains(*path))
        .collect();
    for path in added {
        let sides = Sides {
            base: None,
            ours: ours.files.get(path).copied(),
            theirs: theirs.files.get(path).copied(),
        };
        if let Some(blob) = merge_one(store, path, sides, &mut conflicts)? {
            merged.insert(path.clone(), blob);
        }
    }

    Ok((Snapshot { files: merged }, conflicts))
}

/// One file in the three states a merge compares.
#[derive(Clone, Copy)]
struct Sides {
    base: Option<ObjectName>,
    ours: Option<ObjectName>,
    theirs: Option<ObjectName>,
}

/// The merged blob of one file, none when it is deleted, with any conflict
/// recorded.
fn merge_one(
    store: &Store,
    path: &str,
    sides: Sides,
    conflicts: &mut Vec<Conflict>,
) -> Result<Option<ObjectName>, HistoryError> {
    let Sides { base, ours, theirs } = sides;
    let conflict = |kind| Conflict {
        path: path.to_owned(),
        kind,
        incoming: theirs,
        base,
    };
    let merged = if ours == theirs || theirs == base {
        ours
    } else if ours == base {
        theirs
    } else {
        match (ours, theirs) {
            (None, kept) => {
                conflicts.push(conflict(ConflictKind::DeletedHere));
                kept
            }
            (kept, None) => {
                conflicts.push(conflict(ConflictKind::DeletedThere));
                kept
            }
            (Some(our_blob), Some(their_blob)) => {
                let base_text = match base {
                    Some(blob) => text_in(store, blob)?,
                    None => Some(String::new()),
                };
                let texts = (
                    base_text,
                    text_in(store, our_blob)?,
                    text_in(store, their_blob)?,
                );
                if let (Some(base_text), Some(our_text), Some(their_text)) = texts {
                    let (text, is_conflicted) = merge_text(&base_text, &our_text, &their_text);
                    if is_conflicted {
                        conflicts.push(conflict(ConflictKind::Text));
                    }
                    Some(store.put(text.as_bytes())?)
                } else {
                    conflicts.push(conflict(ConflictKind::Binary));
                    Some(our_blob)
                }
            }
        }
    };

    Ok(merged)
}

/// The text of the blob `blob`, when it is text and has arrived: media on
/// its way is never merged, and so is never waited for.
fn text_in(store: &Store, blob: ObjectName) -> Result<Option<String>, HistoryError> {
    let text = if store.has(blob) {
        text_of(&store.get(blob)?)
    } else {
        None
    };

    Ok(text)
}

/// The text of a file, when it is text.
fn text_of(bytes: &[u8]) -> Option<String> {
    std::str::from_utf8(bytes)
        .ok()
        .filter(|text| !text.contains('\0'))
        .map(str::to_owned)
}

/// The files `side` moved since `base`: each path it no longer has, mapped
/// to the new path that holds the same blob, or else the most similar text.
fn moves(
    store: &Store,
    base: &Snapshot,
    side: &Snapshot,
) -> Result<BTreeMap<String, String>, HistoryError> {
    let gone: Vec<(&String, ObjectName)> = base
        .files
        .iter()
        .filter(|(path, _)| !side.files.contains_key(*path))
        .map(|(path, blob)| (path, *blob))
        .collect();
    let mut arrived: Vec<(&String, ObjectName)> = side
        .files
        .iter()
        .filter(|(path, _)| !base.files.contains_key(*path))
        .map(|(path, blob)| (path, *blob))
        .collect();
    let mut moved = BTreeMap::new();
    let mut unmatched = Vec::new();

    for (path, blob) in gone {
        match arrived.iter().position(|(_, other)| *other == blob) {
            Some(n) => {
                moved.insert(path.clone(), arrived.remove(n).0.clone());
            }
            None => unmatched.push((path, blob)),
        }
    }
    for (path, blob) in unmatched {
        // Only a text can be matched by likeness.
        let old = text_in(store, blob)?;
        let mut best: Option<(usize, f32)> = None;
        for (n, (_, other)) in arrived.iter().enumerate().filter(|_| old.is_some()) {
            if let Some(new) = text_in(store, *other)? {
                let ratio = TextDiff::from_lines(old.as_deref().unwrap_or_default(), &new).ratio();
                if ratio >= MOVE_SIMILARITY && best.is_none_or(|(_, high)| ratio > high) {
                    best = Some((n, ratio));
                }
            }
        }
        if let Some((n, _)) = best {
            moved.insert(path.clone(), arrived.remove(n).0.clone());
        }
    }

    Ok(moved)
}

/// Every revision `revision` descends from, itself included.
///
/// # Errors
///
/// A revision on the way is not in the store.
pub fn ancestors(store: &Store, revision: ObjectName) -> Result<HashSet<ObjectName>, HistoryError> {
    let mut seen = HashSet::new();
    let mut pending = vec![revision];
    while let Some(next) = pending.pop() {
        if seen.insert(next) {
            pending.extend(store.revision(next)?.parents);
        }
    }

    Ok(seen)
}

/// The revision two others both descend from that is nearest to them: of
/// the shared ancestors, those no other shared ancestor descends from, and of
/// those the latest. None when the two share no history.
///
/// # Errors
///
/// A revision on the way is not in the store.
pub fn common_ancestor(
    store: &Store,
    first: ObjectName,
    second: ObjectName,
) -> Result<Option<ObjectName>, HistoryError> {
    let of_first = ancestors(store, first)?;
    let shared: Vec<ObjectName> = ancestors(store, second)?
        .into_iter()
        .filter(|revision| of_first.contains(revision))
        .collect();
    let mut below = HashSet::new();
    for revision in &shared {
        for parent in store.revision(*revision)?.parents {
            if !below.contains(&parent) {
                below.extend(ancestors(store, parent)?);
            }
        }
    }
    let mut nearest = None;
    for revision in shared
        .into_iter()
        .filter(|revision| !below.contains(revision))
    {
        let time = store.revision(revision)?.time;
        if nearest.is_none_or(|(_, latest)| (time, revision) > latest) {
            nearest = Some((revision, (time, revision)));
        }
    }

    Ok(nearest.map(|(revision, _)| revision))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::store::Revision;

    #[test]
    fn edits_to_different_paragraphs_both_survive() {
        let base = "First.\n\nSecond.\n\nThird.\n";
        let ours = "First, revised.\n\nSecond.\n\nThird.\n";
        let theirs = "First.\n\nSecond.\n\nThird, revised.\n";

        assert_eq!(
            merge_text(base, ours, theirs),
            (
                "First, revised.\n\nSecond.\n\nThird, revised.\n".to_owned(),
                false
            )
        );
    }

    #[test]
    fn edits_to_one_paragraph_keep_the_local_text() {
        let base = "First.\n\nSecond.\n";
        let ours = "First, here.\n\nSecond.\n";
        let theirs = "First, there.\n\nSecond, there.\n";

        // The second paragraph changed on one side only and is taken.
        assert_eq!(
            merge_text(base, ours, theirs),
            ("First, here.\n\nSecond, there.\n".to_owned(), true)
        );
    }

    struct Fixture {
        _directory: tempfile::TempDir,
        store: Store,
    }

    impl Fixture {
        fn new() -> Self {
            let directory = tempfile::tempdir().expect("a temporary directory");
            let store = Store::open(directory.path()).expect("the store opens");
            Self {
                _directory: directory,
                store,
            }
        }

        fn snapshot(&self, files: &[(&str, &str)]) -> Snapshot {
            Snapshot {
                files: files
                    .iter()
                    .map(|(path, text)| {
                        let blob = self.store.put(text.as_bytes()).expect("stored");
                        ((*path).to_owned(), blob)
                    })
                    .collect(),
            }
        }

        fn text(&self, snapshot: &Snapshot, path: &str) -> String {
            let blob = snapshot.files[path];
            String::from_utf8(self.store.get(blob).expect("read")).expect("text")
        }

        fn revision(&self, parents: &[ObjectName], time: u64) -> ObjectName {
            let snapshot = self
                .store
                .put_snapshot(&Snapshot::default())
                .expect("stored");
            let revision = Revision {
                snapshot,
                parents: parents.to_vec(),
                device: "d".to_owned(),
                time,
            };
            self.store.put_revision(&revision).expect("stored")
        }
    }

    #[test]
    fn each_side_takes_what_only_it_changed() {
        let fixture = Fixture::new();
        let base = fixture.snapshot(&[("a.md", "A\n"), ("b.md", "B\n"), ("c.md", "C\n")]);
        let ours = fixture.snapshot(&[("a.md", "A here\n"), ("b.md", "B\n"), ("d.md", "D\n")]);
        let theirs = fixture.snapshot(&[("a.md", "A\n"), ("b.md", "B there\n"), ("c.md", "C\n")]);
        let (merged, conflicts) =
            merge_snapshots(&fixture.store, &base, &ours, &theirs).expect("merged");

        assert_eq!(conflicts, []);
        assert_eq!(
            merged.files.keys().collect::<Vec<_>>(),
            ["a.md", "b.md", "d.md"]
        );
        assert_eq!(fixture.text(&merged, "a.md"), "A here\n");
        assert_eq!(fixture.text(&merged, "b.md"), "B there\n");
    }

    #[test]
    fn an_edit_follows_a_file_the_other_side_moved() {
        let fixture = Fixture::new();
        let text = "One.\n\nTwo.\n\nThree.\n\nFour.\n";
        let base = fixture.snapshot(&[("1. Old.md", text)]);
        let ours = fixture.snapshot(&[("1. Old.md", "One.\n\nTwo.\n\nThree.\n\nFour, here.\n")]);
        // Moved and edited at once: matched by its likeness.
        let theirs = fixture.snapshot(&[(
            "2. New/1. Old.md",
            "One, there.\n\nTwo.\n\nThree.\n\nFour.\n",
        )]);
        let (merged, conflicts) =
            merge_snapshots(&fixture.store, &base, &ours, &theirs).expect("merged");

        assert_eq!(conflicts, []);
        assert_eq!(
            merged.files.keys().collect::<Vec<_>>(),
            ["2. New/1. Old.md"]
        );
        assert_eq!(
            fixture.text(&merged, "2. New/1. Old.md"),
            "One, there.\n\nTwo.\n\nThree.\n\nFour, here.\n"
        );
    }

    #[test]
    fn a_change_against_a_deletion_is_kept_and_reported() {
        let fixture = Fixture::new();
        let base = fixture.snapshot(&[("a.md", "A\n")]);
        let ours = fixture.snapshot(&[]);
        let theirs = fixture.snapshot(&[("a.md", "A, changed\n")]);
        let (merged, conflicts) =
            merge_snapshots(&fixture.store, &base, &ours, &theirs).expect("merged");

        assert_eq!(fixture.text(&merged, "a.md"), "A, changed\n");
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].kind, ConflictKind::DeletedHere);
    }

    #[test]
    fn binary_files_both_changed_keep_the_local_one() {
        let fixture = Fixture::new();
        let base = fixture.snapshot(&[("+figures/a.png", "\0base")]);
        let ours = fixture.snapshot(&[("+figures/a.png", "\0here")]);
        let theirs = fixture.snapshot(&[("+figures/a.png", "\0there")]);
        let (merged, conflicts) =
            merge_snapshots(&fixture.store, &base, &ours, &theirs).expect("merged");

        assert_eq!(fixture.text(&merged, "+figures/a.png"), "\0here");
        assert_eq!(conflicts[0].kind, ConflictKind::Binary);
        assert_eq!(
            conflicts[0].incoming,
            theirs.files.get("+figures/a.png").copied()
        );
    }

    #[test]
    fn the_common_ancestor_is_the_nearest_one_shared() {
        let fixture = Fixture::new();
        let root = fixture.revision(&[], 1);
        let shared = fixture.revision(&[root], 2);
        let here = fixture.revision(&[shared], 3);
        let there = fixture.revision(&[shared], 4);
        let there_again = fixture.revision(&[there], 5);
        let unrelated = fixture.revision(&[], 6);

        assert_eq!(
            common_ancestor(&fixture.store, here, there_again).expect("walked"),
            Some(shared)
        );
        assert_eq!(
            common_ancestor(&fixture.store, here, shared).expect("walked"),
            Some(shared)
        );
        assert_eq!(
            common_ancestor(&fixture.store, here, unrelated).expect("walked"),
            None
        );
    }
}
