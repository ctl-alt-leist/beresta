//! Layout of small projects made for each test: what a profile's settings
//! change on the page.

use std::path::Path;

use beresta::build::lay_out;
use beresta::document::layout::pages::{Item, Page};
use beresta::document::layout::units::Color;

/// The pages of a one-note project whose note is `note` and whose profile
/// is `profile`.
fn pages(profile: &str, note: &str) -> Vec<Page> {
    pages_with(profile, note, None)
}

/// The pages of a one-note project, with the image `figure` beside its note
/// as `figure.png`.
fn pages_with(profile: &str, note: &str, figure: Option<&Path>) -> Vec<Page> {
    let root = tempfile::tempdir().expect("a temporary directory");
    if let Some(figure) = figure {
        std::fs::copy(figure, root.path().join("figure.png")).expect("the figure is copied");
    }
    let anchor = root.path().join(".beresta/profiles");
    std::fs::create_dir_all(&anchor).expect("the anchor is made");
    std::fs::write(anchor.join("article.toml"), profile).expect("the profile is written");
    std::fs::write(root.path().join("1. Note.md"), note).expect("the note is written");

    lay_out(root.path(), None).expect("it lays out").pages
}

/// Each text run on the pages: its left edge, its baseline, and its text.
fn runs(pages: &[Page]) -> Vec<(f32, f32, String, Color)> {
    pages
        .iter()
        .flat_map(|page| &page.items)
        .filter_map(|item| match item {
            Item::Text { origin, run } => {
                Some((origin.0, origin.1, run.text.to_string(), run.color))
            }
            _ => None,
        })
        .collect()
}

/// The left edge of the run showing `text`.
fn left_of(pages: &[Page], text: &str) -> f32 {
    runs(pages)
        .into_iter()
        .find(|run| run.2 == text)
        .map_or_else(|| panic!("no run shows {text}"), |run| run.0)
}

/// The vertical rules on the pages, as their x.
fn vertical_rules(pages: &[Page]) -> Vec<f32> {
    pages
        .iter()
        .flat_map(|page| &page.items)
        .filter_map(|item| match item {
            Item::Rule { from, to, .. } if (from.0 - to.0).abs() < 1.0e-3 => Some(from.0),
            _ => None,
        })
        .collect()
}

const MARGIN: &str = "[layout.margins]\nleft = \"72pt\"\nright = \"72pt\"\n";

#[test]
fn a_heading_level_takes_its_alignment_and_case() {
    // A top-level note's # is a chapter; ## is a section.
    let note = "## Plain\n\nText.\n\n### Lower\n\nText.\n";
    let left = pages(MARGIN, note);
    let styled = pages(
        &format!(
            "{MARGIN}[typography.headings]\nsection_align = \"center\"\n\
             subsection_case = \"uppercase\"\n"
        ),
        note,
    );

    assert!((left_of(&left, "Plain") - 72.0).abs() < 0.5);
    assert!(left_of(&styled, "Plain") > 150.0, "the section is centered");
    assert!(runs(&styled).iter().any(|run| run.2 == "LOWER"));
}

#[test]
fn a_paragraph_after_a_heading_is_indented_when_asked() {
    let note = "# Heading\n\nFirst.\n";
    let profile = format!("{MARGIN}[typography]\nparagraph_indent = \"20pt\"\n");
    let plain = pages(&profile, note);
    let indented = pages(&format!("{profile}indent_after_heading = true\n"), note);

    assert!((left_of(&plain, "First.") - 72.0).abs() < 0.5);
    assert!((left_of(&indented, "First.") - 92.0).abs() < 0.5);
}

#[test]
fn a_quotation_is_ruled_at_its_left_and_set_beyond_its_indent() {
    let profile =
        format!("{MARGIN}[layout.quotes]\nrule = \"4pt solid #e1e6eb\"\nindent = \"10pt\"\n");
    let set = pages(&profile, "> Quoted.\n");
    let rules = vertical_rules(&set);

    assert!(!rules.is_empty(), "the quotation is ruled");
    assert!(rules.iter().all(|x| (x - 74.0).abs() < 0.5), "{rules:?}");
    assert!((left_of(&set, "Quoted.") - 86.0).abs() < 0.5);
}

