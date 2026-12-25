//! The revision store: immutable objects named by the hash of their bytes,
//! and each device's log of the revisions its head has pointed to.
//!
//! The store lives in `.beresta/history/`, which the path rule keeps on the
//! device: `objects/` holds blobs, snapshots, and revisions under the first
//! two characters of their names, `logs/` one log per device, this device's
//! and copies of the others', and beside them the index, the settings, and
//! the record of what has been sent to storage.

use std::collections::BTreeMap;
use std::fmt::{self, Write as _};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use crate::history::HistoryError;

/// The directory, inside `.beresta/`, that holds the history.
pub const HISTORY_DIRECTORY: &str = "history";

/// The name of an object: the BLAKE3 hash of its bytes.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObjectName([u8; 32]);

impl ObjectName {
    /// The name of `bytes`.
    #[must_use]
    pub fn of(bytes: &[u8]) -> Self {
        Self(*blake3::hash(bytes).as_bytes())
    }

    /// The first eight characters, enough to name a revision to the writer.
    #[must_use]
    pub fn short(&self) -> String {
        self.to_string()[..8].to_owned()
    }

    /// Where the object sits under an `objects/` directory, or in storage.
    #[must_use]
    pub fn key(&self) -> String {
        let hex = self.to_string();

        format!("objects/{}/{}", &hex[..2], &hex[2..])
    }
}

impl fmt::Display for ObjectName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0
            .iter()
            .try_for_each(|byte| write!(formatter, "{byte:02x}"))
    }
}

impl fmt::Debug for ObjectName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.short())
    }
}

impl FromStr for ObjectName {
    type Err = HistoryError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let mut bytes = [0u8; 32];
        let is_hex = text.len() == 64 && text.is_ascii();
        let parsed = is_hex
            && bytes.iter_mut().enumerate().all(|(n, byte)| {
                u8::from_str_radix(&text[2 * n..2 * n + 2], 16)
                    .map(|value| *byte = value)
                    .is_ok()
            });

        if parsed {
            Ok(Self(bytes))
        } else {
            Err(HistoryError::Corrupt(format!("not an object name: {text}")))
        }
    }
}

/// The objects one object names, by whether it waits for them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Named {
    /// Those it is stored only beside: a revision's history and snapshot, a
    /// snapshot's writing.
    pub awaited: Vec<ObjectName>,
    /// The blobs of a snapshot's media, which may arrive after it.
    pub following: Vec<ObjectName>,
}

/// The extensions of media: files large and never merged, whose bytes may
/// reach a device after the revision that names them, so that a book or a
/// photograph on its way never holds back the writing beside it. Any other
/// file arrives with its revision.
pub const MEDIA_EXTENSIONS: [&str; 22] = [
    "pdf", "djvu", "epub", "png", "jpg", "jpeg", "gif", "tif", "tiff", "heic", "webp", "otf",
    "ttf", "woff", "woff2", "mp3", "m4a", "wav", "mp4", "mov", "zip", "gz",
];

/// Whether the file at `path` is media, whose bytes may follow the revision
/// that names it.
#[must_use]
pub fn may_follow(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            MEDIA_EXTENSIONS
                .iter()
                .any(|media| extension.eq_ignore_ascii_case(media))
        })
}

/// Every shared path of the project at one moment, with the blob each holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// Paths from the project root, `/` between names, to their blobs.
    pub files: BTreeMap<String, ObjectName>,
}

impl Snapshot {
    const HEADER: &'static str = "beresta snapshot";

    fn encode(&self) -> Vec<u8> {
        let mut text = format!("{}\n", Self::HEADER);
        for (path, blob) in &self.files {
            let _ = writeln!(text, "{blob} {path}");
        }

        text.into_bytes()
    }

