//! The LaTeX reader: LaTeX math, as notes write it between dollar signs,
//! read into the math tree that `math` sets. It is kept for the notes
//! already written; another syntax would be another reader of the same tree.
//!
//! `passes` rewrites a display's LaTeX before it is read, `commands` names
//! what LaTeX's commands mean, and `parse` builds the tree.

pub(crate) mod commands;
pub mod parse;
pub mod passes;
