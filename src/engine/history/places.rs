//! Where the project is: following a move another device made, and recording that it was followed.

use super::store::LogEntry;
use super::{History, HistoryError};

impl History {
    /// The place another device moved the project to after this one last
    /// moved it, when that is not `place`, where it is here: where the
    /// writer means it to be, for this device to follow.
    ///
    /// # Errors
    ///
    /// The store's logs cannot be read.
    pub fn place_to_follow(&self, place: &str) -> Result<Option<String>, HistoryError> {
        let own = self.store.log(&self.device.id)?;
        let since = own.last_move().map_or(0, |(time, _)| time);
        let mut latest: Option<(u64, String)> = None;
        for device in self.store.devices()? {
            let is_other = device != self.device.id;
            let log = self.store.log(&device)?;
            let moved = log
                .last_move()
                .filter(|(time, _)| is_other && *time > since)
                .filter(|(time, _)| latest.as_ref().is_none_or(|(best, _)| time > best));
            if let Some((time, moved)) = moved {
                latest = Some((time, moved.to_owned()));
            }
        }

        Ok(latest
            .map(|(_, moved)| moved)
            .filter(|moved| moved != place))
    }

    /// Records that the project is at `place` because this device followed
    /// it there, so the place is not taken for a move of its own.
    ///
    /// # Errors
    ///
    /// The log cannot be written.
    pub fn followed_to(&self, place: &str) -> Result<(), HistoryError> {
        let mut log = self.store.log(&self.device.id)?;
        log.entries.push(LogEntry::Place(place.to_owned()));

        self.store.set_log(&self.device.id, &log)
    }
}
