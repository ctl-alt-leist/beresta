//! LaTeX's command names: the characters they name, the operator names
//! set upright, and the accents.

use crate::document::math::symbols::Class;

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
        "Box" | "square" => ('□', Or),
        "blacksquare" => ('■', Or),
        "Diamond" | "lozenge" => ('◊', Or),
        "blacklozenge" => ('⧫', Or),
        "blacktriangle" => ('▴', Or),
        "triangledown" => ('▽', Or),
        "blacktriangledown" => ('▾', Or),
        "bigcirc" => ('◯', B),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn operator_names_and_limits() {
        assert_eq!(operator_name("cos"), Some(("cos", false)));
        assert_eq!(operator_name("lim"), Some(("lim", true)));
        assert_eq!(operator_name("frac"), None);
    }

    #[test]
    fn the_shapes_are_known() {
        assert_eq!(command_symbol("square").map(|found| found.0), Some('□'));
        assert_eq!(
            command_symbol("blacksquare").map(|found| found.0),
            Some('■')
        );
    }
}
