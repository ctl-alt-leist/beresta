//! Order: the order a directory's entries compile in, and the order the file
//! tree shows them. Document order follows the roles (front matter, then
//! Parts, chapters, appendices, unnumbered names, and `+` and `_` names
//! last), so a name's place and its role cannot disagree.

use std::cmp::Ordering;

use crate::project::paths::Prefix;
use crate::project::roles::{Division, Role, roman_value};

/// Sorts `entries` into document order. Each entry's name is read beside
/// the names of all the entries, which are its siblings.
pub fn sort_in_document_order<T>(entries: &mut [T], name_of: impl Fn(&T) -> &str) {
    let names: Vec<String> = entries
        .iter()
        .map(|entry| name_of(entry).to_owned())
        .collect();
    let siblings: Vec<&str> = names.iter().map(String::as_str).collect();

    entries.sort_by(|a, b| document_order(name_of(a), name_of(b), &siblings));
}

/// Sorts `entries` into the file tree's order: directories before files,
/// names opening with a symbol (`+figures`, `_archive`) before names opening
/// with a letter or a digit, and then document order.
pub fn sort_in_tree_order<T>(
    entries: &mut [T],
    name_of: impl Fn(&T) -> &str,
    is_directory: impl Fn(&T) -> bool,
) {
    let names: Vec<String> = entries
        .iter()
        .map(|entry| name_of(entry).to_owned())
        .collect();
    let siblings: Vec<&str> = names.iter().map(String::as_str).collect();
    // Each entry's place is worked out once, not at every comparison, so a
    // folder of twenty thousand files sorts in a moment.
    let keys: Vec<_> = entries
        .iter()
        .map(|entry| {
            let name = name_of(entry);
            (
                !is_directory(entry),
                !opens_with_symbol(name),
                document_rank(name, &siblings),
                Natural::of(name),
            )
        })
        .collect();
    let mut order: Vec<usize> = (0..entries.len()).collect();
    order.sort_by(|&a, &b| {
        let (key_a, key_b) = (&keys[a], &keys[b]);
        (key_a.0, key_a.1, key_a.2)
            .cmp(&(key_b.0, key_b.1, key_b.2))
            .then_with(|| key_a.3.cmp(&key_b.3))
    });
    // The entries are moved into the order found: the entry for each place
    // is followed to wherever earlier swaps have put it.
    for k in 0..order.len() {
        let mut from = order[k];
        while from < k {
            from = order[from];
        }
        entries.swap(k, from);
    }
}

/// How two sibling names compare in document order.
#[must_use]
pub fn document_order(a: &str, b: &str, siblings: &[&str]) -> Ordering {
    let order = document_rank(a, siblings)
        .cmp(&document_rank(b, siblings))
        .then_with(|| natural_order(a, b));

    order
}

/// A name's group in document order and its number within the group.
fn document_rank(name: &str, siblings: &[&str]) -> (u8, u32) {
    let division = Division::of(name, siblings);
    let group = match Prefix::of(name) {
        Prefix::Auxiliary => 5,
        Prefix::Scratch => 6,
        Prefix::Hidden => 7,
        Prefix::Plain => match division.role {
            Role::FrontMatter => 0,
            Role::Part => 1,
            Role::Chapter => 2,
            Role::Appendix => 3,
            Role::Plain => 4,
        },
    };

    (group, division.number)
}

fn opens_with_symbol(name: &str) -> bool {
    name.chars()
        .next()
        .is_some_and(|first| !first.is_alphanumeric())
}

/// How two names compare read naturally: a chain of Roman numerals opening
/// both is compared by value (`X.IV` before `X.V`), runs of digits are
/// compared as numbers (7 before 10), and letters without regard to case.
#[must_use]
pub fn natural_order(a: &str, b: &str) -> Ordering {
    Natural::of(a).cmp(&Natural::of(b))
}

/// A name as natural order compares it, read once.
struct Natural<'a> {
    chain: Option<Vec<u32>>,
    chunks: Vec<Chunk>,
    name: &'a str,
}

impl<'a> Natural<'a> {
    fn of(name: &'a str) -> Self {
        Self {
            chain: roman_chain(name),
            chunks: chunks(name),
            name,
        }
    }

    /// How it compares with `other` read naturally; Roman chains count only
    /// when both names open with one.
    fn cmp(&self, other: &Self) -> Ordering {
        let chains = self.chain.as_ref().zip(other.chain.as_ref());
        let order = chains
            .map_or(Ordering::Equal, |(chain_a, chain_b)| chain_a.cmp(chain_b))
            .then_with(|| self.chunks.cmp(&other.chunks))
            .then_with(|| self.name.cmp(other.name));

        order
    }
}

/// The values of a chain of uppercase Roman numerals opening a name, such as
/// `X.II` in "X.II Extended Gauge Geometry", counted only when a period marks
/// it as a numeral, so that a word like `MIX` is left alone.
fn roman_chain(name: &str) -> Option<Vec<u32>> {
    let length = name
        .find(|character: char| !matches!(character, 'I' | 'V' | 'X' | 'L' | 'C' | 'D' | 'M' | '.'))
        .unwrap_or(name.len());
    let candidate = name[..length].trim_end_matches('.');
    let follows = name[candidate.len()..].chars().next();
    let is_marked = candidate.contains('.') || follows == Some('.');
    let is_complete =
        matches!(follows, None | Some('.')) || follows.is_some_and(char::is_whitespace);
    let values: Option<Vec<u32>> = candidate.split('.').map(roman_value).collect();

    values.filter(|_| !candidate.is_empty() && is_marked && is_complete)
}

/// A piece of a name, for natural comparison: digits read as a number sort
/// before text.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Chunk {
    Number(u128),
    Text(String),
}

