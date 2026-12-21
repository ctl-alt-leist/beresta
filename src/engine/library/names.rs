//! File names made from a work: a pattern such as `{year}_{authors}_{title}`
//! filled with the work's year, the surnames of its authors, and its title,
//! each folded to lowercase ASCII words joined by hyphens.

use crate::library::Work;

/// The pattern a library names its files by when its settings name none:
/// `1993_page_information-in-black-hole-radiation.pdf`.
pub const DEFAULT_PATTERN: &str = "{year}_{authors}_{title}";

/// The patterns offered by name, each with what it makes of one work.
pub const PATTERNS: [(&str, &str); 4] = [
    ("year, authors, title", DEFAULT_PATTERN),
    ("authors, year, title", "{authors}_{year}_{title}"),
    ("handle", "{handle}"),
    ("handle and title", "{handle}_{title}"),
];

/// The most of a title a name keeps, in characters, cut where a word ends:
/// a name stays short enough to read in a list of files.
pub const TITLE_LIMIT: usize = 90;

/// Words joined to the surname they stand before: `'t Hooft` is `thooft`,
/// `Van Raamsdonk` is `vanraamsdonk`.
const PARTICLES: [&str; 13] = [
    "van", "von", "de", "der", "den", "di", "da", "du", "le", "la", "'t", "dos", "del",
];

/// Words after a surname that are not part of it.
const SUFFIXES: [&str; 5] = ["jr", "jr.", "sr", "sr.", "iii"];

/// The Greek letters by name, as a physicist writes them out: `ΛCDM` is
/// `lambda-cdm`, not the bare `l` a plain folding gives.
const GREEK: [(char, &str); 24] = [
    ('α', "alpha"),
    ('β', "beta"),
    ('γ', "gamma"),
    ('δ', "delta"),
    ('ε', "epsilon"),
    ('ζ', "zeta"),
    ('η', "eta"),
    ('θ', "theta"),
    ('ι', "iota"),
    ('κ', "kappa"),
    ('λ', "lambda"),
    ('μ', "mu"),
    ('ν', "nu"),
    ('ξ', "xi"),
    ('ο', "omicron"),
    ('π', "pi"),
    ('ρ', "rho"),
    ('σ', "sigma"),
    ('τ', "tau"),
    ('υ', "upsilon"),
    ('φ', "phi"),
    ('χ', "chi"),
    ('ψ', "psi"),
    ('ω', "omega"),
];

/// `text` with each Greek letter spelled out as a word of its own.
fn spelled(text: &str) -> String {
    let mut spelled = String::new();
    for character in text.chars() {
        let lower = character.to_lowercase().next().unwrap_or(character);
        match GREEK.iter().find(|(letter, _)| *letter == lower) {
            Some((_, name)) => {
                spelled.push(' ');
                spelled.push_str(name);
                spelled.push(' ');
            }
            None => spelled.push(character),
        }
    }

    spelled
}

/// `text` as lowercase ASCII words joined by hyphens: Greek letters spelled
/// out, accents and other scripts folded to ASCII, apostrophes dropped so
/// that `Wilson's` is `wilsons`, and every other run of punctuation or space
/// one hyphen, so that `SU(3)` is `su-3`.
#[must_use]
pub fn slug(text: &str) -> String {
    let folded = deunicode::deunicode(&spelled(text)).to_lowercase();
    let mut slug = String::new();
    let mut is_parted = false;
    for character in folded.chars() {
        if character.is_ascii_alphanumeric() {
            if is_parted && !slug.is_empty() {
                slug.push('-');
            }
            slug.push(character);
            is_parted = false;
        } else if !matches!(character, '\'' | '’') {
            is_parted = true;
        }
    }

    slug
}

/// `slug` cut to at most `limit` characters where a word ends; a first word
/// longer than the limit is cut inside it.
#[must_use]
pub fn shortened(slug: &str, limit: usize) -> String {
    let shortened = if slug.len() <= limit {
        slug.to_owned()
    } else {
        let cut = &slug[..=limit];
        match cut.rfind('-') {
            Some(end) if end > 0 => cut[..end].to_owned(),
            _ => slug[..limit].to_owned(),
        }
    };

    shortened
}

