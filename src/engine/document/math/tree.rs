//! The math tree: what a formula is, apart from how it was written. A
//! reader of some syntax builds it, `tex` for LaTeX, and `layout` sets it.

use crate::document::layout::units::Length;
use crate::document::math::symbols::Class;

/// Which style a fraction or a style command sets its contents in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StyleChoice {
    /// `\displaystyle`, `\dfrac`.
    Display,
    /// `\textstyle`, `\tfrac`.
    Text,
    /// `\scriptstyle`.
    Script,
}

/// The kind of an environment of rows and columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableKind {
    /// `aligned`, `align*`, `alignat*`, `split`: columns alternately right
    /// and left aligned, pairs set apart.
    Aligned,
    /// `gathered`, `gather*`, `equation*`: one centered column.
    Gathered,
    /// `cases`: two left-aligned columns, a brace on the left.
    Cases,
    /// `matrix` and its delimited forms: centered columns.
    Matrix,
}

/// A node of a math tree.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    /// One character, already in its alphabet, and its class.
    Atom(char, Class),
    /// A script letter in its round-hand form, as `\mathscr` sets it.
    RoundHand(char),
    /// A character a bold alphabet has no bold form for, and its class: set
    /// heavier by drawing along its outline, as TeX's `\pmb` does where a
    /// font has no bold.
    Heavy(char, Class),
    /// Upright text in the text font: `\text{…}`.
    Text(String),
    /// An operator name set upright, and whether it takes limits in display style.
    Operator(String, bool),
    /// A braced group, which sets as one ordinary atom.
    Group(Vec<Node>),
    /// A base with scripts. `limits` is `Some` when `\limits` or `\nolimits` says.
    Scripts {
        /// The base.
        base: Box<Node>,
        /// The subscript.
        sub: Option<Box<Node>>,
        /// The superscript.
        sup: Option<Box<Node>>,
        /// How many primes follow the base, as in `f''`.
        primes: usize,
        /// Whether limits go above and below, when written.
        limits: Option<bool>,
    },
    /// A fraction or a binomial.
    Fraction {
        /// The numerator.
        numerator: Box<Node>,
        /// The denominator.
        denominator: Box<Node>,
        /// The style its parts are set in, when the command fixes it.
        style: Option<StyleChoice>,
        /// Whether a rule separates them.
        has_rule: bool,
        /// Delimiters around it, as a binomial has.
        delimiters: Option<(char, char)>,
    },
    /// A radical, with its index.
    Radical {
        /// The index, as the 3 of a cube root.
        index: Option<Box<Node>>,
        /// What is under the sign.
        radicand: Box<Node>,
    },
    /// Delimiters grown to their contents: `\left( … \middle| … \right)`.
    /// A `None` delimiter is written `.` and shows nothing.
    Delimited {
        /// The left delimiter.
        left: Option<char>,
        /// The contents, separated by the middle delimiters.
        parts: Vec<Vec<Node>>,
        /// The middle delimiters, one between each two parts.
        middles: Vec<char>,
        /// The right delimiter.
        right: Option<char>,
    },
    /// A delimiter at a fixed size: `\big(` is size 1, `\Bigg)` size 4.
    Sized(char, u8, Class),
    /// An accent over a base.
    Accent {
        /// The combining accent.
        accent: char,
        /// Whether it stretches to the base.
        is_wide: bool,
        /// The base.
        base: Box<Node>,
    },
    /// Something set over or under a base: `\overset`, `\underbrace`.
    Stack {
        /// The base.
        base: Box<Node>,
        /// What goes above.
        over: Option<Box<Node>>,
        /// What goes below.
        under: Option<Box<Node>>,
        /// A brace stretched between, `⏞` or `⏟`, when there is one.
        brace: Option<char>,
    },
    /// Space, in ems of the current size.
    Space(f32),
    /// A change of style for the nodes after it in its list.
    Style(StyleChoice),
    /// An environment of rows and columns.
    Table {
        /// What kind.
        kind: TableKind,
        /// Rows of cells.
        rows: Vec<Vec<Vec<Node>>>,
        /// Extra space after each row, in points or ems as written.
        gaps: Vec<Option<Length>>,
        /// Delimiters around it, as `pmatrix` has.
        delimiters: (Option<char>, Option<char>),
    },
    /// Something that takes space without showing: `\phantom`.
    Phantom(Box<Node>),
    /// Something the parser could not read, shown as written.
    Error(String),
}
