//! What a citation or a footnote's mark shows when the pointer rests on it,
//! and the works a note cites, listed below it. Each is written as
//! Markdown, so the view sets it as it sets a note, its math drawn and its
//! emphasis kept.

use std::ops::Range;

use crate::document::format::syntax::{SyntaxKind, SyntaxNode};
use crate::document::model::{CitationStyle, Document, citation_keys};
use crate::editor::follow::key_at;
use crate::project::Bibliography;

/// Where a note's citations are looked up.
#[derive(Clone, Copy, Default)]
pub struct Sources<'a> {
    /// The works the project cites from.
    pub bibliography: Option<&'a Bibliography>,
    /// The project read as one document, which numbers its citations.
    pub document: Option<&'a Document>,
}

/// What a mark shows beside the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Aside {
    /// The mark's place in the note.
    pub span: Range<usize>,
    /// What it shows: Markdown, or TOML when `is_toml`.
    pub source: String,
    /// Whether it shows the bibliography's entries as the file writes
    /// them, which are TOML.
    pub is_toml: bool,
    /// The figure or equation it shows as it prints, in place of `source`:
    /// the place of its note among the document's notes, and where in that
    /// note it is written.
    pub printed: Option<(usize, usize)>,
}

impl Sources<'_> {
    /// How the work `key` is labeled, as its citations print.
    fn label(&self, key: &str) -> String {
        self.document.map_or_else(
            || format!("[{key}]"),
            |document| document.citation_label(key),
        )
    }

    /// Whether `key` names a figure or an equation of the document rather
    /// than a work.
    fn is_inner(&self, key: &str) -> bool {
        self.document
            .is_some_and(|document| document.reference_text(key).is_some())
    }

    /// The work `key` as the list of references gives it, or as the
    /// bibliography file writes it with `raw`; a line saying it is missing
    /// when the bibliography lacks it.
    fn work(&self, key: &str, raw: bool) -> String {
        let work = self.bibliography.and_then(|bibliography| {
            if raw {
                bibliography.entry_source(key)
            } else {
                bibliography
                    .get(key)
                    .map(|work| format!("**{}** {}", self.label(key), work.describe()))
            }
        });
        let missing = if raw {
            format!("# No work {key} in the bibliography.")
        } else {
            format!("*No work `{key}` in the bibliography.*")
        };

        work.unwrap_or(missing)
    }
}

/// The citation or footnote mark the source position `offset` falls on,
/// and what it shows: the works it cites as the list of references gives
/// them, or with `raw` as the bibliography file writes them, or the
/// footnote's text. None when `offset` is on neither, or on a citation of
/// figures and equations alone.
#[must_use]
pub fn aside_at(
    text: &str,
    tree: &SyntaxNode,
    offset: usize,
    sources: Sources,
    raw: bool,
) -> Option<Aside> {
    let mark = mark_at(tree, offset)?;
    let span = mark.span.range();
    let written = text.get(span.clone()).unwrap_or_default();
    // A figure or an equation under the pointer shows as it prints,
    // numbered or not.
    let printed = (mark.kind == SyntaxKind::Citation)
        .then(|| key_at(written, offset - span.start))
        .flatten()
        .and_then(|key| sources.document?.reference_place(&key));
    let source = if mark.kind == SyntaxKind::Citation {
        let works: Vec<String> = citation_keys(written)
            .iter()
            .filter(|key| !sources.is_inner(key))
            .map(|key| sources.work(key, raw))
            .collect();
        Some(works.join("\n\n")).filter(|works| !works.is_empty())
    } else {
        let label = written.trim_start_matches("[^").trim_end_matches(']');
        Some(footnote(text, tree, label).unwrap_or_else(|| format!("*No footnote `{label}`.*")))
    };

    let is_toml = raw && mark.kind == SyntaxKind::Citation;
    let shown = match (printed, source) {
        (Some(place), _) => Some((String::new(), false, Some(place))),
        (None, Some(source)) => Some((source, is_toml, None)),
        (None, None) => None,
    };

    shown.map(|(source, is_toml, printed)| Aside {
        span,
        source,
        is_toml,
        printed,
    })
}

/// The works a note cites that the bibliography holds, under `heading`, in
/// the order its list of references gives them: by number when citations
/// are numbered, else by key. None when it cites none.
#[must_use]
pub fn references(
    text: &str,
    tree: &SyntaxNode,
    sources: Sources,
    heading: &str,
) -> Option<String> {
    let mut keys: Vec<String> = Vec::new();
    let mut citations = Vec::new();
    gather(tree, SyntaxKind::Citation, &mut citations);
    for citation in citations {
        let written = text.get(citation.span.range()).unwrap_or_default();
        for key in citation_keys(written) {
            let is_work = sources
                .bibliography
                .is_some_and(|bibliography| bibliography.get(&key).is_some());
            if is_work && !keys.contains(&key) {
                keys.push(key);
            }
        }
    }
    let numbered = sources
        .document
        .filter(|document| document.citation_style == CitationStyle::Numbered);
    match numbered {
        Some(document) => keys.sort_by_key(|key| {
            document
                .citation_numbers
                .get(key)
                .copied()
                .unwrap_or(usize::MAX)
        }),
        None => keys.sort(),
    }
    let works: Vec<String> = keys.iter().map(|key| sources.work(key, false)).collect();

    (!works.is_empty()).then(|| format!("## {heading}\n\n{}", works.join("\n\n")))
}