    /// A snapshot read from its bytes.
    ///
    /// # Errors
    ///
    /// The bytes are not a snapshot.
    pub fn decode(bytes: &[u8]) -> Result<Self, HistoryError> {
        let text = std::str::from_utf8(bytes)
            .map_err(|_| HistoryError::Corrupt("a snapshot is not text".to_owned()))?;
        let mut lines = text.lines();
        let mut files = BTreeMap::new();
        let is_snapshot = lines.next() == Some(Self::HEADER);
        for line in lines.filter(|_| is_snapshot) {
            let (blob, path) = line
                .split_once(' ')
                .ok_or_else(|| HistoryError::Corrupt(format!("a snapshot line: {line}")))?;
            files.insert(path.to_owned(), blob.parse()?);
        }

        if is_snapshot {
            Ok(Self { files })
        } else {
            Err(HistoryError::Corrupt("not a snapshot".to_owned()))
        }
    }
}

/// One state of the project in its history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Revision {
    /// The project's files at this state.
    pub snapshot: ObjectName,
    /// The revisions it follows: none for the first, two for a merge.
    pub parents: Vec<ObjectName>,
    /// The device that made it.
    pub device: String,
    /// When it was made, in seconds since 1970, UTC.
    pub time: u64,
}

impl Revision {
    const HEADER: &'static str = "beresta revision";

    fn encode(&self) -> Vec<u8> {
        let mut text = format!("{}\nsnapshot {}\n", Self::HEADER, self.snapshot);
        for parent in &self.parents {
            let _ = writeln!(text, "parent {parent}");
        }
        let _ = write!(text, "device {}\ntime {}\n", self.device, self.time);

        text.into_bytes()
    }

    /// A revision read from its bytes.
    ///
    /// # Errors
    ///
    /// The bytes are not a revision.
    pub fn decode(bytes: &[u8]) -> Result<Self, HistoryError> {
        let corrupt = |what: &str| HistoryError::Corrupt(format!("a revision: {what}"));
        let text = std::str::from_utf8(bytes).map_err(|_| corrupt("not text"))?;
        let mut lines = text.lines();
        let mut snapshot = None;
        let mut parents = Vec::new();
        let mut device = None;
        let mut time = None;
        let is_revision = lines.next() == Some(Self::HEADER);
        for line in lines.filter(|_| is_revision) {
            let (key, value) = line.split_once(' ').ok_or_else(|| corrupt(line))?;
            match key {
                "snapshot" => snapshot = Some(value.parse()?),
                "parent" => parents.push(value.parse()?),
                "device" => device = Some(value.to_owned()),
                "time" => time = value.parse().ok(),
                _ => {}
            }
        }

        Ok(Self {
            snapshot: snapshot
                .filter(|_| is_revision)
                .ok_or_else(|| corrupt("no snapshot"))?,
            parents,
            device: device.ok_or_else(|| corrupt("no device"))?,
            time: time.ok_or_else(|| corrupt("no time"))?,
        })
    }
}

/// A line of a device's log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LogEntry {
    /// The device's name, as the writer gave it or the machine reports it.
    Device(String),
    /// The device's head moved to this revision, one it made or one it
    /// took from another device.
    Head(ObjectName),
    /// The writer named a revision.
    Name(ObjectName, String),
    /// Where the project sits in the device's vault, from the vault's
    /// folder.
    Place(String),
    /// The writer moved the project on the device, at this time, to this
    /// place in its vault: what the other devices follow.
    Moved(u64, String),
}

impl LogEntry {
    fn encode(&self) -> String {
        match self {
            Self::Device(name) => format!("device {name}\n"),
            Self::Head(revision) => format!("head {revision}\n"),
            Self::Name(revision, name) => format!("name {revision} {name}\n"),
            Self::Place(place) => format!("place {place}\n"),
            Self::Moved(time, place) => format!("moved {time} {place}\n"),
        }
    }

    fn decode(line: &str) -> Result<Self, HistoryError> {
        let corrupt = || HistoryError::Corrupt(format!("a log line: {line}"));
        let (key, value) = line.split_once(' ').ok_or_else(corrupt)?;
        match key {
            "device" => Ok(Self::Device(value.to_owned())),
            "head" => Ok(Self::Head(value.parse()?)),
            "name" => {
                let (revision, name) = value.split_once(' ').ok_or_else(corrupt)?;
                Ok(Self::Name(revision.parse()?, name.to_owned()))
            }
            "place" => Ok(Self::Place(value.to_owned())),
            "moved" => {
                let (time, place) = value.split_once(' ').ok_or_else(corrupt)?;
                Ok(Self::Moved(
                    time.parse().map_err(|_| corrupt())?,
                    place.to_owned(),
                ))
            }
            _ => Err(corrupt()),
        }
    }
}

