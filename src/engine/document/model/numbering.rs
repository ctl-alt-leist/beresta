//! Numbering of sections, equations, and figures, as the compiled document
//! numbers them: one pass over a note's model, continuing the counts where
//! the notes before it left off.

use std::collections::BTreeMap;

use crate::document::model::{BlockKind, Note, reference_key};
use crate::project::{NotePlace, Profile};

/// The heading levels that can be numbered: section, subsection, subsubsection.
const NUMBERED_LEVELS: [&str; 3] = ["section", "subsection", "subsubsection"];

/// How a profile numbers things, grouped as the profile groups them.
#[derive(Clone, Debug, PartialEq)]
pub struct NumberingSettings {
    /// How headings are numbered, from `[typography.headings]`.
    pub headings: HeadingNumbering,
    /// How display equations are numbered, from `[equations]`.
    pub equations: EquationNumbering,
    /// How figures are numbered, from `[layout.figures]`.
    pub figures: FigureNumbering,
}

/// How headings are numbered.
#[derive(Clone, Debug, PartialEq)]
pub struct HeadingNumbering {
    /// Whether compiled levels 2, 3, and 4 are numbered.
    pub numbered: [bool; 3],
    /// The counter style of each: `decimal`, `upper-roman`, `lower-alpha`, …
    pub styles: [String; 3],
    /// Printed after a heading's number.
    pub suffix: String,
    /// Whether a subsection prints 2.1 rather than 1.
    pub nested: bool,
}

/// How display equations are numbered.
#[derive(Clone, Debug, PartialEq)]
pub struct EquationNumbering {
    /// Whether display equations are numbered unless one says otherwise.
    pub numbered: bool,
    /// Whether the count restarts with each section, labeled (2.1).
    pub by_section: bool,
    /// What a reference prints before the label.
    pub reference: String,
}

/// How figures are numbered.
#[derive(Clone, Debug, PartialEq)]
pub struct FigureNumbering {
    /// Whether captions show their number.
    pub numbered: bool,
    /// The label before a caption's number.
    pub label: String,
    /// Between a caption's number and its text.
    pub separator: String,
    /// What a reference prints before the number.
    pub reference: String,
}

impl NumberingSettings {
    /// The numbering a profile asks for.
    #[must_use]
    pub fn from_profile(profile: &Profile) -> Self {
        let flag = |key: &str| {
            profile
                .setting(key)
                .and_then(toml::Value::as_bool)
                .unwrap_or(false)
        };
        let text = |key: &str, fallback: &str| {
            profile
                .setting(key)
                .and_then(toml::Value::as_str)
                .unwrap_or(fallback)
                .to_owned()
        };

        Self {
            headings: HeadingNumbering {
                numbered: NUMBERED_LEVELS
                    .map(|level| flag(&format!("typography.headings.{level}_numbered"))),
                styles: NUMBERED_LEVELS.map(|level| {
                    text(
                        &format!("typography.headings.{level}_number_style"),
                        "decimal",
                    )
                }),
                suffix: text("typography.headings.number_suffix_text", ""),
                nested: flag("typography.headings.number_nested"),
            },
            equations: EquationNumbering {
                numbered: flag("equations.numbered"),
                by_section: flag("equations.by_section"),
                reference: text("equations.reference_text", "Eq."),
            },
            figures: FigureNumbering {
                numbered: flag("layout.figures.caption_numbered"),
                label: text("layout.figures.caption_label_text", ""),
                separator: text("layout.figures.caption_separator_text", ". "),
                reference: text("layout.figures.reference_text", "Fig."),
            },
        }
    }
}

/// Where the counts stand when a note begins, carried from note to note.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// Equations numbered so far, in this section when counted by section.
    pub equation: u32,
    /// Figures numbered so far.
    pub figure: u32,
}

/// Every number a note shows, keyed by where the block it labels begins.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NoteNumbers {
    /// A heading's number, with its suffix.
    pub headings: BTreeMap<usize, String>,
    /// An equation's label, (3) or (2.3).
    pub equations: BTreeMap<usize, String>,
    /// A figure's caption label, "Figure 3. ", when captions are numbered.
    pub figures: BTreeMap<usize, Option<String>>,
    /// What each reference key names in this note prints: `fig:loop` to "Fig. 3".
    pub references: BTreeMap<String, String>,
    /// The counts after the note.
    pub end: Counts,
}

