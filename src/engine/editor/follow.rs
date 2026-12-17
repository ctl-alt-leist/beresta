//! Where a link leads: what ⌘ and a click on a link, a wikilink, or a
//! citation goes to.

use crate::document::format::syntax::{SyntaxKind, SyntaxNode};
use crate::document::model::citation_keys;

/// Where a mark leads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destination {
    /// A note, by the name a wikilink gives it: `[[Notes/Gauss]]`.
    Note(String),
    /// A link's address, as written: a web address, or a file's path.
    Address(String),
    /// The key a citation names under the pointer: a work, or a figure or
    /// an equation of the document.
    Key(String),
}

/// Where the mark at `offset` of `text` leads, if a link, a wikilink, or a
/// citation is there. In a citation of several keys it is the key under
/// `offset`, or the first.
#[must_use]
pub fn destination_at(text: &str, tree: &SyntaxNode, offset: usize) -> Option<Destination> {
    let mark = mark_at(tree, offset)?;
    let written = text.get(mark.span.range()).unwrap_or_default();

    match mark.kind {
        SyntaxKind::WikiLink => {
            let inner = written.trim_start_matches("[[").trim_end_matches("]]");
            let name = inner.split(['|', '#']).next().unwrap_or_default().trim();
            (!name.is_empty()).then(|| Destination::Note(name.to_owned()))
        }
        SyntaxKind::Link => mark
            .children
            .iter()
            .find(|child| child.kind == SyntaxKind::Url)
            .and_then(|url| text.get(url.span.range()))
            .map(|url| Destination::Address(url.trim().to_owned())),
        SyntaxKind::Autolink => {
            let address = written.trim_start_matches('<').trim_end_matches('>');
            Some(Destination::Address(address.to_owned()))
        }
        _ => key_at(written, offset - mark.span.start).map(Destination::Key),
    }
}

/// The innermost link, autolink, wikilink, or citation holding `offset`.
fn mark_at(node: &SyntaxNode, offset: usize) -> Option<&SyntaxNode> {
    let holds = |node: &SyntaxNode| node.span.start <= offset && offset < node.span.end;
    let inner = node
        .children
        .iter()
        .filter(|child| holds(child))
        .find_map(|child| mark_at(child, offset));
    let is_mark = matches!(
        node.kind,
        SyntaxKind::WikiLink | SyntaxKind::Link | SyntaxKind::Autolink | SyntaxKind::Citation
    );

    inner.or_else(|| (is_mark && holds(node)).then_some(node))
}

/// The key of the citation `written` that holds `within`, counted from the
/// citation's start, or the first key when `within` falls between keys.
pub(crate) fn key_at(written: &str, within: usize) -> Option<String> {
    let keys = citation_keys(written);
    let mut start = 0;
    let mut under = None;
    for key in &keys {
        if let Some(found) = written[start..].find(&format!("@{key}")) {
            let from = start + found;
            let to = from + 1 + key.len();
            if (from..to).contains(&within) {
                under = Some(key.clone());
            }
            start = to;
        }
    }

    under.or_else(|| keys.into_iter().next())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::format::parse;

    fn at(text: &str, mark: &str) -> Option<Destination> {
        let offset = text.find(mark).expect("the mark is in the text");
        destination_at(text, &parse(text), offset)
    }

    #[test]
    fn a_mark_leads_to_its_note_its_address_or_the_key_under_the_pointer() {
        let text = "See [[Notes/Gauss|the law]], [the site](https://example.org/a), \
                    <https://example.org/b>, and [@page-1993; @eq:gauss] here.\n";
        assert_eq!(
            at(text, "the law"),
            Some(Destination::Note("Notes/Gauss".to_owned()))
        );
        assert_eq!(
            at(text, "site"),
            Some(Destination::Address("https://example.org/a".to_owned()))
        );
        assert_eq!(
            at(text, "example.org/b"),
            Some(Destination::Address("https://example.org/b".to_owned()))
        );
        assert_eq!(
            at(text, "gauss]"),
            Some(Destination::Key("eq:gauss".to_owned()))
        );
        assert_eq!(
            at(text, "page-1993"),
            Some(Destination::Key("page-1993".to_owned()))
        );
        assert_eq!(
            at(text, "[@page"),
            Some(Destination::Key("page-1993".to_owned())),
            "the bracket leads to the first key"
        );
        assert_eq!(at(text, "here"), None);
        assert_eq!(
            at("[[Gauss#Flux]]", "Flux"),
            Some(Destination::Note("Gauss".to_owned()))
        );
    }
}
