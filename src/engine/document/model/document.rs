//! The project as one document: its notes in document order, each read,
//! numbered on from the note before it, and every reference and citation
//! checked against what the document and its bibliography name.

use crate::document::format::syntax::line_of;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::document::format::parse;
use crate::document::format::syntax::{Span, SyntaxNode};
use crate::document::model::numbering::{
    Counts, NoteNumbers, NumberingSettings, number_note, outermost_level,
};
use crate::document::model::{
    Block, BlockKind, Inline, InlineKind, Note, lone_image, read_note, read_parsed_note,
    reference_key,
};
use crate::issues::Issue;
use crate::project::images::Images;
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
    /// The number each footnote prints with, as [`number_footnotes`] gives it: every
    /// view of the document, the pages and the editor, prints these.
    pub footnote_numbers: BTreeMap<String, usize>,
    /// The compiled level a note at the document's top takes when the
    /// document has several: 1, a chapter, or 2, a section, from
    /// `[typography.headings] first_level`.
    pub first_level: usize,
    /// References and citations that name nothing.
    pub issues: Vec<Issue>,
    /// The images its figures show, found and measured as it is read, so laying it out reads
    /// no file.
    pub images: Images,
    /// The project's root, from which its images are found.
    root: PathBuf,
}

/// The compiled level `[typography.headings] first_level` names: 2 for
/// "section", 1 for "chapter" or anything else.
fn first_level(profile: &crate::project::Profile) -> usize {
    let level = match profile
        .setting("typography.headings.first_level")
        .and_then(toml::Value::as_str)
    {
        Some("section") => 2,
        _ => 1,
    };

    level
}

