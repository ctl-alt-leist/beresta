//! Completion of the names a note refers to: notes after `[[`, the
//! project's equations and figures and then the bibliography's handles after
//! `[@`, and image names after `::: figure`. The editor knows only the note
//! it holds, so what else exists comes from the host as a [`Names`].

use crate::editor::change::{Change, ChangeSet};
use crate::editor::history::EditKind;
use crate::editor::selection::Selection;
use crate::editor::text;
use crate::editor::{Editor, Transaction};

/// What a note can name, gathered by the host from the project.
#[derive(Clone, Debug, Default)]
pub struct Names {
    /// Every note, by its path in the project, such as `1. Bundles/2. Fibers.md`.
    pub notes: Vec<String>,
    /// Every label a cross-reference can name, with the text it prints:
    /// `("eq:gauge", "(1.2)")`.
    pub references: Vec<(String, String)>,
    /// The bibliography: each handle, with its authors and year.
    pub library: Vec<(String, String)>,
    /// The images the note can put in a `::: figure` line.
    pub figures: Vec<String>,
}

/// What kind of name an option is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A note.
    Note,
    /// An equation, figure, or other label.
    Reference,
    /// A bibliography handle.
    Citation,
    /// An image.
    Figure,
}

/// One name offered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// The name, as it is inserted.
    pub label: String,
    /// What is shown beside it: a note's folder, a label's printed text, a
    /// work's authors and year.
    pub detail: String,
    /// What it names.
    pub kind: Kind,
}

/// The names offered at the cursor, for the text from `from` to the cursor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Completion {
    /// Where the text being completed starts.
    pub from: usize,
    /// The choices, best first.
    pub choices: Vec<Choice>,
}

impl Editor {
    /// The names to offer at the cursor, if the cursor is where a name goes
    /// and any name fits what is typed so far.
    #[must_use]
    pub fn completion(&self, names: &Names) -> Option<Completion> {
        let head = self.selection.main().head;
        let line = text::line_at(&self.text, head);
        let before = &self.text[line.from..head];
        let found = self.selection.is_single() && self.selection.main().is_empty();
        let context = if found {
            wikilink(before, names)
                .or_else(|| citation(before, names))
                .or_else(|| figure(before, names))
        } else {
            None
        };

        context.and_then(|(start, choices)| {
            let typed = &before[start..];
            let ranked = rank(typed, choices);
            (!ranked.is_empty()).then_some(Completion {
                from: line.from + start,
                choices: ranked,
            })
        })
    }

    /// Accepts `choice` for `completion`: the typed text becomes its label,
    /// and a note name steps over the `]]` after it.
    pub fn accept(&mut self, completion: &Completion, choice: &Choice) {
        let head = self.selection.main().head;
        let closing = if choice.kind == Kind::Note && self.slice(head, head + 2) == "]]" {
            2
        } else {
            0
        };
        let cursor = completion.from + choice.label.len() + closing;
        self.dispatch(Transaction {
            changes: ChangeSet::one(Change::replace(completion.from, head, &choice.label)),
            selection: Some(Selection::cursor(cursor)),
            kind: EditKind::Other,
        });
    }
}

/// After `[[`: note names, each once, with its folder.
fn wikilink(before: &str, names: &Names) -> Option<(usize, Vec<Choice>)> {
    let open = before.rfind("[[")?;
    let mut seen: Vec<&str> = Vec::new();
    let choices = names
        .notes
        .iter()
        .filter_map(|path| {
            let (folder, file) = path.rsplit_once('/').unwrap_or(("", path));
            let name = file.strip_suffix(".md").unwrap_or(file);
            let detail = folder.rsplit('/').next().unwrap_or("");
            let first = !seen.contains(&name);
            seen.push(name);
            first.then(|| Choice {
                label: name.to_owned(),
                detail: detail.to_owned(),
                kind: Kind::Note,
            })
        })
        .collect();

    // A name never holds `[`, `]`, `|`, or `#`, so text holding one matches
    // no note and nothing is offered.
    Some((open + 2, choices))
}

/// After `[@`, or `; @` inside one: labels with their printed text, then
/// bibliography handles.
fn citation(before: &str, names: &Names) -> Option<(usize, Vec<Choice>)> {
    let open = before.rfind("[@")?;
    let inside = &before[open + 1..];
    let at = open + 1 + inside.rfind('@')?;
    let key = &before[at + 1..];
    let between = &before[open + 1..at];
    let after_separator = between.is_empty() || between.trim_end().ends_with(';');
    let fits = !inside.contains(']')
        && !key.contains(|c: char| c.is_whitespace() || c == ';')
        && after_separator;
    let references = names.references.iter().map(|(name, printed)| Choice {
        label: name.clone(),
        detail: printed.clone(),
        kind: Kind::Reference,
    });
    let works = names.library.iter().map(|(handle, detail)| Choice {
        label: handle.clone(),
        detail: detail.clone(),
        kind: Kind::Citation,
    });

    fits.then(|| (at + 1, references.chain(works).collect()))
}