/// A device's log, as a whole.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Log {
    /// Its lines, oldest first.
    pub entries: Vec<LogEntry>,
}

impl Log {
    /// The revision the device's head points to now.
    #[must_use]
    pub fn head(&self) -> Option<ObjectName> {
        self.entries.iter().rev().find_map(|entry| match entry {
            LogEntry::Head(revision) => Some(*revision),
            _ => None,
        })
    }

    /// The device's name, if its log gives one.
    #[must_use]
    pub fn device_name(&self) -> Option<&str> {
        self.entries.iter().rev().find_map(|entry| match entry {
            LogEntry::Device(name) => Some(name.as_str()),
            _ => None,
        })
    }

    /// Where the project sits in the device's vault, if its log says.
    #[must_use]
    pub fn place(&self) -> Option<&str> {
        self.entries.iter().rev().find_map(|entry| match entry {
            LogEntry::Place(place) | LogEntry::Moved(_, place) => Some(place.as_str()),
            _ => None,
        })
    }

    /// The last time the writer moved the project on the device, and where
    /// to, if they ever did.
    #[must_use]
    pub fn last_move(&self) -> Option<(u64, &str)> {
        self.entries.iter().rev().find_map(|entry| match entry {
            LogEntry::Moved(time, place) => Some((*time, place.as_str())),
            _ => None,
        })
    }

    /// The names the device gave revisions.
    pub fn names(&self) -> impl Iterator<Item = (ObjectName, &str)> {
        self.entries.iter().filter_map(|entry| match entry {
            LogEntry::Name(revision, name) => Some((*revision, name.as_str())),
            _ => None,
        })
    }

    /// The log as stored.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        self.entries
            .iter()
            .map(LogEntry::encode)
            .collect::<String>()
            .into_bytes()
    }

    /// A log read back; a torn last line, from a write cut short by a synced
    /// folder, is left for the next read.
    ///
    /// # Errors
    ///
    /// A line that is whole and not a log line.
    pub fn decode(bytes: &[u8]) -> Result<Self, HistoryError> {
        let text = String::from_utf8_lossy(bytes);
        let whole = text.rfind('\n').map_or("", |end| &text[..end]);
        let entries = whole
            .lines()
            .filter(|line| !line.is_empty())
            .map(LogEntry::decode)
            .collect::<Result<_, _>>()?;

        Ok(Self { entries })
    }
}

/// The store of one project on one device.
pub struct Store {
    directory: PathBuf,
}

impl Store {
    /// The store of the project at `root`, made if it is not there yet.
    ///
    /// # Errors
    ///
    /// The directories cannot be made.
    pub fn open(root: &Path) -> Result<Self, HistoryError> {
        let directory = root
            .join(crate::project::paths::PROJECT_DIRECTORY)
            .join(HISTORY_DIRECTORY);
        for inner in ["objects", "logs"] {
            let path = directory.join(inner);
            fs::create_dir_all(&path).map_err(|source| HistoryError::io(&path, source))?;
        }

        Ok(Self { directory })
    }

    /// The directory the store keeps its files in.
    #[must_use]
    pub fn directory(&self) -> &Path {
        &self.directory
    }

    /// Stores `bytes` as an object and returns its name; storing an object
    /// already there writes nothing.
    ///
    /// # Errors
    ///
    /// The object cannot be written.
    pub fn put(&self, bytes: &[u8]) -> Result<ObjectName, HistoryError> {
        let name = ObjectName::of(bytes);
        let path = self.directory.join(name.key());
        if !path.exists() {
            write_atomically(&path, bytes)?;
        }

        Ok(name)
    }

