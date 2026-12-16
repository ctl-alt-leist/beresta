//! Finding text: every match of a query in a note, without regard to case,
//! and the matches across a vault's notes, each with the words around it,
//! as the earlier editor's vault search gave them.

use std::ops::Range;
use std::path::PathBuf;

use crate::vault::Vault;

/// The most hits a vault search gives.
const MOST_HITS: usize = 300;

/// The most hits a vault search gives from one note.
const MOST_PER_NOTE: usize = 20;

/// The characters of context shown on either side of a hit.
const CONTEXT: usize = 50;

/// A match in a note of the vault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    /// The note.
    pub path: PathBuf,
    /// Where the match is in the note's text, in bytes.
    pub range: Range<usize>,
    /// The text before it on its line, up to `CONTEXT` characters.
    pub before: String,
    /// The text matched.
    pub matched: String,
    /// The text after it on its line, up to `CONTEXT` characters.
    pub after: String,
}

fn fold(character: char) -> char {
    character.to_lowercase().next().unwrap_or(character)
}

/// Every match of `query` in `text`, without regard to case, as byte ranges
/// in `text` that do not overlap; none for an empty query.
#[must_use]
pub fn matches(text: &str, query: &str) -> Vec<Range<usize>> {
    let wanted: Vec<char> = query.chars().map(fold).collect();
    let characters: Vec<(usize, char)> = text.char_indices().collect();
    let mut found = Vec::new();
    let mut n = 0;
    while !wanted.is_empty() && n + wanted.len() <= characters.len() {
        let is_match = characters[n..n + wanted.len()]
            .iter()
            .zip(&wanted)
            .all(|((_, character), want)| fold(*character) == *want);
        if is_match {
            let end = characters
                .get(n + wanted.len())
                .map_or(text.len(), |(offset, _)| *offset);
            found.push(characters[n].0..end);
            n += wanted.len();
        } else {
            n += 1;
        }
    }

    found
}

/// The matches of `query` in the vault's notes, in the tree's order, the
/// first on each line only.
#[must_use]
pub fn search(vault: &Vault, query: &str) -> Vec<Hit> {
    let mut hits = Vec::new();
    let notes = if query.trim().is_empty() {
        Vec::new()
    } else {
        vault.notes()
    };
    for note in notes {
        let text = std::fs::read_to_string(&note.path).unwrap_or_default();
        let mut line_start = 0;
        let mut from_note = 0;
        for line in text.split_inclusive('\n') {
            let first = matches(line, query).into_iter().next();
            if let Some(range) =
                first.filter(|_| hits.len() < MOST_HITS && from_note < MOST_PER_NOTE)
            {
                hits.push(hit(note.path.clone(), line, line_start, range));
                from_note += 1;
            }
            line_start += line.len();
        }
    }

    hits
}

/// The hit at `range` of `line`, which begins `line_start` bytes into its
/// note.
fn hit(path: PathBuf, line: &str, line_start: usize, range: Range<usize>) -> Hit {
    let line = line.trim_end_matches(['\n', '\r']);
    let before_all = &line[..range.start];
    let after_all = &line[range.end.min(line.len())..];
    let skipped = before_all.chars().count().saturating_sub(CONTEXT);
    let before: String = before_all.chars().skip(skipped).collect();

    Hit {
        path,
        range: line_start + range.start..line_start + range.end,
        before,
        matched: line[range.start..range.end.min(line.len())].to_owned(),
        after: after_all.chars().take(CONTEXT).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::tests::vault_of;

    #[test]
    fn matches_ignore_case_and_count_bytes() {
        assert_eq!(matches("The Ψ wave, the ψ WAVE", "ψ wave"), [4..11, 17..24]);
        assert_eq!(matches("aaaa", "aa"), [0..2, 2..4]);
        assert_eq!(matches("text", ""), []);
        assert_eq!(matches("ab", "abc"), []);
    }

    #[test]
    fn a_vault_search_finds_each_line_once_with_its_context() {
        let root = vault_of(&["One.md", "Two.md", "image.png"]);
        std::fs::write(
            root.path().join("One.md"),
            "# One\n\nA gauge, a Gauge.\nNone.\n",
        )
        .expect("written");
        std::fs::write(root.path().join("Two.md"), "gauge").expect("written");
        std::fs::write(root.path().join("image.png"), "gauge").expect("written");
        let vault = Vault::read(root.path());
        let hits = search(&vault, "GAUGE");
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].before, "A ");
        assert_eq!(hits[0].matched, "gauge");
        assert_eq!(hits[0].after, ", a Gauge.");
        assert_eq!(hits[0].range, 9..14);
        assert_eq!(hits[1].path, root.path().join("Two.md"));
        assert_eq!(search(&vault, "  "), []);
    }
}
