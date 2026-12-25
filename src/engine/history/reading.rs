//! Reading the history: its revisions and devices, what a revision changed, and a restore.

use std::collections::{HashMap, HashSet};

use super::merge::ancestors;
use super::store::{ObjectName, Snapshot};
use super::{Activity, Change, Edit, History, HistoryError, Listed, differences, now};

impl History {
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

    /// Every device known to the history, this one first and then the one
    /// that edited last: what each has made, and its last edit.
    ///
    /// # Errors
    ///
    /// The logs, a revision, or a snapshot cannot be read.
    pub fn devices(&self) -> Result<Vec<Activity>, HistoryError> {
        let revisions = self.revisions()?;
        let mut devices: Vec<String> = self.store.devices()?;
        devices.extend(
            revisions
                .iter()
                .map(|listed| listed.revision.device.clone()),
        );
        devices.push(self.device.id.clone());
        devices.sort();
        devices.dedup();
        let mut activities = devices
            .into_iter()
            .map(|device| {
                let made: Vec<&Listed> = revisions
                    .iter()
                    .filter(|listed| listed.revision.device == device)
                    .collect();
                let is_this = device == self.device.id;
                let logged = self.store.log(&device)?.device_name().map(str::to_owned);
                let name = if is_this {
                    self.device.name.clone()
                } else {
                    logged
                        .or_else(|| made.first().map(|listed| listed.device_name.clone()))
                        .unwrap_or_else(|| device.clone())
                };
                // The latest edit by time; of two in one second, the one
                // after the other, which has the more ancestors.
                let edits: Vec<&&Listed> = made
                    .iter()
                    .filter(|listed| listed.revision.parents.len() < 2)
                    .collect();
                let latest = edits.iter().map(|listed| listed.revision.time).max();
                let last = edits
                    .into_iter()
                    .filter(|listed| Some(listed.revision.time) == latest)
                    .map(|listed| {
                        ancestors(&self.store, listed.name).map(|before| (before.len(), *listed))
                    })
                    .collect::<Result<Vec<_>, HistoryError>>()?
                    .into_iter()
                    .max_by_key(|(before, _)| *before)
                    .map(|(_, listed)| {
                        self.changes(listed.name).map(|changes| Edit {
                            time: listed.revision.time,
                            changes,
                        })
                    })
                    .transpose()?;
                Ok(Activity {
                    revisions: made.len(),
                    device,
                    name,
                    is_this,
                    last,
                })
            })
            .collect::<Result<Vec<_>, HistoryError>>()?;
        activities.sort_by_key(|activity| {
            (
                !activity.is_this,
                std::cmp::Reverse(activity.last.as_ref().map(|edit| edit.time)),
            )
        });

        Ok(activities)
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
}
