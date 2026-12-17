//! History and sync: a revision store on git's model, scanned from the folder,
//! merged three ways, and synced through any storage. See `docs/8. History and Sync.md`.
//!
//! [`History`] is the whole of it as a program uses it: record what the folder
//! holds, name a revision, list and restore, and sync with other devices.

pub mod merge;
pub mod scan;
pub mod storage;
pub mod store;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::project::{ProjectError, find_root};
use merge::{Conflict, ConflictKind, ancestors, common_ancestor, merge_snapshots, merge_text};
use scan::{Index, scan};
use storage::Storage;
use store::{Log, LogEntry, ObjectName, Revision, Snapshot, Store, write_atomically};

/// What can go wrong keeping or syncing the history.
#[derive(Debug, thiserror::Error)]
pub enum HistoryError {
    /// A file of the project, the store, or the storage could not be used.
    #[error("{path}: {source}")]
    Io {
        /// The file.
        path: PathBuf,
        /// What went wrong.
        source: std::io::Error,
    },
    /// Something in the store is not what it should be.
    #[error("the history is damaged: {0}")]
    Corrupt(String),
    /// The project could not be found.
    #[error(transparent)]
    Project(#[from] ProjectError),
    /// The history's settings could not be read or written.
    #[error("the history settings: {0}")]
    Settings(String),
    /// A revision was asked for by a name that matches none, or several.
    #[error("no single revision is named {0}")]
    NoRevision(String),
    /// There is nothing recorded yet to name.
    #[error("nothing has been recorded yet")]
    NothingRecorded,
}

impl HistoryError {
    /// An I/O error at `path`.
    #[must_use]
    pub fn io(path: &Path, source: std::io::Error) -> Self {
        Self::Io {
            path: path.to_path_buf(),
            source,
        }
    }
}

/// This device, as the history knows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    /// Its identity, made once and never changed; it names its log.
    pub id: String,
    /// The name it is shown by.
    pub name: String,
}

/// The device's settings for this project's history.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The folder the project syncs through, if it syncs.
    pub storage: Option<PathBuf>,
    /// How many minutes without a change close a revision; until then
    /// further changes join it.
    pub session_minutes: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            storage: None,
            session_minutes: 10,
        }
    }
}

/// A revision as listed: its name, what it records, and what it was called.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    /// Its object name.
    pub name: ObjectName,
    /// The revision.
    pub revision: Revision,
    /// The names the writer gave it.
    pub labels: Vec<String>,
    /// The name of the device that made it.
    pub device_name: String,
}

/// What one revision did to one path, against its first parent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// The path is new.
    Added,
    /// The path's contents changed.
    Changed,
    /// The path is gone.
    Removed,
}

/// What a sync did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncReport {
    /// The revisions sent to storage.
    pub sent: usize,
    /// The devices whose changes were taken in.
    pub received: Vec<String>,
    /// The paths written in the folder.
    pub written: Vec<String>,
    /// The conflicts the merges found.
    pub conflicts: Vec<Conflict>,
}

const DEVICE_FILE: &str = "device.toml";
const SETTINGS_FILE: &str = "settings.toml";
const SENT_FILE: &str = "sent";
const CONFLICTS_FILE: &str = "conflicts";

/// The folder the project at `root` syncs through, read without beginning
/// a history for a project that has none; none when it does not sync.
#[must_use]
pub fn sync_folder(root: &Path) -> Option<PathBuf> {
    let settings = root
        .join(crate::project::paths::PROJECT_DIRECTORY)
        .join(store::HISTORY_DIRECTORY)
        .join(SETTINGS_FILE);
    let read: Option<Settings> = read_toml(&settings).ok().flatten();

    read.and_then(|settings| settings.storage)
}

/// A project's history on this device.
pub struct History {
    root: PathBuf,
    store: Store,
    device: Device,
    index: Index,
    settings: Settings,
}

