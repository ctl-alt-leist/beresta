//! Characters in math, apart from any syntax: the class of each, which
//! sets the space around it, which operators take limits, and the Unicode
//! math alphabets.

/// What an atom is to the spacing around it, as TeX classes atoms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// A letter, a digit, a symbol.
    Ordinary,
    /// A large operator: a sum, an integral.
    Operator,
    /// A binary operator: plus, times.
    Binary,
    /// A relation: equals, arrows.
    Relation,
    /// An opening delimiter.
    Open,
    /// A closing delimiter.
    Close,
    /// Punctuation: a comma.
    Punctuation,
    /// A delimited subformula.
    Inner,
}

/// The class of a character written directly.
#[must_use]
pub fn class_of(character: char) -> Class {
    match character {
        '+' | '-' | '−' | '*' | '∗' | '∙' | '±' | '∓' | '×' | '÷' | '⋅' | '·' | '∘' | '∧' | '∨'
        | '∩' | '∪' | '⊕' | '⊗' | '⊖' | '∖' => Class::Binary,
        '=' | '<' | '>' | '≤' | '≥' | '≠' | '≡' | '≈' | '∼' | '≃' | '≅' | '∝' | '∈' | '∉' | '∋'
        | '⊂' | '⊃' | '⊆' | '⊇' | '→' | '←' | '↔' | '⇒' | '⇐' | '⇔' | '⟶' | '⟹' | '↦' | ':'
        | '≪' | '≫' | '⟂' | '∥' => Class::Relation,
        '(' | '[' | '{' | '⟨' | '⌊' | '⌈' => Class::Open,
        ')' | ']' | '}' | '⟩' | '⌋' | '⌉' => Class::Close,
        ',' | ';' => Class::Punctuation,
        '∑' | '∏' | '∐' | '∫' | '∬' | '∭' | '∮' | '∯' | '⋃' | '⋂' | '⨁' | '⨂' => {
            Class::Operator
        }
        _ => Class::Ordinary,
    }
}

/// Whether a large operator takes its limits above and below in display
/// style; integrals take theirs beside them.
#[must_use]
pub fn takes_limits(character: char) -> bool {
    !matches!(character, '∫' | '∬' | '∭' | '∮' | '∯')
}

/// A math alphabet, which maps letters and digits to their styled forms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alphabet {
    /// Italic letters, upright digits and capital Greek: TeX's default.
    Default,
    /// Upright: `\mathrm`, operator names.
    Roman,
    /// `\mathbf`: bold upright, but lowercase Greek bold italic, as the
    /// earlier editor's math set it, so a bold ψ keeps its shape apart from
    /// a bold Ψ.
    Bold,
    /// `\boldsymbol`: bold, italic where the default is italic.
    BoldSymbol,
    /// `\mathit`.
    Italic,
    /// `\mathcal`: the script letters in their plain chancery forms, which
    /// are the ones a font like STIX Two Math gives the script code points.
    Script,
    /// `\mathscr`: the script letters in their flourished round-hand forms,
    /// which such a font keeps as a stylistic alternate.
    RoundHand,
    /// `\mathbb`.
    DoubleStruck,
    /// `\mathfrak`.
    Fraktur,
    /// `\mathsf`.
    Sans,
    /// `\mathtt`.
    Monospace,
}

/// `character` in `alphabet`, as the Unicode mathematical alphanumerics write it.
#[must_use]
pub fn styled(character: char, alphabet: Alphabet) -> char {
    let latin_upper = character.is_ascii_uppercase();
    let latin_lower = character.is_ascii_lowercase();
    let digit = character.is_ascii_digit();
    let greek_lower = ('α'..='ω').contains(&character) && character != '\u{3c2}';
    let greek_upper = ('Α'..='Ω').contains(&character);
    let offset =
        |base: u32, from: char| char::from_u32(base + (u32::from(character) - u32::from(from)));

    let found = match alphabet {
        Alphabet::Default | Alphabet::Italic if latin_upper => italic_latin(character, true),
        Alphabet::Default | Alphabet::Italic if latin_lower => italic_latin(character, false),
        Alphabet::Default
            if greek_lower || matches!(character, 'ϵ' | 'ϑ' | 'ϕ' | 'ϱ' | 'ϖ' | 'ε' | '∂') =>
        {
            italic_greek(character)
        }
        Alphabet::Italic if greek_lower || greek_upper => italic_greek(character),
        Alphabet::Bold if latin_upper => offset(0x1D400, 'A'),
        Alphabet::Bold if latin_lower => offset(0x1D41A, 'a'),
        Alphabet::Bold | Alphabet::BoldSymbol if digit => offset(0x1D7CE, '0'),
        Alphabet::BoldSymbol if latin_upper => offset(0x1D468, 'A'),
        Alphabet::BoldSymbol if latin_lower => offset(0x1D482, 'a'),
        Alphabet::Bold | Alphabet::BoldSymbol if greek_upper => offset(0x1D6A8, 'Α'),
        Alphabet::Bold | Alphabet::BoldSymbol if greek_lower => offset(0x1D736, 'α'),
        Alphabet::Script | Alphabet::RoundHand if latin_upper => script_upper(character),
        Alphabet::Script | Alphabet::RoundHand if latin_lower => offset(0x1D4B6, 'a'),
        Alphabet::DoubleStruck if latin_upper => double_struck_upper(character),
        Alphabet::DoubleStruck if latin_lower => offset(0x1D552, 'a'),
        Alphabet::DoubleStruck if digit => offset(0x1D7D8, '0'),
        Alphabet::Fraktur if latin_upper => fraktur_upper(character),
        Alphabet::Fraktur if latin_lower => offset(0x1D51E, 'a'),
        Alphabet::Sans if latin_upper => offset(0x1D5A0, 'A'),
        Alphabet::Sans if latin_lower => offset(0x1D5BA, 'a'),
        Alphabet::Sans if digit => offset(0x1D7E2, '0'),
        Alphabet::Monospace if latin_upper => offset(0x1D670, 'A'),
        Alphabet::Monospace if latin_lower => offset(0x1D68A, 'a'),
        Alphabet::Monospace if digit => offset(0x1D7F6, '0'),
        _ => None,
    };

    found.unwrap_or(character)
}

