//! Syncing through storage: taking in what other devices left, merging, writing the folder,
//! and leaving this device's revisions for the others.

use crate::files::{LOGGED_FILE, PROJECT_DIRECTORY, SENT_FILE, SYNC_RULES_FILE};
use crate::files::{read_if_there, write_atomically};
use crate::project::unsynced::{PACKAGE_MANIFESTS, SyncRules};
use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::Path;

use super::merge::{
    Conflict, ConflictKind, ancestors, common_ancestor, merge_snapshots, merge_text,
};
use super::storage::Storage;
use super::store::{Log, LogEntry, ObjectName, Revision, Snapshot, Store};
use super::{History, HistoryError, SyncReport, differences, now, now_millis, read_text};

impl History {
    /// Records the folder, takes in what other devices have left in
    /// `storage`, merging where both changed the project, writes the result
    /// into the folder, and leaves this device's revisions for the others,
    /// with the project's `place` in its vault when it has one, so a device
    /// that has never had the project knows where to put it.
    ///
    /// # Errors
    ///
    /// The folder, the store, or the storage cannot be read or written.
    pub fn sync(
        &mut self,
        storage: &dyn Storage,
        place: Option<&str>,
    ) -> Result<SyncReport, HistoryError> {
        let mut report = SyncReport::default();
        self.record()?;
        let mut sent = self.sent()?;
        // Storage without this device's log has lost what was sent to it,
        // or is new, as for a copy given its own id: all of it goes again.
        // Whether the log is there is asked, not its bytes, since a log the
        // provider has offloaded reads as not yet arrived.
        if !storage.has(&format!("logs/{}", self.device.id))? {
            sent.clear();
        }
        if let Some(place) = place {
            let mut log = self.store.log(&self.device.id)?;
            // A place other than the one last given is a move the writer
            // made here, which the other devices follow; the first is not.
            let entry = match log.place() {
                None => Some(LogEntry::Place(place.to_owned())),
                Some(last) if last != place => {
                    Some(LogEntry::Moved(now_millis(), place.to_owned()))
                }
                Some(_) => None,
            };
            if let Some(entry) = entry {
                log.entries.push(entry);
                self.store.set_log(&self.device.id, &log)?;
            }
        }
        let heads = self.receive(storage, &mut sent, &mut report.unfound)?;
        for (device, head) in heads {
            if self.take(head, &mut report.written, &mut report.conflicts)? {
                report.received.push(device);
            }
        }
        report.written.extend(self.fill(storage)?);
        report.awaited = self.index.pending.keys().cloned().collect();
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
        unfound: &mut Vec<String>,
    ) -> Result<Vec<(String, ObjectName)>, HistoryError> {
        let mut heads = Vec::new();
        for key in storage.list("logs/")? {
            let device = key.trim_start_matches("logs/").to_owned();
            let bytes = if device == self.device.id {
                None
            } else {
                let got = storage.get(&key)?;
                if got.is_none() {
                    unfound.push(key.clone());
                }
                got
            };
            if let Some(bytes) = bytes {
                let log = Log::decode(&bytes)?;
                self.store.set_log(&device, &log)?;
                let named: BTreeSet<ObjectName> = log
                    .entries
                    .iter()
                    .filter_map(|entry| match entry {
                        LogEntry::Head(revision) | LogEntry::Name(revision, _) => Some(*revision),
                        LogEntry::Device(_) | LogEntry::Place(_) | LogEntry::Moved(..) => None,
                    })
                    .collect();
                for revision in named {
                    self.fetch(storage, revision, sent, unfound)?;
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
    /// object stored only after all it awaits, so an object in the store
    /// always has its whole history and writing beside it. Media follows,
    /// fetched as the files awaiting it are filled; objects that have not
    /// reached storage yet are left for a later sync.
    fn fetch(
        &self,
        storage: &dyn Storage,
        wanted: ObjectName,
        sent: &mut BTreeSet<ObjectName>,
        unfound: &mut Vec<String>,
    ) -> Result<(), HistoryError> {
        let mut pending = vec![(wanted, None::<Vec<u8>>)];
        let mut seen = HashSet::new();
        while let Some((name, fetched)) = pending.pop() {
            match fetched {
                _ if self.store.has(name) => {}
                Some(bytes) => {
                    let is_whole = Store::named_by(&bytes)?
                        .awaited
                        .into_iter()
                        .all(|named| self.store.has(named));
                    if is_whole {
                        self.store.put_named(name, &bytes)?;
                        if bytes.starts_with(b"beresta revision") {
                            sent.insert(name);
                        }
                    }
                }
                None if seen.insert(name) => {
                    let got = storage.get(&name.key())?;
                    if got.is_none() && !unfound.contains(&name.key()) {
                        unfound.push(name.key());
                    }
                    if let Some(bytes) = got {
                        let named = Store::named_by(&bytes)?;
                        pending.push((name, Some(bytes)));
                        pending.extend(
                            named
                                .awaited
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

    /// Fetches the blob `blob` when the store lacks it and storage has it;
    /// whether the store has it now.
    fn fetch_blob(&self, storage: &dyn Storage, blob: ObjectName) -> Result<bool, HistoryError> {
        if !self.store.has(blob)
            && let Some(bytes) = storage.get(&blob.key())?
        {
            self.store.put_named(blob, &bytes)?;
        }

        Ok(self.store.has(blob))
    }

    /// Writes each pending file whose media has now arrived, fetching it
    /// from storage first, unless the file was changed here meanwhile;
    /// returns the paths written.
    fn fill(&mut self, storage: &dyn Storage) -> Result<Vec<String>, HistoryError> {
        let mut written = Vec::new();
        for (path, blob) in self.index.pending.clone() {
            let file = self.root.join(&path);
            // The scan that began the sync let go of any path changed here;
            // this is for one changed while the sync ran.
            if self.fetch_blob(storage, blob)? && self.index.is_current(&path, &file)? {
                self.store.copy_out(blob, &file)?;
                self.index.record(&path, &file, blob)?;
                self.index.pending.remove(&path);
                written.push(path);
            }
        }

        Ok(written)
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
    pub(super) fn apply(
        &mut self,
        from: &Snapshot,
        to: &Snapshot,
        conflicts: &mut Vec<Conflict>,
    ) -> Result<Vec<String>, HistoryError> {
        let mut written = Vec::new();
        let rules = self.rules_of(to)?;
        for (path, old, new) in differences(from, to) {
            let file = self.root.join(&path);
            let is_current = self.index.is_current(&path, &file)?;
            // A path gone there because the rules now leave it out stays here.
            // A folder is a package by a manifest the revision holds, which
            // may be written only after the paths it governs.
            let is_package = |folder: &str| {
                PACKAGE_MANIFESTS.iter().any(|manifest| {
                    let at = if folder.is_empty() {
                        (*manifest).to_owned()
                    } else {
                        format!("{folder}/{manifest}")
                    };
                    to.files.contains_key(&at)
                })
            };
            let is_left_out = new.is_none() && rules.left_out_where(&path, is_package).is_some();
            match (new, is_current) {
                (Some(blob), true) if self.store.has(blob) => {
                    self.store.copy_out(blob, &file)?;
                    self.index.record(&path, &file, blob)?;
                    self.index.pending.remove(&path);
                    written.push(path);
                }
                // Media on its way: what the folder holds stays until it
                // arrives.
                (Some(blob), true) => {
                    self.index.pending.insert(path, blob);
                }
                // Changed here, and the media there has yet to arrive: what
                // is here is kept, as media never merges.
                (Some(blob), false)
                    if !self.store.has(blob) || old.is_some_and(|old| !self.store.has(old)) => {}
                (Some(blob), false) => match read_if_there(&file)? {
                    // Deleted here since the scan and changed there: the change
                    // is kept, as a merge of the two histories keeps it.
                    None => {
                        self.store.copy_out(blob, &file)?;
                        self.index.record(&path, &file, blob)?;
                        conflicts.push(Conflict {
                            path: path.clone(),
                            kind: ConflictKind::DeletedHere,
                            incoming: Some(blob),
                            base: old,
                        });
                        written.push(path);
                    }
                    Some(local) => {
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
                },
                (None, true) => {
                    if file.exists() && !is_left_out {
                        fs::remove_file(&file).map_err(|source| HistoryError::io(&file, source))?;
                        remove_empty_directories(&self.root, &file);
                        written.push(path.clone());
                    }
                    self.index.entries.remove(&path);
                    self.index.pending.remove(&path);
                }
                // Changed here since the scan and gone there: kept.
                (None, false) => {}
            }
        }

        Ok(written)
    }

    /// The sync rules `snapshot` holds, or the folder's when it holds none
    /// that has arrived.
    fn rules_of(&self, snapshot: &Snapshot) -> Result<SyncRules, HistoryError> {
        let path = format!("{PROJECT_DIRECTORY}/{SYNC_RULES_FILE}");
        let arrived = snapshot
            .files
            .get(&path)
            .filter(|blob| self.store.has(**blob))
            .map(|blob| self.store.get(*blob))
            .transpose()?;
        let rules = match arrived {
            Some(bytes) => SyncRules::parse(&String::from_utf8_lossy(&bytes)),
            None => SyncRules::read(&self.root),
        };

        rules.map_err(HistoryError::from)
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
                // Media this device is still waiting for is in storage
                // already: it came from there.
                if self.store.has(*blob) && !storage.has(&blob.key())? {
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
        // Written only when it changed, so a sync that changed nothing leaves
        // storage untouched, and wakes no one watching it. A log storage has
        // but cannot give back, one the provider took off the device, is
        // told from the copy kept of what was last written: writing it again
        // unread would make it a new file for the provider to send, and the
        // other devices would lose sight of this one until it did.
        let key = format!("logs/{}", self.device.id);
        let encoded = log.encode();
        let logged = self.store.directory().join(LOGGED_FILE);
        let stored = match storage.get(&key)? {
            Some(bytes) => Some(bytes),
            None if storage.has(&key)? => fs::read(&logged).ok(),
            None => None,
        };
        if stored.as_deref() != Some(encoded.as_slice()) {
            storage.put(&key, &encoded)?;
        }
        write_atomically(&logged, &encoded)?;

        Ok(order.len())
    }

    pub(super) fn move_head(
        &self,
        log: &mut Log,
        revision: ObjectName,
    ) -> Result<(), HistoryError> {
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

    pub(super) fn sent(&self) -> Result<BTreeSet<ObjectName>, HistoryError> {
        let text = read_text(&self.store.directory().join(SENT_FILE))?;

        text.lines().map(str::parse).collect()
    }

    fn save_sent(&self, sent: &BTreeSet<ObjectName>) -> Result<(), HistoryError> {
        let text: String = sent
            .iter()
            .flat_map(|name| [name.to_string(), "\n".to_owned()])
            .collect();

        write_atomically(&self.store.directory().join(SENT_FILE), text.as_bytes())
            .map_err(HistoryError::from)
    }
}

/// Removes the directories above `file` that its removal left empty, up to
/// the project root.
fn remove_empty_directories(root: &Path, file: &Path) {
    let mut directory = file.parent();
    while let Some(path) = directory.filter(|path| *path != root && path.starts_with(root)) {
        directory = fs::remove_dir(path).ok().and_then(|()| path.parent());
    }
}