impl History {
    /// The history of the project holding `start`, begun if it has none.
    ///
    /// # Errors
    ///
    /// No project holds `start`, or the store cannot be opened.
    pub fn open(start: &Path) -> Result<Self, HistoryError> {
        let root = find_root(start)?;
        let store = Store::open(&root)?;
        let device = load_or_make_device(&store)?;
        let index = Index::load(&store)?;
        let settings = read_toml(&store.directory().join(SETTINGS_FILE))?.unwrap_or_default();

        Ok(Self {
            root,
            store,
            device,
            index,
            settings,
        })
    }

    /// The project's root.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// This device.
    #[must_use]
    pub fn device(&self) -> &Device {
        &self.device
    }

    /// The store.
    #[must_use]
    pub fn store(&self) -> &Store {
        &self.store
    }

    /// The settings.
    #[must_use]
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Changes the settings and saves them.
    ///
    /// # Errors
    ///
    /// They cannot be saved.
    pub fn set_settings(&mut self, settings: Settings) -> Result<(), HistoryError> {
        self.settings = settings;

        write_toml(&self.store.directory().join(SETTINGS_FILE), &self.settings)
    }

    /// The revision this device's head points to.
    ///
    /// # Errors
    ///
    /// Its log cannot be read.
    pub fn head(&self) -> Result<Option<ObjectName>, HistoryError> {
        Ok(self.store.log(&self.device.id)?.head())
    }

    /// Records what the folder holds now as a revision, and returns it; none
    /// when nothing changed. A change made soon after the last revision,
    /// before that one was named or sent, joins it instead of following it.
    ///
    /// # Errors
    ///
    /// The folder cannot be scanned or the store written.
    pub fn record(&mut self) -> Result<Option<ObjectName>, HistoryError> {
        self.record_at(now(), true)
    }

    fn record_at(&mut self, time: u64, may_join: bool) -> Result<Option<ObjectName>, HistoryError> {
        let scanned = scan(&self.root, &self.store, &mut self.index)?;
        self.index.save(&self.store)?;
        let snapshot = self.store.put_snapshot(&scanned)?;
        let mut log = self.store.log(&self.device.id)?;
        let head = log.head();
        let last = head.map(|head| self.store.revision(head)).transpose()?;
        // An empty project with no history has nothing to record, so a new
        // device takes the others' history rather than merging with nothing.
        let is_unchanged = match &last {
            Some(last) => last.snapshot == snapshot,
            None => scanned.files.is_empty(),
        };
        let recorded = if is_unchanged {
            None
        } else {
            let joins = match (head, &last) {
                (Some(head), Some(last)) if may_join => {
                    last.device == self.device.id
                        && last.parents.len() <= 1
                        && time.saturating_sub(last.time) < 60 * self.settings.session_minutes
                        && !log.names().any(|(named, _)| named == head)
                        && !self.sent()?.contains(&head)
                }
                _ => false,
            };
            let parents = match (joins, head, last) {
                (true, _, Some(last)) => last.parents,
                (_, head, _) => head.into_iter().collect(),
            };
            let revision = self.store.put_revision(&Revision {
                snapshot,
                parents,
                device: self.device.id.clone(),
                time,
            })?;
            if joins {
                log.entries.pop();
            }
            self.move_head(&mut log, revision)?;
            Some(revision)
        };

        Ok(recorded)
    }

    /// Records the folder, then names the revision it now stands at.
    ///
    /// # Errors
    ///
    /// Nothing has been recorded, or the log cannot be written.
    pub fn name(&mut self, label: &str) -> Result<ObjectName, HistoryError> {
        self.record()?;
        let mut log = self.store.log(&self.device.id)?;
        let head = log.head().ok_or(HistoryError::NothingRecorded)?;
        log.entries.push(LogEntry::Name(head, label.to_owned()));
        self.store.set_log(&self.device.id, &log)?;

        Ok(head)
    }

