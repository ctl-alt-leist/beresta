//! The document: from source text to the drawn page.
//!
//! The pipeline runs `format` (source text to a lossless syntax tree with
//! spans), `model` (typed blocks and inlines, numbering, references,
//! citations), `tex` (LaTeX math read into a math tree), `math` (math
//! layout), `layout` (lines, figures, tables, pages), and `render` (the
//! screen and PDF). See `docs/2. Developer Guide/5. Document Model.md`.

pub mod format;
pub mod layout;
pub mod math;
pub mod model;
pub mod render;
pub mod tex;
