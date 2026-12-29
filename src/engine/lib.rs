//! The beresta engine: everything the programs and bindings share.
//!
//! One engine parses the source format, builds and numbers the document
//! model, lays it out, and draws it, both on screen and to PDF, so that the
//! editor and the printed document cannot disagree. The same engine keeps a
//! project's history and syncs it between devices.
//!
//! The architecture and the order of work are in `docs/2. Developer Guide/2. Architecture.md` and
//! `docs/2. Developer Guide/1. Plan.md`.

pub mod build;
pub mod config;
pub mod defaults;
pub mod document;
pub mod editor;
pub mod files;
pub mod history;
pub mod issues;
pub mod library;
pub mod limits;
pub mod log;
pub mod ops;
pub mod platform;
pub mod problems;
pub mod project;
pub mod theme;
pub mod timing;
pub(crate) mod toml_edits;

/// The engine's version, as the workspace declares it.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
