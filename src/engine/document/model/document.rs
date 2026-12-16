//! The project as one document: its notes in document order, each read,
//! numbered on from the note before it, and every reference and citation
//! checked against what the document and its bibliography name.

use std::collections::BTreeMap;

use crate::document::format::syntax::Span;
use crate::document::model::numbering::{Counts, NoteNumbers, NumberingSettings, number_note};
use crate::document::model::{Block, Inline, InlineKind, Note, read_note};
use crate::issues::Issue;
use crate::project::{NotePlace, Project, ProjectError};

/// The prefixes of keys that refer into the document rather than to the bibliography.
const DOCUMENT_REFERENCE_PREFIXES: [&str; 2] = ["eq:", "fig:"];

/// One note of the document.
#[derive(Clone, Debug)]
pub struct DocumentNote {
    /// Where the note sits in the project.
    pub place: NotePlace,
    /// Its source text.
    pub source: String,
    /// Its model.
    pub note: Note,
    /// Its numbers.
    pub numbers: NoteNumbers,
}

/// The project's notes read as one document.
#[derive(Clone, Debug)]
pub struct Document {
    /// The notes, in document order.
    pub notes: Vec<DocumentNote>,
    /// What each reference key prints, from every note: `eq:gauss` to "Eq. (2.3)".
    pub references: BTreeMap<String, String>,
    /// How the document is numbered.
    pub numbering: NumberingSettings,
    /// References and citations that name nothing.
    pub issues: Vec<Issue>,
}

impl Document {
    /// Reads and numbers every note of `project`.
    ///
    /// # Errors
    ///
    /// When a note cannot be read.
    pub fn read(project: &Project) -> Result<Self, ProjectError> {
        let numbering = NumberingSettings::from_profile(&project.profile);
        let mut counts = Counts::default();
        let mut notes = Vec::with_capacity(project.notes.len());

        for place in &project.notes {
            let path = project.root.join(&place.relative);
            let source = std::fs::read_to_string(&path)
                .map_err(|source| ProjectError::Read { path, source })?;
            let note = read_note(&source);
            let numbers = number_note(&note, &numbering, place, counts);
            counts = numbers.end;
            notes.push(DocumentNote {
                place: place.clone(),
                source,
                note,
                numbers,
            });
        }

        let references = gather_references(&notes);
        let mut document = Self {
            notes,
            references,
            numbering,
            issues: Vec::new(),
        };
        document.issues = document.check_citations(project);

        Ok(document)
    }

    /// The place of the note at `relative`, within the project, among the
    /// document's notes.
    #[must_use]
    pub fn index_of(&self, relative: &std::path::Path) -> Option<usize> {
        self.notes
            .iter()
            .position(|note| note.place.relative == relative)
    }

    /// Reads the note in place `index` from `source`, as while it is being
    /// edited: that note and every note after it are numbered again, the
    /// others' models kept as they were, and the references gathered again.
    /// The citation issues are left as they were found.
    pub fn take_source(&mut self, index: usize, source: &str) {
        if let Some(document_note) = self.notes.get_mut(index) {
            source.clone_into(&mut document_note.source);
            document_note.note = read_note(source);
        }
        let mut counts = index
            .checked_sub(1)
            .and_then(|before| self.notes.get(before))
            .map_or_else(Counts::default, |before| before.numbers.end);
        for document_note in self.notes.iter_mut().skip(index) {
            document_note.numbers = number_note(
                &document_note.note,
                &self.numbering,
                &document_note.place,
                counts,
            );
            counts = document_note.numbers.end;
        }
        self.references = gather_references(&self.notes);
    }

    /// What a citation of `keys` prints: references into the document by
    /// what their target prints, "Fig. 3", then bibliography keys in
    /// brackets, as written.
    #[must_use]
    pub fn citation_text(&self, keys: &[String]) -> String {
        let references: Vec<String> = keys
            .iter()
            .filter(|key| key.contains(':'))
            .map(|key| self.reference_text(key).unwrap_or(key).to_owned())
            .collect();
        let citations: Vec<&str> = keys
            .iter()
            .filter(|key| !key.contains(':'))
            .map(String::as_str)
            .collect();
        let mut text = references.join(", ");
        if !citations.is_empty() {
            if !text.is_empty() {
                text.push(' ');
            }
            text.push('[');
            text.push_str(&citations.join("; "));
            text.push(']');
        }

        text
    }

    /// The keys of the citation that begins at `start` in the note in place
    /// `index`, if one begins there.
    #[must_use]
    pub fn citation_at(&self, index: usize, start: usize) -> Option<Vec<String>> {
        let keys: Vec<String> = self
            .notes
            .get(index)
            .map_or_else(Vec::new, |entry| cited_keys(&entry.note))
            .into_iter()
            .filter(|(span, _)| span.start == start)
            .map(|(_, key)| key)
            .collect();

        Some(keys).filter(|keys| !keys.is_empty())
    }

