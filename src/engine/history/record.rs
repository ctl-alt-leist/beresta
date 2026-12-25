//! Recording what the folder holds as a revision, and naming one.

use crate::files::PROJECT_PATH;

use super::scan::scan;
use super::store::{LogEntry, ObjectName, Revision};
use super::{History, HistoryError, now};

impl History {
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

    pub(super) fn record_at(
        &mut self,
        time: u64,
        may_join: bool,
    ) -> Result<Option<ObjectName>, HistoryError> {
        let scanned = scan(&self.root, &self.store, &mut self.index)?;
        self.index.save(&self.store)?;
        let snapshot = self.store.put_snapshot(&scanned)?;
        let mut log = self.store.log(&self.device.id)?;
        let head = log.head();
        let last = head.map(|head| self.store.revision(head)).transpose()?;
        // An empty project with no history, its id all it holds, has nothing
        // to record, so a new device takes the others' history rather than
        // merging with nothing.
        let is_unchanged = match &last {
            Some(last) => last.snapshot == snapshot,
            None => scanned.files.keys().all(|path| *path == PROJECT_PATH),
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
}
