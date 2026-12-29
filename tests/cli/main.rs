//! The `beresta` command, run as the writer runs it.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn beresta(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_beresta"))
        .args(arguments)
        .current_dir(repository())
        .output()
        .expect("the beresta command runs")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// `text` with its paths' separators written `/`: the command prints a path
/// as the system writes it, `\` on Windows.
fn slashed(text: &str) -> String {
    text.replace('\\', "/")
}

#[test]
fn move_renumbers_what_it_leaves_and_joins_and_mends_the_links() {
    let folder = tempfile::tempdir().expect("a folder");
    let root = folder.path();
    std::fs::create_dir_all(root.join(".beresta")).expect("made");
    std::fs::write(root.join("1. One.md"), "See [[3. Three]].\n").expect("written");
    std::fs::write(root.join("2. Two.md"), "Two.\n").expect("written");
    std::fs::write(root.join("3. Three.md"), "Three.\n").expect("written");
    let run = |arguments: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_beresta"))
            .args(arguments)
            .current_dir(root)
            .output()
            .expect("the beresta command runs")
    };

    let moved = run(&["move", "3. Three.md", ".", "--at", "1"]);
    assert!(
        moved.status.success(),
        "{}",
        String::from_utf8_lossy(&moved.stderr)
    );
    assert_eq!(
        stdout(&moved),
        "1. One.md → 2. One.md\n2. Two.md → 3. Two.md\n3. Three.md → 1. Three.md\n\
         mended the links in 2. One.md\n"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("2. One.md")).expect("read"),
        "See [[1. Three]].\n"
    );
    std::fs::rename(root.join("3. Two.md"), root.join("5. Two.md")).expect("renamed");
    let renumbered = run(&["renumber"]);
    assert_eq!(stdout(&renumbered), "5. Two.md → 3. Two.md\n");
    let renamed = run(&["rename", "1. Three.md", "1. Third"]);
    assert_eq!(
        stdout(&renamed),
        "1. Three.md → 1. Third.md\nmended the links in 2. One.md\n"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("2. One.md")).expect("read"),
        "See [[1. Third]].\n"
    );
}

#[test]
fn format_writes_a_note_from_another_system_in_the_one_form() {
    let folder = tempfile::tempdir().expect("a folder");
    let root = folder.path();
    std::fs::create_dir_all(root.join(".beresta")).expect("made");
    let note = root.join("1. Note.md");
    std::fs::write(&note, b"\xEF\xBB\xBF# Note\r\n\r\nA line.\r\n").expect("written");

    let formatted = Command::new(env!("CARGO_BIN_EXE_beresta"))
        .args(["format", "."])
        .current_dir(root)
        .output()
        .expect("the beresta command runs");
    assert!(
        formatted.status.success(),
        "{}",
        String::from_utf8_lossy(&formatted.stderr)
    );
    assert_eq!(std::fs::read(&note).expect("read"), b"# Note\n\nA line.\n");
}

#[test]
fn format_composes_a_name_written_decomposed_and_mends_the_links_to_it() {
    let folder = tempfile::tempdir().expect("a folder");
    let root = folder.path();
    std::fs::create_dir_all(root.join(".beresta")).expect("made");
    // \u{301}: the accent written apart from its letter, as older Macs did.
    let chapter = root.join("1. Poincare\u{301}");
    std::fs::create_dir_all(&chapter).expect("made");
    std::fs::write(chapter.join("1. Groups.md"), "# Groups\n\nA line.\n").expect("written");
    std::fs::write(
        root.join("2. Links.md"),
        "# Links\n\nSee [[1. Poincare\u{301}/1. Groups]].\n",
    )
    .expect("written");

    let formatted = Command::new(env!("CARGO_BIN_EXE_beresta"))
        .args(["format", "."])
        .current_dir(root)
        .output()
        .expect("the beresta command runs");
    assert!(
        formatted.status.success(),
        "{}",
        String::from_utf8_lossy(&formatted.stderr)
    );
    let names: Vec<String> = std::fs::read_dir(root)
        .expect("read")
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("1."))
        .collect();
    assert_eq!(names, ["1. Poincar\u{e9}"]);
    assert_eq!(
        std::fs::read_to_string(root.join("2. Links.md")).expect("read"),
        "# Links\n\nSee [[1. Poincar\u{e9}/1. Groups]].\n"
    );
}

