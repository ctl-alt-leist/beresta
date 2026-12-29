//! Roles: what each name in the file tree is to the document's outline (a
//! Part, a chapter, an appendix, front matter), read from its numeral. The
//! roles decide the document's order and how far each note's headings move
//! down, so the outline and the order come from one reading of the names.

/// What a name is to the document's outline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Before the body: `i.`, `ii.`, or a name containing "front matter".
    FrontMatter,
    /// A Part, set on a divider page: an uppercase Roman numeral, `II.`.
    Part,
    /// A chapter, or inside a chapter a sub-chapter: an Arabic numeral, `3.`,
    /// counted from `1.`, or from `0.` when there is one.
    Chapter,
    /// An appendix, lettered: `a.`, `B.`, or a name containing "appendix".
    Appendix,
    /// A name with no numeral that the outline reads.
    Plain,
}

impl Role {
    /// The role's name, as the writer says it.
    #[must_use]
    pub fn name(self) -> &'static str {
        let name = match self {
            Self::FrontMatter => "front matter",
            Self::Part => "part",
            Self::Chapter => "chapter",
            Self::Appendix => "appendix",
            Self::Plain => "plain",
        };

        name
    }

    /// Whether a directory in this role moves the headings of the notes
    /// inside it down a level. Parts and plain directories do not.
    #[must_use]
    pub fn adds_heading_level(self) -> bool {
        matches!(self, Self::FrontMatter | Self::Chapter | Self::Appendix)
    }
}

/// A name's role, its number within the role, and, for a lettered
/// appendix, its letter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Division {
    /// What the name is to the outline.
    pub role: Role,
    /// Its numeral's value: 3 for `3.`, 4 for `IV.` or `iv.`, 2 for `b.`;
    /// 0 when the role carries no numeral.
    pub number: u32,
    /// The letter of a lettered appendix, as written.
    pub letter: Option<char>,
}

impl Division {
    /// The division of `name`, among `siblings`, the names beside it.
    /// Siblings matter only to a single uppercase Roman letter (`I.`, `V.`),
    /// which is a Part beside a Part written with several letters (`II.`) and
    /// otherwise an appendix.
    #[must_use]
    pub fn of(name: &str, siblings: &[&str]) -> Self {
        let division = match Reading::of(name) {
            Reading::Settled(division) => division,
            Reading::SingleUpper(letter) => {
                let beside_a_part = siblings.iter().any(|sibling| {
                    matches!(
                        Reading::of(sibling),
                        Reading::Settled(Self {
                            role: Role::Part,
                            ..
                        })
                    )
                });

                match roman_value(&letter.to_string()) {
                    Some(value) if beside_a_part => Self::new(Role::Part, value, None),
                    _ => Self::new(Role::Appendix, letter_number(letter), Some(letter)),
                }
            }
        };

        division
    }

    fn new(role: Role, number: u32, letter: Option<char>) -> Self {
        Self {
            role,
            number,
            letter,
        }
    }
}

/// What a name says by itself, before its siblings are consulted.
enum Reading {
    Settled(Division),
    SingleUpper(char),
}

impl Reading {
    fn of(name: &str) -> Self {
        let trimmed = name.trim();
        let lower = trimmed.to_lowercase();
        let numeral = Numeral::of(trimmed);
        let reading = match numeral {
            _ if lower.contains("front matter") => Self::settled(Role::FrontMatter, 0, None),
            _ if lower.contains("appendi") => {
                let letter = numeral.and_then(Numeral::single_letter);
                Self::settled(Role::Appendix, letter.map_or(0, letter_number), letter)
            }
            Some(numeral) if numeral.stands_alone => Self::of_standing_numeral(numeral.text),
            Some(numeral) if is_arabic(numeral.text) => {
                Self::settled(Role::Chapter, arabic_value(numeral.text), None)
            }
            _ => Self::settled(Role::Plain, 0, None),
        };

        reading
    }

    /// A numeral followed by a space or the end of the name.
    fn of_standing_numeral(text: &str) -> Self {
        let single = single_char(text);
        let reading = match single {
            Some(letter @ ('i' | 'v' | 'x')) => Self::settled(
                Role::FrontMatter,
                roman_value(&letter.to_string()).unwrap_or(0),
                None,
            ),
            Some(letter) if letter.is_ascii_lowercase() => {
                Self::settled(Role::Appendix, letter_number(letter), Some(letter))
            }
            Some(letter) if letter.is_ascii_uppercase() => Self::SingleUpper(letter),
            _ if is_roman(text, false) => {
                Self::settled(Role::FrontMatter, roman_value(text).unwrap_or(0), None)
            }
            _ if is_roman(text, true) => {
                Self::settled(Role::Part, roman_value(text).unwrap_or(0), None)
            }
            _ if is_arabic(text) => Self::settled(Role::Chapter, arabic_value(text), None),
            _ => Self::settled(Role::Plain, 0, None),
        };

        reading
    }

