//! The history and sync, run as devices run them: projects in folders,
//! syncing through a folder they share.

use std::fs;
use std::path::{Path, PathBuf};

use beresta::history::identity::{project_id, project_syncs, set_project_id, set_project_syncs};
use beresta::history::merge::ConflictKind;
use beresta::history::projects::{
    Outcome, Synced, is_synced, join, start, stop, sync_all, sync_project,
};
use beresta::history::storage::{FolderStorage, Storage};
use beresta::history::{Change, History, Settings};

/// A device: its own copy of the project.
struct Device {
    root: PathBuf,
    device: beresta::history::Device,
}

/// A device known as `name`.
fn named(name: &str) -> beresta::history::Device {
    beresta::history::Device {
        id: format!("{name}-id"),
        name: name.to_owned(),
    }
}

impl Device {
    /// A device with an empty project, the one with id `project`, known as
    /// `name`.
    fn new(place: &Path, name: &str, project: &str) -> Self {
        let root = place.join(name);
        fs::create_dir_all(root.join(".beresta")).expect("the project is made");
        set_project_id(&root, project, true).expect("the project is named");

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
        History::open_as(&self.root, self.device.clone(), Settings::default())
            .expect("the history opens")
    }

    fn sync(&self, storage: &FolderStorage) -> beresta::history::SyncReport {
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
    world
        .desk
        .write(".beresta/profiles/book.toml", "[layout]\n");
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
        world.pad.read(".beresta/profiles/book.toml").as_deref(),
        Some("[layout]\n")
    );
    assert_eq!(world.pad.read("_scratch/idea.md"), None);
}

#[test]
fn a_name_reaches_another_device_with_its_accents_composed() {
    let world = world();
    // \u{301}: the accent written apart from its letter, as older Macs did.
    world.desk.write("1. Cafe\u{301}.md", "First.\n");
    world.desk.sync(&world.storage);
    world.pad.sync(&world.storage);

    let names: Vec<String> = std::fs::read_dir(&world.pad.root)
        .expect("read")
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("1."))
        .collect();
    assert_eq!(names, ["1. Caf\u{e9}.md"]);
    // The desk's own file, its name unchanged on disk, is no change.
    assert_eq!(world.desk.history().record().expect("recorded"), None);
}

