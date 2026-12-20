//! The project as one document: its notes in document order, each read,
//! numbered on from the note before it, and every reference and citation
//! checked against what the document and its bibliography name.

use std::collections::BTreeMap;

use crate::document::format::parse;
use crate::document::format::syntax::{Span, SyntaxNode};
use crate::document::model::numbering::{Counts, NoteNumbers, NumberingSettings, number_note};
use crate::document::model::{
    Block, Inline, InlineKind, Note, read_note, read_parsed_note, reference_key,
};
use crate::issues::Issue;
use crate::project::{NotePlace, Project, ProjectError};

/// The prefixes of keys that refer into the document rather than to the bibliography.
const DOCUMENT_REFERENCE_PREFIXES: [&str; 2] = ["eq:", "fig:"];

/// `key` without a file extension, so `fig:ray-fiber.png` names the figure
/// `fig:ray-fiber`.
fn bare_key(key: &str) -> &str {
    key.rsplit_once('.')
        .filter(|(_, extension)| {
            !extension.is_empty()
                && extension
                    .chars()
                    .all(|character| character.is_ascii_alphanumeric())
        })
        .map_or(key, |(stem, _)| stem)
}

/// How a citation of a work in the bibliography prints.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CitationStyle {
    /// By its key, as written: `[kogut-susskind-1975]`.
    #[default]
    Key,
    /// By its number, in the order works are first cited: `[1]`.
    Numbered,
}

impl CitationStyle {
    /// The style `[bibliography] citation_style` names, "key" or
    /// "numbered".
    #[must_use]
    pub fn from_profile(profile: &crate::project::Profile) -> Self {
        let style = match profile
            .setting("bibliography.citation_style")
            .and_then(toml::Value::as_str)
        {
            Some("numbered") => Self::Numbered,
            _ => Self::Key,
        };

        style
    }
}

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
    /// How a citation of a work prints: the profile's choice, which a view
    /// may change for itself.
    pub citation_style: CitationStyle,
    /// The number of each work cited, in the order works are first cited.
    pub citation_numbers: BTreeMap<String, usize>,
    /// References and citations that name nothing.
    pub issues: Vec<Issue>,
}

impl Document {
    /// How a citation of the work `key` prints, and the list of references
    /// labels it: its number or its key, in brackets.
    #[must_use]
    pub fn citation_label(&self, key: &str) -> String {
        let label = match self.citation_style {
            CitationStyle::Numbered => self
                .citation_numbers
                .get(key)
                .map_or_else(|| key.to_owned(), ToString::to_string),
            CitationStyle::Key => key.to_owned(),
        };

        format!("[{label}]")
    }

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
        let citation_numbers = number_citations(&notes);
        let mut document = Self {
            notes,
            references,
            numbering,
            citation_style: CitationStyle::from_profile(&project.profile),
            citation_numbers,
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
        self.take_parsed_source(index, source, &parse(source));
    }