#[test]
fn new_makes_a_note_at_its_number_renumbering_the_names_after_it() {
    let folder = tempfile::tempdir().expect("a folder");
    let root = folder.path();
    std::fs::create_dir_all(root.join(".beresta")).expect("made");
    std::fs::write(root.join("1. One.md"), "x\n").expect("written");
    std::fs::write(root.join("2. Two.md"), "See [[2. Two]].\n").expect("written");
    let new = |arguments: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_beresta"))
            .arg("new")
            .args(arguments)
            .current_dir(root)
            .output()
            .expect("the beresta command runs")
    };

    let made = new(&["2. Groups"]);
    assert_eq!(
        stdout(&made),
        "made 2. Groups.md\n2. Two.md → 3. Two.md\nmended the links in 3. Two.md\n"
    );
    assert!(new(&["Figures", "--folder"]).status.success());
    assert!(
        !new(&["Figures", "--folder"]).status.success(),
        "it is there"
    );
    let mut names: Vec<String> = std::fs::read_dir(root)
        .expect("read")
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| !name.starts_with('.'))
        .collect();
    names.sort();
    assert_eq!(names, ["1. One.md", "2. Groups.md", "3. Two.md", "Figures"]);
    assert_eq!(
        std::fs::read_to_string(root.join("3. Two.md")).expect("read"),
        "See [[3. Two]].\n"
    );
}

#[test]
fn settings_shows_sets_and_resets_the_devices_folders() {
    let config = tempfile::tempdir().expect("a folder");
    let projects = tempfile::tempdir().expect("a folder");
    let settings = |arguments: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_beresta"))
            .arg("settings")
            .args(arguments)
            .env("BERESTA_CONFIG_DIR", config.path())
            .output()
            .expect("the beresta command runs")
    };
    let folder = projects.path().display().to_string();

    let set = settings(&["--projects-folder", &folder]);
    assert!(stdout(&set).contains(&format!("Projects folder  {folder}\n")));
    let written: toml::Table = std::fs::read_to_string(config.path().join("sync.toml"))
        .expect("saved")
        .parse()
        .expect("TOML");
    // A folder within the home folder is written from `~`, as Windows's
    // temporary folders are.
    let projects_written = written
        .get("projects")
        .and_then(toml::Value::as_str)
        .map(PathBuf::from)
        .expect("the projects folder");
    let within_home = projects_written
        .strip_prefix("~")
        .unwrap_or(&projects_written);
    assert!(
        projects.path().ends_with(within_home),
        "{}",
        projects_written.display()
    );
    assert!(
        !settings(&["--sync-folder", "/no/such/folder"])
            .status
            .success()
    );
    let reset = settings(&["--reset", "projects-folder"]);
    assert!(stdout(&reset).contains("(default)\n"));
}

#[test]
fn toc_prints_the_outline_with_roles() {
    let output = beresta(&["toc", "tests/projects/structure"]);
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
    let output = beresta(&["toc", "tests/projects/structure", "--depth", "1"]);
    let lines: Vec<String> = stdout(&output).lines().skip(2).map(str::to_owned).collect();

    assert_eq!(lines.len(), 4);
    assert!(lines.iter().all(|line| !line.starts_with(' ')));
}

#[test]
fn files_lists_the_notes_from_any_path_inside_the_project() {
    let output = beresta(&[
        "files",
        "tests/projects/pendulum/The Pendulum/1. The Simple Pendulum.md",
    ]);
    let files = stdout(&output);

    assert_eq!(files.lines().count(), 5);
    assert_eq!(
        files.lines().next().map(slashed).as_deref(),
        Some("The Pendulum/1. The Simple Pendulum.md")
    );
}

#[test]
fn check_passes_on_a_clean_project() {
    let project = tempfile::tempdir().expect("a temporary directory");
    std::fs::create_dir_all(project.path().join(".beresta/profiles"))
        .expect("the project directory");
    std::fs::write(
        project.path().join("1. Note.md"),
        "# Note\n\nA paragraph.\n\n| a | b |\n| --- | --- |\n| 1 | 2 |\n",
    )
    .expect("the note");
    let path = project.path().to_string_lossy().into_owned();
    assert!(
        !beresta(&["check", &path]).status.success(),
        "the table is not aligned"
    );
    assert!(beresta(&["format", &path]).status.success());

    assert!(beresta(&["check", &path]).status.success());
}

