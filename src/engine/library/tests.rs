use super::*;
use crate::files::{CATALOG_FILE, GROUPS_FILE, REFERENCES_FILE, VOCABULARY_FILE};

const CATALOG: &str = r#"# The catalog.

[[papers]]
handle = "page-1993"
file = "Articles/page.pdf"
year = 1993
title = "Information in Black Hole Radiation"
authors = "Don N. Page"
publication = "Physical Review Letters 71"
arxiv = ""
area = "holography"
kind = "article"
tags = ["page-curve", "black-hole-information"]

[[papers]]
handle = "dirac-1930"
year = 1930
title = "The Principles of Quantum Mechanics"
authors = "Paul A. M. Dirac"
area = "quantum-mechanics"
kind = "book"
tags = ["early-quantum-theory"]

[[papers]]
handle = "ryu-takayanagi-2006"
file_name = "Articles/rt.pdf"
year = "2006"
title = "Holographic Derivation of Entanglement Entropy from AdS/CFT"
authors = "Shinsei Ryu, Tadashi Takayanagi"
area = "holography"
kind = "article"
tags = ["holographic-entanglement", "page-curve"]
"#;

const VOCABULARY: &str = r#"
[areas]
holography = "Holography."
quantum-mechanics = "Quantum mechanics."

[kinds]
article = "A paper."
book = "A book."

[tags]
page-curve = "The Page curve."
black-hole-information = "Information."
holographic-entanglement = "Entanglement."
early-quantum-theory = "The old quantum theory."
"#;

/// A library in a fresh folder: the catalog above, its vocabulary, and the
/// two files it names, with one file it does not.
fn library() -> (tempfile::TempDir, Library) {
    let folder = tempfile::tempdir().expect("a folder");
    let root = folder.path();
    fs::create_dir_all(root.join(".beresta")).expect("made");
    fs::create_dir_all(root.join("Articles")).expect("made");
    fs::create_dir_all(root.join("_old")).expect("made");
    fs::write(root.join(".beresta/library.toml"), "[names]\n").expect("written");
    fs::write(root.join(CATALOG_FILE), CATALOG).expect("written");
    fs::write(root.join(VOCABULARY_FILE), VOCABULARY).expect("written");
    for name in [
        "Articles/page.pdf",
        "Articles/rt.pdf",
        "Articles/stray.pdf",
        "_old/kept.pdf",
        "notes.txt",
    ] {
        fs::write(root.join(name), name).expect("written");
    }
    let library = Library::open(root).expect("a library");

    (folder, library)
}

fn handles(works: &[&Work]) -> Vec<String> {
    works.iter().map(|work| work.handle.clone()).collect()
}

