//! The engine for Python, as the `beresta._native` extension module.

use pyo3::prelude::*;

/// The `beresta._native` module.
#[pymodule]
mod _native {
    #[pymodule_export]
    const VERSION: &str = beresta::VERSION;
}