#[test]
fn check_and_format_on_a_project_reach_every_document_in_it() {
    let project = tempfile::tempdir().expect("a temporary directory");
    std::fs::create_dir_all(project.path().join(".beresta")).expect("the project directory");
    std::fs::create_dir_all(project.path().join("Paper")).expect("the paper's folder");
    std::fs::write(project.path().join("Paper/+document.toml"), "[document]\n")
        .expect("the paper's document file");
    std::fs::write(
        project.path().join("1. Note.md"),
        "# Note\n\nA paragraph.\n",
    )
    .expect("the note");
    std::fs::write(
        project.path().join("Paper/1. Start.md"),
        "# Start\n\n| a | b |\n| --- | --- |\n| 1 | 2 |\n",
    )
    .expect("the paper's note");
    let path = project.path().to_string_lossy().into_owned();
    let output = beresta(&["check", &path]);
    assert!(!output.status.success(), "the paper's table is not aligned");
    assert!(stdout(&output).contains("Start.md"), "{}", stdout(&output));
    assert!(beresta(&["format", &path]).status.success());

    assert!(beresta(&["check", &path]).status.success());
}

#[test]
fn format_gives_a_papers_two_titles_the_one_edited_last() {
    let project = tempfile::tempdir().expect("a temporary directory");
    std::fs::create_dir_all(project.path().join(".beresta")).expect("the project directory");
    std::fs::create_dir_all(project.path().join("Paper")).expect("the paper's folder");
    let note = project.path().join("Paper/1. Start.md");
    let document = project.path().join("Paper/+document.toml");
    std::fs::write(&note, "# Start\n\nText.\n").expect("the paper's note");
    // Written after the note, the document's title is the latest.
    std::fs::write(&document, "[document]\ntitle = \"Links That Emerge\"\n")
        .expect("the paper's document file");
    let path = project.path().to_string_lossy().into_owned();
    let output = beresta(&["check", &path]);
    assert!(!output.status.success());
    assert!(stdout(&output).contains("heading"), "{}", stdout(&output));
    assert!(beresta(&["format", &path]).status.success());

    assert_eq!(
        std::fs::read_to_string(&note).expect("read"),
        "# Links That Emerge\n\nText.\n"
    );
    assert!(beresta(&["check", &path]).status.success());
}

#[test]
fn the_sample_has_no_problems() {
    let output = beresta(&["check", "tests/projects/pendulum"]);

    assert!(output.status.success(), "{}", stdout(&output));
}

#[test]
fn check_fails_when_a_reference_names_nothing() {
    let project = tempfile::tempdir().expect("a temporary directory");
    std::fs::create_dir_all(project.path().join(".beresta/profiles"))
        .expect("the project directory");
    std::fs::write(
        project.path().join("1. Note.md"),
        "# Note\n\nAs [@eq:missing] shows.\n\n$$\na = b\n$$ {#present  numbered = true}\n\nBy [@eq:present].\n",
    )
    .expect("the note");
    let path = project.path().to_string_lossy().into_owned();
    let output = beresta(&["check", &path]);

    assert!(!output.status.success());
    assert!(stdout(&output).contains("1. Note.md:3: nothing in the document is named eq:missing"));
    assert!(!stdout(&output).contains("eq:present"));
}

#[test]
fn check_fails_when_the_configuration_has_problems() {
    let project = tempfile::tempdir().expect("a temporary directory");
    std::fs::create_dir_all(project.path().join(".beresta/profiles"))
        .expect("the project directory");
    std::fs::write(
        project.path().join(".beresta/profiles/article.toml"),
        "[output.pdf]\nengine = \"weasyprint\"\n",
    )
    .expect("the profile");
    let path = project.path().to_string_lossy().into_owned();
    let output = beresta(&["check", &path]);

    assert!(!output.status.success());
    assert!(
        slashed(&stdout(&output))
            .contains(".beresta/profiles/article.toml: output is not read by beresta")
    );
}

#[test]
fn a_path_outside_any_project_is_an_error() {
    let output = beresta(&["toc", "/"]);

    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("not inside a beresta project"));
}

#[test]
fn as_names_a_profile_that_must_exist() {
    let output = beresta(&["profiles", "tests/projects/pendulum", "--as", "journal"]);

    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("no profile named journal"));
}

