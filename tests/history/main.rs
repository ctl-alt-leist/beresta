//! The history and sync, run as devices run them: projects in folders,
//! syncing through a folder they share.

use std::fs;
use std::path::{Path, PathBuf};

use pinax::history::identity::{project_id, set_project_id};
use pinax::history::merge::ConflictKind;
use pinax::history::storage::{FolderStorage, Storage};
use pinax::history::vault::{Outcome, join, sync_project, sync_vaults};
use pinax::history::{Change, History, Settings};

/// A device: its own copy of the project.
struct Device {
    root: PathBuf,
    device: pinax::history::Device,
}

/// A device known as `name`.
fn named(name: &str) -> pinax::history::Device {
    pinax::history::Device {
        id: format!("{name}-id"),
        name: name.to_owned(),
    }
}

impl Device {
    /// A device with an empty project, the one with id `project`, known as
    /// `name`.
    fn new(place: &Path, name: &str, project: &str) -> Self {
        let root = place.join(name);
        fs::create_dir_all(root.join(".pinax")).expect("the project is made");
        set_project_id(&root, project).expect("the project is named");

        Self {
            root,
            device: named(name),
        }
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
        History::open_as(&self.root, self.device.clone()).expect("the history opens")
    }

    fn sync(&self, storage: &FolderStorage) -> pinax::history::SyncReport {
        self.history().sync(storage, None).expect("the sync runs")
    }
}

struct World {
    place: tempfile::TempDir,
    desk: Device,
    pad: Device,
    storage: FolderStorage,
}

