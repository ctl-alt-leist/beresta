//! The history and sync, run as devices run them: projects in folders,
//! syncing through a folder they share.

use std::fs;
use std::path::{Path, PathBuf};

use pinax::history::merge::ConflictKind;
use pinax::history::storage::FolderStorage;
use pinax::history::{Change, History};

/// A device: its own copy of the project.
struct Device {
    root: PathBuf,
}

impl Device {
    /// A device with an empty project, known as `name`.
    fn new(place: &Path, name: &str) -> Self {
        let root = place.join(name);
        let history = root.join(".pinax/history");
        fs::create_dir_all(&history).expect("the project is made");
        fs::write(
            history.join("device.toml"),
            format!("id = \"{name}-id\"\nname = \"{name}\"\n"),
        )
        .expect("the device is named");

        Self { root }
    }

    fn write(&self, path: &str, text: &str) {
        let file = self.root.join(path);
        fs::create_dir_all(file.parent().expect("a parent")).expect("a directory");
        fs::write(file, text).expect("written");
    }

    fn read(&self, path: &str) -> Option<String> {
        fs::read_to_string(self.root.join(path)).ok()
    }

    fn history(&self) -> History {
        History::open(&self.root).expect("the history opens")
    }

    fn sync(&self, storage: &FolderStorage) -> pinax::history::SyncReport {
        self.history().sync(storage).expect("the sync runs")
    }
}

struct World {
    _place: tempfile::TempDir,
    desk: Device,
    pad: Device,
    storage: FolderStorage,
}

fn world() -> World {
    let place = tempfile::tempdir().expect("a temporary directory");
    let desk = Device::new(place.path(), "desk");
    let pad = Device::new(place.path(), "pad");
    let storage = FolderStorage::new(&place.path().join("cloud"));

    World {
        _place: place,
        desk,
        pad,
        storage,
    }
}

const NOTE: &str = "First paragraph.\n\nSecond paragraph.\n\nThird paragraph.\n";

#[test]
fn a_change_soon_after_joins_the_revision_until_it_is_named() {
    let world = world();
    let desk = &world.desk;
    desk.write("1. Fibers.md", NOTE);
    let mut history = desk.history();
    let first = history.record().expect("recorded").expect("a revision");

    assert_eq!(history.record().expect("recorded"), None, "nothing changed");

    desk.write("1. Fibers.md", "Changed.\n");
    let joined = history.record().expect("recorded").expect("a revision");
    let joined_revision = history.store().revision(joined).expect("read");

    assert!(joined_revision.parents.is_empty(), "it replaced the first");
    assert_eq!(history.revisions().expect("listed").len(), 1);

    history.name("sent to referees").expect("named");
    desk.write("1. Fibers.md", "Changed again.\n");
    let after = history.record().expect("recorded").expect("a revision");
    let after_revision = history.store().revision(after).expect("read");

    assert_ne!(first, joined);
    assert_eq!(after_revision.parents, [joined]);
    assert_eq!(history.find("sent to referees").expect("found"), joined);
}

#[test]
fn a_file_is_restored_and_the_restoring_is_itself_recorded() {
    let world = world();
    let desk = &world.desk;
    desk.write("1. Fibers.md", NOTE);
    desk.write("2. Field.md", "Field.\n");
    let mut history = desk.history();
    let named = history.name("draft").expect("named");
    desk.write("1. Fibers.md", "Rewritten.\n");
    fs::remove_file(desk.root.join("2. Field.md")).expect("removed");
    history.record().expect("recorded");

    let written = history
        .restore(named, &["1. Fibers.md".to_owned()])
        .expect("restored");

    assert_eq!(written, ["1. Fibers.md"]);
    assert_eq!(desk.read("1. Fibers.md").as_deref(), Some(NOTE));
    assert_eq!(desk.read("2. Field.md"), None, "only the path asked for");
    let head = history.head().expect("read").expect("a head");
    assert_eq!(
        history.changes(head).expect("read"),
        [("1. Fibers.md".to_owned(), Change::Changed)]
    );
}

#[test]
fn a_new_device_receives_the_project_and_scratch_stays_home() {
    let world = world();
    world.desk.write("1. Fibers.md", NOTE);
    world.desk.write("+figures/torus.svg", "<svg/>");
    world.desk.write(".pinax/profiles/book.toml", "[layout]\n");
    world.desk.write("_scratch/idea.md", "Mine.\n");
    world.desk.sync(&world.storage);
    let report = world.pad.sync(&world.storage);

    assert_eq!(report.received, ["desk"]);
    // It took the desk's revision as its own, with nothing to merge.
    assert_eq!(
        world.pad.history().head().expect("read"),
        world.desk.history().head().expect("read")
    );
    assert_eq!(world.pad.read("1. Fibers.md").as_deref(), Some(NOTE));
    assert_eq!(
        world.pad.read("+figures/torus.svg").as_deref(),
        Some("<svg/>")
    );
    assert_eq!(
        world.pad.read(".pinax/profiles/book.toml").as_deref(),
        Some("[layout]\n")
    );
    assert_eq!(world.pad.read("_scratch/idea.md"), None);
}