    /// Every revision known here, from every device, latest first.
    ///
    /// # Errors
    ///
    /// The logs or a revision cannot be read.
    pub fn revisions(&self) -> Result<Vec<Listed>, HistoryError> {
        let mut labels: HashMap<ObjectName, Vec<String>> = HashMap::new();
        let mut device_names = HashMap::new();
        let mut known = HashSet::new();
        for device in self.store.devices()? {
            let log = self.store.log(&device)?;
            for (revision, label) in log.names() {
                labels.entry(revision).or_default().push(label.to_owned());
            }
            if let Some(head) = log.head().filter(|head| self.store.has(*head)) {
                known.extend(ancestors(&self.store, head)?);
            }
            device_names.insert(
                device.clone(),
                log.device_name().unwrap_or(&device).to_owned(),
            );
        }
        let mut listed = known
            .into_iter()
            .map(|name| {
                let revision = self.store.revision(name)?;
                let device_name = device_names
                    .get(&revision.device)
                    .cloned()
                    .unwrap_or_else(|| revision.device.clone());
                Ok(Listed {
                    name,
                    labels: labels.remove(&name).unwrap_or_default(),
                    device_name,
                    revision,
                })
            })
            .collect::<Result<Vec<_>, HistoryError>>()?;
        listed.sort_by(|first, second| {
            (second.revision.time, second.name).cmp(&(first.revision.time, first.name))
        });

        Ok(listed)
    }

    /// The revision a writer means by `text`: a name they gave one, or the
    /// start of its object name.
    ///
    /// # Errors
    ///
    /// No revision, or more than one, answers to it.
    pub fn find(&self, text: &str) -> Result<ObjectName, HistoryError> {
        let revisions = self.revisions()?;
        let labeled: Vec<ObjectName> = revisions
            .iter()
            .filter(|listed| listed.labels.iter().any(|label| label == text))
            .map(|listed| listed.name)
            .collect();
        let found: Vec<ObjectName> = if labeled.is_empty() {
            revisions
                .iter()
                .filter(|listed| !text.is_empty() && listed.name.to_string().starts_with(text))
                .map(|listed| listed.name)
                .collect()
        } else {
            labeled
        };

        match found.as_slice() {
            [only] => Ok(*only),
            _ => Err(HistoryError::NoRevision(text.to_owned())),
        }
    }

    /// What `revision` did, path by path, against its first parent.
    ///
    /// # Errors
    ///
    /// It or its parent cannot be read.
    pub fn changes(&self, revision: ObjectName) -> Result<Vec<(String, Change)>, HistoryError> {
        let revision = self.store.revision(revision)?;
        let after = self.store.snapshot(revision.snapshot)?;
        let before = match revision.parents.first() {
            Some(parent) => self
                .store
                .snapshot(self.store.revision(*parent)?.snapshot)?,
            None => Snapshot::default(),
        };

        Ok(differences(&before, &after)
            .into_iter()
            .map(|(path, old, new)| {
                let change = match (old, new) {
                    (None, _) => Change::Added,
                    (_, None) => Change::Removed,
                    _ => Change::Changed,
                };
                (path, change)
            })
            .collect())
    }

    /// Brings back `paths`, or the whole project when none are given, as
    /// they were at `revision`, recording the folder first so nothing is
    /// lost and the restored state after; returns the paths written.
    ///
    /// # Errors
    ///
    /// The revision cannot be read or the folder written.
    pub fn restore(
        &mut self,
        revision: ObjectName,
        paths: &[String],
    ) -> Result<Vec<String>, HistoryError> {
        self.record()?;
        let current = self.index.snapshot();
        let then = self
            .store
            .snapshot(self.store.revision(revision)?.snapshot)?;
        let target = if paths.is_empty() {
            then
        } else {
            let mut target = current.clone();
            for path in paths {
                match then.files.get(path) {
                    Some(blob) => target.files.insert(path.clone(), *blob),
                    None => target.files.remove(path),
                };
            }
            target
        };
        let written = self.apply(&current, &target, &mut Vec::new())?;
        self.index.save(&self.store)?;
        // A revision of its own, so the state it replaced stays in history.
        self.record_at(now(), false)?;

        Ok(written)
    }

