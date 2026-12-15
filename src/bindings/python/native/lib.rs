//! The engine for Python, as the `pinax._native` extension module.

use pyo3::prelude::*;

/// The `pinax._native` module.
#[pymodule]
mod _native {
    #[pymodule_export]
    const VERSION: &str = pinax::VERSION;
}
