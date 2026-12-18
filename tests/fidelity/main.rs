//! pinax's layout of the sample, held to the earlier compiler's PDF of it.
//!
//! The two typesetters break lines and pages differently, so they are not
//! compared pixel for pixel. What must agree is what a reader cites and
//! finds: the headings in order, every equation's number in order, and each
//! figure's number and printed width. `reference.json` holds these as the
//! earlier compiler printed them; README.md says how it was made.

use std::path::{Path, PathBuf};

use pinax::build::lay_out;
use pinax::document::layout::pages::{Item, Page};

/// How far a figure's printed width may differ from the reference's, as a
/// fraction of it: the earlier compiler's A4 page is a little wider.
const WIDTH_TOLERANCE: f32 = 0.01;

#[derive(serde::Deserialize)]
struct Reference {
    headings: Vec<String>,
    equations: Vec<String>,
    figures: Vec<Figure>,
}

#[derive(serde::Deserialize)]
struct Figure {
    number: usize,
    width: f32,
}

fn here() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fidelity")
}

fn reference() -> Reference {
    let text =
        std::fs::read_to_string(here().join("reference.json")).expect("the reference is readable");

    serde_json::from_str(&text).expect("the reference has the expected shape")
}

/// The sample laid out as the reference was compiled: as a book whose one
/// chapter, numbered 9, holds the notes. The repository's sample names the
/// chapter's directory without its number, which makes it a plain directory
/// and its notes' headings chapter headings, so a copy restores the number.
fn pages() -> Vec<Page> {
    let sample = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/+sample");
    let copy = tempfile::tempdir().expect("a temporary directory");
    copy_tree(&sample, copy.path());
    std::fs::rename(
        copy.path().join("The Gauge Principle"),
        copy.path().join("9. The Gauge Principle"),
    )
    .expect("the chapter is numbered");

    lay_out(copy.path(), None)
        .expect("the sample lays out")
        .pages
}

/// Copies the project at `from` into `to`, leaving out built PDFs.
fn copy_tree(from: &Path, to: &Path) {
    for entry in std::fs::read_dir(from).expect("the sample is readable") {
        let entry = entry.expect("an entry");
        let target = to.join(entry.file_name());
        let is_pdf = entry
            .path()
            .extension()
            .is_some_and(|extension| extension == "pdf");
        if entry.path().is_dir() {
            std::fs::create_dir_all(&target).expect("a directory");
            copy_tree(&entry.path(), &target);
        } else if !is_pdf {
            std::fs::copy(entry.path(), &target).expect("a copy");
        }
    }
}

/// The text of `pages`, read as a reader of the page would: runs that
/// touch on one baseline are one word, the fragments a hyphenated word was
/// set in, and any other gap is a space. Whitespace is collapsed and quotes
/// and dashes made plain, as the reference's are.
fn plain_text(pages: &[Page]) -> String {
    let mut text = String::new();
    // Where the last run ended: its baseline, its right edge, and its size.
    let mut last: Option<(f32, f32, f32)> = None;

    for item in pages.iter().flat_map(|page| &page.items) {
        if let Item::Text { origin, run } = item {
            let touches = last.is_some_and(|(baseline, right, size)| {
                (origin.1 - baseline).abs() < 0.01 && (origin.0 - right).abs() < 0.05 * size
            });
            if !touches {
                text.push(' ');
            }
            text.push_str(&run.text);
            last = Some((origin.1, origin.0 + run.width(), run.size));
        }
    }
    for (curly, straight) in [
        ("’", "'"),
        ("‘", "'"),
        ("“", "\""),
        ("”", "\""),
        ("–", "-"),
        ("—", "-"),
    ] {
        text = text.replace(curly, straight);
    }

    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether `text` is an equation number as the layout sets it: `(3.18)`.
fn is_equation_number(text: &str) -> bool {
    text.strip_prefix('(')
        .and_then(|rest| rest.strip_suffix(')'))
        .and_then(|inside| inside.split_once('.'))
        .is_some_and(|(chapter, number)| {
            !chapter.is_empty()
                && chapter
                    .chars()
                    .all(|character| character.is_ascii_alphanumeric())
                && !number.is_empty()
                && number.chars().all(|character| character.is_ascii_digit())
        })
}

#[test]
fn the_headings_come_in_the_reference_order() {
    let text = plain_text(&pages());
    let mut position = 0;
    let mut missing = Vec::new();

    for heading in reference().headings {
        match text[position..].find(&heading) {
            Some(at) => position += at + heading.len(),
            None => missing.push(heading),
        }
    }

    assert!(missing.is_empty(), "missing or out of order: {missing:#?}");
}

#[test]
fn the_equations_are_numbered_as_the_reference_numbers_them() {
    let numbers: Vec<String> = pages()
        .iter()
        .flat_map(|page| &page.items)
        .filter_map(|item| match item {
            Item::Text { run, .. } if is_equation_number(&run.text) => Some(run.text.to_string()),
            _ => None,
        })
        .collect();

    assert_eq!(numbers, reference().equations);
}

#[test]
fn the_figures_are_numbered_and_sized_as_the_reference_has_them() {
    let pages = pages();
    let text = plain_text(&pages);
    let numbers: Vec<usize> = text
        .match_indices("Figure ")
        .filter_map(|(at, found)| {
            let rest = &text[at + found.len()..];
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            rest[digits.len()..]
                .starts_with('.')
                .then(|| digits.parse().ok())
                .flatten()
        })
        .collect();
    let widths: Vec<f32> = pages
        .iter()
        .flat_map(|page| &page.items)
        .filter_map(|item| match item {
            Item::Image { size, .. } => Some(size.0),
            _ => None,
        })
        .collect();
    let reference = reference();

    let expected: Vec<usize> = reference
        .figures
        .iter()
        .map(|figure| figure.number)
        .collect();
    assert_eq!(numbers, expected);
    assert_eq!(widths.len(), reference.figures.len());
    for (width, figure) in widths.iter().zip(&reference.figures) {
        assert!(
            (width - figure.width).abs() <= WIDTH_TOLERANCE * figure.width,
            "figure {} is {width} wide, the reference {}",
            figure.number,
            figure.width
        );
    }
}

#[test]
fn the_chapter_page_shows_its_title_ruled_as_the_reference_does() {
    let pages = pages();
    // The sample is the whole book: its title page, then the chapter's.
    let chapter = &pages[1..2];
    let has_rule = chapter[0]
        .items
        .iter()
        .any(|item| matches!(item, Item::Rule { .. }));

    assert_eq!(plain_text(chapter), "The Gauge Principle");
    assert!(has_rule, "the title is ruled under, as the headings are");
}