#[test]
fn build_writes_the_pdf_beside_the_directory_built() {
    let parent = tempfile::tempdir().expect("a temporary directory");
    let project = parent.path().join("Book");
    let chapter = project.join("1. Start");
    std::fs::create_dir_all(project.join(".beresta/profiles")).expect("the project directory");
    std::fs::create_dir(&chapter).expect("the chapter");
    std::fs::write(chapter.join("1. Note.md"), "# Note\n\nSome text.\n").expect("the note");

    let whole = beresta(&["build", &project.to_string_lossy()]);
    let part = beresta(&["build", &chapter.to_string_lossy()]);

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

/// Runs `beresta` in `directory` as the device `name`, whose configuration
/// and state folders are in `device`.
fn beresta_as(
    directory: &std::path::Path,
    name: &str,
    device: &std::path::Path,
    arguments: &[&str],
) -> Output {
    Command::new(env!("CARGO_BIN_EXE_beresta"))
        .args(arguments)
        .current_dir(directory)
        .env("BERESTA_DEVICE", name)
        .env("BERESTA_CONFIG_DIR", device.join("config"))
        .env("BERESTA_STATE_DIR", device.join("state"))
        .output()
        .expect("the beresta command runs")
}

/// A device `name` in `place`, syncing through `cloud`, its projects in its
/// `Beresta` folder: its folder, and its projects folder.
fn device(place: &std::path::Path, name: &str, cloud: &std::path::Path) -> (PathBuf, PathBuf) {
    let folder = place.join(name);
    let projects = folder.join("Beresta");
    std::fs::create_dir_all(&projects).expect("a projects folder");
    std::fs::create_dir_all(folder.join("config")).expect("a configuration folder");
    // Literal strings, so that a Windows path's `\` is not read as an escape.
    std::fs::write(
        folder.join("config/sync.toml"),
        format!(
            "folder = '{}'\nprojects = '{}'\n",
            cloud.display(),
            projects.display()
        ),
    )
    .expect("the settings are written");

    (folder, projects)
}

/// Every file under `folder`, at any depth.
fn files_under(folder: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut pending = vec![folder.to_path_buf()];
    while let Some(next) = pending.pop() {
        for entry in std::fs::read_dir(&next).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else {
                files.push(path);
            }
        }
    }

    files
}

#[test]
fn history_names_restores_and_syncs_a_project() {
    let place = tempfile::tempdir().expect("a temporary directory");
    let cloud = place.path().join("cloud");
    let (desk, desk_projects) = device(place.path(), "desk", &cloud);
    let (pad, pad_projects) = device(place.path(), "pad", &cloud);
    let book = desk_projects.join("Physics/Book");
    std::fs::create_dir_all(book.join(".beresta/profiles")).expect("a project");
    let note = book.join("1. Fibers.md");
    std::fs::write(&note, "Draft.\n").expect("written");
    let on_desk = |arguments: &[&str]| beresta_as(&book, "desk", &desk, arguments);

    let named = on_desk(&["history", "--name", "first draft"]);
    assert!(stdout(&named).starts_with("named "), "{}", stdout(&named));

    std::fs::write(&note, "Rewritten.\n").expect("written");
    let restored = on_desk(&["restore", "first draft", "1. Fibers.md"]);
    assert_eq!(
        stdout(&restored).lines().nth(1),
        Some("  1. Fibers.md"),
        "{}",
        stdout(&restored)
    );
    assert_eq!(std::fs::read_to_string(&note).expect("read"), "Draft.\n");

    let listed = stdout(&on_desk(&["history", "--file", "1. Fibers.md"]));
    assert_eq!(listed.lines().count(), 3, "{listed}");
    assert!(listed.contains("\"first draft\""), "{listed}");

    let unsynced = on_desk(&["sync"]);
    assert!(
        stdout(&unsynced).starts_with("no project syncs yet"),
        "{}",
        stdout(&unsynced)
    );
    let started = on_desk(&["sync", "--start"]);
    assert!(
        stdout(&started).ends_with("Book syncs\n"),
        "{}",
        stdout(&started)
    );
    let pdf = b"%PDF-1.7 a book\n";
    std::fs::create_dir_all(book.join("+papers")).expect("a folder");
    std::fs::write(book.join("+papers/book.pdf"), pdf).expect("written");
    let sent = on_desk(&["sync"]);
    assert!(sent.status.success(), "{}", stdout(&sent));
    // The book's upload is not made yet; the note does not wait for it.
    let name = beresta::history::store::ObjectName::of(pdf).to_string();
    let object = files_under(&cloud)
        .into_iter()
        .find(|path| path.file_name().is_some_and(|file| file == &name[2..]))
        .expect("the book's object");
    std::fs::remove_file(&object).expect("held back");
    assert!(
        slashed(&stdout(&sent)).starts_with("Physics/Book: sent "),
        "{}",
        stdout(&sent)
    );
    let received = beresta_as(&pad_projects, "pad", &pad, &["sync"]);
    assert!(
        stdout(&received).contains("wrote 1 files, 1 on the way"),
        "{}",
        stdout(&received)
    );
    assert_eq!(
        std::fs::read_to_string(pad_projects.join("Physics/Book/1. Fibers.md")).expect("read"),
        "Draft.\n"
    );
}

