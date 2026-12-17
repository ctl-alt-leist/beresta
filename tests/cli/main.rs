//! The `pinax` command, run as the writer runs it.

use std::path::PathBuf;
use std::process::{Command, Output};

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn pinax(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_pinax"))
        .args(arguments)
        .current_dir(repository())
        .output()
        .expect("the pinax command runs")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn toc_prints_the_outline_with_roles() {
    let output = pinax(&["toc", "tests/projects/structure"]);
    let expected = "\
A Study of Quantum Field Theory

i. Preface                                               front matter
I. Foundations                                           part
  1. Introduction                                        chapter
    1. Historical Context
    2. Motivation and Scope
  2. Quantum Field Theory                                chapter
    1. Mathematical Foundations
    2. Feynman Diagrams
II. Frontiers                                            part
  3. Black Holes                                         chapter
    1. Thermodynamic Properties
    2. Information Paradox
    3. Toy Models                                        sub-chapter
      1. Two-Dimensional Gravity
A. Mathematical Reference                                appendix A
  1. Useful Integrals
";

    assert!(output.status.success());
    assert_eq!(stdout(&output), expected);
}

#[test]
fn toc_depth_limits_how_deep_directories_open() {
    let output = pinax(&["toc", "tests/projects/structure", "--depth", "1"]);
    let lines: Vec<String> = stdout(&output).lines().skip(2).map(str::to_owned).collect();

    assert_eq!(lines.len(), 4);
    assert!(lines.iter().all(|line| !line.starts_with(' ')));
}

#[test]
fn files_lists_the_notes_from_any_path_inside_the_project() {
    let output = pinax(&["files", "docs/+sample/The Gauge Principle/1. Fibers.md"]);
    let files = stdout(&output);

    assert_eq!(files.lines().count(), 11);
    assert_eq!(
        files.lines().next(),
        Some("The Gauge Principle/1. Fibers.md")
    );
}

#[test]
fn check_passes_on_a_clean_project() {
    let project = tempfile::tempdir().expect("a temporary directory");
    std::fs::create_dir_all(project.path().join(".pinax/profiles")).expect("the project directory");
    std::fs::write(
        project.path().join("1. Note.md"),
        "# Note\n\nA paragraph.\n\n| a | b |\n| --- | --- |\n| 1 | 2 |\n",
    )
    .expect("the note");
    let path = project.path().to_string_lossy().into_owned();
    assert!(
        !pinax(&["check", &path]).status.success(),
        "the table is not aligned"
    );
    assert!(pinax(&["format", &path]).status.success());

    assert!(pinax(&["check", &path]).status.success());
}

#[test]
fn the_sample_has_no_problems_but_those_of_its_layout() {
    let output = pinax(&["check", "docs/+sample"]);
    let layout = [
        "names no width",
        "columns do not line up",
        "lone \\\\",
        "two relations on one line",
        "runs past 80 characters; wrap it before an operator",
    ];
    let text = stdout(&output);
    let problems: Vec<&str> = text.lines().filter(|line| line.starts_with("  ")).collect();

    assert!(
        problems
            .iter()
            .all(|line| layout.iter().any(|kind| line.contains(kind))),
        "{text}"
    );
}

#[test]
fn check_fails_when_a_reference_names_nothing() {
    let project = tempfile::tempdir().expect("a temporary directory");
    std::fs::create_dir_all(project.path().join(".pinax/profiles")).expect("the project directory");
    std::fs::write(
        project.path().join("1. Note.md"),
        "# Note\n\nAs [@eq:missing] shows.\n\n$$\na = b\n$$ {#present  numbered = true}\n\nBy [@eq:present].\n",
    )
    .expect("the note");
    let path = project.path().to_string_lossy().into_owned();
    let output = pinax(&["check", &path]);

    assert!(!output.status.success());
    assert!(stdout(&output).contains("1. Note.md:3: nothing in the document is named eq:missing"));
    assert!(!stdout(&output).contains("eq:present"));
}

#[test]
fn check_fails_when_the_configuration_has_problems() {
    let project = tempfile::tempdir().expect("a temporary directory");
    std::fs::create_dir_all(project.path().join(".pinax/profiles")).expect("the project directory");
    std::fs::write(
        project.path().join(".pinax/profiles/article.toml"),
        "[output.pdf]\nengine = \"weasyprint\"\n",
    )
    .expect("the profile");
    let path = project.path().to_string_lossy().into_owned();
    let output = pinax(&["check", &path]);

    assert!(!output.status.success());
    assert!(stdout(&output).contains(".pinax/profiles/article.toml: output is not read by pinax"));
}

#[test]
fn a_path_outside_any_project_is_an_error() {
    let output = pinax(&["toc", "/"]);

    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("not inside a pinax project"));
}