    /// Stores the contents of the file at `file` as an object, by copying
    /// the file, which on a disk that clones files (APFS, on a Mac and an
    /// iPad) takes no room of its own until one of them changes: a library
    /// of PDFs is not kept twice. The copy is what is hashed, so a file
    /// changing meanwhile cannot be stored under another's name.
    ///
    /// # Errors
    ///
    /// The file cannot be copied or read, or the object written.
    pub fn put_file(&self, file: &Path) -> Result<ObjectName, HistoryError> {
        let temporary = temporary_beside(&self.directory.join("copy"));
        let stored = fs::copy(file, &temporary)
            .and_then(|_| fs::read(&temporary))
            .map_err(|source| HistoryError::io(file, source))
            .and_then(|bytes| {
                let name = ObjectName::of(&bytes);
                let path = self.directory.join(name.key());
                if !path.exists() {
                    let parent = path.parent().unwrap_or(&self.directory);
                    fs::create_dir_all(parent)
                        .and_then(|()| fs::rename(&temporary, &path))
                        .map_err(|source| HistoryError::io(&path, source))?;
                }
                Ok(name)
            });
        let _ = fs::remove_file(&temporary);

        stored
    }

    /// Writes the object `name` out to `file`, by copying it, so that on a
    /// disk that clones files the two share their room.
    ///
    /// # Errors
    ///
    /// The store does not hold it, or the file cannot be written.
    pub fn copy_out(&self, name: ObjectName, file: &Path) -> Result<(), HistoryError> {
        let directory = file.parent().unwrap_or(Path::new("."));
        let temporary = temporary_beside(file);
        let written = fs::create_dir_all(directory)
            .and_then(|()| fs::copy(self.directory.join(name.key()), &temporary))
            .and_then(|_| fs::rename(&temporary, file));
        if written.is_err() {
            let _ = fs::remove_file(&temporary);
        }

        written.map_err(|source| HistoryError::io(file, source))
    }

    /// Stores an object fetched from elsewhere, after checking that its
    /// bytes are the ones its name says.
    ///
    /// # Errors
    ///
    /// The bytes do not hash to `name`, or cannot be written.
    pub fn put_named(&self, name: ObjectName, bytes: &[u8]) -> Result<(), HistoryError> {
        if ObjectName::of(bytes) == name {
            self.put(bytes).map(|_| ())
        } else {
            Err(HistoryError::Corrupt(format!(
                "object {} does not match its name",
                name.short()
            )))
        }
    }

    /// Whether the store holds the object.
    #[must_use]
    pub fn has(&self, name: ObjectName) -> bool {
        self.directory.join(name.key()).exists()
    }

    /// The bytes of an object.
    ///
    /// # Errors
    ///
    /// The store does not hold it, or it cannot be read.
    pub fn get(&self, name: ObjectName) -> Result<Vec<u8>, HistoryError> {
        let path = self.directory.join(name.key());

        fs::read(&path).map_err(|source| HistoryError::io(&path, source))
    }

    /// Stores a snapshot.
    ///
    /// # Errors
    ///
    /// It cannot be written.
    pub fn put_snapshot(&self, snapshot: &Snapshot) -> Result<ObjectName, HistoryError> {
        self.put(&snapshot.encode())
    }

    /// Reads a snapshot.
    ///
    /// # Errors
    ///
    /// It is missing or is not a snapshot.
    pub fn snapshot(&self, name: ObjectName) -> Result<Snapshot, HistoryError> {
        Snapshot::decode(&self.get(name)?)
    }

    /// Stores a revision.
    ///
    /// # Errors
    ///
    /// It cannot be written.
    pub fn put_revision(&self, revision: &Revision) -> Result<ObjectName, HistoryError> {
        self.put(&revision.encode())
    }

    /// Reads a revision.
    ///
    /// # Errors
    ///
    /// It is missing or is not a revision.
    pub fn revision(&self, name: ObjectName) -> Result<Revision, HistoryError> {
        Revision::decode(&self.get(name)?)
    }