#[test]
fn a_change_saved_on_one_device_reaches_the_other_while_both_watch() {
    let place = tempfile::tempdir().expect("a temporary directory");
    let cloud = place.path().join("cloud");
    let (desk, desk_projects) = device(place.path(), "desk", &cloud);
    let (pad, pad_projects) = device(place.path(), "pad", &cloud);
    let book = desk_projects.join("Book");
    std::fs::create_dir_all(book.join(".beresta")).expect("a project");
    std::fs::write(book.join("1. One.md"), "First.\n").expect("written");
    let started = beresta_as(&book, "desk", &desk, &["sync", "--start"]);
    assert!(started.status.success(), "{}", stdout(&started));
    let watchers: Vec<_> = [("desk", &desk), ("pad", &pad)]
        .into_iter()
        .map(|(name, folder)| {
            Command::new(env!("CARGO_BIN_EXE_beresta"))
                .args(["sync", "--watch"])
                .env("BERESTA_DEVICE", name)
                .env("BERESTA_CONFIG_DIR", folder.join("config"))
                .env("BERESTA_STATE_DIR", folder.join("state"))
                .stdout(std::process::Stdio::null())
                .spawn()
                .expect("the watcher starts")
        })
        .collect();
    let arrived = |text: &str| {
        (0..100).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(100));
            std::fs::read_to_string(pad_projects.join("Book/1. One.md"))
                .is_ok_and(|read| read == text)
        })
    };
    let first = arrived("First.\n");

    std::fs::write(book.join("1. One.md"), "Second.\n").expect("written");
    let second = arrived("Second.\n");
    for mut watcher in watchers {
        drop(watcher.kill());
        drop(watcher.wait());
    }
    assert!(first, "the project reached the other device");
    assert!(second, "the change reached the other device");
}

#[test]
fn sync_unsynced_lists_what_is_left_out_and_the_rule_for_each() {
    let folder = tempfile::tempdir().expect("a folder");
    let root = folder.path();
    for (path, text) in [
        (".beresta/sync.toml", "[leave]\nnames = [\"*.csv\"]\n"),
        ("+code/pyproject.toml", ""),
        ("+code/run.py", ""),
        ("+code/venv/lib.py", ""),
        ("+code/table.csv", ""),
        ("_draft.md", ""),
        ("1. Fibers.md", ""),
    ] {
        std::fs::create_dir_all(root.join(path).parent().expect("a parent")).expect("made");
        std::fs::write(root.join(path), text).expect("written");
    }
    let output = beresta(&["sync", "--unsynced", &root.display().to_string()]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        stdout(&output),
        "\
+code/table.csv  (leave.names: *.csv)
+code/venv  (built in: a package's toolchain, venv)
_draft.md  (the path rule: scratch)
"
    );
}

#[test]
fn a_watch_held_by_its_input_stops_when_the_input_closes() {
    let config = tempfile::tempdir().expect("a folder");
    let state = tempfile::tempdir().expect("a folder");
    let mut watching = Command::new(env!("CARGO_BIN_EXE_beresta"))
        .args(["sync", "--watch", "--until-input-closes"])
        .env("BERESTA_CONFIG_DIR", config.path())
        .env("BERESTA_STATE_DIR", state.path())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .spawn()
        .expect("the beresta command runs");
    std::thread::sleep(std::time::Duration::from_millis(500));
    let still = watching.try_wait().expect("asked");
    assert!(still.is_none(), "it watches while its input is open");
    drop(watching.stdin.take());

    let started = std::time::Instant::now();
    let mut ended = None;
    while ended.is_none() && started.elapsed() < std::time::Duration::from_secs(10) {
        ended = watching.try_wait().expect("asked");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    if ended.is_none() {
        drop(watching.kill());
    }
    assert!(ended.is_some_and(|status| status.success()), "{ended:?}");
}