#[test]
fn a_line_ending_one_system_writes_never_reaches_another() {
    let world = world();
    world
        .desk
        .write("1. Fibers.md", "First.\r\n\r\nSecond.\r\n");
    world.desk.write("+code/fit.py", "x = 1\r\n");
    world.desk.sync(&world.storage);
    world.pad.sync(&world.storage);

    assert_eq!(
        world.pad.read("1. Fibers.md").as_deref(),
        Some("First.\n\nSecond.\n")
    );
    assert_eq!(world.pad.read("+code/fit.py").as_deref(), Some("x = 1\r\n"));
    // The desk's own file, unchanged but for its line endings, is no change.
    assert_eq!(world.desk.history().record().expect("recorded"), None);
    // The pad's edit merges with the desk's file as the history keeps it.
    world
        .pad
        .write("1. Fibers.md", "First.\n\nSecond, changed.\n");
    world.pad.sync(&world.storage);
    world
        .desk
        .write("1. Fibers.md", "First, here.\r\n\r\nSecond.\r\n");
    let report = world.desk.sync(&world.storage);
    assert!(report.conflicts.is_empty(), "{:?}", report.conflicts);
    assert_eq!(
        world.desk.read("1. Fibers.md").as_deref(),
        Some("First, here.\n\nSecond, changed.\n")
    );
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

/// Takes the object holding `bytes` out of the shared folder, as an upload
/// not yet made; gives it back with [`arrive`].
fn hold_back(world: &World, bytes: &[u8]) -> PathBuf {
    let object = world
        .place
        .path()
        .join("cloud")
        .join(beresta::history::store::ObjectName::of(bytes).key());
    fs::rename(&object, object.with_extension("held")).expect("held back");

    object
}

fn arrive(object: &Path) {
    fs::rename(object.with_extension("held"), object).expect("arrived");
}

const PDF: &str = "%PDF-1.7 a book\n";

#[test]
fn media_follows_its_revision_and_the_writing_does_not_wait_for_it() {
    let world = world();
    let (desk, pad) = (&world.desk, &world.pad);
    desk.write("1. Fibers.md", NOTE);
    desk.write("+papers/book.pdf", PDF);
    desk.sync(&world.storage);
    let book = hold_back(&world, PDF.as_bytes());

    // The note arrives without the book, which is awaited, not gone.
    let report = pad.sync(&world.storage);
    assert_eq!(pad.read("1. Fibers.md").as_deref(), Some(NOTE));
    assert_eq!(pad.read("+papers/book.pdf"), None);
    assert_eq!(report.awaited, ["+papers/book.pdf"]);
    // An edit here while it is on its way goes back without losing it.
    pad.write("1. Fibers.md", "First paragraph, here.\n");
    pad.sync(&world.storage);
    desk.sync(&world.storage);
    assert_eq!(
        desk.read("1. Fibers.md").as_deref(),
        Some("First paragraph, here.\n")
    );
    assert_eq!(desk.read("+papers/book.pdf").as_deref(), Some(PDF));

    arrive(&book);
    let report = pad.sync(&world.storage);
    assert_eq!(pad.read("+papers/book.pdf").as_deref(), Some(PDF));
    assert!(report.written.iter().any(|path| path == "+papers/book.pdf"));
    assert_eq!(report.awaited, Vec::<String>::new());
}

#[test]
fn the_writing_of_a_revision_arrives_whole_or_not_at_all() {
    let world = world();
    let (desk, pad) = (&world.desk, &world.pad);
    desk.write("1. Fibers.md", NOTE);
    desk.write("2. Gauge.md", "Gauge.\n");
    desk.sync(&world.storage);
    let gauge = hold_back(&world, b"Gauge.\n");

    let report = pad.sync(&world.storage);
    assert_eq!(pad.read("1. Fibers.md"), None);
    // What holds it back is told.
    let key = beresta::history::store::ObjectName::of(b"Gauge.\n").key();
    assert_eq!(report.unfound, [key]);

    arrive(&gauge);
    pad.sync(&world.storage);
    assert_eq!(pad.read("1. Fibers.md").as_deref(), Some(NOTE));
    assert_eq!(pad.read("2. Gauge.md").as_deref(), Some("Gauge.\n"));
}

#[test]
fn the_older_media_stays_until_the_newer_arrives_and_an_edit_to_it_is_kept() {
    let world = world();
    let (desk, pad) = (&world.desk, &world.pad);
    desk.write("+papers/book.pdf", PDF);
    desk.write("+papers/other.pdf", PDF);
    desk.sync(&world.storage);
    pad.sync(&world.storage);
    let second = "%PDF-1.7 a second edition\n";
    desk.write("+papers/book.pdf", second);
    desk.write("+papers/other.pdf", second);
    desk.sync(&world.storage);
    let edition = hold_back(&world, second.as_bytes());

    pad.sync(&world.storage);
    assert_eq!(pad.read("+papers/book.pdf").as_deref(), Some(PDF));
    // Waiting is no edit: the desk keeps its second edition.
    pad.sync(&world.storage);
    desk.sync(&world.storage);
    assert_eq!(desk.read("+papers/book.pdf").as_deref(), Some(second));
    // A change made here to the older one is an edit, and is kept.
    pad.write("+papers/other.pdf", "%PDF-1.7 annotated\n");

    arrive(&edition);
    pad.sync(&world.storage);
    assert_eq!(pad.read("+papers/book.pdf").as_deref(), Some(second));
    assert_eq!(
        pad.read("+papers/other.pdf").as_deref(),
        Some("%PDF-1.7 annotated\n")
    );
}

#[test]
fn media_restored_before_it_arrives_is_sent_as_named_and_written_when_it_does() {
    let world = world();
    let (desk, pad) = (&world.desk, &world.pad);
    desk.write("+papers/book.pdf", PDF);
    desk.history().name("first").expect("named");
    let second = "%PDF-1.7 a second edition\n";
    desk.write("+papers/book.pdf", second);
    desk.sync(&world.storage);
    let first = hold_back(&world, PDF.as_bytes());
    let edition = hold_back(&world, second.as_bytes());

    pad.sync(&world.storage);
    let mut history = pad.history();
    let named = history.find("first").expect("the named revision");
    history.restore(named, &[]).expect("restored");
    pad.sync(&world.storage);
    arrive(&first);
    arrive(&edition);
    pad.sync(&world.storage);
    desk.sync(&world.storage);

    assert_eq!(pad.read("+papers/book.pdf").as_deref(), Some(PDF));
    assert_eq!(desk.read("+papers/book.pdf").as_deref(), Some(PDF));
}

#[test]
fn a_later_edition_overtakes_the_one_awaited_and_a_deletion_ends_the_wait() {
    let world = world();
    let (desk, pad) = (&world.desk, &world.pad);
    desk.write("+papers/book.pdf", PDF);
    desk.write("+papers/other.pdf", PDF);
    desk.sync(&world.storage);
    pad.sync(&world.storage);
    let second = "%PDF-1.7 a second edition\n";
    desk.write("+papers/book.pdf", second);
    desk.write("+papers/other.pdf", second);
    desk.sync(&world.storage);
    let edition = hold_back(&world, second.as_bytes());
    pad.sync(&world.storage);

    // Back to the first edition, which the pad has.
    desk.write("+papers/book.pdf", PDF);
    fs::remove_file(desk.root.join("+papers/other.pdf")).expect("removed");
    desk.sync(&world.storage);
    let report = pad.sync(&world.storage);
    assert_eq!(report.awaited, Vec::<String>::new());
    arrive(&edition);
    pad.sync(&world.storage);
    desk.sync(&world.storage);

    for device in [desk, pad] {
        assert_eq!(device.read("+papers/book.pdf").as_deref(), Some(PDF));
        assert_eq!(device.read("+papers/other.pdf"), None);
    }
}

#[test]
fn a_merge_never_waits_for_media() {
    let world = world();
    let (desk, pad) = (&world.desk, &world.pad);
    desk.write("1. Fibers.md", NOTE);
    desk.write("+papers/book.pdf", PDF);
    desk.sync(&world.storage);
    let book = hold_back(&world, PDF.as_bytes());
    pad.sync(&world.storage);

    // Both sides change: the desk removes the book the pad never had.
    fs::remove_file(desk.root.join("+papers/book.pdf")).expect("removed");
    desk.sync(&world.storage);
    pad.write("1. Fibers.md", "First paragraph, here.\n");
    pad.history().record().expect("recorded");
    pad.sync(&world.storage);
    arrive(&book);
    pad.sync(&world.storage);

    assert_eq!(pad.read("+papers/book.pdf"), None);
    assert_eq!(
        pad.read("1. Fibers.md").as_deref(),
        Some("First paragraph, here.\n")
    );
}

#[test]
fn each_device_is_told_with_its_last_edit_this_one_first() {
    let world = world();
    world.desk.write("1. Fibers.md", NOTE);
    world.desk.sync(&world.storage);
    world.pad.sync(&world.storage);
    world.pad.write("2. Links.md", "Links.\n");
    world.pad.sync(&world.storage);
    world.desk.write("1. Fibers.md", "Fibers, again.\n");
    // The desk takes the pad's edit into its own: a merge, not an edit.
    world.desk.sync(&world.storage);

    let devices = world.desk.history().devices().expect("read");
    let told: Vec<(&str, bool)> = devices
        .iter()
        .map(|activity| (activity.name.as_str(), activity.is_this))
        .collect();
    assert_eq!(told, [("desk", true), ("pad", false)]);
    let last = |n: usize| devices[n].last.as_ref().expect("an edit").changes.clone();
    assert_eq!(last(0), [("1. Fibers.md".to_owned(), Change::Changed)]);
    assert_eq!(last(1), [("2. Links.md".to_owned(), Change::Added)]);
    assert!(devices[0].revisions > devices[1].revisions);
    // A device renamed since it last wrote its log is told by its new name.
    let renamed = History::open_as(
        &world.desk.root,
        beresta::history::Device {
            id: "desk-id".to_owned(),
            name: "desk, renamed".to_owned(),
        },
        Settings::default(),
    )
    .expect("opens");
    assert_eq!(renamed.devices().expect("read")[0].name, "desk, renamed");

    // Seen from the pad, the pad comes first, and a device that has made
    // nothing is still told.
    let fresh = History::open_as(&world.pad.root, named("new pad"), Settings::default())
        .expect("opens")
        .devices()
        .expect("read");
    assert_eq!(fresh[0].name, "new pad");
    assert_eq!(fresh[0].last, None);
}

#[test]
fn a_copied_project_becomes_a_project_of_its_own() {
    let world = world();
    world.desk.write("1. Fibers.md", NOTE);
    world.desk.sync(&world.storage);
    let copy = world.desk.root.with_file_name("desk copy");
    copy_folder(&world.desk.root, &copy);

    let copied =
        History::open_as(&copy, named("desk"), Settings::default()).expect("the history opens");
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
    assert!(!project_syncs(&copy), "a copy syncs only once chosen");
    assert!(project_syncs(&world.desk.root));

    // A project moved, its old folder gone, keeps its id.
    let moved = world.desk.root.with_file_name("desk moved");
    fs::rename(&world.desk.root, &moved).expect("moved");
    let history =
        History::open_as(&moved, named("desk"), Settings::default()).expect("the history opens");
    assert_eq!(history.project(), "book-0000");
}

#[test]
fn a_project_carried_to_a_new_machine_goes_on_from_where_the_old_one_left_it() {
    let world = world();
    world.desk.write("1. Fibers.md", NOTE);
    let before = world.desk.history().record().expect("recorded");

    let carried =
        History::open_as(&world.desk.root, named("new desk"), Settings::default()).expect("opens");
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

/// Settings for a device whose state is in `state`, syncing through
/// `folder`, its projects arriving in `projects`.
fn settings(folder: &Path, projects: &Path, state: &Path) -> Settings {
    Settings {
        folder: Some(folder.to_path_buf()),
        projects: Some(projects.to_path_buf()),
        record: Some(state.join("projects.toml")),
        ..Settings::default()
    }
}

#[test]
fn a_device_new_to_a_project_is_given_it_at_its_place_among_its_projects() {
    let place = tempfile::tempdir().expect("a temporary directory");
    let real = fs::canonicalize(place.path()).expect("real");
    let base = real.as_path();
    let folder = base.join("cloud");
    let (desk, pad) = (named("desk"), named("pad"));
    let on_desk = settings(
        &folder,
        &base.join("Desk Projects"),
        &base.join("desk state"),
    );
    let on_pad = settings(&folder, &base.join("Pad Projects"), &base.join("pad state"));
    let book = base.join("Desk Projects/Physics/Gauge Fields");
    fs::create_dir_all(book.join(".beresta")).expect("a project");
    fs::write(book.join("1. Fibers.md"), NOTE).expect("written");

    assert_eq!(
        start(&on_desk, &desk, &base.join("Desk Projects")).expect("started"),
        std::slice::from_ref(&book)
    );
    let sent = sync_all(&on_desk, &desk);
    assert!(matches!(sent[0].outcome, Outcome::Synced(..)), "{sent:?}");
    let id = project_id(&book).expect("given an id");
    assert!(
        folder.join(&id).join("logs/desk-id").is_file(),
        "its folder is named by its id"
    );

    let taken = sync_all(&on_pad, &pad);
    let arrived = base.join("Pad Projects/Physics/Gauge Fields");
    assert_eq!(taken.len(), 1);
    assert_eq!(project_id(&arrived), Some(id.clone()));
    assert_eq!(
        fs::read_to_string(arrived.join("1. Fibers.md"))
            .ok()
            .as_deref(),
        Some(NOTE)
    );
    assert_eq!(
        Synced::load(&on_pad).expect("read").id_of(&arrived),
        Some(id.as_str())
    );

    // A place taken by another project is left alone; a folder there that
    // holds none, empty or copied before syncing began, is taken as this
    // one, as is a project there without an id.
    let taken_home = base.join("Taken");
    fs::create_dir_all(taken_home.join("Physics/Gauge Fields/Inner/.beresta")).expect("a folder");
    fs::write(
        taken_home.join("Physics/Gauge Fields/Inner/.beresta/project.toml"),
        "id = \"zzzz-zzzz\"\n",
    )
    .expect("written");
    let on_taken = settings(&folder, &taken_home, &base.join("taken state"));
    assert_eq!(
        join(&on_taken, &named("taken")).expect("joined"),
        Vec::<PathBuf>::new()
    );
    let empty_home = base.join("Empty Home");
    fs::create_dir_all(empty_home.join("Physics/Gauge Fields")).expect("a folder");
    fs::write(empty_home.join("Physics/Gauge Fields/.DS_Store"), "").expect("written");
    let on_empty = settings(&folder, &empty_home, &base.join("empty state"));
    assert_eq!(
        join(&on_empty, &named("empty")).expect("joined"),
        [empty_home.join("Physics/Gauge Fields")]
    );
    let copied_home = base.join("Copied");
    fs::create_dir_all(copied_home.join("Physics/Gauge Fields/.beresta")).expect("a project");
    let on_copied = settings(&folder, &copied_home, &base.join("copied state"));
    assert_eq!(
        join(&on_copied, &named("copied")).expect("joined"),
        [copied_home.join("Physics/Gauge Fields")]
    );

    // Stopped on the pad and gone from there, it is not brought back.
    assert!(is_synced(&arrived));
    fs::create_dir_all(base.join("Empty")).expect("a folder");
    assert!(!is_synced(&base.join("Empty")), "a folder with no project");
    assert_eq!(
        stop(&on_pad, &pad, &arrived).expect("stopped"),
        std::slice::from_ref(&arrived)
    );
    assert!(!is_synced(&arrived));
    // Stopped once, it stops everywhere: the desk takes the choice at its
    // next sync, and lets the project go at the one after.
    let taken = sync_all(&on_desk, &desk);
    assert!(matches!(taken[0].outcome, Outcome::Synced(..)), "{taken:?}");
    assert!(!project_syncs(&book), "the choice reached the desk");
    assert!(sync_all(&on_desk, &desk).is_empty(), "let go");
    assert!(matches!(
        sync_project(&on_desk, &desk, &book).outcome,
        Outcome::Off
    ));
    fs::remove_dir_all(&arrived).expect("removed");
    assert_eq!(join(&on_pad, &pad).expect("joined"), Vec::<PathBuf>::new());
    // A place reaching outside the projects folder is refused.
    let storage = FolderStorage::new(&folder.join(&id));
    for log in [
        "logs/desk-id",
        "logs/pad-id",
        "logs/copied-id",
        "logs/empty-id",
    ] {
        storage.put(log, b"place ../Elsewhere\n").expect("put");
    }
    let on_fourth = settings(&folder, &base.join("Fourth"), &base.join("fourth state"));
    assert_eq!(
        join(&on_fourth, &named("fourth")).expect("joined"),
        Vec::<PathBuf>::new()
    );
    assert!(!base.join("Elsewhere").exists());
}

#[test]
fn a_project_moved_on_one_device_moves_on_the_others() {
    let place = tempfile::tempdir().expect("a temporary directory");
    let real = fs::canonicalize(place.path()).expect("real");
    let base = real.as_path();
    let folder = base.join("cloud");
    let (desk, pad) = (named("desk"), named("pad"));
    let on_desk = settings(&folder, &base.join("Desk"), &base.join("desk state"));
    let on_pad = settings(&folder, &base.join("Pad"), &base.join("pad state"));
    let book = base.join("Desk/Physics/Gauge Fields");
    fs::create_dir_all(book.join(".beresta")).expect("a project");
    fs::write(book.join("1. Fibers.md"), NOTE).expect("written");
    start(&on_desk, &desk, &book).expect("started");
    drop(sync_all(&on_desk, &desk));
    drop(sync_all(&on_pad, &pad));
    let on_the_pad = base.join("Pad/Physics/Gauge Fields");
    assert!(on_the_pad.join("1. Fibers.md").is_file(), "arrived");
    fs::write(base.join("Pad/Physics/.DS_Store"), "").expect("written");

    // The writer moves it on the desk; the desk's next sync says so, and
    // the pad's moves it there too, taking away the folder left empty.
    let moved = base.join("Desk/Gauge Theory/Papers/Gauge Fields");
    fs::create_dir_all(moved.parent().expect("a parent")).expect("made");
    fs::rename(&book, &moved).expect("moved");
    drop(sync_all(&on_desk, &desk));
    let synced = sync_all(&on_pad, &pad);
    let followed = base.join("Pad/Gauge Theory/Papers/Gauge Fields");
    assert_eq!(synced[0].root, followed, "{synced:?}");
    assert_eq!(synced[0].moved_from.as_ref(), Some(&on_the_pad));
    assert!(followed.join("1. Fibers.md").is_file());
    assert!(
        !base.join("Pad/Physics").exists(),
        "the folder left empty is taken away"
    );
    let id = project_id(&followed).expect("an id");
    assert_eq!(
        Synced::load(&on_pad).expect("read").id_of(&followed),
        Some(id.as_str())
    );

    // Following is not a move of its own: neither device moves again.
    for _ in 0..2 {
        assert!(
            sync_all(&on_desk, &desk)
                .iter()
                .all(|one| one.moved_from.is_none())
        );
        assert!(
            sync_all(&on_pad, &pad)
                .iter()
                .all(|one| one.moved_from.is_none())
        );
    }
    assert!(moved.is_dir() && followed.is_dir());

    // A later move on the pad is followed on the desk, unless the place is
    // taken there.
    let again = base.join("Pad/Gauge Fields");
    fs::rename(&followed, &again).expect("moved");
    let taken = base.join("Desk/Gauge Fields");
    fs::create_dir_all(&taken).expect("made");
    fs::write(taken.join("other.md"), NOTE).expect("written");
    fs::create_dir_all(taken.join("Other/.beresta")).expect("made");
    fs::write(
        taken.join("Other/.beresta/project.toml"),
        "id = \"zzzz-zzzz\"\n",
    )
    .expect("written");
    drop(sync_all(&on_pad, &pad));
    assert!(
        sync_all(&on_desk, &desk)
            .iter()
            .all(|one| one.moved_from.is_none())
    );
    assert!(moved.is_dir(), "left where it is");
    fs::remove_dir_all(&taken).expect("removed");
    let synced = sync_all(&on_desk, &desk);
    assert!(synced.iter().any(|one| one.root == taken), "{synced:?}");
    assert!(taken.join("1. Fibers.md").is_file());
}

#[test]
fn a_project_never_arrives_inside_another_project() {
    let place = tempfile::tempdir().expect("a temporary directory");
    let real = fs::canonicalize(place.path()).expect("real");
    let base = real.as_path();
    let folder = base.join("cloud");
    let desk = named("desk");
    let on_desk = settings(
        &folder,
        &base.join("Desk Projects"),
        &base.join("desk state"),
    );
    let paper = base.join("Desk Projects/Physics/Gauge Fields");
    fs::create_dir_all(paper.join(".beresta")).expect("a project");
    fs::write(paper.join("1. Fibers.md"), NOTE).expect("written");
    start(&on_desk, &desk, &paper).expect("started");
    let sent = sync_all(&on_desk, &desk);
    assert!(matches!(sent[0].outcome, Outcome::Synced(..)), "{sent:?}");

    // On a device new to it, the paper's place is a folder of a project
    // that holds it, as it is once papers are joined into one project.
    let inside_home = base.join("Inside");
    fs::create_dir_all(inside_home.join("Physics/.beresta")).expect("a project");
    fs::write(
        inside_home.join("Physics/.beresta/project.toml"),
        "id = \"yyyy-yyyy\"\n",
    )
    .expect("written");
    fs::create_dir_all(inside_home.join("Physics/Gauge Fields")).expect("a folder");
    let on_inside = settings(&folder, &inside_home, &base.join("inside state"));

    assert_eq!(
        join(&on_inside, &named("inside")).expect("joined"),
        Vec::<PathBuf>::new()
    );
    assert!(!inside_home.join("Physics/Gauge Fields/.beresta").exists());
}

#[test]
fn a_project_gone_from_a_device_and_stopped_on_another_is_let_go() {
    let place = tempfile::tempdir().expect("a temporary directory");
    let real = fs::canonicalize(place.path()).expect("real");
    let base = real.as_path();
    let folder = base.join("cloud");
    let (desk, pad) = (named("desk"), named("pad"));
    let on_desk = settings(&folder, &base.join("Desk"), &base.join("desk state"));
    let on_pad = settings(&folder, &base.join("Pad"), &base.join("pad state"));
    let paper = base.join("Desk/Gauge Fields");
    fs::create_dir_all(paper.join(".beresta")).expect("a project");
    fs::write(paper.join("1. Fibers.md"), NOTE).expect("written");
    start(&on_desk, &desk, &paper).expect("started");
    drop(sync_all(&on_desk, &desk));
    let arrived = join(&on_pad, &pad).expect("joined");
    drop(sync_all(&on_pad, &pad));

    // Thrown away on the pad, and kept still, it is missing there; once the
    // desk stops it, the pad lets it go rather than wait for it.
    fs::remove_dir_all(&arrived[0]).expect("thrown away");
    let missing = sync_all(&on_pad, &pad);
    assert!(
        matches!(missing[0].outcome, Outcome::Missing),
        "{missing:?}"
    );
    stop(&on_desk, &desk, &paper).expect("stopped");

    assert!(sync_all(&on_pad, &pad).is_empty(), "let go");
    assert!(Synced::load(&on_pad).expect("read").projects.is_empty());
}

#[test]
fn a_file_too_large_waits_until_the_writer_keeps_it() {
    let place = tempfile::tempdir().expect("a temporary directory");
    let real = fs::canonicalize(place.path()).expect("real");
    let base = real.as_path();
    let folder = base.join("cloud");
    let (desk, pad) = (named("desk"), named("pad"));
    let on_desk = settings(&folder, &base.join("Desk"), &base.join("desk state"));
    let on_pad = settings(&folder, &base.join("Pad"), &base.join("pad state"));
    let paper = base.join("Desk/Gauge Fields");
    let megabyte = vec![b'x'; 1024 * 1024];
    fs::create_dir_all(paper.join(".beresta")).expect("a project");
    fs::create_dir_all(paper.join("+code")).expect("a folder");
    fs::write(paper.join(".beresta/sync.toml"), "[large]\nmegabytes = 1\n").expect("rules");
    fs::write(paper.join("1. Fibers.md"), NOTE).expect("written");
    fs::write(paper.join("+code/run.csv"), b"t,x\n").expect("written");
    start(&on_desk, &desk, &paper).expect("started");
    drop(sync_all(&on_desk, &desk));
    let arrived = join(&on_pad, &pad).expect("joined").remove(0);
    drop(sync_all(&on_pad, &pad));
    assert!(arrived.join("+code/run.csv").is_file());

    // A large file made, and a small one grown large: neither goes, and what
    // went of the small one before stays as it was.
    fs::write(
        paper.join("+code/movie.mp4"),
        [megabyte.as_slice(), b"!"].concat(),
    )
    .expect("made");
    fs::write(
        paper.join("+code/run.csv"),
        [megabyte.as_slice(), b"!"].concat(),
    )
    .expect("grown");
    drop(sync_all(&on_desk, &desk));
    drop(sync_all(&on_pad, &pad));
    assert!(!arrived.join("+code/movie.mp4").exists(), "it waits");
    assert_eq!(
        fs::read(arrived.join("+code/run.csv")).expect("kept"),
        b"t,x\n"
    );
    let held: Vec<String> = beresta::history::scan::held(&paper)
        .expect("listed")
        .into_iter()
        .map(|(path, _, _)| path)
        .collect();
    assert_eq!(held, ["+code/movie.mp4", "+code/run.csv"]);

    // Kept, it goes.
    fs::write(
        paper.join(".beresta/sync.toml"),
        "[large]\nmegabytes = 1\n\n[keep]\npaths = [\"+code/movie.mp4\"]\n",
    )
    .expect("kept");
    drop(sync_all(&on_desk, &desk));
    drop(sync_all(&on_pad, &pad));
    assert!(arrived.join("+code/movie.mp4").is_file(), "it goes");
}

#[test]
fn a_project_made_by_hand_in_the_projects_folder_starts_syncing() {
    let place = tempfile::tempdir().expect("a temporary directory");
    let real = fs::canonicalize(place.path()).expect("real");
    let base = real.as_path();
    let desk = named("desk");
    let on_desk = settings(
        &base.join("cloud"),
        &base.join("Desk"),
        &base.join("desk state"),
    );
    let by_hand = base.join("Desk/By Hand");
    fs::create_dir_all(by_hand.join(".beresta")).expect("made");
    fs::write(by_hand.join("1. Note.md"), NOTE).expect("written");
    let stopped = base.join("Desk/Stopped");
    fs::create_dir_all(stopped.join(".beresta")).expect("made");
    fs::write(
        stopped.join(".beresta/project.toml"),
        "id = \"yyyy-yyyy\"\nsync = false\n",
    )
    .expect("written");

    let synced = sync_all(&on_desk, &desk);
    assert!(
        synced
            .iter()
            .any(|one| one.root == by_hand && matches!(one.outcome, Outcome::Synced(..))),
        "{synced:?}"
    );
    assert!(project_syncs(&by_hand));
    assert!(
        !project_syncs(&stopped),
        "one the writer stopped stays stopped"
    );
}

#[test]
fn a_synced_project_moved_anywhere_is_followed() {
    let place = tempfile::tempdir().expect("a temporary directory");
    let real = fs::canonicalize(place.path()).expect("real");
    let base = real.as_path();
    let desk = named("desk");
    let on_desk = settings(
        &base.join("cloud"),
        &base.join("Projects"),
        &base.join("state"),
    );
    let book = base.join("Projects/Book");
    fs::create_dir_all(book.join(".beresta")).expect("a project");
    fs::write(book.join("1. Fibers.md"), NOTE).expect("written");
    start(&on_desk, &desk, &book).expect("started");
    let id = project_id(&book).expect("given an id");

    // Moved within the projects folder, a sync finds it.
    let shelved = base.join("Projects/Shelf/Book");
    fs::create_dir_all(shelved.parent().expect("a parent")).expect("made");
    fs::rename(&book, &shelved).expect("moved");
    let synced = sync_all(&on_desk, &desk);
    assert_eq!(synced[0].root, shelved);
    assert!(
        matches!(synced[0].outcome, Outcome::Synced(..)),
        "{synced:?}"
    );

    // Moved out of it, the sync says it is missing, and opening it in beresta
    // tells the record where it went.
    let away = base.join("Elsewhere/Book");
    fs::create_dir_all(away.parent().expect("a parent")).expect("made");
    fs::rename(&shelved, &away).expect("moved");
    let synced = sync_all(&on_desk, &desk);
    assert!(matches!(synced[0].outcome, Outcome::Missing), "{synced:?}");
    History::open_as(&away, desk.clone(), on_desk.clone()).expect("opened");
    assert_eq!(
        Synced::load(&on_desk)
            .expect("read")
            .id_of(&fs::canonicalize(&away).expect("real")),
        Some(id.as_str())
    );
    let synced = sync_all(&on_desk, &desk);
    assert!(
        matches!(synced[0].outcome, Outcome::Synced(..)),
        "{synced:?}"
    );

    // With its log lost from the sync folder, a project this device syncs
    // is not brought in a second time at the place another device gives.
    let storage = FolderStorage::new(&base.join("cloud").join(&id));
    fs::remove_file(base.join("cloud").join(&id).join("logs/desk-id")).expect("removed");
    storage.put("logs/pad-id", b"place Book\n").expect("put");
    assert_eq!(
        join(&on_desk, &desk).expect("joined"),
        Vec::<PathBuf>::new()
    );

    // A project brought here some other way, cloned with git, say, is
    // followed when opened if it syncs, and not if it does not.
    for (name, is_synced) in [("Cloned", true), ("Kept", false)] {
        let root = base.join(name);
        fs::create_dir_all(root.join(".beresta")).expect("a project");
        set_project_id(&root, &format!("{}-0000", name.to_lowercase()), is_synced).expect("named");
        History::open_as(&root, desk.clone(), on_desk.clone()).expect("opened");
        assert_eq!(
            Synced::load(&on_desk).expect("read").id_of(&root).is_some(),
            is_synced,
            "{name}"
        );
    }
}

// Unix permissions and links; Windows has its own.
#[cfg(unix)]
#[test]
fn a_place_is_read_within_the_projects_folder_however_it_is_named() {
    use beresta::history::projects::place_of;

    let place = tempfile::tempdir().expect("a temporary directory");
    let real = fs::canonicalize(place.path()).expect("real");
    let book = real.join("Projects/Physics/Book");
    fs::create_dir_all(&book).expect("a folder");
    let link = real.join("Linked");
    std::os::unix::fs::symlink(real.join("Projects"), &link).expect("linked");
    let linked = settings(&real.join("cloud"), &link, &real.join("state"));

    assert_eq!(place_of(&linked, &book).as_deref(), Some("Physics/Book"));
    assert_eq!(
        place_of(&linked, &real.join("Away/Book")).as_deref(),
        Some("Book")
    );
}

#[test]
fn a_project_already_syncing_is_left_to_that_sync() {
    let place = tempfile::tempdir().expect("a temporary directory");
    let real = fs::canonicalize(place.path()).expect("real");
    let base = real.as_path();
    let on_desk = settings(
        &base.join("cloud"),
        &base.join("Projects"),
        &base.join("state"),
    );
    let book = base.join("Projects/Book");
    fs::create_dir_all(book.join(".beresta/history")).expect("a project");
    let synced = sync_project(&on_desk, &named("desk"), &book);
    assert!(
        matches!(synced.outcome, Outcome::Off),
        "a project syncs only once chosen: {synced:?}"
    );
    set_project_syncs(&book, true).expect("chosen");
    let lock = fs::File::create(book.join(".beresta/history/lock")).expect("made");
    lock.lock().expect("locked");

    let synced = sync_project(&on_desk, &named("desk"), &book);
    assert!(matches!(synced.outcome, Outcome::Busy), "{synced:?}");
    drop(lock);
    let synced = sync_project(&on_desk, &named("desk"), &book);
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

/// Storage whose files may be taken off the device, as iCloud Drive takes
/// them when room runs short: there, and unreadable until brought back.
struct Offloading {
    inner: FolderStorage,
    offloaded: std::cell::RefCell<Vec<String>>,
    puts: std::cell::RefCell<Vec<String>>,
}

impl Storage for Offloading {
    fn put(&self, key: &str, bytes: &[u8]) -> Result<(), beresta::history::HistoryError> {
        self.puts.borrow_mut().push(key.to_owned());
        self.offloaded.borrow_mut().retain(|gone| gone != key);
        self.inner.put(key, bytes)
    }

    fn get(&self, key: &str) -> Result<Option<Vec<u8>>, beresta::history::HistoryError> {
        let is_offloaded = self.offloaded.borrow().iter().any(|gone| gone == key);
        if is_offloaded {
            Ok(None)
        } else {
            self.inner.get(key)
        }
    }

    fn has(&self, key: &str) -> Result<bool, beresta::history::HistoryError> {
        self.inner.has(key)
    }

    fn list(&self, prefix: &str) -> Result<Vec<String>, beresta::history::HistoryError> {
        self.inner.list(prefix)
    }
}

#[test]
fn a_log_taken_off_the_device_is_written_again_only_when_it_changed() {
    let world = world();
    let storage = Offloading {
        inner: FolderStorage::new(&world.place.path().join("cloud")),
        offloaded: std::cell::RefCell::new(Vec::new()),
        puts: std::cell::RefCell::new(Vec::new()),
    };
    let desk = &world.desk;
    desk.write("1. Fibers.md", NOTE);
    desk.history().sync(&storage, None).expect("synced");
    let log = "logs/desk-id".to_owned();
    let writes = |storage: &Offloading| {
        storage
            .puts
            .borrow()
            .iter()
            .filter(|key| **key == log)
            .count()
    };
    let before = writes(&storage);

    storage.offloaded.borrow_mut().push(log.clone());
    desk.history().sync(&storage, None).expect("synced");
    assert_eq!(writes(&storage), before, "unchanged, so left alone");

    desk.write("1. Fibers.md", "Rewritten.\n");
    desk.history().sync(&storage, None).expect("synced");
    assert_eq!(writes(&storage), before + 1, "changed, so written");

    // A device that cannot read it says so.
    storage.offloaded.borrow_mut().push(log.clone());
    let report = world.pad.history().sync(&storage, None).expect("synced");
    assert_eq!(report.unfound, [log]);
}

#[test]
fn a_package_s_sources_sync_and_what_its_tools_make_and_its_data_do_not() {
    let world = world();
    let desk = &world.desk;
    desk.write("+code/pyproject.toml", "[project]\nname = \"gauge\"\n");
    desk.write("+code/9.4_field_torus.py", "print(1)\n");
    desk.write("+code/gauge/__init__.py", "from gauge.torus import field\n");
    desk.write("+code/venv/lib/site.py", "made\n");
    desk.write("+code/build/lib/gauge.py", "made\n");
    desk.write("+code/__pycache__/vortex.cpython-313.pyc", "made\n");
    desk.write("+code/.venv/bin/python", "made\n");
    desk.write("+code/results/run.npy", "data\n");
    desk.write("+figures/build/torus.svg", "<svg/>\n");
    desk.sync(&world.storage);

    let pad = &world.pad;
    pad.sync(&world.storage);
    assert_eq!(
        pad.read("+code/9.4_field_torus.py").as_deref(),
        Some("print(1)\n")
    );
    assert!(pad.read("+code/pyproject.toml").is_some());
    assert!(
        pad.read("+figures/build/torus.svg").is_some(),
        "not a package's"
    );
    assert!(
        pad.read("+code/gauge/__init__.py").is_some(),
        "Python's own, not scratch"
    );
    for made in [
        "+code/venv/lib/site.py",
        "+code/build/lib/gauge.py",
        "+code/__pycache__/vortex.cpython-313.pyc",
        "+code/results/run.npy",
    ] {
        assert_eq!(pad.read(made), None, "{made}");
    }
    let left: Vec<String> = beresta::history::scan::unsynced(&desk.root)
        .expect("listed")
        .into_iter()
        .map(|(path, rule)| format!("{path} ({rule})"))
        .collect();
    assert_eq!(
        left,
        [
            "+code/.venv (the path rule: hidden)",
            "+code/__pycache__ (built in: made by a tool, __pycache__)",
            "+code/build (built in: a package's toolchain, build)",
            "+code/results/run.npy (built in: data, *.npy)",
            "+code/venv (built in: a package's toolchain, venv)",
        ]
    );
}

#[test]
fn what_the_writer_leaves_out_stays_on_each_device_and_a_kept_path_syncs() {
    let world = world();
    let desk = &world.desk;
    desk.write("+code/results/table.txt", "rows\n");
    desk.write("+code/results/final.txt", "the figure's\n");
    desk.sync(&world.storage);
    let pad = &world.pad;
    pad.sync(&world.storage);
    assert!(pad.read("+code/results/table.txt").is_some());

    desk.write(
        ".beresta/sync.toml",
        "[leave]\npaths = [\"+code/results\"]\n\n[keep]\npaths = [\"+code/results/final.txt\"]\n",
    );
    desk.write("+code/results/table.txt", "more rows\n");
    desk.write("+code/results/final.txt", "the figure's, again\n");
    desk.sync(&world.storage);
    pad.sync(&world.storage);
    assert_eq!(
        pad.read("+code/results/table.txt").as_deref(),
        Some("rows\n"),
        "left out, so the pad keeps its own copy and is sent no change"
    );
    assert_eq!(
        pad.read("+code/results/final.txt").as_deref(),
        Some("the figure's, again\n"),
        "kept"
    );
    assert!(pad.read(".beresta/sync.toml").is_some(), "the rules sync");
    let left: Vec<String> = beresta::history::scan::unsynced(&desk.root)
        .expect("listed")
        .into_iter()
        .map(|(path, _)| path)
        .collect();
    assert_eq!(left, ["+code/results"], "the folder once, for all it holds");
}

#[test]
fn a_project_that_is_itself_a_package_leaves_out_what_its_toolchain_makes() {
    let world = world();
    let desk = &world.desk;
    desk.write("Cargo.toml", "[package]\nname = \"notes\"\n");
    desk.write("target/debug/notes", "made\n");
    desk.write("1. Fibers.md", NOTE);
    desk.sync(&world.storage);
    let pad = &world.pad;
    pad.sync(&world.storage);
    assert!(pad.read("1. Fibers.md").is_some());
    assert_eq!(pad.read("target/debug/notes"), None);
}

#[test]
fn rules_that_cannot_be_read_stop_the_sync_rather_than_guess() {
    let world = world();
    let desk = &world.desk;
    desk.write("1. Fibers.md", NOTE);
    desk.write(".beresta/sync.toml", "[leave]\npaths = [\"+code/*.npy\"]\n");
    let failed = desk.history().sync(&world.storage, None);
    assert!(failed.is_err());
}

#[test]
fn a_folder_that_becomes_a_package_keeps_what_its_toolchain_made_on_each_device() {
    let world = world();
    let desk = &world.desk;
    desk.write("+code/build/notes.txt", "the writer's\n");
    desk.sync(&world.storage);
    let pad = &world.pad;
    pad.sync(&world.storage);
    assert!(pad.read("+code/build/notes.txt").is_some());

    desk.write("+code/pyproject.toml", "[project]\nname = \"gauge\"\n");
    desk.sync(&world.storage);
    pad.sync(&world.storage);
    assert!(pad.read("+code/pyproject.toml").is_some());
    assert_eq!(
        pad.read("+code/build/notes.txt").as_deref(),
        Some("the writer's\n"),
        "left out now, and kept"
    );
}

#[test]
fn changes_to_the_record_made_at_once_are_all_kept() {
    let place = tempfile::tempdir().expect("a temporary directory");
    let settings = Settings {
        record: Some(place.path().join("state").join("projects.toml")),
        ..Settings::default()
    };
    // Two writers, as the app and the background agent may be, each adding
    // its own projects to the record at the same time.
    let writers: Vec<_> = ["app", "agent"]
        .into_iter()
        .map(|writer| {
            let settings = settings.clone();
            std::thread::spawn(move || {
                for n in 0..40 {
                    Synced::change(&settings, |synced| {
                        let id = format!("{writer}-{n}");
                        synced.projects.insert(id.clone(), PathBuf::from(id));
                        Ok(())
                    })
                    .expect("the record changes");
                }
            })
        })
        .collect();
    for writer in writers {
        writer.join().expect("the writer finishes");
    }
    let record = Synced::load(&settings).expect("it reads");
    assert_eq!(record.projects.len(), 80, "no change was lost");
}