#[test]
fn a_display_equation_sits_at_the_left_when_asked() {
    let note = "$$\nx = y\n$$\n";
    let centered = pages(MARGIN, note);
    let left = pages(&format!("{MARGIN}[math]\ndisplay_align = \"left\"\n"), note);
    let leftmost = |pages: &[Page]| {
        pages
            .iter()
            .flat_map(|page| &page.items)
            .filter_map(|item| match item {
                Item::Text { origin, .. } => Some(origin.0),
                _ => None,
            })
            .fold(f32::MAX, f32::min)
    };

    assert!(leftmost(&centered) > 150.0);
    assert!((leftmost(&left) - 72.0).abs() < 1.0);
}

#[test]
fn links_and_footnote_marks_take_the_accent_color() {
    let accent = Color::parse("#ff0000").expect("a color");
    let profile = format!("{MARGIN}[styling]\naccent_color = \"#ff0000\"\n");
    let set = runs(&pages(
        &profile,
        "Read [this](https://example.org) now.[^a]\n\n[^a]: A note.\n",
    ));
    let color_of = |text: &str| {
        set.iter()
            .find(|run| run.2 == text)
            .map_or_else(|| panic!("no run shows {text}"), |run| run.3)
    };

    assert_eq!(color_of("this"), accent);
    assert_eq!(color_of("1"), accent);
    assert_ne!(color_of("Read"), accent);
}

#[test]
fn a_short_caption_is_centered_when_asked() {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/projects/pendulum/The Pendulum");
    let image = std::fs::read_dir(root.join("+figures"))
        .expect("the sample has figures")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| path.extension().is_some_and(|extension| extension == "png"))
        .expect("a raster figure");
    let note = "::: figure figure.png\n\nShort.\n\n:::\n";
    let profile = format!("{MARGIN}[layout.figures]\ncaption_align = \"left\"\n");
    let left = pages_with(&profile, note, Some(&image));
    let centered = pages_with(
        &format!("{profile}caption_short_centered = true\n"),
        note,
        Some(&image),
    );

    assert!(left_of(&centered, "Short.") > left_of(&left, "Short.") + 100.0);
}

#[test]
fn footnotes_take_their_own_line_height() {
    let long = "word ".repeat(60);
    let note = format!("Text.[^a]\n\n[^a]: {long}\n");
    let gap = |line_height: f32| {
        let profile = format!(
            "{MARGIN}[layout.footnotes]\nfont_size = \"10pt\"\nline_height = {line_height}\n"
        );
        let mut baselines: Vec<f32> = runs(&pages(&profile, &note))
            .into_iter()
            .filter(|run| run.2 == "word")
            .map(|run| run.1)
            .collect();
        baselines.dedup_by(|a, b| (*a - *b).abs() < 0.01);

        baselines[1] - baselines[0]
    };

    // Lines are spaced in proportion to the line height.
    assert!((gap(2.0) / gap(1.4) - 2.0 / 1.4).abs() < 1.0e-3);
}

#[test]
fn ligatures_are_set_unless_turned_off() {
    let glyphs = |ligatures: &str| {
        // A system's own face that joins fi with its standard ligatures: the
        // Mac's Helvetica Neue, Windows's Calibri, or Linux's DejaVu Sans.
        // The faces beresta carries join it only as a discretionary one.
        let profile = format!(
            "{MARGIN}[typography]\nbody_font = \"sans\"\nligatures = \"{ligatures}\"\n\
             [typography.fonts]\nsans = [\"Helvetica Neue\", \"Calibri\", \"DejaVu Sans\"]\n"
        );
        pages(&profile, "fit\n")
            .iter()
            .flat_map(|page| &page.items)
            .find_map(|item| match item {
                Item::Text { run, .. } if &*run.text == "fit" => Some(run.glyphs.len()),
                _ => None,
            })
            .expect("the word is set")
    };

    assert_eq!(glyphs("normal"), 2, "fi is one glyph");
    assert_eq!(glyphs("none"), 3);
}

