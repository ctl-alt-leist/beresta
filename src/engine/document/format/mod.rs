//! The source format: parsing, settings groups, and directives.
//!
//! The parser keeps every character, marks included, with its span, because
//! the editor hides and reveals markup in place. The format is specified in
//! `docs/source-format.md` and pinned by `tests/conformance/`.