    /// The objects a stored object names directly: a revision's snapshot
    /// and parents, a snapshot's blobs; a blob names none. Those it is
    /// stored only beside are awaited; the blobs of media, which may follow
    /// it (see [`may_follow`]), are not.
    ///
    /// # Errors
    ///
    /// The object cannot be read.
    pub fn named_by(bytes: &[u8]) -> Result<Named, HistoryError> {
        let named = if bytes.starts_with(Revision::HEADER.as_bytes()) {
            let revision = Revision::decode(bytes)?;
            let mut awaited = revision.parents;
            awaited.push(revision.snapshot);
            Named {
                awaited,
                following: Vec::new(),
            }
        } else if bytes.starts_with(Snapshot::HEADER.as_bytes()) {
            let (following, awaited): (Vec<_>, Vec<_>) = Snapshot::decode(bytes)?
                .files
                .into_iter()
                .partition(|(path, _)| may_follow(path));
            Named {
                awaited: awaited.into_iter().map(|(_, blob)| blob).collect(),
                following: following.into_iter().map(|(_, blob)| blob).collect(),
            }
        } else {
            Named::default()
        };

        Ok(named)
    }

    /// The log of `device`, empty when it has none here.
    ///
    /// # Errors
    ///
    /// It cannot be read or is not a log.
    pub fn log(&self, device: &str) -> Result<Log, HistoryError> {
        let path = self.log_path(device);
        let log = if path.exists() {
            Log::decode(&fs::read(&path).map_err(|source| HistoryError::io(&path, source))?)?
        } else {
            Log::default()
        };

        Ok(log)
    }

    /// Replaces the log of `device`.
    ///
    /// # Errors
    ///
    /// It cannot be written.
    pub fn set_log(&self, device: &str, log: &Log) -> Result<(), HistoryError> {
        write_atomically(&self.log_path(device), &log.encode())
    }

    /// The devices whose logs the store holds.
    ///
    /// # Errors
    ///
    /// The logs directory cannot be read.
    pub fn devices(&self) -> Result<Vec<String>, HistoryError> {
        let path = self.directory.join("logs");
        let mut devices: Vec<String> = fs::read_dir(&path)
            .map_err(|source| HistoryError::io(&path, source))?
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| !name.starts_with('.'))
            .collect();
        devices.sort();

        Ok(devices)
    }

    fn log_path(&self, device: &str) -> PathBuf {
        self.directory.join("logs").join(device)
    }
}

/// A hidden file beside `path` for writing it whole before it is moved into place, its name
/// unique to this process and this call, so two writers in one process, a note saving while a
/// sync writes, never share one.
fn temporary_beside(path: &Path) -> PathBuf {
    static WRITTEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = WRITTEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let name = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());

    path.with_file_name(format!(".{name}.beresta-{}-{n}", std::process::id()))
}