/// The innermost citation or footnote mark holding `offset`.
fn mark_at(node: &SyntaxNode, offset: usize) -> Option<&SyntaxNode> {
    let holds = |node: &SyntaxNode| node.span.start <= offset && offset < node.span.end;
    let inner = node
        .children
        .iter()
        .filter(|child| holds(child))
        .find_map(|child| mark_at(child, offset));
    let is_mark = matches!(
        node.kind,
        SyntaxKind::Citation | SyntaxKind::FootnoteReference
    );

    inner.or_else(|| (is_mark && holds(node)).then_some(node))
}

/// Every node of `kind` under `node`, in order.
fn gather<'a>(node: &'a SyntaxNode, kind: SyntaxKind, found: &mut Vec<&'a SyntaxNode>) {
    if node.kind == kind {
        found.push(node);
    }
    for child in &node.children {
        gather(child, kind, found);
    }
}

/// The text of the footnote labeled `label`, its continuation lines taken
/// out of their indent.
fn footnote(text: &str, tree: &SyntaxNode, label: &str) -> Option<String> {
    let mut definitions = Vec::new();
    gather(tree, SyntaxKind::FootnoteDefinition, &mut definitions);
    let found = definitions.into_iter().find_map(|definition| {
        let mark = definition.child(SyntaxKind::ReferenceMark)?;
        let named = text.get(mark.span.range())?;
        let is_it = named
            .trim_start_matches("[^")
            .trim_end_matches(':')
            .trim_end_matches(']')
            == label;
        is_it.then(|| text.get(mark.span.end..definition.span.end))?
    });

    found.map(|body| {
        body.lines()
            .map(str::trim)
            .collect::<Vec<_>>()
            .join("\n")
            .trim()
            .to_owned()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::Editor;
    use crate::issues::Issue;

    fn library() -> (tempfile::TempDir, Bibliography) {
        let directory = tempfile::tempdir().expect("a temporary directory");
        let path = directory.path().join("library.toml");
        std::fs::write(
            &path,
            "[vocabulary]\narea = { x = \"x\" }\n\n\
             [[papers]]\nhandle = \"page-1993\"\nyear = 1993\n\
             title = \"Information in Black Hole Radiation\"\nauthors = \"Don N. Page\"\n\n\
             [[papers]]\nhandle = \"kogut-susskind-1975\"\nyear = 1975\n\
             title = \"Hamiltonian Formulation\"\nauthors = \"John Kogut and Leonard Susskind\"\n",
        )
        .expect("the library is written");
        let mut issues: Vec<Issue> = Vec::new();
        let bibliography = Bibliography::read(&path, &mut issues).expect("it reads");

        (directory, bibliography)
    }

    fn aside(text: &str, at: &str, bibliography: &Bibliography, raw: bool) -> Option<Aside> {
        let editor = Editor::new(text);
        let offset = text.find(at).expect("the place");
        let sources = Sources {
            bibliography: Some(bibliography),
            document: None,
        };

        aside_at(text, editor.tree(), offset, sources, raw)
    }

    #[test]
    fn a_citation_shows_its_works_and_a_footnote_its_text() {
        let (_directory, bibliography) = library();
        let text = "Radiation [@page-1993; @nobody] and a note[^gauge].\n\n\
                    [^gauge]: The field $A$ is\n    a connection.\n";
        let cited = aside(text, "page-1993", &bibliography, false).expect("an aside");
        assert_eq!(
            cited.span,
            text.find('[').unwrap()..text.find(" and").unwrap()
        );
        assert_eq!(
            cited.source,
            "**[page-1993]** Don N. Page (1993). Information in Black Hole Radiation.\n\n\
             *No work `nobody` in the bibliography.*"
        );
        let noted = aside(text, "gauge]", &bibliography, false).expect("an aside");
        assert_eq!(noted.source, "The field $A$ is\na connection.");
        let raw = aside(text, "@page", &bibliography, true).expect("an aside");
        assert!(
            raw.is_toml
                && raw
                    .source
                    .starts_with("[[papers]]\nhandle = \"page-1993\"\nyear = 1993\n")
                && raw
                    .source
                    .ends_with("\n\n# No work nobody in the bibliography."),
            "{}",
            raw.source
        );
        assert!(
            !raw.source.contains("kogut"),
            "only its own entry: {}",
            raw.source
        );
        assert_eq!(aside(text, "Radiation [", &bibliography, false), None);
    }

    #[test]
    fn a_note_lists_the_works_it_cites_once_each_by_key() {
        let (_directory, bibliography) = library();
        let text = "See [@page-1993], then [@kogut-susskind-1975; @page-1993] and [@nobody].";
        let editor = Editor::new(text);
        let sources = Sources {
            bibliography: Some(&bibliography),
            document: None,
        };
        let listed = references(text, editor.tree(), sources, "References").expect("a list");
        assert_eq!(
            listed,
            "## References\n\n\
             **[kogut-susskind-1975]** John Kogut and Leonard Susskind (1975). Hamiltonian Formulation.\n\n\
             **[page-1993]** Don N. Page (1993). Information in Black Hole Radiation."
        );
        let editor = Editor::new("No citations.");
        assert_eq!(
            references("No citations.", editor.tree(), sources, "References"),
            None
        );
    }
}
