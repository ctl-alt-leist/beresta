//! Where a wikilink leads. `[[Black Holes]]`, `[[3. Black Holes]]`, and
//! `[[II. Frontiers/3. Black Holes]]` all lead to the note
//! `II. Frontiers/3. Black Holes.md`: a link names a note by its path from
//! the root, by its name, or by its title, the name without its numeral, so
//! a link by title still leads to its note after the note is renumbered.

use std::path::{Path, PathBuf};

use crate::document::format::syntax::{SyntaxKind, SyntaxNode};
use crate::project::roles::title_of;

/// The note among `notes` that `target`, a wikilink's target, leads to from
/// the note at `from`; `root` is where paths in links start. A path from the
/// root is matched first, then a name, then a title; among several notes of
/// one name or title, the one nearest `from` is chosen.
#[must_use]
pub fn resolve(
    root: &Path,
    notes: &[PathBuf],
    target: &str,
    from: Option<&Path>,
) -> Option<PathBuf> {
    let wanted = target.trim().trim_end_matches(".md");
    let by_path = notes.iter().find(|note| {
        note.strip_prefix(root).is_ok_and(|relative| {
            relative
                .with_extension("")
                .to_string_lossy()
                .replace('\\', "/")
                == wanted
        })
    });
    let stem = |note: &PathBuf| {
        note.file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
    };
    let nearest = |matches: &dyn Fn(&PathBuf) -> bool| {
        notes
            .iter()
            .filter(|note| matches(note))
            .max_by_key(|note| {
                // Fewer folders apart is nearer; the first found wins a tie.
                let shared = from.map_or(0, |from| shared_folders(from, note));
                (shared, std::cmp::Reverse(note.as_os_str().len()))
            })
    };
    let is_path = wanted.contains('/');
    let found = by_path
        .or_else(|| {
            (!is_path)
                .then(|| nearest(&|note| stem(note).as_deref() == Some(wanted)))
                .flatten()
        })
        .or_else(|| {
            (!is_path)
                .then(|| nearest(&|note| stem(note).is_some_and(|stem| title_of(&stem) == wanted)))
                .flatten()
        });

    found.cloned()
}

/// The span of each wikilink's target in `source`: the text between `[[`
/// and a `|` or `]]`. A link inside code is not one.
#[must_use]
pub fn targets(source: &str) -> Vec<(usize, usize)> {
    fn gather(node: &SyntaxNode, source: &str, targets: &mut Vec<(usize, usize)>) {
        if node.kind == SyntaxKind::WikiLink {
            let inner_start = node.span.start + 2;
            let inner_end = node.span.end.saturating_sub(2).max(inner_start);
            let inner = &source[inner_start..inner_end];
            let end = inner.find('|').map_or(inner_end, |bar| inner_start + bar);
            targets.push((inner_start, end));
        }
        for child in &node.children {
            gather(child, source, targets);
        }
    }
    let mut targets = Vec::new();
    gather(
        &crate::document::format::parse(source),
        source,
        &mut targets,
    );

    targets
}

/// How many folders `one` and `other` share from the top.
fn shared_folders(one: &Path, other: &Path) -> usize {
    let one = one.parent().unwrap_or(one);
    let other = other.parent().unwrap_or(other);

    one.components()
        .zip(other.components())
        .take_while(|(first, second)| first == second)
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notes(root: &Path, names: &[&str]) -> Vec<PathBuf> {
        names.iter().map(|name| root.join(name)).collect()
    }

    #[test]
    fn a_link_leads_by_path_then_name_then_title() {
        let root = Path::new("/project");
        let notes = notes(
            root,
            &[
                "II. Frontiers/3. Black Holes.md",
                "Notes/Black Holes Draft.md",
                "i. Preface.md",
            ],
        );
        let leads = |target: &str| resolve(root, &notes, target, None);

        let black_holes = Some(root.join("II. Frontiers/3. Black Holes.md"));
        assert_eq!(leads("II. Frontiers/3. Black Holes"), black_holes);
        assert_eq!(leads("3. Black Holes"), black_holes);
        assert_eq!(leads("Black Holes"), black_holes);
        assert_eq!(leads("Preface"), Some(root.join("i. Preface.md")));
        assert_eq!(leads("Frontiers/3. Black Holes"), None);
        assert_eq!(leads("Wormholes"), None);
    }

    #[test]
    fn among_notes_of_one_title_the_nearest_is_chosen() {
        let root = Path::new("/project");
        let notes = notes(
            root,
            &[
                "1. One/1. Summary.md",
                "2. Two/1. Summary.md",
                "2. Two/2. Detail.md",
            ],
        );
        let from = root.join("2. Two/2. Detail.md");

        assert_eq!(
            resolve(root, &notes, "Summary", Some(&from)),
            Some(root.join("2. Two/1. Summary.md"))
        );
    }
}
