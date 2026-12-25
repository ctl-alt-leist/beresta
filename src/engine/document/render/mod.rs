//! Rendering of laid-out pages, to the screen and to PDF, from one description.

pub mod pdf;
#[cfg(feature = "screen")]
pub mod screen;
pub(crate) mod svg;