    /// The conflicts merges have left for the writer.
    ///
    /// # Errors
    ///
    /// The record of them cannot be read.
    pub fn conflicts(&self) -> Result<Vec<Conflict>, HistoryError> {
        let path = self.store.directory().join(CONFLICTS_FILE);
        let text = read_text(&path)?;

        text.lines().map(decode_conflict).collect()
    }

    /// Clears the conflict at `path`, once the writer has settled it; true
    /// when there was one.
    ///
    /// # Errors
    ///
    /// The record of conflicts cannot be read or written.
    pub fn resolve(&self, path: &str) -> Result<bool, HistoryError> {
        let conflicts = self.conflicts()?;
        let kept: Vec<Conflict> = conflicts
            .iter()
            .filter(|conflict| conflict.path != path)
            .cloned()
            .collect();
        self.save_conflicts(&kept)?;

        Ok(kept.len() < conflicts.len())
    }

    /// Records the folder, takes in what other devices have left in
    /// `storage`, merging where both changed the project, writes the result
    /// into the folder, and leaves this device's revisions for the others.
    ///
    /// # Errors
    ///
    /// The folder, the store, or the storage cannot be read or written.
    pub fn sync(&mut self, storage: &dyn Storage) -> Result<SyncReport, HistoryError> {
        let mut report = SyncReport::default();
        self.record()?;
        let mut sent = self.sent()?;
        let heads = self.receive(storage, &mut sent)?;
        for (device, head) in heads {
            if self.take(head, &mut report.written, &mut report.conflicts)? {
                report.received.push(device);
            }
        }
        self.index.save(&self.store)?;
        if !report.conflicts.is_empty() {
            let mut conflicts = self.conflicts()?;
            conflicts.retain(|old| report.conflicts.iter().all(|new| new.path != old.path));
            conflicts.extend(report.conflicts.iter().cloned());
            self.save_conflicts(&conflicts)?;
        }
        report.sent = self.send(storage, &mut sent)?;
        self.save_sent(&sent)?;

        Ok(report)
    }

    /// Copies the other devices' logs from storage, with every object their
    /// revisions need, and returns each device's head that arrived whole.
    fn receive(
        &self,
        storage: &dyn Storage,
        sent: &mut BTreeSet<ObjectName>,
    ) -> Result<Vec<(String, ObjectName)>, HistoryError> {
        let mut heads = Vec::new();
        for key in storage.list("logs/")? {
            let device = key.trim_start_matches("logs/").to_owned();
            let bytes = if device == self.device.id {
                None
            } else {
                storage.get(&key)?
            };
            if let Some(bytes) = bytes {
                let log = Log::decode(&bytes)?;
                self.store.set_log(&device, &log)?;
                let named: BTreeSet<ObjectName> = log
                    .entries
                    .iter()
                    .filter_map(|entry| match entry {
                        LogEntry::Head(revision) | LogEntry::Name(revision, _) => Some(*revision),
                        LogEntry::Device(_) => None,
                    })
                    .collect();
                for revision in named {
                    self.fetch(storage, revision, sent)?;
                }
                let name = log.device_name().unwrap_or(&device).to_owned();
                if let Some(head) = log.head().filter(|head| self.store.has(*head)) {
                    heads.push((name, head));
                }
            }
        }

        Ok(heads)
    }

    /// Fetches `wanted` and everything it names that the store lacks, each
    /// object stored only after all it names, so an object in the store
    /// always has its whole history beside it. Objects that have not reached
    /// storage yet are left for a later sync.
    fn fetch(
        &self,
        storage: &dyn Storage,
        wanted: ObjectName,
        sent: &mut BTreeSet<ObjectName>,
    ) -> Result<(), HistoryError> {
        let mut pending = vec![(wanted, None::<Vec<u8>>)];
        let mut seen = HashSet::new();
        while let Some((name, fetched)) = pending.pop() {
            match fetched {
                _ if self.store.has(name) => {}
                Some(bytes) => {
                    let is_whole = Store::named_by(&bytes)?
                        .into_iter()
                        .all(|named| self.store.has(named));
                    if is_whole {
                        self.store.put_named(name, &bytes)?;
                        if bytes.starts_with(b"pinax revision") {
                            sent.insert(name);
                        }
                    }
                }
                None if seen.insert(name) => {
                    if let Some(bytes) = storage.get(&name.key())? {
                        let named = Store::named_by(&bytes)?;
                        pending.push((name, Some(bytes)));
                        pending.extend(
                            named
                                .into_iter()
                                .filter(|named| !self.store.has(*named))
                                .map(|named| (named, None)),
                        );
                    }
                }
                None => {}
            }
        }

        Ok(())
    }