    /// Reads the note in place `index` from `source` as
    /// [`Document::take_source`] does, `tree` its parse, as an editor holds
    /// one already.
    pub fn take_parsed_source(&mut self, index: usize, source: &str, tree: &SyntaxNode) {
        if let Some(document_note) = self.notes.get_mut(index) {
            source.clone_into(&mut document_note.source);
            document_note.note = read_parsed_note(source, tree);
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
        self.citation_numbers = number_citations(&self.notes);
    }

    /// What a citation of `keys` prints: references into the document by
    /// what their target prints, "Fig. 3", then the works it cites in
    /// brackets, by key as written or by number, as the style says.
    #[must_use]
    pub fn citation_text(&self, keys: &[String]) -> String {
        let references: Vec<String> = keys
            .iter()
            .filter(|key| key.contains(':'))
            .map(|key| self.reference_text(key).unwrap_or(key).to_owned())
            .collect();
        let works: Vec<&str> = keys
            .iter()
            .filter(|key| !key.contains(':'))
            .map(String::as_str)
            .collect();
        let citations: Vec<String> = match self.citation_style {
            CitationStyle::Key => works.iter().map(|key| (*key).to_owned()).collect(),
            CitationStyle::Numbered => {
                let mut numbers: Vec<usize> = works
                    .iter()
                    .filter_map(|key| self.citation_numbers.get(*key).copied())
                    .collect();
                numbers.sort_unstable();
                numbers.dedup();
                numbers.iter().map(ToString::to_string).collect()
            }
        };
        let separator = match self.citation_style {
            CitationStyle::Key => "; ",
            CitationStyle::Numbered => ", ",
        };
        let mut text = references.join(", ");
        if !citations.is_empty() {
            if !text.is_empty() {
                text.push(' ');
            }
            text.push('[');
            text.push_str(&citations.join(separator));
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

    /// The number each footnote cited in the notes before place `index`
    /// prints with, counted in the order footnotes are first cited, as the
    /// pages number them; a note's own footnotes continue the count.
    #[must_use]
    pub fn footnote_numbers_before(&self, index: usize) -> BTreeMap<String, usize> {
        let mut numbers = BTreeMap::new();
        for document_note in self.notes.iter().take(index) {
            for block in document_note.note.each_block() {
                for inline in block_inlines(block) {
                    collect_footnotes(inline, &mut numbers);
                }
            }
        }

        numbers
    }

    /// What a reference into the document prints, if anything has its name.
    /// A key with a file extension also finds the figure named without it,
    /// so `[@fig:ray-fiber.png]` finds `[@fig:ray-fiber]`.
    #[must_use]
    pub fn reference_text(&self, key: &str) -> Option<&str> {
        let bare = bare_key(key);
        let text = self
            .references
            .get(key)
            .or_else(|| self.references.get(bare));

        text.map(String::as_str)
    }

    /// Where the figure or equation `key` names is written: the place of
    /// its note among the document's notes, and the offset in that note's
    /// source where it begins. The first with the name is the one.
    #[must_use]
    pub fn reference_place(&self, key: &str) -> Option<(usize, usize)> {
        let bare = bare_key(key);

        self.notes
            .iter()
            .enumerate()
            .find_map(|(n, document_note)| {
                document_note
                    .note
                    .each_block()
                    .into_iter()
                    .find(|block| {
                        reference_key(block).is_some_and(|found| found == key || found == bare)
                    })
                    .map(|block| (n, block.span.start))
            })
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

/// The number of each work the notes cite, counted in the order works are
/// first cited; references into the document take none.
fn number_citations(notes: &[DocumentNote]) -> BTreeMap<String, usize> {
    let mut numbers = BTreeMap::new();
    for document_note in notes {
        for (_, key) in cited_keys(&document_note.note) {
            if !key.contains(':') {
                let next = numbers.len() + 1;
                numbers.entry(key).or_insert(next);
            }
        }
    }

    numbers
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

/// Numbers the footnotes `inline` cites that have no number yet.
fn collect_footnotes(inline: &Inline, numbers: &mut BTreeMap<String, usize>) {
    match &inline.kind {
        InlineKind::FootnoteReference(label) => {
            let next = numbers.len() + 1;
            numbers.entry(label.clone()).or_insert(next);
        }
        InlineKind::Emphasis(content)
        | InlineKind::Strong(content)
        | InlineKind::Strike(content)
        | InlineKind::Link { content, .. }
        | InlineKind::WikiLink { content, .. } => {
            for child in content {
                collect_footnotes(child, numbers);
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
        std::fs::create_dir_all(root.path().join(".beresta/profiles")).expect("the anchor is made");
        std::fs::write(
            root.path().join(".beresta/profiles/article.toml"),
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
    fn works_are_cited_by_key_or_numbered_in_the_order_first_cited() {
        let (_root, project) = project(&[
            ("1. One.md", "See [@b-2000], then [@a-1999; @b-2000].\n"),
            ("2. Two.md", "Later [@c-2001] and [@a-1999].\n"),
        ]);
        let mut document = Document::read(&project).expect("it reads");
        let keys =
            |keys: &[&str]| -> Vec<String> { keys.iter().map(|key| (*key).to_owned()).collect() };
        assert_eq!(document.citation_style, CitationStyle::Key);
        assert_eq!(
            document.citation_text(&keys(&["a-1999", "b-2000"])),
            "[a-1999; b-2000]"
        );
        document.citation_style = CitationStyle::Numbered;
        assert_eq!(document.citation_numbers["b-2000"], 1);
        assert_eq!(document.citation_numbers["a-1999"], 2);
        assert_eq!(document.citation_numbers["c-2001"], 3);
        assert_eq!(
            document.citation_text(&keys(&["c-2001", "a-1999"])),
            "[2, 3]"
        );
        document.take_source(0, "First [@a-1999].\n");
        assert_eq!(document.citation_numbers["a-1999"], 1);
        assert_eq!(document.citation_numbers["c-2001"], 2);
        assert!(!document.citation_numbers.contains_key("b-2000"));
    }

    #[test]
    fn a_reference_finds_the_note_and_the_place_its_figure_or_equation_is_written() {
        let two = "Words.\n\n$$\ny = 2\n$$\n{#later}\n\n::: figure ray.svg\n\nA ray.\n\n:::\n";
        let (_root, project) = project(&[("1. One.md", "First.\n"), ("2. Two.md", two)]);
        let document = Document::read(&project).expect("it reads");
        assert_eq!(
            document.reference_place("eq:later"),
            Some((1, two.find("$$").expect("the display")))
        );
        let figure = Some((1, two.find(":::").expect("the figure")));
        assert_eq!(document.reference_place("fig:ray"), figure);
        assert_eq!(document.reference_place("fig:ray.svg"), figure);
        assert_eq!(document.reference_place("eq:nowhere"), None);
    }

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
