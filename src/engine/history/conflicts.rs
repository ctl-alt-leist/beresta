//! The conflicts merges leave for the writer, kept until the writer settles them.

use crate::files::{CONFLICTS_FILE, write_atomically};

use super::merge::{Conflict, ConflictKind};
use super::store::ObjectName;
use super::{History, HistoryError, read_text};

impl History {
    /// The conflicts merges have left for the writer.
    ///
    /// # Errors
    ///
    /// The record of them cannot be read.
    pub fn conflicts(&self) -> Result<Vec<Conflict>, HistoryError> {
        let path = self.store.directory().join(CONFLICTS_FILE);
        let text = read_text(&path)?;

        text.lines().map(decode_conflict).collect()
    }

    /// Clears the conflict at `path`, once the writer has settled it; true
    /// when there was one.
    ///
    /// # Errors
    ///
    /// The record of conflicts cannot be read or written.
    pub fn resolve(&self, path: &str) -> Result<bool, HistoryError> {
        let conflicts = self.conflicts()?;
        let kept: Vec<Conflict> = conflicts
            .iter()
            .filter(|conflict| conflict.path != path)
            .cloned()
            .collect();
        self.save_conflicts(&kept)?;

        Ok(kept.len() < conflicts.len())
    }

    pub(super) fn save_conflicts(&self, conflicts: &[Conflict]) -> Result<(), HistoryError> {
        let text: String = conflicts.iter().map(encode_conflict).collect();

        write_atomically(
            &self.store.directory().join(CONFLICTS_FILE),
            text.as_bytes(),
        )
        .map_err(HistoryError::from)
    }
}

fn encode_conflict(conflict: &Conflict) -> String {
    let kind = match conflict.kind {
        ConflictKind::Text => "text",
        ConflictKind::Binary => "binary",
        ConflictKind::DeletedHere => "deleted-here",
        ConflictKind::DeletedThere => "deleted-there",
    };
    let named = |name: Option<ObjectName>| name.map_or("-".to_owned(), |name| name.to_string());

    format!(
        "{kind} {} {} {}\n",
        named(conflict.incoming),
        named(conflict.base),
        conflict.path
    )
}

fn decode_conflict(line: &str) -> Result<Conflict, HistoryError> {
    let corrupt = || HistoryError::Corrupt(format!("a conflict: {line}"));
    let mut fields = line.splitn(4, ' ');
    let mut next = || fields.next().ok_or_else(corrupt);
    let kind = match next()? {
        "text" => Some(ConflictKind::Text),
        "binary" => Some(ConflictKind::Binary),
        "deleted-here" => Some(ConflictKind::DeletedHere),
        "deleted-there" => Some(ConflictKind::DeletedThere),
        _ => None,
    }
    .ok_or_else(corrupt)?;
    let named = |field: &str| (field != "-").then(|| field.parse()).transpose();
    let incoming = named(next()?)?;
    let base = named(next()?)?;

    Ok(Conflict {
        path: next()?.to_owned(),
        kind,
        incoming,
        base,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_conflict_of_a_kind_not_known_is_refused_not_misread() {
        assert!(decode_conflict("vanished - - Note.md").is_err());
        let conflict = decode_conflict("deleted-there - - Note.md").expect("it reads");
        assert_eq!(conflict.kind, ConflictKind::DeletedThere);
        assert_eq!(
            decode_conflict(encode_conflict(&conflict).trim_end())
                .expect("again")
                .path,
            "Note.md"
        );
    }
}
