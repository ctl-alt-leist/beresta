//! Reading whole projects: the fixture projects here.

use std::path::{Path, PathBuf};

use beresta::defaults::Shelf;
use beresta::project::{Document, ProfileSource, ProjectError, find_root};
use toml::Value;

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A short book on the pendulum: three chapters' notes in a plain
/// directory, two appendices, figures, a table, citations, and a gallery of
/// the mathematics the typesetter sets.
fn sample() -> PathBuf {
    repository().join("tests/projects/pendulum")
}

fn structure() -> PathBuf {
    repository().join("tests/projects/structure")
}

/// The paths of the document's notes from the project's root, written with
/// `/` whatever the system writes, so one list is expected everywhere.
fn note_paths(document: &Document) -> Vec<String> {
    document
        .notes
        .iter()
        .map(|place| slashed(&place.relative.to_string_lossy()))
        .collect()
}

/// `text` with its paths' separators written `/`, as Windows's `\` is not.
fn slashed(text: &str) -> String {
    text.replace('\\', "/")
}

#[test]
fn the_sample_compiles_its_sections_then_its_appendices() {
    let document = Document::open(&sample(), None).unwrap();
    let chapter = "The Pendulum";
    let expected: Vec<String> = [
        "1. The Simple Pendulum.md",
        "2. Small Oscillations.md",
        "3. The Phase Plane.md",
        "a. The Elliptic Integral.md",
        "b. A Gallery of Notation.md",
    ]
    .iter()
    .map(|name| format!("{chapter}/{name}"))
    .collect();

    assert_eq!(note_paths(&document), expected);
    assert_eq!(document.title(), "The Pendulum");
}

#[test]
fn the_samples_notes_sit_in_a_plain_directory_and_its_appendices_are_lettered() {
    let document = Document::open(&sample(), None).unwrap();
    let places: Vec<(usize, u32, Option<char>)> = document
        .notes
        .iter()
        .map(|place| (place.heading_offset, place.first_section, place.appendix))
        .collect();

    // `The Pendulum` has no number, so it adds no heading level and each
    // note's sections are numbered from its own first.
    assert_eq!(places[0], (0, 1, None));
    assert_eq!(places[2], (0, 1, None));
    assert_eq!(places[3], (0, 1, Some('a')));
    assert_eq!(places[4], (0, 1, Some('b')));
}

#[test]
fn a_project_is_found_from_any_path_inside_it() {
    let note = sample().join("The Pendulum/1. The Simple Pendulum.md");

    assert_eq!(
        find_root(&note).unwrap(),
        beresta::project::paths::normalize(&sample())
    );
    assert!(matches!(
        find_root(Path::new("/")),
        Err(ProjectError::NotInProject(_))
    ));
}

#[test]
fn parts_chapters_sub_chapters_front_matter_and_appendices_take_their_places() {
    let document = Document::open(&structure(), None).unwrap();
    let expected = [
        "i. Preface.md",
        "I. Foundations/1. Introduction/1. Historical Context.md",
        "I. Foundations/1. Introduction/2. Motivation and Scope.md",
        "I. Foundations/2. Quantum Field Theory/1. Mathematical Foundations.md",
        "I. Foundations/2. Quantum Field Theory/2. Feynman Diagrams.md",
        "II. Frontiers/3. Black Holes/1. Thermodynamic Properties.md",
        "II. Frontiers/3. Black Holes/2. Information Paradox.md",
        "II. Frontiers/3. Black Holes/3. Toy Models/1. Two-Dimensional Gravity.md",
        "A. Mathematical Reference/1. Useful Integrals.md",
    ];

    assert_eq!(note_paths(&document), expected);
}

#[test]
fn parts_add_no_heading_level_and_chapters_sub_chapters_and_appendices_do() {
    let document = Document::open(&structure(), None).unwrap();
    let offsets: Vec<usize> = document
        .notes
        .iter()
        .map(|place| place.heading_offset)
        .collect();

    assert_eq!(offsets, [0, 1, 1, 1, 1, 1, 1, 2, 1]);
    assert_eq!(document.notes[8].appendix, Some('A'));
}

#[test]
fn auxiliary_documents_and_companion_files_stay_out_of_the_document() {
    let document = Document::open(&structure(), None).unwrap();
    let paths = note_paths(&document);

    assert!(
        paths
            .iter()
            .all(|path| !path.starts_with('+') && path != "README.md")
    );
}