fn world() -> World {
    let place = tempfile::tempdir().expect("a temporary directory");
    let desk = Device::new(place.path(), "desk", "book-0000");
    let pad = Device::new(place.path(), "pad", "book-0000");
    let storage = FolderStorage::new(&place.path().join("cloud"));

    World {
        place,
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
fn a_copied_project_becomes_a_project_of_its_own() {
    let world = world();
    world.desk.write("1. Fibers.md", NOTE);
    world.desk.sync(&world.storage);
    let copy = world.desk.root.with_file_name("desk copy");
    copy_folder(&world.desk.root, &copy);

    let copied = History::open_as(&copy, named("desk")).expect("the history opens");
    assert_ne!(
        copied.project(),
        "book-0000",
        "the copy is given its own id"
    );
    assert_eq!(
        world.desk.history().project(),
        "book-0000",
        "the original keeps its id"
    );

    // A project moved, its old folder gone, keeps its id.
    let moved = world.desk.root.with_file_name("desk moved");
    fs::rename(&world.desk.root, &moved).expect("moved");
    let history = History::open_as(&moved, named("desk")).expect("the history opens");
    assert_eq!(history.project(), "book-0000");
}

#[test]
fn a_project_carried_to_a_new_machine_goes_on_from_where_the_old_one_left_it() {
    let world = world();
    world.desk.write("1. Fibers.md", NOTE);
    let before = world.desk.history().record().expect("recorded");

    let carried = History::open_as(&world.desk.root, named("new desk")).expect("opens");
    assert_eq!(carried.head().expect("read"), before);
    assert_eq!(carried.device().name, "new desk");
}

#[test]
fn storage_that_lost_what_was_sent_is_given_all_of_it_again() {
    let world = world();
    world.desk.write("1. Fibers.md", NOTE);
    world.desk.sync(&world.storage);
    let folder = world.place.path().join("cloud");
    fs::remove_dir_all(&folder).expect("emptied");

    let report = world.desk.sync(&world.storage);
    assert_eq!(report.sent, 1);
    world.pad.sync(&world.storage);
    assert_eq!(world.pad.read("1. Fibers.md").as_deref(), Some(NOTE));
}

/// `from`, copied whole to `to`.
fn copy_folder(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("made");
    for item in fs::read_dir(from).expect("read").filter_map(Result::ok) {
        let target = to.join(item.file_name());
        if item.path().is_dir() {
            copy_folder(&item.path(), &target);
        } else {
            fs::copy(item.path(), &target).expect("copied");
        }
    }
}

/// Settings syncing the vault at `vault` through `folder`.
fn settings(folder: &Path, vault: &Path) -> Settings {
    Settings {
        folder: Some(folder.to_path_buf()),
        vaults: vec![vault.to_path_buf()],
        ..Settings::default()
    }
}

#[test]
fn a_device_new_to_a_project_is_given_it_at_its_place_in_the_vault() {
    let place = tempfile::tempdir().expect("a temporary directory");
    let folder = place.path().join("cloud");
    let (desk, pad) = (named("desk"), named("pad"));
    let desk_vault = place.path().join("Desk Notebook");
    let pad_vault = place.path().join("Pad Notebook");
    let book = desk_vault.join("Physics/Gauge Fields");
    fs::create_dir_all(book.join(".pinax")).expect("a project");
    fs::write(book.join("1. Fibers.md"), NOTE).expect("written");
    fs::create_dir_all(&pad_vault).expect("a vault");

    let sent = sync_vaults(&settings(&folder, &desk_vault), &desk);
    assert!(matches!(sent[0].outcome, Outcome::Synced(..)), "{sent:?}");
    let id = project_id(&book).expect("given an id");
    assert!(
        folder.join(&id).join("logs/desk-id").is_file(),
        "its folder is named by its id"
    );

    let taken = sync_vaults(&settings(&folder, &pad_vault), &pad);
    let arrived = pad_vault.join("Physics/Gauge Fields");
    assert_eq!(taken.len(), 1);
    assert_eq!(project_id(&arrived), Some(id.clone()));
    assert_eq!(
        fs::read_to_string(arrived.join("1. Fibers.md"))
            .ok()
            .as_deref(),
        Some(NOTE)
    );

    // A place taken by a folder that is not this project is left alone; a
    // project there without an id, copied before syncing began, is taken as
    // this one.
    let taken_vault = place.path().join("Taken");
    fs::create_dir_all(taken_vault.join("Physics/Gauge Fields")).expect("a folder");
    let joined = join(&settings(&folder, &taken_vault), &named("taken")).expect("joined");
    assert_eq!(joined, Vec::<PathBuf>::new());
    let copied_vault = place.path().join("Copied");
    fs::create_dir_all(copied_vault.join("Physics/Gauge Fields/.pinax")).expect("a project");
    let joined = join(&settings(&folder, &copied_vault), &named("copied")).expect("joined");
    assert_eq!(joined, [copied_vault.join("Physics/Gauge Fields")]);

    // Let go on the pad, it is not brought back.
    fs::remove_dir_all(&arrived).expect("removed");
    assert_eq!(
        join(&settings(&folder, &pad_vault), &pad).expect("joined"),
        Vec::<PathBuf>::new()
    );
    // A device that never had it is given it again, and a place reaching
    // outside the vault is refused.
    let other_vault = place.path().join("Other");
    fs::create_dir_all(&other_vault).expect("a vault");
    let other = named("other");
    assert_eq!(
        join(&settings(&folder, &other_vault), &other)
            .expect("joined")
            .len(),
        1
    );
    let storage = FolderStorage::new(&folder.join(&id));
    for log in ["logs/desk-id", "logs/pad-id"] {
        storage.put(log, b"place ../Elsewhere\n").expect("put");
    }
    let fourth = place.path().join("Fourth");
    fs::create_dir_all(&fourth).expect("a vault");
    assert_eq!(
        join(&settings(&folder, &fourth), &named("fourth")).expect("joined"),
        Vec::<PathBuf>::new()
    );
    assert!(!place.path().join("Elsewhere").exists());
}

#[test]
fn a_project_already_syncing_is_left_to_that_sync() {
    let place = tempfile::tempdir().expect("a temporary directory");
    let vault = place.path().join("Notebook");
    let book = vault.join("Book");
    fs::create_dir_all(book.join(".pinax/history")).expect("a project");
    let lock = fs::File::create(book.join(".pinax/history/lock")).expect("made");
    lock.lock().expect("locked");

    let synced = sync_project(
        &settings(&place.path().join("cloud"), &vault),
        &named("desk"),
        &book,
    );
    assert!(matches!(synced.outcome, Outcome::Busy), "{synced:?}");
    drop(lock);
    let synced = sync_project(
        &settings(&place.path().join("cloud"), &vault),
        &named("desk"),
        &book,
    );
    assert!(matches!(synced.outcome, Outcome::Synced(..)), "{synced:?}");
}

#[test]
fn a_sync_with_nothing_new_leaves_storage_untouched() {
    let world = world();
    world.desk.write("1. Fibers.md", NOTE);
    world.desk.sync(&world.storage);
    let log = world.place.path().join("cloud/logs/desk-id");
    let written = fs::metadata(&log)
        .and_then(|meta| meta.modified())
        .expect("written");
    std::thread::sleep(std::time::Duration::from_millis(20));

    world.desk.sync(&world.storage);
    let again = fs::metadata(&log)
        .and_then(|meta| meta.modified())
        .expect("written");
    assert_eq!(written, again);
}