    /// Takes another device's head into this one: nothing when this device
    /// has it already, its state when this device is behind it, a merge
    /// when the two grew apart. True when anything changed.
    fn take(
        &mut self,
        theirs: ObjectName,
        written: &mut Vec<String>,
        conflicts: &mut Vec<Conflict>,
    ) -> Result<bool, HistoryError> {
        let mut log = self.store.log(&self.device.id)?;
        let ours = log.head();
        let current = self.index.snapshot();
        let their_state = self.store.snapshot(self.store.revision(theirs)?.snapshot)?;
        let is_behind = match ours {
            Some(ours) => ancestors(&self.store, theirs)?.contains(&ours),
            None => true,
        };
        let has_it = match ours {
            Some(ours) => ancestors(&self.store, ours)?.contains(&theirs),
            None => false,
        };
        let took = if has_it {
            false
        } else if is_behind {
            written.extend(self.apply(&current, &their_state, conflicts)?);
            self.move_head(&mut log, theirs)?;
            true
        } else if let Some(ours) = ours {
            let base = match common_ancestor(&self.store, ours, theirs)? {
                Some(base) => self.store.snapshot(self.store.revision(base)?.snapshot)?,
                None => Snapshot::default(),
            };
            let our_state = self.store.snapshot(self.store.revision(ours)?.snapshot)?;
            let (merged, found) = merge_snapshots(&self.store, &base, &our_state, &their_state)?;
            conflicts.extend(found);
            written.extend(self.apply(&current, &merged, conflicts)?);
            let snapshot = self.store.put_snapshot(&self.index.snapshot())?;
            let revision = self.store.put_revision(&Revision {
                snapshot,
                parents: vec![ours, theirs],
                device: self.device.id.clone(),
                time: now(),
            })?;
            self.move_head(&mut log, revision)?;
            true
        } else {
            false
        };

        Ok(took)
    }

    /// Writes into the folder what differs between `from`, what the folder
    /// held at the last scan, and `to`, each file whole and at once. A file
    /// changed since that scan is merged with what arrives, never replaced.
    fn apply(
        &mut self,
        from: &Snapshot,
        to: &Snapshot,
        conflicts: &mut Vec<Conflict>,
    ) -> Result<Vec<String>, HistoryError> {
        let mut written = Vec::new();
        for (path, old, new) in differences(from, to) {
            let file = self.root.join(&path);
            let is_current = self.index.is_current(&path, &file)?;
            match (new, is_current) {
                (Some(blob), true) => {
                    write_atomically(&file, &self.store.get(blob)?)?;
                    self.index.record(&path, &file, blob)?;
                    written.push(path);
                }
                (Some(blob), false) => {
                    let local = fs::read(&file).unwrap_or_default();
                    let base = old.map(|old| self.store.get(old)).transpose()?;
                    let incoming = self.store.get(blob)?;
                    let texts = (
                        std::str::from_utf8(base.as_deref().unwrap_or_default()).ok(),
                        std::str::from_utf8(&local).ok(),
                        std::str::from_utf8(&incoming).ok(),
                    );
                    if let (Some(base), Some(local), Some(incoming)) = texts {
                        let (text, is_conflicted) = merge_text(base, local, incoming);
                        if is_conflicted {
                            conflicts.push(Conflict {
                                path: path.clone(),
                                kind: ConflictKind::Text,
                                incoming: Some(blob),
                                base: old,
                            });
                        }
                        write_atomically(&file, text.as_bytes())?;
                        written.push(path);
                    }
                }
                (None, true) => {
                    if file.exists() {
                        fs::remove_file(&file).map_err(|source| HistoryError::io(&file, source))?;
                        remove_empty_directories(&self.root, &file);
                        written.push(path.clone());
                    }
                    self.index.entries.remove(&path);
                }
                // Changed here since the scan and gone there: kept.
                (None, false) => {}
            }
        }

        Ok(written)
    }