#[test]
fn the_profile_comes_from_the_document_and_as_overrides_it() {
    let book = Document::open(&structure(), None).unwrap();
    let article = Document::open(&structure(), Some("article")).unwrap();
    let base_size = |document: &Document| {
        document
            .profile
            .setting("typography.base_size")
            .and_then(Value::as_str)
            .map(str::to_owned)
    };

    assert_eq!(book.profile.name, "user:book");
    assert_eq!(base_size(&book).as_deref(), Some("12px"));
    assert_eq!(article.profile.name, "user:article");
    assert_eq!(base_size(&article).as_deref(), Some("11px"));
    assert_eq!(article.profile.sources.len(), 3);
    assert!(matches!(article.profile.sources[1], ProfileSource::File(_)));
}

#[test]
fn the_bibliography_is_read_from_the_project_root() {
    let document = Document::open(&structure(), None).unwrap();
    let bibliography = document.bibliography.unwrap();

    assert_eq!(bibliography.references.len(), 5);
    assert_eq!(
        bibliography
            .get("hawking-1975")
            .map(|reference| reference.year.as_deref()),
        Some(Some("1975"))
    );
}

#[test]
fn the_document_owns_its_references_its_profile_and_its_own_style() {
    let place = tempfile::tempdir().unwrap();
    let root = place.path().join("Paper");
    let library = place.path().join("library.toml");
    std::fs::create_dir_all(root.join(".beresta/profiles")).unwrap();
    std::fs::write(&library, "[[papers]]\nhandle = \"page-1993\"\n").unwrap();
    std::fs::write(root.join("1. One.md"), "Text.\n").unwrap();
    let text = |text: &str| {
        std::fs::write(root.join("+document.toml"), text).unwrap();
        Document::open(&root, None).unwrap()
    };

    let document = text(&format!(
        "[document]\nprofile = \"article\"\nreferences = '{}'\n\n\
         [style.typography]\nbase_size = \"13pt\"\n",
        library.display()
    ));
    assert_eq!(document.profile.name, "beresta:article");
    assert_eq!(
        document.profile.sources,
        [
            ProfileSource::Base,
            ProfileSource::Builtin(Shelf::Beresta, "article".to_owned()),
            ProfileSource::Document,
        ]
    );
    assert_eq!(
        document
            .profile
            .setting("typography.base_size")
            .and_then(Value::as_str),
        Some("13pt")
    );
    assert_eq!(document.bibliography.map(|works| works.path), Some(library));
    assert_eq!(document.issues, []);

    let document = text("[document]\ntype = \"book\"\nreferences = \"\"\n");
    let messages: Vec<&str> = document
        .issues
        .iter()
        .map(|issue| issue.message.as_str())
        .collect();
    assert_eq!(messages, ["document.type is now document.profile"]);
    assert!(document.bibliography.is_none());
    std::fs::write(root.join(".beresta/book.toml"), "").unwrap();
    let document = text("[document]\nreferences = \"../library.toml\"\n");
    assert_eq!(
        document.issues.len(),
        1,
        "a profile left loose in .beresta/"
    );
    assert!(
        document.bibliography.is_some(),
        "a path from the project root"
    );
}

#[test]
fn every_sample_note_reads_whole() {
    use beresta::document::model::{BlockKind, read_note};

    let document = Document::open(&sample(), None).unwrap();
    let mut headings = [0; 6];
    let (mut equations, mut figures, mut tables, mut rules) = (0, 0, 0, 0);

    for place in &document.notes {
        // Read as beresta reads a note, so a checkout with Windows line
        // breaks reads as one without.
        let source =
            beresta::files::read_text(&document.project.root.join(&place.relative)).unwrap();
        for block in read_note(&source).each_block() {
            match &block.kind {
                BlockKind::Heading { level, .. } => headings[usize::from(*level) - 1] += 1,
                BlockKind::Equation { .. } => equations += 1,
                BlockKind::Figure { .. } => figures += 1,
                BlockKind::Table { .. } => tables += 1,
                BlockKind::Rule => rules += 1,
                BlockKind::Unclosed { text } => {
                    panic!("{}: unclosed block: {text}", place.relative.display())
                }
                _ => {}
            }
        }
    }

    assert_eq!(headings, [5, 8, 0, 0, 0, 0]);
    assert_eq!((equations, figures, tables, rules), (14, 2, 1, 1));
}