#[test]
fn two_columns_set_text_at_the_column_width_side_by_side() {
    let profile = format!("{MARGIN}[layout]\ncolumns = 2\ncolumn_gap = \"20pt\"\n");
    let note = "word ".repeat(1500);
    let set = runs(&pages(&profile, &note));
    let words: Vec<&(f32, f32, String, Color)> = set.iter().filter(|run| run.2 == "word").collect();
    // A4 is 595.28pt wide: 451.28 between the margins, columns of 215.64.
    let second = 72.0 + 215.64 + 20.0;
    let rightmost = words.iter().map(|run| run.0).fold(0.0, f32::max);

    assert!(words.iter().any(|run| (run.0 - second).abs() < 0.5));
    assert!(rightmost < second + 215.64);
    assert!(
        words
            .iter()
            .all(|run| run.0 < 72.0 + 215.64 - 10.0 || run.0 >= second - 0.5)
    );
}

#[test]
fn a_rule_of_none_is_not_drawn() {
    let profile = format!("{MARGIN}[layout.quotes]\nrule = \"none\"\n");

    assert_eq!(
        vertical_rules(&pages(&profile, "> Quoted.\n")),
        Vec::<f32>::new()
    );
}

#[test]
fn lines_are_spaced_by_the_line_height_times_the_size_in_any_font() {
    let note = "word ".repeat(300);
    let pitch = |font: &str| {
        let profile = format!(
            "{MARGIN}[typography]\nbase_size = \"10pt\"\nline_height = 1.5\n\
             [typography.fonts]\nserif = [\"{font}\"]\n"
        );
        let mut baselines: Vec<f32> = runs(&pages(&profile, &note))
            .into_iter()
            .filter(|run| run.2 == "word")
            .map(|run| run.1)
            .collect();
        baselines.dedup_by(|a, b| (*a - *b).abs() < 0.01);

        baselines[2] - baselines[1]
    };

    // The two report different heights for the same size.
    assert!((pitch("Times New Roman") - 15.0).abs() < 0.01);
    assert!((pitch("TeX Gyre Termes") - 15.0).abs() < 0.01);
}

#[test]
fn a_footnote_is_set_at_the_foot_of_the_page_that_cites_it() {
    let note = format!(
        "{}Cited here.[^a]\n\n{}\n\n[^a]: The noted text.\n",
        "word ".repeat(400),
        "after ".repeat(900)
    );
    let set = pages(MARGIN, &note);
    let page_of = |text: &str| {
        set.iter()
            .position(|page| {
                page.items
                    .iter()
                    .any(|item| matches!(item, Item::Text { run, .. } if &*run.text == text))
            })
            .unwrap_or_else(|| panic!("no page shows {text}"))
    };
    let lowest = |page: usize| {
        set[page]
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Text { origin, run } if ["word", "after"].contains(&&*run.text) => {
                    Some(origin.1)
                }
                _ => None,
            })
            .fold(0.0, f32::max)
    };
    let noted = runs(&set)
        .into_iter()
        .find(|run| run.2 == "noted")
        .expect("the footnote is set");

    assert_eq!(page_of("noted"), page_of("here."));
    assert!(noted.1 > lowest(page_of("noted")), "it is below the text");
    assert!(runs(&set).iter().all(|run| run.2 != "Notes"));
}

