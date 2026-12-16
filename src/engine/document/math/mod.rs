//! TeX math layout from OpenType math fonts, following TeX's rules.
//!
//! `parse` reads TeX into a tree, `symbols` names the characters and their
//! classes, `layout` sets the tree as boxes from the font's MATH table, and
//! `passes` rewrites a display's TeX before it is read.

pub mod layout;
pub mod parse;
pub mod passes;
pub mod symbols;
