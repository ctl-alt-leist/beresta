//! The source format's shared cases, run against the engine. Each JSON file
//! here pins one rule of `docs/2. Developer Guide/4. Source Format.md`.

mod format;
mod image_lookup;
mod math_passes;

use std::path::PathBuf;

/// The path of a case file in this directory.
fn case_file(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/conformance")
        .join(name)
}

/// The cases in `name`, parsed.
fn read_cases<T: serde::de::DeserializeOwned>(name: &str) -> Vec<T> {
    let text = std::fs::read_to_string(case_file(name)).expect("the case file is readable");

    serde_json::from_str(&text).expect("the case file holds cases of the expected shape")
}