#[test]
fn the_sample_numbers_its_equations_within_each_note_and_by_letter() {
    use beresta::document::model::Text;

    let document = Document::open(&sample(), None).unwrap();
    let text = Text::read(&document).unwrap();
    let first_label = |name: &str| {
        let note = text
            .notes
            .iter()
            .find(|note| note.place.relative.ends_with(name))
            .unwrap();
        note.numbers.equations.values().next().cloned()
    };

    assert_eq!(
        first_label("1. The Simple Pendulum.md").as_deref(),
        Some("(1.1)")
    );
    assert_eq!(
        first_label("b. A Gallery of Notation.md").as_deref(),
        Some("(B.1)")
    );
    assert_eq!(text.reference_text("fig:phase-plane"), Some("Fig. 2"));
    assert!(text.issues.is_empty(), "{:?}", text.issues);
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("the copy's directory");
    for entry in std::fs::read_dir(from).expect("the directory copied") {
        let path = entry.expect("an entry of the directory").path();
        let target = to.join(path.file_name().expect("an entry's name"));
        if path.is_dir() {
            copy_tree(&path, &target);
        } else if path.extension().is_none_or(|extension| extension != "pdf") {
            std::fs::copy(&path, &target).expect("the file copied");
        }
    }
}

#[test]
fn the_sample_builds_with_every_command_of_its_math_known() {
    let parent = tempfile::tempdir().unwrap();
    let copy = parent.path().join("sample");
    copy_tree(&sample(), &copy);

    let build = beresta::build::build(&copy, None).unwrap();
    let issues: Vec<String> = build
        .issues
        .iter()
        .map(|issue| format!("{}: {}", issue.origin, issue.message))
        .collect();

    assert!(issues.is_empty(), "{issues:#?}");
    assert!(build.pages > 5);
}

#[test]
fn an_author_is_a_name_or_a_name_and_an_affiliation() {
    use beresta::project::Author;

    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join(".beresta")).unwrap();
    let authors = |written: &str| {
        std::fs::write(
            root.path().join("+document.toml"),
            format!("[document]\nauthors = {written}\n"),
        )
        .unwrap();
        Document::open(root.path(), None).unwrap().info.authors
    };
    let named = Author::named("Ada Byron");
    let placed = Author {
        affiliation: Some("London".to_owned()),
        ..Author::named("Alan Turing")
    };

    assert_eq!(authors("\"Ada Byron\""), std::slice::from_ref(&named));
    assert_eq!(
        authors("[\"Ada Byron\", \"Alan Turing\"]"),
        [named.clone(), Author::named("Alan Turing")]
    );
    assert_eq!(
        authors("[\"Ada Byron\", { name = \"Alan Turing\", affiliation = \"London\" }]"),
        [named, placed.clone()]
    );
    assert_eq!(
        authors("{ name = \"Alan Turing\", affiliation = \"London\" }"),
        [placed]
    );
}

