//! `image-lookup-cases.json`: where the image a figure names is found.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use beresta::project::images::image_candidates;
use serde::Deserialize;

use crate::read_cases;

#[derive(Deserialize)]
struct Case {
    name: String,
    note_dir: String,
    root: String,
    files: Vec<String>,
    name_given: String,
    expected: Option<String>,
}

#[test]
fn every_image_is_found_where_the_cases_say() {
    let cases: Vec<Case> = read_cases("image-lookup-cases.json");

    for case in cases {
        let files: HashSet<PathBuf> = case.files.iter().map(PathBuf::from).collect();
        let found = image_candidates(
            &case.name_given,
            Path::new(&case.note_dir),
            Path::new(&case.root),
        )
        .into_iter()
        .find(|candidate| files.contains(candidate));

        assert_eq!(found, case.expected.map(PathBuf::from), "{}", case.name);
    }
}
