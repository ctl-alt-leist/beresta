//! The document: from source text to the drawn page.
//!
//! The pipeline runs `format` (source text to a lossless syntax tree with
//! spans), `model` (typed blocks and inlines, numbering, references,
//! citations), `math` (TeX math layout), `layout` (lines, figures, tables,
//! pages), and `render` (the screen and PDF). See `docs/document-model.md`.

pub mod format;
pub mod layout;
pub mod math;
pub mod model;
pub mod render;