#[test]
fn references_that_cannot_be_read_leave_citations_unresolved_and_say_so() {
    let copy = tempfile::tempdir().expect("a folder");
    copy_tree(&structure(), copy.path());
    let information = copy.path().join("+document.toml");
    let text = std::fs::read_to_string(&information).expect("read");
    let elsewhere = text
        .lines()
        .map(|line| {
            if line.trim_start().starts_with("references") {
                "references = \"/nowhere/on/this/device/+library.toml\"".to_owned()
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(&information, elsewhere).expect("written");

    let document = Document::open(copy.path(), None).expect("it opens all the same");
    assert!(document.bibliography.is_none());
    assert!(
        document
            .issues
            .iter()
            .any(|issue| slashed(&issue.message).contains("/nowhere/on/this/device")),
        "{:?}",
        document.issues
    );
}

#[test]
fn a_paper_in_several_notes_sets_each_note_as_a_section_and_numbers_them_through() {
    use beresta::document::model::Text;

    let root = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| std::fs::write(root.path().join(name), text).unwrap();
    std::fs::create_dir(root.path().join(".beresta")).unwrap();
    write(
        "+document.toml",
        "[document]\nprofile = \"article\"\ntitle = \"A Review\"\n",
    );
    write("0. Abstract.md", "::: abstract\nWe review.\n:::\n");
    write("1. Introduction.md", "# Introduction\n\n## Background\n");
    write("2. Methods.md", "## Methods\n\n### Detail\n");
    write("a. Notation.md", "# Notation\n\n$$\na = b\n$$\n");
    let document = Document::open(root.path(), None).unwrap();
    let text = Text::read(&document).unwrap();
    let headings = |name: &str| -> Vec<String> {
        let note = text
            .notes
            .iter()
            .find(|note| note.place.relative.ends_with(name))
            .unwrap();
        note.numbers.headings.values().cloned().collect()
    };
    let offsets: Vec<usize> = text
        .notes
        .iter()
        .map(|note| note.place.heading_offset)
        .collect();

    assert_eq!(headings("1. Introduction.md"), ["1. ", "1.1. "]);
    assert_eq!(headings("2. Methods.md"), ["2. ", "2.1. "]);
    assert_eq!(headings("a. Notation.md"), ["Appendix A. "]);
    assert_eq!(offsets[1..], [1, 0, 1]);
}

#[test]
fn a_note_built_in_place_keeps_its_page_and_alone_starts_over() {
    use beresta::build::{Standing, lay_out_as};
    use beresta::document::layout::pages::Item;

    let root = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| std::fs::write(root.path().join(name), text).unwrap();
    std::fs::create_dir(root.path().join(".beresta")).unwrap();
    write(
        "+document.toml",
        "[document]\nprofile = \"article\"\ntitle = \"A Review\"\n",
    );
    let filler = "Words enough to fill a line of the page and then some more. ".repeat(60);
    write(
        "1. Introduction.md",
        &format!("# Introduction\n\n{filler}\n\n{filler}\n"),
    );
    write("2. Methods.md", "# Methods\n\n$$\na = b\n$$\n");
    let methods = root.path().join("2. Methods.md");
    let texts = |pages: &[beresta::document::layout::pages::Page]| -> Vec<String> {
        pages
            .iter()
            .flat_map(|page| page.items.iter())
            .filter_map(|item| match item {
                Item::Text { run, .. } => Some(run.text.to_string()),
                _ => None,
            })
            .collect()
    };

    let in_place = lay_out_as(&methods, None, Standing::InDocument).unwrap();
    let alone = lay_out_as(&methods, None, Standing::Alone).unwrap();
    let in_place_texts = texts(&in_place.pages);
    let alone_texts = texts(&alone.pages);

    // In place: section 2, on the page it falls on in the whole.
    assert!(
        in_place_texts.iter().any(|text| text == "2."),
        "{in_place_texts:?}"
    );
    assert!(
        in_place_texts.iter().any(|text| text == "2"),
        "page 2: {in_place_texts:?}"
    );
    // Alone: its # the title, unnumbered, on page 1.
    assert!(
        !alone_texts.iter().any(|text| text == "2."),
        "{alone_texts:?}"
    );
    assert!(
        alone_texts.iter().any(|text| text == "1"),
        "page 1: {alone_texts:?}"
    );
}

/// A project holding the root's document, two papers each a document of
/// its own, and a project of its own within it.
fn project_of_documents() -> tempfile::TempDir {
    let root = tempfile::tempdir().expect("it is there");
    let write = |name: &str, text: &str| {
        let path = root.path().join(name);
        std::fs::create_dir_all(path.parent().expect("it is there")).expect("it is there");
        std::fs::write(path, text).expect("it is there");
    };
    std::fs::create_dir(root.path().join(".beresta")).expect("it is there");
    write("Notebook/1. Ideas.md", "# Ideas\n");
    write(
        "Papers/1. First/+document.toml",
        "[document]\ntitle = \"The First\"\n",
    );
    write("Papers/1. First/1. Introduction.md", "# Introduction\n");
    write("Papers/1. First/+references.toml", "");
    write("Papers/2. Second/+document.toml", "[document]\n");
    write("Papers/2. Second/1. Start.md", "# Start\n");
    write("Elsewhere/.beresta/project.toml", "");
    write("Elsewhere/1. Apart.md", "# Apart\n");

    root
}

#[test]
fn a_project_holds_a_document_in_each_folder_with_a_document_file() {
    let root = project_of_documents();
    let documents = beresta::project::documents(root.path());
    assert_eq!(
        documents,
        [
            PathBuf::new(),
            PathBuf::from("Papers/1. First"),
            PathBuf::from("Papers/2. Second"),
        ],
        "the root's, then each paper's, and none of the project within"
    );

    // The root's document holds what no other document does.
    let whole = Document::open(root.path(), None).expect("it is there");
    assert_eq!(note_paths(&whole), ["Notebook/1. Ideas.md"]);

    // A note opens the document around it, its paths still from the root.
    let first = Document::open(
        &root.path().join("Papers/1. First/1. Introduction.md"),
        None,
    )
    .expect("it is there");
    assert_eq!(first.base, PathBuf::from("Papers/1. First"));
    assert_eq!(note_paths(&first), ["Papers/1. First/1. Introduction.md"]);
    assert_eq!(first.title(), "The First");
    let second = Document::open(&root.path().join("Papers/2. Second"), None).expect("it is there");
    assert_eq!(
        second.title(),
        "Second",
        "titled by its folder when untitled"
    );
    assert_eq!(
        find_root(&root.path().join("Papers/2. Second/1. Start.md")).expect("it is there"),
        first.project.root
    );

    // The project within keeps its own notes.
    let apart =
        Document::open(&root.path().join("Elsewhere/1. Apart.md"), None).expect("it is there");
    assert_eq!(note_paths(&apart), ["1. Apart.md"]);
}

#[test]
fn a_project_within_another_keeps_its_own_history_and_is_found_for_sync() {
    let root = project_of_documents();
    let left = beresta::history::scan::unsynced(root.path()).expect("it is there");
    assert!(
        left.iter().any(|(path, rule)| path == "Elsewhere"
            && *rule == beresta::project::unsynced::Rule::OwnProject),
        "{left:?}"
    );
    let found = beresta::history::projects::projects(root.path());
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[1].ends_with("Elsewhere"), "{found:?}");
}

#[test]
fn a_project_within_a_project_is_a_problem_of_both() {
    let root = project_of_documents();
    let messages = |start: &Path| -> Vec<String> {
        let document = Document::open(start, None).expect("it opens");
        let text = beresta::document::model::Text::read(&document).expect("it reads");
        beresta::problems::of(&document, &text)
            .into_iter()
            .map(|issue| format!("{}: {}", issue.origin, issue.message))
            .collect()
    };

    let outer = messages(root.path());
    assert!(
        outer
            .iter()
            .any(|message| message.contains("Elsewhere: is a project within the project")),
        "{outer:?}"
    );
    let inner = messages(&root.path().join("Elsewhere/1. Apart.md"));
    assert!(
        inner
            .iter()
            .any(|message| message.contains("lies within the project")),
        "{inner:?}"
    );
}

#[test]
fn a_link_that_leads_to_no_note_is_a_problem() {
    let root = tempfile::tempdir().expect("a folder");
    std::fs::create_dir_all(root.path().join(".beresta/profiles")).expect("made");
    std::fs::create_dir_all(root.path().join("Notes")).expect("made");
    std::fs::write(
        root.path().join("1. One.md"),
        "# One\n\n[[Two]], [[Notes/Aside]], [[Three|shown]], and `[[Code]]`.\n",
    )
    .expect("written");
    std::fs::write(root.path().join("2. Two.md"), "# Two\n").expect("written");
    std::fs::write(root.path().join("Notes/Aside.md"), "# Aside\n").expect("written");

    let document = Document::open(root.path(), None).expect("it opens");
    let text = beresta::document::model::Text::read(&document).expect("it reads");
    let broken: Vec<String> = beresta::problems::of(&document, &text)
        .into_iter()
        .filter(|issue| issue.message.contains("leads to no note"))
        .map(|issue| issue.message)
        .collect();
    assert_eq!(
        broken,
        ["the link [[Three]] leads to no note of the project"]
    );
}

#[test]
fn a_document_kept_in_an_auxiliary_folder_holds_its_notes() {
    let root = tempfile::tempdir().expect("a folder");
    let sample = root.path().join("+samples/Sample");
    std::fs::create_dir_all(root.path().join(".beresta")).expect("made");
    std::fs::create_dir_all(sample.join("_drafts")).expect("made");
    std::fs::write(
        sample.join("+document.toml"),
        "[document]\ntitle = \"Sample\"\n",
    )
    .expect("written");
    std::fs::write(sample.join("1. First.md"), "# First\n").expect("written");
    std::fs::write(sample.join("2. Second.md"), "# Second\n").expect("written");
    std::fs::write(sample.join("_drafts/Draft.md"), "# Draft\n").expect("written");
    std::fs::write(root.path().join("1. Main.md"), "# Main\n").expect("written");

    let document = Document::open(&sample, None).expect("it opens");
    assert_eq!(
        note_paths(&document),
        [
            "+samples/Sample/1. First.md",
            "+samples/Sample/2. Second.md"
        ]
    );
    let around = Document::open(root.path(), None).expect("it opens");
    assert_eq!(note_paths(&around), ["1. Main.md"]);
}

#[test]
fn a_notebook_holds_notes_each_a_document_of_its_own() {
    let root = tempfile::tempdir().expect("a folder");
    let notebook = root.path().join("Notebook");
    std::fs::create_dir_all(root.path().join(".beresta")).expect("made");
    std::fs::create_dir_all(&notebook).expect("made");
    std::fs::write(
        notebook.join("+document.toml"),
        "[document]\nnotebook = true\n",
    )
    .expect("written");
    for (name, label) in [("Fibers", "a"), ("Wilson Loops", "b")] {
        std::fs::write(
            notebook.join(format!("{name}.md")),
            format!("# {name}\n\n$$\nx = 1\n$$ {{#{label}}}\n"),
        )
        .expect("written");
    }
    let second = notebook.join("Wilson Loops.md");

    let whole = Document::open(&notebook, None).expect("it opens");
    assert_eq!(whole.notes.len(), 2);
    let alone = Document::open(&second, None).expect("it opens");
    assert_eq!(note_paths(&alone), ["Notebook/Wilson Loops.md"]);
    assert_eq!(alone.target(), second);
    assert_eq!(
        beresta::project::document_target(&second).ok(),
        Some(second.clone())
    );
    let first_number = |note: &Path, key: &str| {
        let document = Document::open(note, None).expect("it opens");
        let text = beresta::document::model::Text::read(&document).expect("it reads");
        text.references.get(key).cloned()
    };
    assert_eq!(
        first_number(&second, "eq:b"),
        first_number(&notebook.join("Fibers.md"), "eq:a"),
        "each note is numbered from its start"
    );
    let builds = beresta::build::build_each(&notebook, None, beresta::build::Standing::InDocument)
        .expect("it builds");
    let outputs: Vec<PathBuf> = builds.into_iter().map(|build| build.output).collect();
    assert_eq!(
        outputs,
        [
            notebook.join("Fibers.pdf"),
            notebook.join("Wilson Loops.pdf")
        ]
    );
}

#[test]
fn names_that_depart_from_the_grammar_are_problems_unless_a_notebook_holds_them() {
    let root = tempfile::tempdir().expect("a folder");
    std::fs::create_dir_all(root.path().join(".beresta")).expect("made");
    std::fs::create_dir_all(root.path().join("3. Three")).expect("made");
    for note in [
        "1. One.md",
        "1. Uno.md",
        "3. Three/1. Inner.md",
        "3. Three/II. Deep.md",
    ] {
        std::fs::write(root.path().join(note), "Text.\n").expect("written");
    }
    let problems = || -> Vec<String> {
        let document = Document::open(root.path(), None).expect("it opens");
        beresta::project::structure::problems(&document)
            .into_iter()
            .map(|issue| {
                let origin = Path::new(&issue.origin)
                    .strip_prefix(root.path())
                    .map_or_else(|_| issue.origin.clone(), |path| path.display().to_string());
                format!("{}: {}", slashed(&origin), issue.message)
            })
            .collect()
    };

    let found = problems();
    assert!(
        found
            .iter()
            .any(|problem| problem.starts_with("1. Uno.md: is chapter 1, as 1. One.md is")),
        "{found:?}"
    );
    assert!(
        found
            .iter()
            .any(|problem| problem.starts_with(": its chapters skip 2")),
        "{found:?}"
    );
    assert!(
        found
            .iter()
            .any(|problem| problem.starts_with("3. Three/II. Deep.md: is numbered as a Part")),
        "{found:?}"
    );
    assert_eq!(found.len(), 3, "{found:?}");

    std::fs::write(
        root.path().join("+document.toml"),
        "[document]\nnotebook = true\n",
    )
    .expect("written");
    assert_eq!(problems(), Vec::<String>::new());
}

#[test]
fn a_paper_in_a_project_is_built_as_its_own_document() {
    let root = project_of_documents();
    let paper = root.path().join("Papers/1. First");
    let laid_out = beresta::build::lay_out(&paper, None).expect("it is there");
    assert_eq!(laid_out.title, "The First");
    let notes: Vec<_> = laid_out
        .pages
        .iter()
        .flat_map(|page| page.marks.iter().map(|mark| mark.written.note.clone()))
        .collect();
    assert!(
        notes.iter().all(|note| note.starts_with("Papers/1. First")) && !notes.is_empty(),
        "{notes:?}"
    );
}