/// After `::: figure `: the images the note can name.
fn figure(before: &str, names: &Names) -> Option<(usize, Vec<Choice>)> {
    let rest = before.strip_prefix(":::")?;
    let rest_trimmed = rest.trim_start_matches([' ', '\t']);
    let after_word = rest_trimmed.strip_prefix("figure")?;
    let typed = after_word.trim_start_matches([' ', '\t']);
    // The word `figure` must be followed by a space; text past the name
    // (settings, a second word) matches no image, so nothing is offered.
    let fits = after_word.len() > typed.len();
    let choices = names
        .figures
        .iter()
        .map(|name| Choice {
            label: name.clone(),
            detail: String::new(),
            kind: Kind::Figure,
        })
        .collect();

    fits.then(|| (before.len() - typed.len(), choices))
}

/// The choices that hold what is typed, ignoring case: those that start
/// with it first, then the rest, each group in the order given.
fn rank(typed: &str, choices: Vec<Choice>) -> Vec<Choice> {
    let typed = typed.to_lowercase();
    let (mut starting, holding): (Vec<Choice>, Vec<Choice>) = choices
        .into_iter()
        .filter(|choice| choice.label.to_lowercase().contains(&typed))
        .partition(|choice| choice.label.to_lowercase().starts_with(&typed));
    starting.extend(holding);

    starting
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::testing::{editor_at, marked, type_keys};

    fn names() -> Names {
        Names {
            notes: vec![
                "1. Bundles/1. Fibers.md".to_owned(),
                "1. Bundles/2. Connections.md".to_owned(),
                "Notes/1. Fibers.md".to_owned(),
            ],
            references: vec![
                ("eq:gauge".to_owned(), "(1.2)".to_owned()),
                ("fig:lattice-namings".to_owned(), "Figure 3".to_owned()),
            ],
            library: vec![(
                "yang-mills-1954".to_owned(),
                "Yang and Mills 1954".to_owned(),
            )],
            figures: vec!["lattice-namings.png".to_owned(), "phase.svg".to_owned()],
        }
    }

    fn labels(completion: Option<Completion>) -> Vec<String> {
        completion.map_or_else(Vec::new, |completion| {
            completion
                .choices
                .into_iter()
                .map(|choice| choice.label)
                .collect()
        })
    }

    #[test]
    fn double_brackets_offer_notes_and_accepting_steps_past_the_close() {
        let mut editor = editor_at("See ", 4);
        type_keys(&mut editor, "[[Fibe");
        let completion = editor.completion(&names());
        assert_eq!(labels(completion.clone()), ["1. Fibers"]);
        let completion = completion.unwrap_or_else(|| unreachable!());
        let choice = completion.choices[0].clone();
        assert_eq!(choice.detail, "1. Bundles");
        editor.accept(&completion, &choice);
        assert_eq!(marked(&editor), "See [[1. Fibers]]|");
    }

    #[test]
    fn references_come_before_works_and_follow_a_semicolon() {
        let editor = editor_at("as in [@", 8);
        assert_eq!(
            labels(editor.completion(&names())),
            ["eq:gauge", "fig:lattice-namings", "yang-mills-1954"]
        );
        let after = editor_at("as in [@eq:gauge; @fig:lat", 26);
        assert_eq!(labels(after.completion(&names())), ["fig:lattice-namings"]);
        let spaced = editor_at("as in [@eq:gauge more", 21);
        assert_eq!(spaced.completion(&names()), None);
        let unseparated = editor_at("[@eq:gauge and @fi", 18);
        assert_eq!(unseparated.completion(&names()), None);
    }

    #[test]
    fn a_figure_line_offers_images() {
        let editor = editor_at("::: figure lat", 14);
        let completion = editor.completion(&names());
        assert_eq!(
            completion.as_ref().map(|completion| completion.from),
            Some(11)
        );
        assert_eq!(labels(completion), ["lattice-namings.png"]);
        assert_eq!(editor_at("::: figures", 11).completion(&names()), None);
    }

    #[test]
    fn names_starting_with_the_text_come_first() {
        let editor = editor_at("[@la", 4);
        assert_eq!(labels(editor.completion(&names())), ["fig:lattice-namings"]);
        let starting = editor_at("[@fig", 5);
        assert_eq!(
            labels(starting.completion(&names())),
            ["fig:lattice-namings"]
        );
        let ranked = rank(
            "a",
            vec![
                Choice {
                    label: "ba".to_owned(),
                    detail: String::new(),
                    kind: Kind::Note,
                },
                Choice {
                    label: "ab".to_owned(),
                    detail: String::new(),
                    kind: Kind::Note,
                },
            ],
        );
        assert_eq!(ranked[0].label, "ab");
    }

    #[test]
    fn nothing_is_offered_in_plain_text() {
        assert_eq!(editor_at("just words", 10).completion(&names()), None);
        assert_eq!(editor_at("[[done]] after", 14).completion(&names()), None);
    }
}