fn chunks(name: &str) -> Vec<Chunk> {
    let mut pieces: Vec<Chunk> = Vec::new();
    let mut current = String::new();

    for character in name.chars() {
        let continues = current
            .chars()
            .next()
            .is_none_or(|first| first.is_ascii_digit() == character.is_ascii_digit());

        if !continues {
            pieces.push(chunk(&current));
            current.clear();
        }
        current.push(character);
    }
    if !current.is_empty() {
        pieces.push(chunk(&current));
    }

    pieces
}

fn chunk(text: &str) -> Chunk {
    let piece = match text.parse::<u128>() {
        Ok(number) if text.starts_with(|character: char| character.is_ascii_digit()) => {
            Chunk::Number(number)
        }
        _ => Chunk::Text(text.to_lowercase()),
    };

    piece
}

#[cfg(test)]
mod tests {
    use super::*;

    fn in_document_order(names: &[&str]) -> Vec<String> {
        let mut entries: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
        sort_in_document_order(&mut entries, String::as_str);

        entries
    }

    #[test]
    fn numbers_are_read_as_numbers_not_digit_by_digit() {
        let names = [
            "10. Ten.md",
            "2. Two.md",
            "7. Seven.md",
            "Note 10.md",
            "Note 9.md",
        ];

        assert_eq!(
            in_document_order(&names),
            [
                "2. Two.md",
                "7. Seven.md",
                "10. Ten.md",
                "Note 9.md",
                "Note 10.md"
            ]
        );
    }

    #[test]
    fn parts_are_read_by_value() {
        let names = ["IX. Nine", "IV. Four", "V. Five", "X. Ten", "II. Two"];

        assert_eq!(
            in_document_order(&names),
            ["II. Two", "IV. Four", "V. Five", "IX. Nine", "X. Ten"]
        );
    }

    #[test]
    fn chains_of_roman_numerals_are_read_by_value() {
        let names = ["X.IX Nine", "X.II Two", "X.V Five", "X.IV Four", "X.X Ten"];

        assert_eq!(
            in_document_order(&names),
            ["X.II Two", "X.IV Four", "X.V Five", "X.IX Nine", "X.X Ten"]
        );
    }

    #[test]
    fn appendices_follow_the_numbered_body() {
        let names = [
            "a. The Path Integral.md",
            "2. Two.md",
            "1. One.md",
            "3. Three.md",
        ];

        assert_eq!(
            in_document_order(&names),
            [
                "1. One.md",
                "2. Two.md",
                "3. Three.md",
                "a. The Path Integral.md"
            ]
        );
    }

    #[test]
    fn front_matter_then_body_then_appendices() {
        let names = [
            "b. B.md",
            "1. One.md",
            "ii. Intro.md",
            "a. A.md",
            "i. Preface.md",
            "2. Two.md",
        ];

        assert_eq!(
            in_document_order(&names),
            [
                "i. Preface.md",
                "ii. Intro.md",
                "1. One.md",
                "2. Two.md",
                "a. A.md",
                "b. B.md"
            ]
        );
    }

    #[test]
    fn appendices_order_by_letter_not_by_roman_value() {
        let names = ["e. E.md", "a. A.md", "d. D.md", "b. B.md", "c. C.md"];

        assert_eq!(
            in_document_order(&names),
            ["a. A.md", "b. B.md", "c. C.md", "d. D.md", "e. E.md"]
        );
    }

    #[test]
    fn zero_follows_the_front_matter_and_leads_the_chapters() {
        assert_eq!(
            in_document_order(&[
                "1. One",
                "a. Notes",
                "0. Abstract",
                "ii. Thanks",
                "i. Preface"
            ]),
            [
                "i. Preface",
                "ii. Thanks",
                "0. Abstract",
                "1. One",
                "a. Notes"
            ]
        );
    }

    #[test]
    fn an_uppercase_appendix_follows_the_chapters() {
        assert_eq!(
            in_document_order(&["A. Reference", "1. Intro"]),
            ["1. Intro", "A. Reference"]
        );
    }

    #[test]
    fn a_roman_letter_without_a_part_beside_it_orders_as_an_appendix() {
        let names = ["C. Readings", "1. Intro", "A. Papers", "B. Articles"];

        assert_eq!(
            in_document_order(&names),
            ["1. Intro", "A. Papers", "B. Articles", "C. Readings"]
        );
    }

    #[test]
    fn auxiliary_and_scratch_names_come_last() {
        let names = ["_archive", "+figures", "Notes.md", "1. One.md"];

        assert_eq!(
            in_document_order(&names),
            ["1. One.md", "Notes.md", "+figures", "_archive"]
        );
    }

    #[test]
    fn the_tree_lists_directories_first_and_symbols_before_letters() {
        let directories = ["a. Appendix", "+figures", "1. One", "_archive"];
        let mut entries = vec![
            "2. Two.md",
            "+plan.md",
            "a. Appendix",
            "+figures",
            "1. One",
            "_archive",
            "b. Notes.md",
        ];
        sort_in_tree_order(&mut entries, |name| name, |name| directories.contains(name));

        assert_eq!(
            entries,
            [
                "+figures",
                "_archive",
                "1. One",
                "a. Appendix",
                "+plan.md",
                "2. Two.md",
                "b. Notes.md"
            ]
        );
    }

    #[test]
    fn a_word_of_roman_letters_is_not_a_numeral() {
        assert!(roman_chain("MIX Notes").is_none());
        assert_eq!(roman_chain("X.IV Four"), Some(vec![10, 4]));
        assert_eq!(roman_chain("IV. Four"), Some(vec![4]));
    }
}