/// A counter value in a counter style: `decimal`, `upper-roman`,
/// `lower-roman`, `upper-alpha`, `lower-alpha`, or `none`.
#[must_use]
pub fn format_counter(value: u32, style: &str) -> String {
    let formatted = match style {
        "upper-roman" => roman(value).to_uppercase(),
        "lower-roman" => roman(value),
        "upper-alpha" | "upper-latin" => alpha(value).to_uppercase(),
        "lower-alpha" | "lower-latin" => alpha(value),
        "none" => String::new(),
        _ => value.to_string(),
    };

    formatted
}

fn roman(value: u32) -> String {
    const NUMERALS: [(u32, &str); 13] = [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    let mut rest = value;
    let mut result = String::new();

    for (amount, numeral) in NUMERALS {
        while rest >= amount {
            result.push_str(numeral);
            rest -= amount;
        }
    }

    result
}

fn alpha(value: u32) -> String {
    let mut rest = value;
    let mut letters = Vec::new();

    while rest > 0 {
        rest -= 1;
        letters.push(char::from(b'a' + u8::try_from(rest % 26).unwrap_or(0)));
        rest /= 26;
    }

    letters.into_iter().rev().collect()
}

/// Running counters for one pass over a note.
struct Counters<'a> {
    settings: &'a NumberingSettings,
    place: &'a NotePlace,
    sections: [u32; 3],
    counts: Counts,
}

impl<'a> Counters<'a> {
    fn new(settings: &'a NumberingSettings, place: &'a NotePlace, start: Counts) -> Self {
        Self {
            settings,
            place,
            sections: [place.first_section.saturating_sub(1), 0, 0],
            counts: start,
        }
    }

    /// The label of a heading at compiled `level`, if its level is numbered.
    fn heading(&mut self, level: usize) -> Option<String> {
        let index = level.checked_sub(2).filter(|index| *index < 3);

        index.and_then(|index| {
            self.sections[index] += 1;
            for deeper in &mut self.sections[index + 1..] {
                *deeper = 0;
            }
            if index == 0 && self.settings.equations.by_section {
                self.counts.equation = 0;
            }
            self.settings.headings.numbered[index].then(|| {
                let parts = if self.settings.headings.nested {
                    0..=index
                } else {
                    index..=index
                };
                let number: Vec<String> = parts
                    .map(|part| {
                        format_counter(self.sections[part], &self.settings.headings.styles[part])
                    })
                    .collect();
                format!("{}{}", number.join("."), self.settings.headings.suffix)
            })
        })
    }

    /// The label of a display equation, (3) or (2.3), if it is numbered.
    fn equation(&mut self, numbered: bool) -> Option<String> {
        numbered.then(|| {
            self.counts.equation += 1;
            let count = self.counts.equation;
            match (self.settings.equations.by_section, self.place.appendix) {
                (true, Some(letter)) => format!("({letter}.{count})"),
                (true, None) => format!("({}.{count})", self.sections[0]),
                (false, _) => format!("({count})"),
            }
        })
    }

    fn figure(&mut self) -> u32 {
        self.counts.figure += 1;

        self.counts.figure
    }
}

