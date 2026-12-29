//! Structure: where a document's names depart from beresta's grammar. Two
//! siblings of one role and number clash, a run of numbers with one missing
//! has a gap, and a Part stands anywhere but at the top of its document. A
//! notebook's notes need no numbers and have no structure to check.
//! Chapters number on across Parts, so a document's chapters are counted
//! together wherever its Parts hold them.

use std::collections::BTreeMap;
use std::path::Path;

use crate::issues::Issue;
use crate::project::roles::{self, Role};
use crate::project::{Document, Entry, EntryKind};

/// Every structural problem of `document`.
#[must_use]
pub fn problems(document: &Document) -> Vec<Issue> {
    let mut issues = Vec::new();
    if !document.info.notebook {
        let root = &document.project.root;
        let top = root.join(&document.base);
        check_siblings(root, &top, &document.contents, Level::Top, &mut issues);
    }

    issues
}

/// Where a folder stands in its document.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Level {
    /// The document's own folder.
    Top,
    /// A Part, whose chapters are counted with the document's.
    Part,
    /// Anywhere else.
    Within,
}

/// Gathers into `issues` the problems of `entries`, the contents of the
/// folder `folder` at `level`, and of everything within them.
fn check_siblings(
    root: &Path,
    folder: &Path,
    entries: &[Entry],
    level: Level,
    issues: &mut Vec<Issue>,
) {
    let in_parts = entries
        .iter()
        .filter(|_| level == Level::Top)
        .filter(|entry| entry.division.role == Role::Part)
        .filter_map(|entry| match &entry.kind {
            EntryKind::Directory(children) => Some(children),
            EntryKind::Note => None,
        })
        .flatten()
        .filter(|child| child.division.role == Role::Chapter);
    let counted = entries
        .iter()
        .filter(|entry| level != Level::Part || entry.division.role != Role::Chapter)
        .chain(in_parts);
    let mut numbered: BTreeMap<(Ordinal, u32), Vec<&Entry>> = BTreeMap::new();
    for entry in counted {
        let ordinal = Ordinal::of(entry.division.role);
        // A name of no numeral is numbered 0, except a chapter `0.`.
        let is_numbered = entry.division.number > 0 || entry.division.role == Role::Chapter;
        if let Some(ordinal) = ordinal.filter(|_| is_numbered) {
            numbered
                .entry((ordinal, entry.division.number))
                .or_default()
                .push(entry);
        }
    }
    for entry in entries {
        if entry.division.role == Role::Part && level != Level::Top {
            issues.push(Issue::new(
                root.join(&entry.relative).display().to_string(),
                "is numbered as a Part, which stands only at the top of a document; \
                 number it as a chapter, or move it up",
            ));
        }
        if let EntryKind::Directory(children) = &entry.kind {
            let inner = if entry.division.role == Role::Part && level == Level::Top {
                Level::Part
            } else {
                Level::Within
            };
            check_siblings(root, &root.join(&entry.relative), children, inner, issues);
        }
    }

    for ((ordinal, number), clashing) in &numbered {
        if let [first, rest @ ..] = clashing.as_slice() {
            for other in rest {
                issues.push(Issue::new(
                    root.join(&other.relative).display().to_string(),
                    format!(
                        "is {} {}, as {} is; renumber one of them",
                        ordinal.name(),
                        ordinal.numeral(*number),
                        first.name
                    ),
                ));
            }
        }
    }
    for ordinal in [Ordinal::Part, Ordinal::Chapter, Ordinal::Appendix] {
        let numbers: Vec<u32> = numbered
            .keys()
            .filter(|(kind, _)| *kind == ordinal)
            .map(|(_, number)| *number)
            .collect();
        // One numbered name is no run: a paper of one note may carry its
        // folder's number.
        let missing: Vec<String> = numbers
            .last()
            .filter(|_| numbers.len() > 1)
            .map_or(0..0, |last| 1..*last)
            .filter(|number| !numbers.contains(number))
            .map(|number| ordinal.numeral(number))
            .collect();
        if !missing.is_empty() {
            issues.push(Issue::new(
                folder.display().to_string(),
                format!(
                    "its {} skip {}: renumber them to run without a gap",
                    ordinal.plural(),
                    missing.join(", ")
                ),
            ));
        }
    }
}

/// A role that counts, by which its names are numbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Ordinal {
    FrontMatter,
    Part,
    Chapter,
    Appendix,
}

impl Ordinal {
    fn of(role: Role) -> Option<Self> {
        match role {
            Role::FrontMatter => Some(Self::FrontMatter),
            Role::Part => Some(Self::Part),
            Role::Chapter => Some(Self::Chapter),
            Role::Appendix => Some(Self::Appendix),
            Role::Plain => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::FrontMatter => "front matter",
            Self::Part => "Part",
            Self::Chapter => "chapter",
            Self::Appendix => "appendix",
        }
    }

    fn plural(self) -> &'static str {
        match self {
            Self::FrontMatter => "front matter",
            Self::Part => "Parts",
            Self::Chapter => "chapters",
            Self::Appendix => "appendices",
        }
    }

    /// `number` as the role writes it: `IV`, `4`, `d`, `iv`.
    fn numeral(self, number: u32) -> String {
        let role = match self {
            Self::FrontMatter => Role::FrontMatter,
            Self::Part => Role::Part,
            Self::Chapter => Role::Chapter,
            Self::Appendix => Role::Appendix,
        };

        roles::numeral(role, number, false)
    }
}
