//! `environment-cases.json` and `row-gap-cases.json`: how a display's TeX is
//! rewritten before it is set.

use beresta::document::tex::passes::{apply_row_gap, star_environments};
use serde::Deserialize;

use crate::read_cases;

#[derive(Deserialize)]
struct EnvironmentCase {
    name: String,
    tex: String,
    expected: String,
}

#[derive(Deserialize)]
struct RowGapCase {
    name: String,
    gap: String,
    tex: String,
    expected: String,
}

#[test]
fn numbered_environments_are_starred() {
    let cases: Vec<EnvironmentCase> = read_cases("environment-cases.json");

    for case in cases {
        assert_eq!(star_environments(&case.tex), case.expected, "{}", case.name);
    }
}

#[test]
fn doubled_row_breaks_become_the_profile_gap() {
    let cases: Vec<RowGapCase> = read_cases("row-gap-cases.json");

    for case in cases {
        assert_eq!(
            apply_row_gap(&case.tex, &case.gap),
            case.expected,
            "{}",
            case.name
        );
    }
}