fn strings(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

#[test]
fn a_folder_is_a_library_only_by_its_library_file() {
    let (folder, library) = library();
    assert!(is_library(folder.path()));
    assert_eq!(library.works.len(), 3);
    assert_eq!(library.pattern, names::DEFAULT_PATTERN);
    let plain = tempfile::tempdir().expect("a folder");
    fs::create_dir_all(plain.path().join(".beresta")).expect("made");
    assert!(!is_library(plain.path()));
    assert!(matches!(
        Library::open(plain.path()),
        Err(LibraryError::NotALibrary(_))
    ));
}

#[test]
fn a_library_is_found_directly_inside_a_folder() {
    let outer = tempfile::tempdir().expect("a folder");
    let inner = outer.path().join("+Library");
    fs::create_dir_all(inner.join(".beresta")).expect("made");
    fs::create_dir_all(outer.path().join("A Project/.beresta")).expect("made");
    assert_eq!(find_in(outer.path()), None, "not yet a library");
    fs::write(inner.join(".beresta/library.toml"), "").expect("written");
    assert_eq!(find_in(outer.path()), Some(inner.clone()));
    assert_eq!(find_in(&inner), None);
}

#[test]
fn a_work_is_read_with_its_file_by_either_name_and_empty_fields_as_none() {
    let (_folder, library) = library();
    let page = library.work("page-1993").expect("there");
    assert_eq!(page.file.as_deref(), Some("Articles/page.pdf"));
    assert_eq!(page.arxiv, None, "an empty field is none");
    assert_eq!(page.year.as_deref(), Some("1993"));
    let rt = library.work("ryu-takayanagi-2006").expect("there");
    assert_eq!(
        rt.file.as_deref(),
        Some("Articles/rt.pdf"),
        "the old field name"
    );
    assert_eq!(rt.year.as_deref(), Some("2006"), "a year written as text");
    let dirac = library.work("dirac-1930").expect("there");
    assert_eq!(library.path_of(dirac), None, "no file");
    assert!(library.path_of(page).is_some());
}

#[test]
fn a_search_needs_every_word_every_tag_the_shelf_and_the_group() {
    let (_folder, mut library) = library();
    let find = |library: &Library, query: Query| handles(&library.find(&query));
    assert_eq!(
        find(&library, Query::default()),
        ["dirac-1930", "page-1993", "ryu-takayanagi-2006"],
        "oldest first"
    );
    let text = |text: &str| Query {
        text: text.to_owned(),
        ..Query::default()
    };
    assert_eq!(find(&library, text("ENTROPY ryu")), ["ryu-takayanagi-2006"]);
    assert_eq!(
        find(&library, text("takayanagi dirac")),
        Vec::<String>::new()
    );
    assert_eq!(find(&library, text("1993")), ["page-1993"]);
    assert_eq!(
        find(&library, text("page-curve")),
        ["page-1993", "ryu-takayanagi-2006"],
        "a tag is searched"
    );
    let tagged = Query {
        tags: strings(&["page-curve", "black-hole-information"]),
        ..Query::default()
    };
    assert_eq!(find(&library, tagged), ["page-1993"]);
    let books = Query {
        shelf: Shelf::Books,
        ..Query::default()
    };
    assert_eq!(find(&library, books), ["dirac-1930"]);
    let articles = Query {
        shelf: Shelf::Articles,
        ..Query::default()
    };
    assert_eq!(
        find(&library, articles),
        ["page-1993", "ryu-takayanagi-2006"]
    );
    library
        .make_group("Reading", &strings(&["ryu-takayanagi-2006", "dirac-1930"]))
        .expect("made");
    let grouped = Query {
        group: Some("Reading".to_owned()),
        ..Query::default()
    };
    assert_eq!(
        find(&library, grouped),
        ["dirac-1930", "ryu-takayanagi-2006"]
    );
}

#[test]
fn a_search_folds_accents() {
    let (folder, _) = library();
    let catalog = CATALOG.replace("Don N. Page", "Erwin Schrödinger");
    fs::write(folder.path().join(CATALOG_FILE), catalog).expect("written");
    let library = Library::open(folder.path()).expect("a library");
    let query = Query {
        text: "schrodinger".to_owned(),
        ..Query::default()
    };
    assert_eq!(handles(&library.find(&query)), ["page-1993"]);
}

#[test]
fn the_tags_among_works_are_counted_most_carried_first() {
    let (_folder, library) = library();
    let all = library.find(&Query::default());
    let tags = Library::tags_among(&all);
    assert_eq!(tags[0], ("page-curve".to_owned(), 2));
    assert_eq!(tags.len(), 4);
    assert_eq!(tags[1].0, "black-hole-information", "a tie goes by name");
}

#[test]
fn groups_are_made_added_to_taken_from_renamed_and_deleted_and_kept_in_their_file() {
    let (folder, mut library) = library();
    library
        .make_group("Page curve", &strings(&["page-1993"]))
        .expect("made");
    library
        .add_to_group(
            "Page curve",
            &strings(&["ryu-takayanagi-2006", "page-1993"]),
        )
        .expect("added");
    let reread = Library::open(folder.path()).expect("read again");
    assert_eq!(
        reread.groups,
        [Group {
            name: "Page curve".to_owned(),
            works: strings(&["page-1993", "ryu-takayanagi-2006"]),
        }],
        "a work already in it is not added twice"
    );
    library
        .remove_from_group("Page curve", &strings(&["page-1993"]))
        .expect("taken");
    library
        .rename_group("Page curve", "Islands")
        .expect("renamed");
    let reread = Library::open(folder.path()).expect("read again");
    assert_eq!(reread.groups[0].name, "Islands");
    assert_eq!(reread.groups[0].works, strings(&["ryu-takayanagi-2006"]));
    library.delete_group("Islands").expect("deleted");
    assert_eq!(Library::open(folder.path()).expect("read again").groups, []);
    assert!(
        folder.path().join("Articles/rt.pdf").is_file(),
        "no file goes with a group"
    );
}

#[test]
fn a_group_name_must_be_new_and_its_works_known() {
    let (_folder, mut library) = library();
    library.make_group("One", &[]).expect("made");
    assert!(matches!(
        library.make_group("One", &[]),
        Err(LibraryError::GroupName(_))
    ));
    assert!(matches!(
        library.make_group("  ", &[]),
        Err(LibraryError::GroupName(_))
    ));
    assert!(matches!(
        library.make_group("Two", &strings(&["nobody-2000"])),
        Err(LibraryError::NoWork(_))
    ));
    assert_eq!(library.groups.len(), 1, "a failed group is not kept");
    assert!(matches!(
        library.delete_group("Two"),
        Err(LibraryError::NoGroup(_))
    ));
    library.make_group("Two", &[]).expect("made");
    assert!(matches!(
        library.rename_group("Two", "One"),
        Err(LibraryError::GroupName(_))
    ));
    library.rename_group("Two", "Two").expect("its own name");
}

#[test]
fn files_no_entry_names_are_loose_leaving_out_scratch_and_other_files() {
    let (_folder, library) = library();
    assert_eq!(library.loose, ["Articles/stray.pdf"]);
}

#[test]
fn the_catalog_is_checked_against_its_files_vocabulary_and_groups() {
    let (folder, _) = library();
    let catalog = CATALOG
        .replace("\"Articles/rt.pdf\"", "\"Articles/gone.pdf\"")
        .replace(
            "[\"early-quantum-theory\"]",
            "[\"early-quantum-theory\", \"unheard-of\"]",
        )
        + "\n[[papers]]\nhandle = \"page-1993\"\ntitle = \"Again\"\n";
    fs::write(folder.path().join(CATALOG_FILE), catalog).expect("written");
    fs::write(
        folder.path().join(GROUPS_FILE),
        "[[groups]]\nname = \"G\"\nworks = [\"nobody-2000\"]\n",
    )
    .expect("written");
    let library = Library::open(folder.path()).expect("a library");
    let said: Vec<String> = library
        .issues
        .iter()
        .map(|issue| format!("{}: {}", issue.origin, issue.message))
        .collect();
    assert_eq!(
        said,
        [
            "dirac-1930: the tag unheard-of is not in the vocabulary",
            "ryu-takayanagi-2006: its file Articles/gone.pdf is not here",
            "page-1993: this handle appears more than once",
            "G: the group names nobody-2000, which is not in the catalog",
        ]
    );
}

#[test]
fn renames_follow_the_pattern_in_each_files_folder_and_skip_what_is_taken() {
    let (folder, library) = library();
    let (renames, issues) = library.renames(names::DEFAULT_PATTERN);
    assert_eq!(
        renames,
        [
            Rename {
                handle: "page-1993".to_owned(),
                from: "Articles/page.pdf".to_owned(),
                to: "Articles/1993_page_information-in-black-hole-radiation.pdf".to_owned(),
            },
            Rename {
                handle: "ryu-takayanagi-2006".to_owned(),
                from: "Articles/rt.pdf".to_owned(),
                to: "Articles/2006_ryu-takayanagi_holographic-derivation-of-entanglement-entropy-from-ads-cft.pdf"
                    .to_owned(),
            },
        ]
    );
    assert!(issues.is_empty(), "the book has no file to name");
    let (renames, issues) = library.renames("{handle}");
    assert_eq!(renames.len(), 2);
    assert_eq!(issues, []);
    fs::write(folder.path().join("Articles/page-1993.pdf"), "").expect("written");
    let (renames, issues) = library.renames("{handle}");
    assert_eq!(renames.len(), 1, "a name already there is not taken");
    assert!(
        issues[0].message.contains("is taken"),
        "{}",
        issues[0].message
    );
    let (renames, issues) = library.renames("{kind}");
    assert_eq!(renames.len(), 1, "two works would take one name");
    assert_eq!(issues.len(), 1);
}

#[test]
fn a_rename_moves_the_file_and_writes_its_new_path_keeping_the_catalog_as_written() {
    let (folder, mut library) = library();
    let (renames, _) = library.renames("{handle}");
    library.rename(&renames).expect("renamed");
    let root = folder.path();
    assert!(root.join("Articles/page-1993.pdf").is_file());
    assert!(!root.join("Articles/page.pdf").exists());
    assert!(root.join("Articles/ryu-takayanagi-2006.pdf").is_file());
    let catalog = fs::read_to_string(root.join(CATALOG_FILE)).expect("read");
    let expected = CATALOG
        .replace(
            "file = \"Articles/page.pdf\"",
            "file = \"Articles/page-1993.pdf\"",
        )
        .replace(
            "file_name = \"Articles/rt.pdf\"",
            "file = \"Articles/ryu-takayanagi-2006.pdf\"",
        );
    assert_eq!(catalog, expected, "only the two lines change");
    let reread = Library::open(root).expect("read again");
    assert!(reread.issues.is_empty(), "{:?}", reread.issues);
    assert_eq!(reread.loose, ["Articles/stray.pdf"]);
}

#[test]
fn a_rename_that_fails_keeps_the_ones_made_before_it() {
    let (folder, mut library) = library();
    let (mut renames, _) = library.renames("{handle}");
    renames[1].from = "Articles/missing.pdf".to_owned();
    assert!(library.rename(&renames).is_err());
    let reread = Library::open(folder.path()).expect("read again");
    assert_eq!(
        reread
            .work("page-1993")
            .and_then(|work| work.file.as_deref()),
        Some("Articles/page-1993.pdf")
    );
    assert_eq!(
        reread
            .work("ryu-takayanagi-2006")
            .and_then(|work| work.file.as_deref()),
        Some("Articles/rt.pdf")
    );
}

#[test]
fn a_file_is_written_into_an_entry_that_had_none_after_its_handle() {
    let (_folder, mut library) = library();
    library.set_file("dirac-1930", "Books/dirac.pdf");
    let entry = library.entry_text("dirac-1930").expect("there");
    assert!(
        entry.starts_with("[[papers]]\nhandle = \"dirac-1930\"\nfile = \"Books/dirac.pdf\"\n"),
        "{entry}"
    );
}

#[test]
fn an_entry_written_tightly_is_found_copied_and_given_its_file_in_place_of_an_old_name() {
    let folder = tempfile::tempdir().expect("a folder");
    fs::create_dir_all(folder.path().join(".beresta")).expect("the anchor");
    fs::write(folder.path().join(".beresta/library.toml"), "").expect("written");
    let catalog = "# Books.\n[[papers]]\nhandle=\"tight-2000\"\nyear = 2000  # first printing\nfile_name = \"old.pdf\"\n";
    fs::write(folder.path().join("+library.toml"), catalog).expect("written");
    let mut library = Library::open(folder.path()).expect("opened");
    let entry = library
        .entry_text("tight-2000")
        .expect("found however it is written");
    assert_eq!(
        entry,
        "[[papers]]\nhandle=\"tight-2000\"\nyear = 2000  # first printing\nfile_name = \"old.pdf\"\n"
    );
    library.set_file("tight-2000", "Books/tight.pdf");
    library.rename(&[]).expect("written");
    let written = fs::read_to_string(folder.path().join("+library.toml")).expect("read");
    assert_eq!(
        written,
        "# Books.\n[[papers]]\nhandle=\"tight-2000\"\nyear = 2000  # first printing\nfile = \"Books/tight.pdf\"\n"
    );
}

#[test]
fn the_pattern_is_kept_in_the_settings() {
    let (folder, mut library) = library();
    library.set_pattern("{handle}").expect("set");
    assert_eq!(
        Library::open(folder.path()).expect("read").pattern,
        "{handle}"
    );
    library.set_pattern("{year} {title}").expect("set again");
    let settings = fs::read_to_string(folder.path().join(".beresta/library.toml")).expect("read");
    assert_eq!(settings, "[names]\npattern = \"{year} {title}\"\n");
}

#[test]
fn an_entry_is_copied_into_references_once() {
    let (folder, library) = library();
    let references = folder.path().join("+references.toml");
    let entry = library.entry_text("page-1993").expect("there");
    assert!(entry.starts_with("[[papers]]\nhandle = \"page-1993\""));
    assert!(entry.ends_with("black-hole-information\"]\n"), "{entry}");
    assert!(add_reference(&references, "page-1993", &entry).expect("copied"));
    assert!(!add_reference(&references, "page-1993", &entry).expect("read"));
    let rt = library.entry_text("ryu-takayanagi-2006").expect("there");
    assert!(add_reference(&references, "ryu-takayanagi-2006", &rt).expect("copied"));
    let text = fs::read_to_string(&references).expect("read");
    assert_eq!(text, format!("{entry}\n{rt}"));
    assert_eq!(library.entry_text("nobody-2000"), None);
}

#[test]
fn citing_copies_the_entry_into_the_references_the_project_names() {
    let (_folder, library) = library();
    let project = tempfile::tempdir().expect("a folder");
    fs::write(
        project.path().join("+document.toml"),
        "[document]\nreferences = \"refs/works.toml\"\ntitle = \"T\"\n",
    )
    .expect("written");
    fs::create_dir_all(project.path().join("refs")).expect("made");
    assert!(library.cite(project.path(), "page-1993").expect("cited"));
    assert!(
        !library.cite(project.path(), "page-1993").expect("cited"),
        "once"
    );
    let copied = fs::read_to_string(project.path().join("refs/works.toml")).expect("read");
    assert_eq!(copied, library.entry_text("page-1993").expect("there"));
    assert!(matches!(
        library.cite(project.path(), "nobody-2000"),
        Err(LibraryError::NoWork(_))
    ));
}

#[test]
fn citing_in_a_project_that_names_no_references_gives_it_a_file_and_names_it() {
    let (_folder, library) = library();
    let project = tempfile::tempdir().expect("a folder");
    let document = project.path().join("+document.toml");
    fs::write(&document, "[document]\ntitle = \"T\"\n").expect("written");
    assert!(library.cite(project.path(), "dirac-1930").expect("cited"));
    assert_eq!(
        fs::read_to_string(&document).expect("read"),
        "[document]\nreferences = \"+references.toml\"\ntitle = \"T\"\n"
    );
    assert!(project.path().join(REFERENCES_FILE).is_file());
    let bare = tempfile::tempdir().expect("a folder");
    assert!(library.cite(bare.path(), "dirac-1930").expect("cited"));
    assert_eq!(
        fs::read_to_string(bare.path().join("+document.toml")).expect("read"),
        "[document]\nreferences = \"+references.toml\"\n"
    );
}

#[test]
fn citing_in_a_document_adds_to_the_nearest_references_of_its_project() {
    let (_folder, library) = library();
    let project = tempfile::tempdir().expect("a folder");
    fs::create_dir_all(project.path().join(".beresta")).expect("made");
    let paper = project.path().join("Papers/1. First");
    fs::create_dir_all(&paper).expect("made");
    fs::write(paper.join("+document.toml"), "[document]\n").expect("written");
    fs::write(project.path().join(REFERENCES_FILE), "").expect("written");
    assert!(library.cite(&paper, "dirac-1930").expect("cited"));
    assert!(
        fs::read_to_string(project.path().join(REFERENCES_FILE))
            .expect("read")
            .contains("dirac-1930"),
        "the project's references take it"
    );
    assert!(
        !paper.join(REFERENCES_FILE).exists(),
        "the paper makes none of its own"
    );
    assert_eq!(
        fs::read_to_string(paper.join("+document.toml")).expect("read"),
        "[document]\n",
        "nor names one"
    );
    let found = crate::project::Document::open(&paper, None).expect("opened");
    assert!(
        found
            .bibliography
            .is_some_and(|bibliography| bibliography.get("dirac-1930").is_some()),
        "and reads it as its own"
    );
}

#[test]
fn a_work_kept_outside_the_library_is_found_where_it_is_kept_and_never_renamed() {
    let (folder, _library) = library();
    let outside = tempfile::tempdir().expect("a folder");
    let kept = outside.path().join("dirac.pdf");
    fs::write(&kept, "kept").expect("written");
    let catalog = CATALOG.replacen(
        "handle = \"dirac-1930\"\n",
        &format!(
            "handle = \"dirac-1930\"\nfile = {:?}\nlocal = false\n",
            kept.display().to_string()
        ),
        1,
    );
    fs::write(folder.path().join(CATALOG_FILE), &catalog).expect("written");
    let library = Library::open(folder.path()).expect("a library");
    let dirac = library.work("dirac-1930").expect("there");
    assert!(dirac.is_kept_elsewhere);
    assert!(
        !library.work("page-1993").expect("there").is_kept_elsewhere,
        "local by default"
    );
    assert_eq!(library.path_of(dirac), Some(kept.clone()));
    assert!(library.issues.is_empty(), "{:?}", library.issues);
    let (renames, _) = library.renames("{handle}");
    assert!(renames.iter().all(|rename| rename.handle != "dirac-1930"));

    let named_within = CATALOG.replacen(
        "handle = \"page-1993\"\n",
        "handle = \"page-1993\"\nlocal = false\n",
        1,
    );
    fs::write(folder.path().join(CATALOG_FILE), named_within).expect("written");
    let library = Library::open(folder.path()).expect("a library");
    assert_eq!(
        library.path_of(library.work("page-1993").expect("there")),
        None,
        "kept elsewhere, so not looked for within"
    );
    assert_eq!(library.issues.len(), 1);

    fs::write(folder.path().join(CATALOG_FILE), &catalog).expect("written");
    fs::remove_file(&kept).expect("removed");
    let library = Library::open(folder.path()).expect("a library");
    assert_eq!(
        library.issues.len(),
        1,
        "a file kept elsewhere and gone is said"
    );
}

#[test]
fn a_file_kept_elsewhere_is_named_from_home_or_by_its_whole_path() {
    let home = Path::new("/home/writer");
    assert_eq!(
        elsewhere_at("~/Desktop/a.pdf", Some(home)),
        Some(home.join("Desktop/a.pdf"))
    );
    assert_eq!(elsewhere_at("~/Desktop/a.pdf", None), None);
    // A whole path as the system writes one: Windows's begins with a drive.
    let kept = if cfg!(windows) {
        "C:\\kept\\a.pdf"
    } else {
        "/kept/a.pdf"
    };
    assert_eq!(elsewhere_at(kept, Some(home)), Some(PathBuf::from(kept)));
    assert_eq!(elsewhere_at("Articles/a.pdf", Some(home)), None);
}