/// The surname of one author, as a name has it: the last word, with the
/// particles before it and without a suffix after it.
fn surname(name: &str) -> String {
    let words: Vec<&str> = name
        .split_whitespace()
        .filter(|word| !SUFFIXES.contains(&word.to_lowercase().as_str()))
        .collect();
    let mut start = words.len().saturating_sub(1);
    while start > 0 && PARTICLES.contains(&words[start - 1].to_lowercase().as_str()) {
        start -= 1;
    }
    let joined = words[start..].concat();
    let folded = deunicode::deunicode(&joined).to_lowercase();

    folded
        .chars()
        .filter(|character| character.is_ascii_alphanumeric() || *character == '-')
        .collect()
}

/// The authors as a name gives them: the surname of one, both of two, all
/// three of three, the first and `et-al` of more, and a collaboration by
/// its name: `page`, `ryu-takayanagi`, `almheiri-et-al`, `atlas`.
#[must_use]
pub fn authors_token(authors: &str) -> String {
    let lowered = authors.to_lowercase();
    let token = if lowered.contains("collaboration") {
        slug(authors.split_whitespace().next().unwrap_or_default())
    } else {
        let is_abridged = lowered.contains("et al");
        let names: Vec<&str> = authors
            .split(',')
            .flat_map(|part| part.split(" and "))
            .map(str::trim)
            .filter(|name| !name.is_empty() && !name.to_lowercase().starts_with("et al"))
            .collect();
        if is_abridged || names.len() > 3 {
            let first = names.first().map_or_else(String::new, |name| surname(name));
            format!("{first}-et-al")
        } else {
            names
                .iter()
                .map(|name| surname(name))
                .collect::<Vec<_>>()
                .join("-")
        }
    };

    token
}

/// The authors of `work` as its handle gives them, the part before its
/// year, which is how the catalog keeps them (`epr-1935` is `epr`,
/// `shokrianzini-brown-freedman-2023` keeps a surname of two words); made
/// from the authors when the handle holds no year.
#[must_use]
pub fn authors_part(work: &Work) -> String {
    let from_handle = work.year.as_ref().and_then(|year| {
        let marker = format!("-{year}");
        let at = work.handle.find(&marker)?;
        let after = &work.handle[at + marker.len()..];
        let is_whole = after.is_empty() || after.starts_with('-');
        (at > 0 && is_whole).then(|| work.handle[..at].to_owned())
    });

    from_handle.unwrap_or_else(|| authors_token(&work.authors))
}