/// Moves `note`'s headings so that its outermost lands at the level its
/// place gives it, in a document of several notes: the document's first
/// level, one deeper for each directory around it that adds one. A note
/// may open with `#` or with `##` and is set the same. In a document of one
/// note the note keeps its own levels, its `#` the title.
fn settle_offset(note: &mut DocumentNote, is_alone: bool, first_level: usize) {
    let directory_offset = note.place.directory_offset;
    note.place.heading_offset = if is_alone {
        directory_offset
    } else {
        let target = first_level + directory_offset;
        outermost_level(&note.note).map_or(target - 1, |level| target.saturating_sub(level))
    };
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
        let first_level = first_level(&project.profile);
        let is_alone = project.notes.len() == 1;
        let mut counts = Counts::default();
        let mut notes = Vec::with_capacity(project.notes.len());

        for place in &project.notes {
            let path = project.root.join(&place.relative);
            let source = std::fs::read_to_string(&path)
                .map_err(|source| ProjectError::Read { path, source })?;
            let mut document_note = DocumentNote {
                place: place.clone(),
                source: String::new(),
                note: read_note(&source),
                numbers: NoteNumbers::default(),
            };
            document_note.source = source;
            settle_offset(&mut document_note, is_alone, first_level);
            document_note.numbers = number_note(
                &document_note.note,
                &numbering,
                &document_note.place,
                counts,
            );
            counts = document_note.numbers.end.clone();
            notes.push(document_note);
        }

        let references = gather_references(&notes);
        let citation_numbers = number_citations(&notes);
        let footnote_numbers =
            number_footnotes(notes.iter().map(|document_note| &document_note.note));
        let mut document = Self {
            notes,
            references,
            numbering,
            citation_style: CitationStyle::from_profile(&project.profile),
            citation_numbers,
            footnote_numbers,
            first_level,
            issues: Vec::new(),
            images: Images::default(),
            root: project.root.clone(),
        };
        document.issues = document.check_citations(project);
        for index in 0..document.notes.len() {
            document.find_images(index);
        }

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
        let is_alone = self.notes.len() == 1;
        if let Some(document_note) = self.notes.get_mut(index) {
            source.clone_into(&mut document_note.source);
            document_note.note = read_parsed_note(source, tree);
            settle_offset(document_note, is_alone, self.first_level);
        }
        let mut counts = index
            .checked_sub(1)
            .and_then(|before| self.notes.get(before))
            .map_or_else(Counts::default, |before| before.numbers.end.clone());
        for document_note in self.notes.iter_mut().skip(index) {
            document_note.numbers = number_note(
                &document_note.note,
                &self.numbering,
                &document_note.place,
                counts,
            );
            counts = document_note.numbers.end.clone();
        }
        self.references = gather_references(&self.notes);
        self.citation_numbers = number_citations(&self.notes);
        self.footnote_numbers =
            number_footnotes(self.notes.iter().map(|document_note| &document_note.note));
        self.find_images(index);
    }

    /// Finds and measures every image again, as when a file the document shows has changed.
    pub fn measure_images_again(&mut self) {
        self.images.forget();
        for index in 0..self.notes.len() {
            self.find_images(index);
        }
    }

    /// Finds and measures the images the note in place `index` shows, those not found before.
    fn find_images(&mut self, index: usize) {
        if let Some(document_note) = self.notes.get(index) {
            let directory = self.root.join(
                document_note
                    .place
                    .relative
                    .parent()
                    .unwrap_or(Path::new("")),
            );
            for block in document_note.note.each_block() {
                let named = match &block.kind {
                    BlockKind::Figure { image, .. } => Some(image.as_str()),
                    BlockKind::Paragraph { content } => lone_image(content),
                    _ => None,
                };
                if let Some(name) = named {
                    self.images.find(name, &directory, &self.root);
                }
            }
        }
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
            let origin = project
                .root
                .join(&document_note.place.relative)
                .display()
                .to_string();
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
                    let line = line_of(&document_note.source, span.start);
                    let what = if is_document_reference {
                        "nothing in the document is named"
                    } else {
                        "the bibliography has no entry"
                    };
                    issues.push(Issue::at(origin.clone(), line, format!("{what} {key}")));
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

/// The number each footnote of `notes` prints with, counted through them in order. A
/// footnote takes the next number where it is first cited, so the numbers rise through the
/// text; the footnotes a block's footnotes cite in turn take theirs after the block's own,
/// as the pages set them below it; and a note's footnotes cited nowhere take theirs at the
/// note's end, where they are set.
#[must_use]
pub fn number_footnotes<'a>(notes: impl IntoIterator<Item = &'a Note>) -> BTreeMap<String, usize> {
    let mut numbers = BTreeMap::new();
    for note in notes {
        let definitions: Vec<(&str, &[Inline])> = note
            .blocks
            .iter()
            .filter_map(|block| match &block.kind {
                BlockKind::Footnote { label, content } => {
                    Some((label.as_str(), content.as_slice()))
                }
                _ => None,
            })
            .collect();
        let blocks = note
            .each_block()
            .into_iter()
            .filter(|block| !matches!(block.kind, BlockKind::Footnote { .. }));
        for block in blocks {
            let mut cited: Vec<&Inline> = block_inlines(block);
            while !cited.is_empty() {
                let mut fresh = Vec::new();
                for inline in cited {
                    number_cited(inline, &mut numbers, &mut fresh);
                }
                cited = fresh
                    .iter()
                    .filter_map(|label| definitions.iter().find(|(defined, _)| defined == label))
                    .flat_map(|(_, content)| content.iter())
                    .collect();
            }
        }
        for (label, _) in &definitions {
            let next = numbers.len() + 1;
            numbers.entry((*label).to_owned()).or_insert(next);
        }
    }

    numbers
}

/// Numbers the footnotes `inline` cites that have no number yet, adding their labels to
/// `fresh`.
fn number_cited(inline: &Inline, numbers: &mut BTreeMap<String, usize>, fresh: &mut Vec<String>) {
    match &inline.kind {
        InlineKind::FootnoteReference(label) if !numbers.contains_key(label) => {
            numbers.insert(label.clone(), numbers.len() + 1);
            fresh.push(label.clone());
        }
        InlineKind::Emphasis(content)
        | InlineKind::Strong(content)
        | InlineKind::Strike(content)
        | InlineKind::Link { content, .. }
        | InlineKind::WikiLink { content, .. } => {
            for child in content {
                number_cited(child, numbers, fresh);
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
    fn footnotes_are_numbered_through_the_text_then_those_they_cite_then_the_uncited() {
        let one = read_note(
            "One[^a] two[^b].\n\n[^a]: Alpha, see[^c].\n\n[^b]: Beta.\n\n[^c]: Gamma.\n\n[^d]: Delta.\n",
        );
        let two = read_note("Again[^a], and new[^e].\n\n[^e]: Epsilon.\n");
        let numbers = number_footnotes([&one, &two]);
        let order: Vec<(&str, usize)> = ["a", "b", "c", "d", "e"]
            .iter()
            .map(|label| (*label, numbers[*label]))
            .collect();
        assert_eq!(order, [("a", 1), ("b", 2), ("c", 3), ("d", 4), ("e", 5)]);
    }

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
