//! Math layout from OpenType math fonts, following TeX's rules, apart
//! from any syntax.
//!
//! `tree` is what a formula is, `symbols` gives the characters their
//! classes and alphabets, and `layout` sets the tree as boxes from the
//! font's MATH table. The LaTeX reader that builds trees is `tex`.

pub mod layout;
pub(crate) mod symbols;
pub(crate) mod tree;