/// The letter a math letter is drawn from in a text font, and whether it
/// is the italic one: an italic Latin or Greek letter of the default
/// alphabet, or an upright Greek capital, as math sets them. None for
/// anything else, which the math font draws.
#[must_use]
pub fn plain_letter(character: char) -> Option<(char, bool)> {
    let is_upright_capital = ('Α'..='Ω').contains(&character) && character != '\u{3a2}';
    let italic = ('A'..='Z')
        .chain('a'..='z')
        .chain('α'..='ω')
        .chain(['ϵ', 'ϑ', 'ϕ', 'ϱ', 'ϖ'])
        .find(|plain| styled(*plain, Alphabet::Default) == character && *plain != character);
    let found = if is_upright_capital {
        Some((character, false))
    } else {
        italic.map(|plain| (plain, true))
    };

    found
}

fn italic_latin(character: char, is_upper: bool) -> Option<char> {
    let found = if is_upper {
        char::from_u32(0x1D434 + u32::from(character) - u32::from('A'))
    } else if character == 'h' {
        Some('ℎ')
    } else {
        char::from_u32(0x1D44E + u32::from(character) - u32::from('a'))
    };

    found
}

fn italic_greek(character: char) -> Option<char> {
    let found = match character {
        'Α'..='Ω' => char::from_u32(0x1D6E2 + u32::from(character) - u32::from('Α')),
        'α'..='ω' => char::from_u32(0x1D6FC + u32::from(character) - u32::from('α')),
        '∂' => Some('𝜕'),
        'ϵ' => Some('𝜖'),
        'ϑ' => Some('𝜗'),
        'ϕ' => Some('𝜙'),
        'ϱ' => Some('𝜚'),
        'ϖ' => Some('𝜛'),
        _ => None,
    };

    found
}

fn script_upper(character: char) -> Option<char> {
    let found = match character {
        'B' => Some('ℬ'),
        'E' => Some('ℰ'),
        'F' => Some('ℱ'),
        'H' => Some('ℋ'),
        'I' => Some('ℐ'),
        'L' => Some('ℒ'),
        'M' => Some('ℳ'),
        'R' => Some('ℛ'),
        _ => char::from_u32(0x1D49C + u32::from(character) - u32::from('A')),
    };

    found
}

fn double_struck_upper(character: char) -> Option<char> {
    let found = match character {
        'C' => Some('ℂ'),
        'H' => Some('ℍ'),
        'N' => Some('ℕ'),
        'P' => Some('ℙ'),
        'Q' => Some('ℚ'),
        'R' => Some('ℝ'),
        'Z' => Some('ℤ'),
        _ => char::from_u32(0x1D538 + u32::from(character) - u32::from('A')),
    };

    found
}

fn fraktur_upper(character: char) -> Option<char> {
    let found = match character {
        'C' => Some('ℭ'),
        'H' => Some('ℌ'),
        'I' => Some('ℑ'),
        'R' => Some('ℜ'),
        'Z' => Some('ℨ'),
        _ => char::from_u32(0x1D504 + u32::from(character) - u32::from('A')),
    };

    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bold_lowercase_greek_is_italic_and_bold_capitals_upright() {
        assert_eq!(styled('ψ', Alphabet::Bold), '𝝍');
        assert_eq!(styled('Ψ', Alphabet::Bold), '𝚿');
        assert_eq!(styled('ψ', Alphabet::BoldSymbol), '𝝍');
    }

    #[test]
    fn a_math_letter_goes_back_to_the_letter_a_text_font_draws() {
        assert_eq!(plain_letter('𝜓'), Some(('ψ', true)));
        assert_eq!(plain_letter('ℎ'), Some(('h', true)));
        assert_eq!(plain_letter('𝑥'), Some(('x', true)));
        assert_eq!(plain_letter('𝜑'), Some(('φ', true)));
        assert_eq!(plain_letter('Ψ'), Some(('Ψ', false)));
        assert_eq!(plain_letter('ℋ'), None);
        assert_eq!(plain_letter('+'), None);
        assert_eq!(plain_letter('x'), None);
    }

    #[test]
    fn letters_take_their_alphabets() {
        assert_eq!(styled('x', Alphabet::Default), '𝑥');
        assert_eq!(styled('h', Alphabet::Default), 'ℎ');
        assert_eq!(styled('2', Alphabet::Default), '2');
        assert_eq!(styled('Φ', Alphabet::Default), 'Φ');
        assert_eq!(styled('γ', Alphabet::Default), '𝛾');
        assert_eq!(styled('v', Alphabet::Bold), '𝐯');
        assert_eq!(styled('ψ', Alphabet::BoldSymbol), '𝝍');
        assert_eq!(styled('C', Alphabet::Script), '𝒞');
        assert_eq!(styled('R', Alphabet::DoubleStruck), 'ℝ');
        assert_eq!(styled('g', Alphabet::Fraktur), '𝔤');
    }
}