/// Numbers a note's headings, display equations, and figures in reading
/// order, counting on from `start`.
#[must_use]
pub fn number_note(
    note: &Note,
    settings: &NumberingSettings,
    place: &NotePlace,
    start: Counts,
) -> NoteNumbers {
    let mut counters = Counters::new(settings, place, start);
    let mut numbers = NoteNumbers::default();

    for block in note.each_block() {
        let position = block.span.start;
        let reference = reference_key(block);
        let printed = match &block.kind {
            BlockKind::Heading { level, .. } => {
                if let Some(label) = counters.heading(usize::from(*level) + place.heading_offset) {
                    numbers.headings.insert(position, label);
                }
                None
            }
            BlockKind::Equation { settings: own, .. } => {
                let numbered = own
                    .values
                    .get("numbered")
                    .and_then(toml::Value::as_bool)
                    .unwrap_or(settings.equations.numbered);
                counters.equation(numbered).map(|label| {
                    numbers.equations.insert(position, label.clone());
                    format!("{} {label}", settings.equations.reference)
                        .trim()
                        .to_owned()
                })
            }
            BlockKind::Figure { .. } => {
                let number = counters.figure();
                let label = settings.figures.numbered.then(|| {
                    format!(
                        "{} {number}{}",
                        settings.figures.label, settings.figures.separator
                    )
                });
                numbers.figures.insert(position, label);
                Some(format!("{} {number}", settings.figures.reference))
            }
            _ => None,
        };

        // The first construct with a name keeps it, as one image may appear in two figures.
        if let (Some(key), Some(text)) = (reference, printed) {
            numbers.references.entry(key).or_insert(text);
        }
    }
    numbers.end = counters.counts;

    numbers
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::document::model::read_note;

    fn settings() -> NumberingSettings {
        NumberingSettings {
            headings: HeadingNumbering {
                numbered: [true, true, false],
                styles: ["decimal", "decimal", "decimal"].map(str::to_owned),
                suffix: String::new(),
                nested: true,
            },
            equations: EquationNumbering {
                numbered: true,
                by_section: true,
                reference: "Eq.".to_owned(),
            },
            figures: FigureNumbering {
                numbered: false,
                label: String::new(),
                separator: ". ".to_owned(),
                reference: "Fig.".to_owned(),
            },
        }
    }

    fn place(first_section: u32, appendix: Option<char>) -> NotePlace {
        NotePlace {
            relative: PathBuf::from("note.md"),
            heading_offset: 1,
            first_section,
            appendix,
        }
    }

    #[test]
    fn berestas_default_numbers_sections_with_a_period_after_the_number() {
        let settings = NumberingSettings::from_profile(&Profile::defaults());
        let place = place(1, None);
        let mut counters = Counters::new(&settings, &place, Counts::default());
        assert_eq!(counters.heading(2).as_deref(), Some("1. "));
        assert_eq!(counters.heading(3).as_deref(), Some("1.1. "));
        assert_eq!(counters.heading(2).as_deref(), Some("2. "));
        assert!(
            settings.equations.numbered,
            "an article numbers its equations"
        );
        assert_eq!(counters.equation(true).as_deref(), Some("(1)"));
    }

    #[test]
    fn a_note_numbers_from_its_first_section() {
        let note = read_note(
            "# Fibers\n\n$$\na\n$$ {#a}\n\n## Within\n\n$$\nb\n$$\n\n$$\nc\n$${numbered = false}",
        );
        let numbers = number_note(&note, &settings(), &place(5, None), Counts::default());

        assert_eq!(numbers.headings.values().collect::<Vec<_>>(), ["5", "5.1"]);
        assert_eq!(
            numbers.equations.values().collect::<Vec<_>>(),
            ["(5.1)", "(5.2)"]
        );
        assert_eq!(numbers.references["eq:a"], "Eq. (5.1)");
        assert_eq!(numbers.end.equation, 2);
    }

    #[test]
    fn an_appendix_labels_its_equations_by_letter() {
        let note = read_note("# Dialog\n\n$$\na\n$$");
        let numbers = number_note(&note, &settings(), &place(1, Some('a')), Counts::default());

        assert_eq!(numbers.equations.values().collect::<Vec<_>>(), ["(a.1)"]);
    }

    #[test]
    fn figures_count_on_from_the_notes_before() {
        let note =
            read_note("::: figure loop.svg\nThe loop.\n:::\n\n::: figure loop.svg\nAgain.\n:::");
        let numbers = number_note(
            &note,
            &settings(),
            &place(1, None),
            Counts {
                equation: 0,
                figure: 3,
            },
        );

        assert_eq!(numbers.references["fig:loop"], "Fig. 4");
        assert_eq!(numbers.end.figure, 5);
    }

    #[test]
    fn counter_styles() {
        assert_eq!(format_counter(14, "upper-roman"), "XIV");
        assert_eq!(format_counter(28, "lower-alpha"), "ab");
        assert_eq!(format_counter(3, "none"), "");
    }
}