    /// Leaves in storage every revision of this device's history that is
    /// not there yet, with what it needs, then this device's log; returns
    /// how many revisions went.
    fn send(
        &self,
        storage: &dyn Storage,
        sent: &mut BTreeSet<ObjectName>,
    ) -> Result<usize, HistoryError> {
        let log = self.store.log(&self.device.id)?;
        let mut order = Vec::new();
        if let Some(head) = log.head() {
            // Parents before children, so storage never holds a revision
            // whose history has not arrived.
            let mut pending = vec![(head, false)];
            let mut seen = HashSet::new();
            while let Some((revision, expanded)) = pending.pop() {
                if expanded {
                    order.push(revision);
                } else if !sent.contains(&revision) && seen.insert(revision) {
                    pending.push((revision, true));
                    for parent in self.store.revision(revision)?.parents {
                        pending.push((parent, false));
                    }
                }
            }
        }
        for revision_name in &order {
            let revision = self.store.revision(*revision_name)?;
            let snapshot = self.store.snapshot(revision.snapshot)?;
            let mut earlier = HashSet::new();
            for parent in &revision.parents {
                let parent = self.store.revision(*parent)?;
                earlier.extend(self.store.snapshot(parent.snapshot)?.files.into_values());
            }
            for blob in snapshot
                .files
                .values()
                .filter(|blob| !earlier.contains(blob))
            {
                if !storage.has(&blob.key())? {
                    storage.put(&blob.key(), &self.store.get(*blob)?)?;
                }
            }
            storage.put(
                &revision.snapshot.key(),
                &self.store.get(revision.snapshot)?,
            )?;
            storage.put(&revision_name.key(), &self.store.get(*revision_name)?)?;
            sent.insert(*revision_name);
        }
        storage.put(&format!("logs/{}", self.device.id), &log.encode())?;

        Ok(order.len())
    }

    fn move_head(&self, log: &mut Log, revision: ObjectName) -> Result<(), HistoryError> {
        let is_named = log
            .entries
            .iter()
            .any(|entry| matches!(entry, LogEntry::Device(_)));
        if !is_named {
            log.entries
                .insert(0, LogEntry::Device(self.device.name.clone()));
        }
        log.entries.push(LogEntry::Head(revision));

        self.store.set_log(&self.device.id, log)
    }

    fn sent(&self) -> Result<BTreeSet<ObjectName>, HistoryError> {
        let text = read_text(&self.store.directory().join(SENT_FILE))?;

        text.lines().map(str::parse).collect()
    }

    fn save_sent(&self, sent: &BTreeSet<ObjectName>) -> Result<(), HistoryError> {
        let text: String = sent
            .iter()
            .flat_map(|name| [name.to_string(), "\n".to_owned()])
            .collect();

        write_atomically(&self.store.directory().join(SENT_FILE), text.as_bytes())
    }

    fn save_conflicts(&self, conflicts: &[Conflict]) -> Result<(), HistoryError> {
        let text: String = conflicts.iter().map(encode_conflict).collect();

        write_atomically(
            &self.store.directory().join(CONFLICTS_FILE),
            text.as_bytes(),
        )
    }
}

/// The paths whose blobs differ between two snapshots, with each side's.
type Difference = (String, Option<ObjectName>, Option<ObjectName>);