    /// What a reference into the document prints, if anything has its name.
    /// A key with a file extension also finds the figure named without it,
    /// so `[@fig:ray-fiber.png]` finds `[@fig:ray-fiber]`.
    #[must_use]
    pub fn reference_text(&self, key: &str) -> Option<&str> {
        let bare = key
            .rsplit_once('.')
            .filter(|(_, extension)| {
                !extension.is_empty()
                    && extension
                        .chars()
                        .all(|character| character.is_ascii_alphanumeric())
            })
            .map_or(key, |(stem, _)| stem);
        let text = self
            .references
            .get(key)
            .or_else(|| self.references.get(bare));

        text.map(String::as_str)
    }

    fn check_citations(&self, project: &Project) -> Vec<Issue> {
        let mut issues = Vec::new();

        for document_note in &self.notes {
            let origin = document_note.place.relative.display().to_string();
            for (span, key) in cited_keys(&document_note.note) {
                let is_document_reference = DOCUMENT_REFERENCE_PREFIXES
                    .iter()
                    .any(|prefix| key.starts_with(prefix));
                let is_found = if is_document_reference {
                    self.reference_text(&key).is_some()
                } else {
                    project
                        .bibliography
                        .as_ref()
                        .is_some_and(|bibliography| bibliography.references.contains_key(&key))
                };
                if !is_found {
                    let line = document_note.source[..span.start].matches('\n').count() + 1;
                    let what = if is_document_reference {
                        "nothing in the document is named"
                    } else {
                        "the bibliography has no entry"
                    };
                    issues.push(Issue::new(
                        format!("{origin}:{line}"),
                        format!("{what} {key}"),
                    ));
                }
            }
        }

        issues
    }
}

/// Every key cited in a note, with the span of its citation.
fn cited_keys(note: &Note) -> Vec<(Span, String)> {
    let mut keys = Vec::new();

    for block in note.each_block() {
        for inline in block_inlines(block) {
            collect_cited(inline, &mut keys);
        }
    }

    keys
}

/// What each reference key prints, from every note; the first note to name
/// a key keeps it.
fn gather_references(notes: &[DocumentNote]) -> BTreeMap<String, String> {
    let mut references = BTreeMap::new();
    for document_note in notes {
        for (key, text) in &document_note.numbers.references {
            references
                .entry(key.clone())
                .or_insert_with(|| text.clone());
        }
    }

    references
}

fn block_inlines(block: &Block) -> Vec<&Inline> {
    use crate::document::model::BlockKind;

    let inlines: Vec<&Inline> = match &block.kind {
        BlockKind::Heading { content, .. }
        | BlockKind::Paragraph { content }
        | BlockKind::Footnote { content, .. } => content.iter().collect(),
        BlockKind::Figure { caption, .. } => caption.iter().collect(),
        BlockKind::Table { header, rows, .. } => header
            .iter()
            .chain(rows.iter().flatten())
            .flatten()
            .collect(),
        _ => Vec::new(),
    };

    inlines
}

fn collect_cited(inline: &Inline, keys: &mut Vec<(Span, String)>) {
    match &inline.kind {
        InlineKind::Cite(cited) => keys.extend(cited.iter().map(|key| (inline.span, key.clone()))),
        InlineKind::Emphasis(content)
        | InlineKind::Strong(content)
        | InlineKind::Strike(content)
        | InlineKind::Link { content, .. }
        | InlineKind::WikiLink { content, .. } => {
            for child in content {
                collect_cited(child, keys);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A project holding `notes`, each a name and its text, numbered by
    /// the default profile.
    fn project(notes: &[(&str, &str)]) -> (tempfile::TempDir, Project) {
        let root = tempfile::tempdir().expect("a temporary directory");
        std::fs::create_dir(root.path().join(".pinax")).expect("the anchor is made");
        std::fs::write(
            root.path().join(".pinax/book.toml"),
            "[equations]\nnumbered = true\n",
        )
        .expect("the profile is written");
        for (name, text) in notes {
            std::fs::write(root.path().join(name), text).expect("the note is written");
        }
        let project = Project::open(root.path(), None).expect("the project opens");

        (root, project)
    }

    const EQUATION: &str = "$$\nx = 1\n$$\n";

    #[test]
    fn a_note_read_from_its_edited_source_numbers_the_notes_after_it_again() {
        let (_root, project) = project(&[
            ("1. One.md", EQUATION),
            ("2. Two.md", "$$\ny = 2\n$$\n{#later}\n"),
        ]);
        let mut document = Document::read(&project).expect("it reads");
        let before = document.reference_text("eq:later").map(str::to_owned);
        let index = document
            .index_of(std::path::Path::new("1. One.md"))
            .expect("the note");
        assert_eq!(index, 0);
        document.take_source(index, &format!("{EQUATION}\n{EQUATION}"));
        let after = document.reference_text("eq:later").map(str::to_owned);
        assert!(before.is_some() && after.is_some());
        assert_ne!(before, after);
        assert_eq!(document.notes[0].source, format!("{EQUATION}\n{EQUATION}"));
        let fresh = {
            std::fs::write(
                project.root.join("1. One.md"),
                format!("{EQUATION}\n{EQUATION}"),
            )
            .expect("written");
            Document::read(&project).expect("it reads")
        };
        assert_eq!(document.references, fresh.references);
    }
}