/// The name `pattern` gives `work`, without its extension: each `{field}`
/// filled, `{year}`, `{authors}`, `{title}`, `{handle}`, and `{kind}`, and
/// any other text kept as written. None when the pattern names a field the
/// work lacks or the name comes out empty.
#[must_use]
pub fn name_for(work: &Work, pattern: &str) -> Option<String> {
    let mut name = String::new();
    let mut rest = pattern;
    let mut is_whole = true;
    while let Some(open) = rest.find('{') {
        name.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let close = after.find('}');
        let field = close.map_or(after, |close| &after[..close]);
        let value = match field {
            "year" => work.year.clone(),
            "authors" => Some(authors_part(work)),
            "title" => Some(shortened(&slug(&work.title), TITLE_LIMIT)),
            "handle" => Some(work.handle.clone()),
            "kind" => work.kind.clone(),
            _ => None,
        };
        match value.filter(|value| !value.is_empty()) {
            Some(value) => name.push_str(&value),
            None => is_whole = false,
        }
        rest = close.map_or("", |close| &after[close + 1..]);
    }
    name.push_str(rest);
    let is_fit = !name.is_empty() && !name.contains(['/', '\\', ':', '\0']);

    (is_whole && is_fit).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn work(handle: &str, year: &str, authors: &str, title: &str) -> Work {
        Work {
            handle: handle.to_owned(),
            year: Some(year.to_owned()),
            authors: authors.to_owned(),
            title: title.to_owned(),
            kind: Some("article".to_owned()),
            ..Work::default()
        }
    }

    #[test]
    fn a_title_folds_to_hyphened_ascii_dropping_apostrophes_and_brackets() {
        assert_eq!(
            slug("Hamiltonian Formulation of Wilson's Lattice Gauge Theories"),
            "hamiltonian-formulation-of-wilsons-lattice-gauge-theories"
        );
        assert_eq!(
            slug("Über die Entropieverminderung"),
            "uber-die-entropieverminderung"
        );
        assert_eq!(
            slug("Pyrochlore Photons: The U(1) Spin Liquid"),
            "pyrochlore-photons-the-u-1-spin-liquid"
        );
        assert_eq!(slug("Stress Testing ΛCDM"), "stress-testing-lambda-cdm");
        assert_eq!(slug("The ψ-Epistemic View"), "the-psi-epistemic-view");
        assert_eq!(slug("  --A, b.  "), "a-b");
    }

    #[test]
    fn a_long_title_is_cut_where_a_word_ends() {
        assert_eq!(shortened("one-two-three", 9), "one-two");
        assert_eq!(shortened("one-two-three", 13), "one-two-three");
        assert_eq!(shortened("one-two-three", 7), "one-two");
        assert_eq!(shortened("abcdefghij", 4), "abcd");
    }

    #[test]
    fn authors_are_named_by_surname_one_two_three_or_the_first_and_et_al() {
        assert_eq!(authors_token("Don N. Page"), "page");
        assert_eq!(
            authors_token("Shinsei Ryu, Tadashi Takayanagi"),
            "ryu-takayanagi"
        );
        assert_eq!(
            authors_token("Ian Affleck and J. Brad Marston"),
            "affleck-marston"
        );
        assert_eq!(authors_token("A, B, C"), "a-b-c");
        assert_eq!(
            authors_token("Ahmed Almheiri, Netta Engelhardt, Donald Marolf, Henry Maxfield"),
            "almheiri-et-al"
        );
        assert_eq!(
            authors_token("Steven L. Finkelstein, et al."),
            "finkelstein-et-al"
        );
        assert_eq!(authors_token("Gerard 't Hooft"), "thooft");
        assert_eq!(authors_token("Mark Van Raamsdonk"), "vanraamsdonk");
        assert_eq!(authors_token("Robert C. Kennicutt Jr."), "kennicutt");
        assert_eq!(authors_token("Erwin Schrödinger"), "schrodinger");
        assert_eq!(authors_token("ATLAS Collaboration"), "atlas");
    }

    #[test]
    fn a_pattern_is_filled_from_the_work() {
        let page = work(
            "page-1993-information",
            "1993",
            "Don N. Page",
            "Information in Black Hole Radiation",
        );
        assert_eq!(
            name_for(&page, DEFAULT_PATTERN).as_deref(),
            Some("1993_page_information-in-black-hole-radiation")
        );
        assert_eq!(
            name_for(&page, "{authors} {year} - {kind}").as_deref(),
            Some("page 1993 - article")
        );
        assert_eq!(
            name_for(&page, "{handle}").as_deref(),
            Some("page-1993-information")
        );
    }

    #[test]
    fn the_authors_part_is_the_handles_before_its_year() {
        let epr = work(
            "epr-1935",
            "1935",
            "Albert Einstein, Boris Podolsky, Nathan Rosen",
            "Can",
        );
        assert_eq!(authors_part(&epr), "epr");
        let suffixed = work("einstein-1905-light", "1905", "Albert Einstein", "Light");
        assert_eq!(authors_part(&suffixed), "einstein");
        let yearless = work("hestenes-ncm", "1986", "David Hestenes", "New Foundations");
        assert_eq!(authors_part(&yearless), "hestenes");
        let inside = work("a-19050-b", "1905", "Bo Ek", "T");
        assert_eq!(authors_part(&inside), "ek", "a year must stand whole");
        let bare = work("1905", "1905", "Bo Ek", "T");
        assert_eq!(authors_part(&bare), "ek", "nothing before the year");
    }

    #[test]
    fn a_pattern_the_work_cannot_fill_gives_no_name() {
        let mut page = work("page-1993", "1993", "Don N. Page", "Information");
        assert_eq!(name_for(&page, "{year}_{colour}"), None, "an unknown field");
        assert_eq!(
            name_for(&page, "{year}/{title}"),
            None,
            "a folder in the name"
        );
        assert_eq!(name_for(&page, ""), None, "nothing");
        page.year = None;
        assert_eq!(name_for(&page, DEFAULT_PATTERN), None, "no year");
        assert_eq!(name_for(&page, "{handle}").as_deref(), Some("page-1993"));
    }
}