#[test]
fn edits_to_different_paragraphs_on_two_devices_both_arrive() {
    let world = world();
    world.desk.write("1. Fibers.md", NOTE);
    world.desk.sync(&world.storage);
    world.pad.sync(&world.storage);

    world
        .desk
        .write("1. Fibers.md", &NOTE.replace("First", "Desk's first"));
    world
        .pad
        .write("1. Fibers.md", &NOTE.replace("Third", "Pad's third"));
    world.desk.sync(&world.storage);
    let report = world.pad.sync(&world.storage);
    world.desk.sync(&world.storage);
    let both = "Desk's first paragraph.\n\nSecond paragraph.\n\nPad's third paragraph.\n";

    assert_eq!(report.conflicts, []);
    assert_eq!(world.pad.read("1. Fibers.md").as_deref(), Some(both));
    assert_eq!(world.desk.read("1. Fibers.md").as_deref(), Some(both));
    // The two devices end at the same revision.
    assert_eq!(
        world.desk.history().head().expect("read"),
        world.pad.history().head().expect("read")
    );
}

#[test]
fn edits_to_one_paragraph_keep_each_side_and_report_the_conflict() {
    let world = world();
    world.desk.write("1. Fibers.md", NOTE);
    world.desk.sync(&world.storage);
    world.pad.sync(&world.storage);

    let desks = NOTE.replace("Second", "Desk's second");
    let pads = NOTE.replace("Second", "Pad's second");
    world.desk.write("1. Fibers.md", &desks);
    world.pad.write("1. Fibers.md", &pads);
    world.desk.sync(&world.storage);
    let report = world.pad.sync(&world.storage);

    // The pad keeps its own passage, and can see the desk's beside it.
    assert_eq!(
        world.pad.read("1. Fibers.md").as_deref(),
        Some(pads.as_str())
    );
    assert_eq!(report.conflicts.len(), 1);
    let conflicts = world.pad.history().conflicts().expect("read");
    assert_eq!(conflicts[0].kind, ConflictKind::Text);
    let incoming = conflicts[0].incoming.expect("the desk's version");
    let history = world.pad.history();
    assert_eq!(
        String::from_utf8(history.store().get(incoming).expect("read")).expect("text"),
        desks
    );
    assert!(history.resolve("1. Fibers.md").expect("resolved"));
    assert_eq!(history.conflicts().expect("read"), []);
}

#[test]
fn an_edit_follows_a_note_the_other_device_moved() {
    let world = world();
    world.desk.write("1. Fibers.md", NOTE);
    world.desk.sync(&world.storage);
    world.pad.sync(&world.storage);

    fs::create_dir_all(world.desk.root.join("2. Gauge")).expect("made");
    fs::rename(
        world.desk.root.join("1. Fibers.md"),
        world.desk.root.join("2. Gauge/1. Fibers.md"),
    )
    .expect("moved");
    world
        .pad
        .write("1. Fibers.md", &NOTE.replace("Third", "Pad's third"));
    world.desk.sync(&world.storage);
    world.pad.sync(&world.storage);
    world.desk.sync(&world.storage);
    let edited = NOTE.replace("Third", "Pad's third");

    for device in [&world.desk, &world.pad] {
        assert_eq!(device.read("1. Fibers.md"), None);
        assert_eq!(
            device.read("2. Gauge/1. Fibers.md").as_deref(),
            Some(edited.as_str())
        );
    }
}

#[test]
fn a_deletion_reaches_the_other_device_and_empties_its_directory() {
    let world = world();
    world.desk.write("2. Gauge/1. Links.md", NOTE);
    world.desk.write("1. Fibers.md", NOTE);
    world.desk.sync(&world.storage);
    world.pad.sync(&world.storage);

    fs::remove_dir_all(world.desk.root.join("2. Gauge")).expect("removed");
    world.desk.sync(&world.storage);
    world.pad.sync(&world.storage);

    assert!(!world.pad.root.join("2. Gauge").exists());
    assert_eq!(world.pad.read("1. Fibers.md").as_deref(), Some(NOTE));
}

#[test]
fn the_folder_a_project_syncs_through_is_read_without_beginning_a_history() {
    let place = tempfile::tempdir().expect("a temporary directory");
    let project = place.path().join("Book");
    fs::create_dir_all(project.join(".pinax/profiles")).expect("made");
    assert_eq!(pinax::history::sync_folder(&project), None);
    assert!(!project.join(".pinax/history").exists());

    let mut history = History::open(&project).expect("the history opens");
    assert_eq!(pinax::history::sync_folder(&project), None);
    let mut settings = history.settings().clone();
    settings.storage = Some(place.path().join("Shared"));
    history.set_settings(settings).expect("saved");
    assert_eq!(
        pinax::history::sync_folder(&project),
        Some(place.path().join("Shared"))
    );
}