fn differences(before: &Snapshot, after: &Snapshot) -> Vec<Difference> {
    let paths: BTreeSet<&String> = before.files.keys().chain(after.files.keys()).collect();

    paths
        .into_iter()
        .filter_map(|path| {
            let old = before.files.get(path).copied();
            let new = after.files.get(path).copied();
            (old != new).then(|| (path.clone(), old, new))
        })
        .collect()
}

/// Removes the directories above `file` that its removal left empty, up to
/// the project root.
fn remove_empty_directories(root: &Path, file: &Path) {
    let mut directory = file.parent();
    while let Some(path) = directory.filter(|path| *path != root && path.starts_with(root)) {
        directory = fs::remove_dir(path).ok().and_then(|()| path.parent());
    }
}

fn encode_conflict(conflict: &Conflict) -> String {
    let kind = match conflict.kind {
        ConflictKind::Text => "text",
        ConflictKind::Binary => "binary",
        ConflictKind::DeletedHere => "deleted-here",
        ConflictKind::DeletedThere => "deleted-there",
    };
    let named = |name: Option<ObjectName>| name.map_or("-".to_owned(), |name| name.to_string());

    format!(
        "{kind} {} {} {}\n",
        named(conflict.incoming),
        named(conflict.base),
        conflict.path
    )
}

fn decode_conflict(line: &str) -> Result<Conflict, HistoryError> {
    let corrupt = || HistoryError::Corrupt(format!("a conflict: {line}"));
    let mut fields = line.splitn(4, ' ');
    let mut next = || fields.next().ok_or_else(corrupt);
    let kind = match next()? {
        "text" => ConflictKind::Text,
        "binary" => ConflictKind::Binary,
        "deleted-here" => ConflictKind::DeletedHere,
        _ => ConflictKind::DeletedThere,
    };
    let named = |field: &str| (field != "-").then(|| field.parse()).transpose();
    let incoming = named(next()?)?;
    let base = named(next()?)?;

    Ok(Conflict {
        path: next()?.to_owned(),
        kind,
        incoming,
        base,
    })
}

fn load_or_make_device(store: &Store) -> Result<Device, HistoryError> {
    let path = store.directory().join(DEVICE_FILE);
    let device = if let Some(device) = read_toml(&path)? {
        device
    } else {
        let seed = format!(
            "{}{:?}{}",
            std::process::id(),
            SystemTime::now(),
            host_name()
        );
        let device = Device {
            id: ObjectName::of(seed.as_bytes()).to_string()[..16].to_owned(),
            name: host_name(),
        };
        write_toml(&path, &device)?;
        device
    };

    Ok(device)
}

/// The machine's name, to show its revisions by.
fn host_name() -> String {
    std::process::Command::new("hostname")
        .arg("-s")
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty() && !name.contains('\n'))
        .unwrap_or_else(|| "this device".to_owned())
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

fn read_text(path: &Path) -> Result<String, HistoryError> {
    let text = if path.exists() {
        fs::read_to_string(path).map_err(|source| HistoryError::io(path, source))?
    } else {
        String::new()
    };

    Ok(text)
}

fn read_toml<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<Option<T>, HistoryError> {
    let read = if path.exists() {
        let text = read_text(path)?;
        Some(toml::from_str(&text).map_err(|error| HistoryError::Settings(error.to_string()))?)
    } else {
        None
    };

    Ok(read)
}

fn write_toml<T: Serialize>(path: &Path, value: &T) -> Result<(), HistoryError> {
    let text = toml::to_string(value).map_err(|error| HistoryError::Settings(error.to_string()))?;

    write_atomically(path, text.as_bytes())
}

/// A snapshot's files, read back as text, for tests and for showing.
///
/// # Errors
///
/// A blob cannot be read.
pub fn texts(store: &Store, snapshot: &Snapshot) -> Result<BTreeMap<String, String>, HistoryError> {
    snapshot
        .files
        .iter()
        .map(|(path, blob)| {
            let bytes = store.get(*blob)?;
            Ok((path.clone(), String::from_utf8_lossy(&bytes).into_owned()))
        })
        .collect()
}