#[test]
fn as_names_a_profile_that_must_exist() {
    let output = pinax(&["profiles", "docs/+sample", "--as", "journal"]);

    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("no profile named journal"));
}

#[test]
fn build_writes_the_pdf_beside_the_directory_built() {
    let parent = tempfile::tempdir().expect("a temporary directory");
    let project = parent.path().join("Book");
    let chapter = project.join("1. Start");
    std::fs::create_dir_all(project.join(".pinax/profiles")).expect("the project directory");
    std::fs::create_dir(&chapter).expect("the chapter");
    std::fs::write(chapter.join("1. Note.md"), "# Note\n\nSome text.\n").expect("the note");

    let whole = pinax(&["build", &project.to_string_lossy()]);
    let part = pinax(&["build", &chapter.to_string_lossy()]);

    assert!(
        whole.status.success(),
        "{}",
        String::from_utf8_lossy(&whole.stderr)
    );
    assert!(
        part.status.success(),
        "{}",
        String::from_utf8_lossy(&part.stderr)
    );
    let pdf = std::fs::read(parent.path().join("Book.pdf")).expect("the book's PDF");
    assert!(pdf.starts_with(b"%PDF"));
    assert!(project.join("1. Start.pdf").is_file());
    assert!(!project.join("1. Start.pdf.partial").exists());
}

fn pinax_in(directory: &std::path::Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_pinax"))
        .args(arguments)
        .current_dir(directory)
        .output()
        .expect("the pinax command runs")
}

#[test]
fn history_names_restores_and_syncs_a_project() {
    let place = tempfile::tempdir().expect("a temporary directory");
    let desk = place.path().join("desk");
    let pad = place.path().join("pad");
    let cloud = place.path().join("cloud");
    for root in [&desk, &pad] {
        std::fs::create_dir_all(root.join(".pinax/profiles")).expect("a project");
    }
    let note = desk.join("1. Fibers.md");
    std::fs::write(&note, "Draft.\n").expect("written");

    let named = pinax_in(&desk, &["history", "--name", "first draft"]);
    assert!(stdout(&named).starts_with("named "), "{}", stdout(&named));

    std::fs::write(&note, "Rewritten.\n").expect("written");
    let restored = pinax_in(&desk, &["restore", "first draft", "1. Fibers.md"]);
    assert_eq!(
        stdout(&restored).lines().nth(1),
        Some("  1. Fibers.md"),
        "{}",
        stdout(&restored)
    );
    assert_eq!(std::fs::read_to_string(&note).expect("read"), "Draft.\n");

    let listed = stdout(&pinax_in(&desk, &["history", "--file", "1. Fibers.md"]));
    assert_eq!(listed.lines().count(), 3, "{listed}");
    assert!(listed.contains("\"first draft\""), "{listed}");

    let cloud_text = cloud.to_string_lossy().into_owned();
    let sent = pinax_in(&desk, &["sync", "--to", &cloud_text]);
    assert!(sent.status.success(), "{}", stdout(&sent));
    let received = pinax_in(&pad, &["sync", "--to", &cloud_text]);
    assert!(
        stdout(&received).contains("wrote 1 files"),
        "{}",
        stdout(&received)
    );
    assert_eq!(
        std::fs::read_to_string(pad.join("1. Fibers.md")).expect("read"),
        "Draft.\n"
    );
}
