//! Symbols: TeX's command names for characters, and the class of every
//! character, which sets the space around it.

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

/// A command that names one character.
#[must_use]
#[allow(
    clippy::too_many_lines,
    reason = "the table of commands reads best whole"
)]
pub fn command_symbol(name: &str) -> Option<(char, Class)> {
    use Class::{
        Binary as B, Close as C, Open as O, Operator as Op, Ordinary as Or, Punctuation as P,
        Relation as R,
    };

    let symbol = match name {
        // Greek, lowercase then uppercase.
        "alpha" => ('α', Or),
        "beta" => ('β', Or),
        "gamma" => ('γ', Or),
        "delta" => ('δ', Or),
        "epsilon" => ('ϵ', Or),
        "varepsilon" => ('ε', Or),
        "zeta" => ('ζ', Or),
        "eta" => ('η', Or),
        "theta" => ('θ', Or),
        "vartheta" => ('ϑ', Or),
        "iota" => ('ι', Or),
        "kappa" => ('κ', Or),
        "lambda" => ('λ', Or),
        "mu" => ('μ', Or),
        "nu" => ('ν', Or),
        "xi" => ('ξ', Or),
        "pi" => ('π', Or),
        "varpi" => ('ϖ', Or),
        "rho" => ('ρ', Or),
        "varrho" => ('ϱ', Or),
        "sigma" => ('σ', Or),
        "varsigma" => ('ς', Or),
        "tau" => ('τ', Or),
        "upsilon" => ('υ', Or),
        "phi" => ('ϕ', Or),
        "varphi" => ('φ', Or),
        "chi" => ('χ', Or),
        "psi" => ('ψ', Or),
        "omega" => ('ω', Or),
        "Gamma" => ('Γ', Or),
        "Delta" => ('Δ', Or),
        "Theta" => ('Θ', Or),
        "Lambda" => ('Λ', Or),
        "Xi" => ('Ξ', Or),
        "Pi" => ('Π', Or),
        "Sigma" => ('Σ', Or),
        "Upsilon" => ('Υ', Or),
        "Phi" => ('Φ', Or),
        "Psi" => ('Ψ', Or),
        "Omega" => ('Ω', Or),
        // Ordinary symbols.
        "partial" => ('∂', Or),
        "nabla" => ('∇', Or),
        "infty" => ('∞', Or),
        "hbar" => ('ℏ', Or),
        "ell" => ('ℓ', Or),
        "emptyset" | "varnothing" => ('∅', Or),
        "prime" => ('′', Or),
        "dagger" => ('†', Or),
        "ddagger" => ('‡', Or),
        "aleph" => ('ℵ', Or),
        "Re" => ('ℜ', Or),
        "Im" => ('ℑ', Or),
        "forall" => ('∀', Or),
        "exists" => ('∃', Or),
        "neg" => ('¬', Or),
        "angle" => ('∠', Or),
        "triangle" => ('△', Or),
        "ldots" | "dots" => ('…', Or),
        "cdots" => ('⋯', Or),
        "vdots" => ('⋮', Or),
        "ddots" => ('⋱', Or),
        "star" => ('⋆', B),
        "flat" => ('♭', Or),
        "sharp" => ('♯', Or),
        "natural" => ('♮', Or),
        "top" => ('⊤', Or),
        "bot" => ('⊥', Or),
        "Box" => ('□', Or),
        "imath" => ('ı', Or),
        "jmath" => ('ȷ', Or),
        "wp" => ('℘', Or),
        "surd" => ('√', Or),
        "checkmark" => ('✓', Or),
        "S" => ('§', Or),
        // Large operators.
        "sum" => ('∑', Op),
        "prod" => ('∏', Op),
        "coprod" => ('∐', Op),
        "int" => ('∫', Op),
        "iint" => ('∬', Op),
        "iiint" => ('∭', Op),
        "oint" => ('∮', Op),
        "oiint" => ('∯', Op),
        "bigcup" => ('⋃', Op),
        "bigcap" => ('⋂', Op),
        "bigoplus" => ('⨁', Op),
        "bigotimes" => ('⨂', Op),
        "bigwedge" => ('⋀', Op),
        "bigvee" => ('⋁', Op),
        "bigsqcup" => ('⨆', Op),
        // Binary operators.
        "pm" => ('±', B),
        "mp" => ('∓', B),
        "times" => ('×', B),
        "div" => ('÷', B),
        "cdot" => ('⋅', B),
        "circ" => ('∘', B),
        "bullet" => ('∙', B),
        "ast" => ('∗', B),
        "wedge" | "land" => ('∧', B),
        "vee" | "lor" => ('∨', B),
        "cap" => ('∩', B),
        "cup" => ('∪', B),
        "setminus" => ('∖', B),
        "oplus" => ('⊕', B),
        "ominus" => ('⊖', B),
        "otimes" => ('⊗', B),
        "oslash" => ('⊘', B),
        "odot" => ('⊙', B),
        "sqcup" => ('⊔', B),
        "sqcap" => ('⊓', B),
        "uplus" => ('⊎', B),
        "diamond" => ('⋄', B),
        "wr" => ('≀', B),
        "amalg" => ('⨿', B),
        // Relations.
        "leq" | "le" => ('≤', R),
        "geq" | "ge" => ('≥', R),
        "neq" | "ne" => ('≠', R),
        "equiv" => ('≡', R),
        "approx" => ('≈', R),
        "sim" => ('∼', R),
        "simeq" => ('≃', R),
        "cong" => ('≅', R),
        "propto" => ('∝', R),
        "ll" => ('≪', R),
        "gg" => ('≫', R),
        "in" => ('∈', R),
        "notin" => ('∉', R),
        "ni" | "owns" => ('∋', R),
        "subset" => ('⊂', R),
        "supset" => ('⊃', R),
        "subseteq" => ('⊆', R),
        "supseteq" => ('⊇', R),
        "perp" => ('⟂', R),
        "parallel" => ('∥', R),
        "mid" => ('∣', R),
        "vdash" => ('⊢', R),
        "dashv" => ('⊣', R),
        "models" => ('⊨', R),
        "asymp" => ('≍', R),
        "doteq" => ('≐', R),
        "prec" => ('≺', R),
        "succ" => ('≻', R),
        "lesssim" => ('≲', R),
        "gtrsim" => ('≳', R),
        "coloneqq" => ('≔', R),
        "triangleq" => ('≜', R),
        "to" | "rightarrow" => ('→', R),
        "leftarrow" | "gets" => ('←', R),
        "leftrightarrow" => ('↔', R),
        "Rightarrow" => ('⇒', R),
        "Leftarrow" => ('⇐', R),
        "Leftrightarrow" => ('⇔', R),
        "longrightarrow" => ('⟶', R),
        "longleftarrow" => ('⟵', R),
        "longleftrightarrow" => ('⟷', R),
        "Longrightarrow" | "implies" => ('⟹', R),
        "Longleftarrow" => ('⟸', R),
        "Longleftrightarrow" | "iff" => ('⟺', R),
        "mapsto" => ('↦', R),
        "longmapsto" => ('⟼', R),
        "hookrightarrow" => ('↪', R),
        "hookleftarrow" => ('↩', R),
        "uparrow" => ('↑', R),
        "downarrow" => ('↓', R),
        "updownarrow" => ('↕', R),
        "nearrow" => ('↗', R),
        "searrow" => ('↘', R),
        "rightleftharpoons" => ('⇌', R),
        "colon" => (':', P),
        // Delimiters.
        "langle" => ('⟨', O),
        "rangle" => ('⟩', C),
        "lbrace" | "{" => ('{', O),
        "rbrace" | "}" => ('}', C),
        "lfloor" => ('⌊', O),
        "rfloor" => ('⌋', C),
        "lceil" => ('⌈', O),
        "rceil" => ('⌉', C),
        "lvert" => ('|', O),
        "rvert" => ('|', C),
        "lVert" => ('‖', O),
        "rVert" => ('‖', C),
        "vert" => ('|', Or),
        "Vert" | "|" => ('‖', Or),
        "lbrack" => ('[', O),
        "rbrack" => (']', C),
        "backslash" => ('\\', Or),
        // Escaped characters.
        "%" => ('%', Or),
        "$" => ('$', Or),
        "&" => ('&', Or),
        "#" => ('#', Or),
        "_" => ('_', Or),
        // No character is the null character: it marks a name that is not a symbol.
        _ => ('\0', Or),
    };

    Some(symbol).filter(|(character, _)| *character != '\0')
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

/// Operator names set upright, as `\sin`; the second value says whether
/// the name takes limits above and below in display style, as `\lim`.
#[must_use]
pub fn operator_name(name: &str) -> Option<(&'static str, bool)> {
    const NAMES: [&str; 32] = [
        "sin", "cos", "tan", "cot", "sec", "csc", "sinh", "cosh", "tanh", "coth", "arcsin",
        "arccos", "arctan", "log", "ln", "exp", "det", "dim", "ker", "deg", "arg", "hom", "gcd",
        "Pr", "tr", "Tr", "rank", "sgn", "lg", "mod", "span", "diag",
    ];
    const LIMIT_NAMES: [&str; 8] = ["lim", "limsup", "liminf", "max", "min", "sup", "inf", "det"];

    let plain = NAMES
        .iter()
        .find(|candidate| **candidate == name)
        .map(|found| (*found, false));
    let limits = LIMIT_NAMES
        .iter()
        .find(|candidate| **candidate == name)
        .map(|found| {
            let shown = match *found {
                "limsup" => "lim sup",
                "liminf" => "lim inf",
                other => other,
            };
            (shown, true)
        });

    limits.or(plain)
}

/// The combining character an accent command places over its base, and
/// whether it stretches to the base's width.
#[must_use]
pub fn accent(name: &str) -> Option<(char, bool)> {
    let accent = match name {
        "hat" => ('\u{302}', false),
        "widehat" => ('\u{302}', true),
        "tilde" => ('\u{303}', false),
        "widetilde" => ('\u{303}', true),
        "bar" => ('\u{304}', false),
        "overline" => ('\u{305}', true),
        "dot" => ('\u{307}', false),
        "ddot" => ('\u{308}', false),
        "dddot" => ('\u{20db}', false),
        "check" => ('\u{30c}', false),
        "breve" => ('\u{306}', false),
        "acute" => ('\u{301}', false),
        "grave" => ('\u{300}', false),
        "vec" => ('\u{20d7}', false),
        "mathring" => ('\u{30a}', false),
        "overrightarrow" => ('\u{20d7}', true),
        _ => ('\0', false),
    };

    Some(accent).filter(|(character, _)| *character != '\0')
}

/// A math alphabet, which maps letters and digits to their styled forms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alphabet {
    /// Italic letters, upright digits and capital Greek: TeX's default.
    Default,
    /// Upright: `\mathrm`, operator names.
    Roman,
    /// `\mathbf`: bold upright.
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
        Alphabet::Bold if greek_upper => offset(0x1D6A8, 'Α'),
        Alphabet::Bold if greek_lower => offset(0x1D6C2, 'α'),
        Alphabet::BoldSymbol if latin_upper => offset(0x1D468, 'A'),
        Alphabet::BoldSymbol if latin_lower => offset(0x1D482, 'a'),
        Alphabet::BoldSymbol if greek_upper => offset(0x1D6A8, 'Α'),
        Alphabet::BoldSymbol if greek_lower => offset(0x1D736, 'α'),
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

    #[test]
    fn operator_names_and_limits() {
        assert_eq!(operator_name("cos"), Some(("cos", false)));
        assert_eq!(operator_name("lim"), Some(("lim", true)));
        assert_eq!(operator_name("frac"), None);
    }
}