/// Each page's running head, as its text.
fn heads_of(pages: &[Page]) -> Vec<String> {
    pages
        .iter()
        .map(|page| {
            page.items
                .iter()
                .filter_map(|item| match item {
                    Item::Text { origin, run } if origin.1 < 50.0 => Some(run.text.to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect()
}

#[test]
fn running_heads_name_the_chapter_and_the_section_of_each_page() {
    let note = format!(
        "# Chapter One\n\n## First\n\n{}\n\n## Second\n\n{}\n",
        "word ".repeat(3000),
        "word ".repeat(3000)
    );
    let both = heads_of(&pages(
        &format!("{MARGIN}[layout.design]\nrunning_heads = \"both\"\n"),
        &note,
    ));
    let unset = heads_of(&pages(MARGIN, &note));
    let second = both
        .iter()
        .position(|head| head.ends_with("Second"))
        .expect("a page shows the second section");

    // After the document's title page, the page the chapter's heading
    // opens shows none.
    assert_eq!(both[1], "");
    assert_eq!(both[2], "Chapter One First");
    assert!(second > 2);
    assert!(
        both[second..]
            .iter()
            .all(|head| head == "Chapter One Second")
    );
    assert!(unset.iter().all(String::is_empty));
}

#[test]
fn a_figure_spanning_the_page_is_as_wide_as_both_columns() {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/projects/pendulum/The Pendulum");
    let image = root.join("+figures/phase-plane.png");
    let width = |settings: &str| {
        let profile = format!("{MARGIN}[layout]\ncolumns = 2\n[layout.figures]\nwidth = 0.5\n");
        let note = format!("::: figure figure.png\n\nA figure.\n\n:::{settings}\n");
        pages_with(&profile, &note, Some(&image))
            .iter()
            .flat_map(|page| &page.items)
            .find_map(|item| match item {
                Item::Image { size, .. } => Some(size.0),
                _ => None,
            })
            .expect("the figure is set")
    };
    // A4 less the margins is 451.28 wide; a column, 451.28 less the gap,
    // halved.
    let body = 595.28 - 144.0;

    assert!((width("{span = \"page\"}") - 0.5 * body).abs() < 0.5);
    assert!(width("") < 0.26 * body);
}

#[test]
fn a_reference_hangs_beside_its_label_as_latex_sets_a_bibliography() {
    let root = tempfile::tempdir().expect("a temporary directory");
    let anchor = root.path().join(".beresta/profiles");
    std::fs::create_dir_all(&anchor).expect("the anchor is made");
    std::fs::write(
        anchor.join("article.toml"),
        "extends = \"beresta:article\"\n[typography]\nparagraph_indent = \"2em\"\n",
    )
    .expect("the profile is written");
    let works: Vec<String> = (0..10)
        .map(|n| {
            format!(
                "[[papers]]\nhandle = \"work-{n}\"\nyear = 2000\n\
                 title = \"{}\"\nauthors = \"Writer{n}\"\n",
                "A title that runs long enough to wrap the entry ".repeat(3)
            )
        })
        .collect();
    std::fs::write(root.path().join("+references.toml"), works.join("\n")).expect("written");
    std::fs::write(
        root.path().join("+document.toml"),
        "[document]\nreferences = \"+references.toml\"\n",
    )
    .expect("written");
    let cites: Vec<String> = (0..10).map(|n| format!("Cited [@work-{n}].")).collect();
    std::fs::write(
        root.path().join("1. Note.md"),
        format!("# Note\n\n{}\n", cites.join(" ")),
    )
    .expect("the note is written");
    let pages = lay_out(root.path(), None).expect("it lays out").pages;

    let text_left = left_of(&pages, "Writer0");
    assert!(
        (left_of(&pages, "Writer9") - text_left).abs() < 1e-3,
        "no entry is indented as a paragraph after another"
    );
    let all = runs(&pages);
    let first = all
        .iter()
        .position(|run| run.2 == "Writer0")
        .expect("the entry");
    let wrapped = all[first..]
        .windows(2)
        .find(|pair| pair[1].1 > pair[0].1 + 1.0)
        .map(|pair| pair[1].0)
        .expect("the entry wraps");
    assert!(
        (wrapped - text_left).abs() < 1e-3,
        "a wrapped line begins under the text, not the label: {wrapped} {text_left}"
    );
    // The labels follow the text, which cites by the same labels.
    let label = |text: &str| {
        all.iter()
            .rev()
            .find(|run| run.2 == text)
            .map_or(f32::NAN, |run| run.0)
    };
    let (one, ten) = (label("[1]"), label("[10]"));
    assert!(one > ten, "the labels are right-aligned: {one} {ten}");
    assert!(ten < text_left);
}

/// The pages of a project whose `+document.toml` is `document`, set through
/// `profile`, holding `note` alone.
fn pages_of_document(document: &str, profile: &str, note: &str) -> Vec<Page> {
    let root = tempfile::tempdir().expect("a temporary directory");
    let anchor = root.path().join(".beresta/profiles");
    std::fs::create_dir_all(&anchor).expect("the anchor is made");
    std::fs::write(anchor.join("article.toml"), profile).expect("the profile is written");
    std::fs::write(root.path().join("+document.toml"), document).expect("the document");
    std::fs::write(root.path().join("1. Note.md"), note).expect("the note is written");

    lay_out(root.path(), None).expect("it lays out").pages
}

/// The baseline of the run showing `text` on the first page, if it shows.
fn first_page_baseline(pages: &[Page], text: &str) -> Option<f32> {
    runs(&pages[..1])
        .into_iter()
        .find(|run| run.2 == text)
        .map(|run| run.1)
}

/// How many runs show `text`.
fn count(pages: &[Page], text: &str) -> usize {
    runs(pages).into_iter().filter(|run| run.2 == text).count()
}

const NO_TITLE_PAGES: &str = "[layout.design]\ntitle_pages = false\n";

#[test]
fn an_article_sets_its_authors_under_its_title_on_its_first_page() {
    let document = "[document]\ntitle = \"Notes\"\nauthors = [\"Ada Byron\", \"Alan Turing\"]\n";
    let note = "# Engines\n\nSome text.\n\n# Looms\n\nMore text.\n";
    let pages = pages_of_document(document, NO_TITLE_PAGES, note);
    let title = first_page_baseline(&pages, "Engines").expect("the title");
    let names = first_page_baseline(&pages, "Byron").expect("the first author");

    assert_eq!(pages.len(), 1, "no page of the title alone");
    assert!(names > title);
    assert_eq!(first_page_baseline(&pages, "and"), Some(names));
    assert_eq!(first_page_baseline(&pages, "Turing"), Some(names));
    assert!(first_page_baseline(&pages, "Some").expect("the text") > names);
    assert_eq!(
        count(&pages, "Byron"),
        1,
        "the authors once, under the first title"
    );
}

#[test]
fn an_article_without_a_title_of_its_own_takes_the_documents() {
    let document = "[document]\ntitle = \"Notes\"\nauthors = \"Ada Byron\"\n";
    let pages = pages_of_document(document, NO_TITLE_PAGES, "Some text.\n");
    let title = first_page_baseline(&pages, "Notes").expect("the document's title");

    assert!(first_page_baseline(&pages, "Byron").expect("the author") > title);
}

#[test]
fn authors_of_several_affiliations_are_numbered_to_them() {
    let several = "[document]\nauthors = [\
        { name = \"Ada Byron\", affiliation = \"London\" }, \
        { name = \"Alan Turing\", affiliation = \"Manchester\" }]\n";
    let one = "[document]\nauthors = [\
        { name = \"Ada Byron\", affiliation = \"London\" }, \
        { name = \"Alan Turing\", affiliation = \"London\" }]\n";
    let note = "# Engines\n\nSome text.\n";
    let numbered = pages_of_document(several, NO_TITLE_PAGES, note);
    let shared = pages_of_document(one, NO_TITLE_PAGES, note);
    let names = first_page_baseline(&numbered, "Byron").expect("the names");

    assert!(first_page_baseline(&numbered, "London").expect("an affiliation") > names);
    assert!(first_page_baseline(&numbered, "Manchester").is_some());
    assert!(first_page_baseline(&shared, "London").is_some());
    // The page's number is a 1 of its own; the marks are a 1 and a 2 by
    // each name and before each affiliation.
    assert_eq!(count(&numbered, "1") - count(&shared, "1"), 2);
    assert_eq!(count(&numbered, "2") - count(&shared, "2"), 2);
}

#[test]
fn a_title_page_carries_the_authors_and_the_article_does_not_repeat_them() {
    let document = "[document]\ntitle = \"Notes\"\nauthors = [\"Ada Byron\", \"Alan Turing\"]\n";
    let profile = "[layout.design]\ntitle_pages = true\n";
    let pages = pages_of_document(document, profile, "# Engines\n\nSome text.\n");
    assert!(first_page_baseline(&pages, "Byron").is_some());
    assert_eq!(count(&pages, "Byron"), 1);
}

#[test]
fn a_table_too_wide_for_its_column_stays_within_it_and_its_cells() {
    let profile = format!("{MARGIN}[layout]\ncolumns = 2\ncolumn_gap = \"20pt\"\n");
    let note = "\
| Quantity | Symbol | Units |
|:---|:---:|---:|
| Gauge potential | $\\mathbf{A}$ | $\\mathrm{kg} \\, \\mathrm{m} \\, \\mathrm{s}^{-2}$ |
| Field strength | $\\mathbf{F} = \\boldsymbol{∂} \\wedge \\mathbf{A} + \\frac{g}{2} \\, \\mathbf{A} \\wedge \\mathbf{A} + \\frac{g}{2} \\, \\mathbf{A} \\wedge \\mathbf{A}$ | dimensionless |
| Characteristically-long-unbreakable-identifier | $x$ | none |
";
    let pages = pages(&profile, note);
    let texts: Vec<(f32, f32, f32, String, usize)> = pages
        .iter()
        .flat_map(|page| &page.items)
        .filter_map(|item| match item {
            // The document's title, the folder's name, and the page
            // numbers span the columns.
            Item::Text { origin, run }
                if !run.glyphs.is_empty()
                    && !run.text.starts_with(".tmp")
                    && !run.text.chars().all(|character| character.is_ascii_digit()) =>
            {
                Some((
                    origin.0,
                    origin.0 + run.width(),
                    origin.1,
                    run.text.to_string(),
                    run.glyphs.len(),
                ))
            }
            _ => None,
        })
        .collect();
    // A4 is 595.28pt wide: 451.28 between the margins, columns of 215.64.
    let first = (72.0, 72.0 + 215.64);
    let second = (72.0 + 215.64 + 20.0, 595.28 - 72.0);
    let within =
        |(from, to): (f32, f32), range: (f32, f32)| from >= range.0 - 0.01 && to <= range.1 + 0.01;

    for (left, right, _, text, _) in &texts {
        assert!(
            within((*left, *right), first) || within((*left, *right), second),
            "{text} runs from {left} to {right}, off its column"
        );
    }
    for (n, a) in texts.iter().enumerate() {
        for b in &texts[n + 1..] {
            let is_same_line = (a.2 - b.2).abs() < 0.5;
            let overlaps = a.0 < b.1 - 0.5 && b.0 < a.1 - 0.5;
            assert!(!(is_same_line && overlaps), "{} overlaps {}", a.3, b.3);
        }
    }
    let shown = |text: &str| {
        texts
            .iter()
            .any(|run| run.3 == text && run.4 == text.chars().count())
    };
    assert!(
        shown("dimensionless"),
        "a narrow column keeps its words whole"
    );
    let baseline = |text: &str| texts.iter().find(|run| run.3 == text).map(|run| run.2);
    let (words, formula) = (baseline("Field"), baseline("𝐅"));
    assert!(
        words
            .zip(formula)
            .is_some_and(|(words, formula)| (words - formula).abs() < 0.01),
        "a row reads along one baseline, tall math and all: {words:?} {formula:?}"
    );
    let word = "Characteristically-long-unbreakable-identifier";
    let parts: Vec<&str> = texts
        .iter()
        .map(|run| run.3.as_str())
        .filter(|text| text.len() > 2 && word.contains(text))
        .collect();
    assert!(parts.len() > 1, "a long word wraps: {parts:?}");
    assert_eq!(parts.concat(), word, "and is whole across its lines");
    assert!(
        parts[..parts.len() - 1]
            .iter()
            .all(|part| part.ends_with('-')),
        "after its hyphens: {parts:?}"
    );
}

#[test]
fn a_trims_margins_follow_it_and_a_left_hand_page_takes_the_outside_margin_at_its_left() {
    let mut note = "Opening words.\n\n".to_owned();
    note.push_str(&"A line to fill the pages.\n\n".repeat(120));
    let profile = "[layout]\npaper_size = \"trade\"\n\
                   [layout.margins]\nleft = \"10%\"\nright = \"20%\"\n";
    let leftmost = |page: &Page| {
        page.items
            .iter()
            .filter_map(|item| match item {
                Item::Text { origin, .. } => Some(origin.0),
                _ => None,
            })
            .fold(f32::INFINITY, f32::min)
    };

    // The first page is the title page. A trade trim is six inches wide,
    // so its left margin, a tenth of it, is 43.2pt on every page after.
    let flat = pages(profile, &note);
    assert!(flat.len() > 3, "the note runs over pages");
    assert!((leftmost(&flat[1]) - 43.2).abs() < 0.01);
    assert!((leftmost(&flat[2]) - 43.2).abs() < 0.01);

    // Mirrored, the second page, a left-hand page, sets its text from the
    // outside margin, a fifth of the width; the third is as before.
    let mirrored = pages(&format!("{profile}mirrored = true\n"), &note);
    assert!((leftmost(&mirrored[1]) - 86.4).abs() < 0.01);
    assert!((leftmost(&mirrored[2]) - 43.2).abs() < 0.01);
    assert!((leftmost(&mirrored[3]) - 86.4).abs() < 0.01);
}

/// The laid-out project whose `+document.toml` is `document`, holding one
/// note and the sample's phase-plane figure as `+figures/plane.png`.
fn covered(document: &str) -> beresta::build::LaidOut {
    let sample =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/projects/pendulum/The Pendulum");
    let root = tempfile::tempdir().expect("a temporary directory");
    std::fs::create_dir_all(root.path().join(".beresta")).expect("the anchor is made");
    std::fs::create_dir_all(root.path().join("+figures")).expect("a figures folder");
    std::fs::copy(
        sample.join("+figures/phase-plane.png"),
        root.path().join("+figures/plane.png"),
    )
    .expect("the figure is copied");
    std::fs::write(root.path().join("+document.toml"), document).expect("written");
    std::fs::write(root.path().join("1. Note.md"), "Words.\n").expect("the note is written");

    lay_out(root.path(), None).expect("it lays out")
}

#[test]
fn a_cover_comes_first_as_art_alone_or_as_a_design_over_an_image() {
    let title = "[document]\ntitle = \"Swinging\"\nauthors = [\"A. Writer\"]\n";
    let texts = |page: &Page| -> Vec<(String, Color)> {
        page.items
            .iter()
            .filter_map(|item| match item {
                Item::Text { run, .. } => Some((run.text.to_string(), run.color)),
                _ => None,
            })
            .collect()
    };
    let images = |page: &Page| {
        page.items
            .iter()
            .filter(|item| matches!(item, Item::Image { .. }))
            .count()
    };

    // Without a cover, the title page comes first, as before.
    let plain = covered(title);
    assert_eq!(images(&plain.pages[0]), 0);
    let pages = plain.pages.len();

    // Art is the whole cover, set alone on a page before the rest, as large
    // as the page holds it.
    let art = covered(&format!("{title}[cover]\nart = \"plane.png\"\n"));
    assert!(art.issues.is_empty(), "{:?}", art.issues);
    assert_eq!(art.pages.len(), pages + 1);
    assert_eq!(images(&art.pages[0]), 1);
    assert!(texts(&art.pages[0]).is_empty(), "nothing is set over art");
    let width = art.style.page.size.0;
    let fills_across = art.pages[0].items.iter().any(|item| {
        matches!(item, Item::Image { origin, size, .. }
            if origin.0.abs() < 0.01 || (size.0 - width).abs() < 0.01)
    });
    assert!(fills_across, "as wide or as tall as the page");

    // The band design sets the title in white on a band across the page,
    // over the image, and the authors below in the headings' color.
    let band = covered(&format!(
        "{title}[cover]\ndesign = \"band\"\nimage = \"plane.png\"\n"
    ));
    assert!(band.issues.is_empty(), "{:?}", band.issues);
    assert_eq!(images(&band.pages[0]), 1);
    let band_across = band.pages[0]
        .items
        .iter()
        .any(|item| matches!(item, Item::Fill { size, .. } if (size.0 - width).abs() < 0.01));
    assert!(band_across);
    let set = texts(&band.pages[0]);
    assert!(
        set.iter()
            .any(|(text, color)| text == "Swinging" && *color == Color::WHITE)
    );
    assert!(
        set.iter()
            .any(|(text, color)| text.contains("Writer") && *color != Color::WHITE)
    );

    // A design or an image that is not there is told, and the cover is
    // set as far as it can be.
    let wrong = covered(&format!(
        "{title}[cover]\ndesign = \"swirl\"\nimage = \"gone.png\"\nshade = 1\n"
    ));
    let told: Vec<&str> = wrong
        .issues
        .iter()
        .map(|issue| issue.message.as_str())
        .collect();
    assert!(
        told.iter().any(|message| message.contains("swirl")),
        "{told:?}"
    );
    assert!(
        told.iter().any(|message| message.contains("gone.png")),
        "{told:?}"
    );
    assert!(
        told.iter().any(|message| message.contains("cover.shade")),
        "{told:?}"
    );
}