    fn settled(role: Role, number: u32, letter: Option<char>) -> Self {
        Self::Settled(Division::new(role, number, letter))
    }
}

/// The numeral that opens a name: letters or digits followed by a period.
#[derive(Clone, Copy)]
struct Numeral<'a> {
    text: &'a str,
    /// Whether a space or the end of the name follows the period, as in
    /// `IV. Title`; in `X.II Title` it does not.
    stands_alone: bool,
}

impl<'a> Numeral<'a> {
    fn of(name: &'a str) -> Option<Self> {
        let numeral = name.split_once('.').and_then(|(text, rest)| {
            let is_numeral = !text.is_empty()
                && text
                    .chars()
                    .all(|character| character.is_ascii_alphanumeric());
            let stands_alone = rest.is_empty() || rest.starts_with(char::is_whitespace);

            is_numeral.then_some(Self { text, stands_alone })
        });

        numeral
    }

    fn single_letter(self) -> Option<char> {
        single_char(self.text).filter(char::is_ascii_alphabetic)
    }
}

fn single_char(text: &str) -> Option<char> {
    let mut characters = text.chars();
    let first = characters.next();

    first.filter(|_| characters.next().is_none())
}

fn letter_number(letter: char) -> u32 {
    u32::from(letter.to_ascii_lowercase()) - u32::from('a') + 1
}

/// Digits with no leading zero, or zero alone, which opens the chapters.
fn is_arabic(text: &str) -> bool {
    (text == "0" || !text.starts_with('0'))
        && !text.is_empty()
        && text.chars().all(|character| character.is_ascii_digit())
}

fn arabic_value(text: &str) -> u32 {
    text.parse().unwrap_or(u32::MAX)
}

/// Whether `text` is written in Roman numerals of one case.
fn is_roman(text: &str, uppercase: bool) -> bool {
    let is_case = if uppercase {
        text.chars().all(|character| character.is_ascii_uppercase())
    } else {
        text.chars().all(|character| character.is_ascii_lowercase())
    };

    is_case && roman_value(text).is_some()
}

/// The value of a Roman numeral in either case, or none if `text` is not one.
/// Each letter adds its value, or subtracts it before a larger one.
#[must_use]
pub fn roman_value(text: &str) -> Option<u32> {
    let values: Option<Vec<u32>> = text.chars().map(roman_digit).collect();
    let total = values.filter(|values| !values.is_empty()).map(|values| {
        values
            .iter()
            .enumerate()
            .fold(0_i64, |total, (position, &value)| {
                let next = values.get(position + 1).copied().unwrap_or(0);
                let signed = i64::from(value);

                if value < next {
                    total - signed
                } else {
                    total + signed
                }
            })
    });

    total.and_then(|total| u32::try_from(total).ok())
}

fn roman_digit(character: char) -> Option<u32> {
    let value = match character.to_ascii_lowercase() {
        'i' => Some(1),
        'v' => Some(5),
        'x' => Some(10),
        'l' => Some(50),
        'c' => Some(100),
        'd' => Some(500),
        'm' => Some(1000),
        _ => None,
    };

    value
}

/// `number` written as `role` numbers a name: `IV` for a Part, `iv` for
/// front matter, `4` for a chapter, and `d` for an appendix, or `D` when
/// `is_upper`; nothing for a plain name.
#[must_use]
pub fn numeral(role: Role, number: u32, is_upper: bool) -> String {
    let letter = || {
        char::from_u32(u32::from('a') + number.saturating_sub(1))
            .map(|letter| {
                if is_upper {
                    letter.to_ascii_uppercase()
                } else {
                    letter
                }
            })
            .map_or_else(|| number.to_string(), String::from)
    };
    let written = match role {
        Role::Part => roman(number),
        Role::FrontMatter => roman(number).to_lowercase(),
        Role::Chapter => number.to_string(),
        Role::Appendix => letter(),
        Role::Plain => String::new(),
    };

    written
}