/// Writes `bytes` to `path` so that a reader sees the old file or the new,
/// never part of one: into a hidden file beside it, then renamed over it.
///
/// # Errors
///
/// The directory cannot be made, or the file written or renamed.
pub fn write_atomically(path: &Path, bytes: &[u8]) -> Result<(), HistoryError> {
    let directory = path.parent().unwrap_or(Path::new("."));
    let temporary = temporary_beside(path);
    let written = fs::create_dir_all(directory)
        .and_then(|()| {
            let mut file = fs::File::create(&temporary)?;
            file.write_all(bytes)?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&temporary, path));
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }

    written.map_err(|source| HistoryError::io(path, source))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_at_once_to_one_file_each_land_whole() {
        let directory = tempfile::tempdir().expect("a temporary directory");
        let path = directory.path().join("Note.md");
        let writers: Vec<_> = (0..4)
            .map(|writer| {
                let path = path.clone();
                std::thread::spawn(move || {
                    let text = format!("writer {writer}\n").repeat(500);
                    for _ in 0..25 {
                        write_atomically(&path, text.as_bytes()).expect("written whole");
                    }
                })
            })
            .collect();
        for writer in writers {
            writer.join().expect("the writer finishes");
        }
        let text = fs::read_to_string(&path).expect("read");
        assert_eq!(
            text.lines().collect::<std::collections::HashSet<_>>().len(),
            1
        );
        let left: Vec<_> = fs::read_dir(directory.path()).expect("listed").collect();
        assert_eq!(left.len(), 1, "no temporary file is left behind");
    }

    #[test]
    fn a_file_stored_by_copying_is_named_by_its_bytes_and_copied_back_out() {
        let directory = tempfile::tempdir().expect("a temporary directory");
        let store = Store::open(&directory.path().join("store")).expect("the store opens");
        let file = directory.path().join("paper.pdf");
        fs::write(&file, b"%PDF a paper").expect("written");
        let name = store.put_file(&file).expect("stored");
        assert_eq!(name, ObjectName::of(b"%PDF a paper"));
        assert_eq!(store.get(name).expect("read back"), b"%PDF a paper");
        assert_eq!(store.put_file(&file).expect("stored again"), name);
        let out = directory.path().join("out/again.pdf");
        store.copy_out(name, &out).expect("copied out");
        assert_eq!(fs::read(&out).expect("read"), b"%PDF a paper");
        let leftovers: Vec<_> = fs::read_dir(store.directory())
            .expect("read")
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().starts_with(".copy"))
            .collect();
        assert!(
            leftovers.is_empty(),
            "no copy is left behind: {leftovers:?}"
        );
        assert!(store.put_file(&directory.path().join("gone.pdf")).is_err());
    }

    #[test]
    fn objects_are_named_by_their_bytes_and_read_back() {
        let directory = tempfile::tempdir().expect("a temporary directory");
        let store = Store::open(directory.path()).expect("the store opens");
        let name = store.put(b"a note").expect("the blob is stored");

        assert_eq!(name, ObjectName::of(b"a note"));
        assert_eq!(store.put(b"a note").expect("stored again"), name);
        assert_eq!(store.get(name).expect("read back"), b"a note");
        assert_eq!(
            name.to_string().parse::<ObjectName>().expect("parsed"),
            name
        );
    }

    #[test]
    fn snapshots_and_revisions_survive_the_round_trip() {
        let directory = tempfile::tempdir().expect("a temporary directory");
        let store = Store::open(directory.path()).expect("the store opens");
        let blob = store.put(b"text").expect("stored");
        let figure = store.put(b"\x89PNG").expect("stored");
        let snapshot = Snapshot {
            files: BTreeMap::from([
                ("1. Fibers.md".to_owned(), blob),
                ("+figures/Fiber.PNG".to_owned(), figure),
            ]),
        };
        let snapshot_name = store.put_snapshot(&snapshot).expect("stored");
        let revision = Revision {
            snapshot: snapshot_name,
            parents: vec![ObjectName::of(b"parent")],
            device: "a1b2".to_owned(),
            time: 1_800_000_000,
        };
        let revision_name = store.put_revision(&revision).expect("stored");

        assert_eq!(store.snapshot(snapshot_name).expect("read"), snapshot);
        assert_eq!(store.revision(revision_name).expect("read"), revision);
        assert_eq!(
            Store::named_by(&store.get(revision_name).expect("read")).expect("named"),
            Named {
                awaited: vec![ObjectName::of(b"parent"), snapshot_name],
                following: Vec::new(),
            }
        );
        // The writing is awaited; media, whatever the case of its
        // extension, may follow.
        assert_eq!(
            Store::named_by(&store.get(snapshot_name).expect("read")).expect("named"),
            Named {
                awaited: vec![blob],
                following: vec![figure],
            }
        );
    }

    #[test]
    fn a_torn_last_log_line_is_left_for_later() {
        let head = ObjectName::of(b"revision");
        let mut bytes = Log {
            entries: vec![LogEntry::Device("desk".to_owned()), LogEntry::Head(head)],
        }
        .encode();
        bytes.extend_from_slice(b"head 12ab");
        let log = Log::decode(&bytes).expect("the whole lines read");

        assert_eq!(log.head(), Some(head));
        assert_eq!(log.device_name(), Some("desk"));
    }
}