/// `number` in uppercase Roman numerals.
fn roman(number: u32) -> String {
    const NUMERALS: [(u32, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut left = number;
    let mut written = String::new();
    for (value, numeral) in NUMERALS {
        while left >= value {
            written.push_str(numeral);
            left -= value;
        }
    }

    written
}

/// A name as a title: without its numeral and without a note's extension,
/// so `3. Black Holes` reads "Black Holes".
#[must_use]
pub fn title_of(name: &str) -> &str {
    let stem = name.strip_suffix(".md").unwrap_or(name).trim();
    let title = match Numeral::of(stem) {
        Some(numeral) if Division::of(stem, &[]).role != Role::Plain => {
            stem[numeral.text.len() + 1..].trim_start()
        }
        _ => stem,
    };

    title
}

#[cfg(test)]
mod tests {
    use super::*;

    fn role(name: &str, siblings: &[&str]) -> Role {
        Division::of(name, siblings).role
    }

    #[test]
    fn numbers_are_written_as_their_roles_write_them() {
        assert_eq!(numeral(Role::Part, 4, true), "IV");
        assert_eq!(numeral(Role::FrontMatter, 9, false), "ix");
        assert_eq!(numeral(Role::Chapter, 12, false), "12");
        assert_eq!(numeral(Role::Appendix, 3, false), "c");
        assert_eq!(numeral(Role::Appendix, 3, true), "C");
        assert_eq!(numeral(Role::Part, 1994, true), "MCMXCIV");
    }

    #[test]
    fn parts_chapters_and_plain_directories() {
        assert_eq!(role("II. Frontiers", &[]), Role::Part);
        assert_eq!(role("3. Black Holes", &[]), Role::Chapter);
        assert_eq!(role("Notes", &[]), Role::Plain);
        assert_eq!(role("X.II Extended Gauge Geometry", &[]), Role::Plain);
    }

    #[test]
    fn a_single_letter_that_is_not_roman_is_an_appendix_even_beside_parts() {
        let siblings = [
            "I. Foundations",
            "II. Frontiers",
            "A. Mathematical Reference",
        ];

        assert_eq!(role("A. Mathematical Reference", &siblings), Role::Appendix);
    }

    #[test]
    fn a_single_roman_letter_is_an_appendix_without_a_part_beside_it() {
        let siblings = ["A. Papers", "B. Articles", "C. Readings"];

        assert_eq!(role("C. Readings", &siblings), Role::Appendix);
        assert_eq!(Division::of("C. Readings", &siblings).number, 3);
    }

    #[test]
    fn a_single_roman_letter_is_a_part_beside_a_part() {
        let siblings = ["I. Foundations", "II. Frontiers"];

        assert_eq!(role("I. Foundations", &siblings), Role::Part);
        assert_eq!(Division::of("V. Five", &["IV. Four"]).number, 5);
    }

    #[test]
    fn front_matter_by_numeral_or_name() {
        assert_eq!(role("0. Front Matter", &[]), Role::FrontMatter);
        assert_eq!(role("i. Prologue", &[]), Role::FrontMatter);
        assert_eq!(role("ii. Introduction", &[]), Role::FrontMatter);
        assert_eq!(role("Front Matter", &[]), Role::FrontMatter);
    }

    #[test]
    fn zero_opens_the_chapters() {
        assert_eq!(role("0. Abstract", &[]), Role::Chapter);
        assert_eq!(Division::of("0. Abstract", &[]).number, 0);
    }

    #[test]
    fn lowercase_letters_are_appendices_except_the_small_romans() {
        for name in ["a. Path Integral", "b. Notation", "c. Tables", "d. Data"] {
            assert_eq!(role(name, &[]), Role::Appendix, "{name}");
        }
        for name in ["i. Preface", "v. Notes", "x. Index"] {
            assert_eq!(role(name, &[]), Role::FrontMatter, "{name}");
        }
    }

    #[test]
    fn appendices_are_numbered_by_their_letter_not_by_roman_value() {
        assert_eq!(Division::of("c. Tables", &[]).number, 3);
        assert_eq!(Division::of("d. Data", &[]).number, 4);
        assert_eq!(Division::of("a. Notes.md", &[]).letter, Some('a'));
    }

    #[test]
    fn a_name_containing_appendix_is_one() {
        assert_eq!(role("Appendices", &[]), Role::Appendix);
    }

    #[test]
    fn note_names_read_the_same_way() {
        assert_eq!(role("1. Fibers.md", &[]), Role::Chapter);
        assert_eq!(
            role("a. A Dialog on Charge and Spin.md", &[]),
            Role::Appendix
        );
        assert_eq!(role("i. Preface.md", &[]), Role::FrontMatter);
    }

    #[test]
    fn only_chapters_front_matter_and_appendices_add_a_heading_level() {
        assert!(Role::Chapter.adds_heading_level());
        assert!(Role::Appendix.adds_heading_level());
        assert!(Role::FrontMatter.adds_heading_level());
        assert!(!Role::Part.adds_heading_level());
        assert!(!Role::Plain.adds_heading_level());
    }

    #[test]
    fn roman_numerals_read_by_value() {
        assert_eq!(roman_value("IV"), Some(4));
        assert_eq!(roman_value("ix"), Some(9));
        assert_eq!(roman_value("MCMXCIV"), Some(1994));
        assert_eq!(roman_value("MIXED"), None);
        assert_eq!(roman_value(""), None);
    }

    #[test]
    fn titles_drop_the_numeral_and_the_extension() {
        assert_eq!(title_of("3. Black Holes"), "Black Holes");
        assert_eq!(
            title_of("a. A Dialog on Charge and Spin.md"),
            "A Dialog on Charge and Spin"
        );
        assert_eq!(title_of("Notes.md"), "Notes");
        assert_eq!(
            title_of("X.II Extended Gauge Geometry"),
            "X.II Extended Gauge Geometry"
        );
    }
}
