//! Every interval and delay beresta keeps time by, in one place: how often it syncs, how
//! long it waits for quiet, how soon it saves. The app, the iPad, and the command line all
//! read them from here, so a sync on one surface keeps the same time as on another.

use std::time::Duration;

/// How long apart the app syncs while it is open; the background sync, when it runs, syncs
/// as soon as anything changes.
pub const SYNC_INTERVAL: Duration = Duration::from_secs(60);

/// How long a burst of changes must fall quiet before the background sync syncs it: a script
/// writing ten figures syncs once, not ten times.
pub const AGENT_QUIET: Duration = Duration::from_secs(1);

/// How long the background sync waits with nothing changing before it syncs anyway, in case
/// a change went unannounced.
pub const AGENT_FALLBACK: Duration = Duration::from_secs(600);

/// How long the iPad waits for iCloud to bring down a file it asked for before it syncs
/// without it.
pub const ICLOUD_PATIENCE: Duration = Duration::from_secs(30);

/// How long without a change closes a revision of a project's history, in minutes; until
/// then further changes join it.
pub const SESSION_MINUTES: u64 = 10;

/// A file modified this recently may change again within the same tick of its clock, so a
/// scan reads it again on the next.
pub const RECENT_CHANGE: Duration = Duration::from_secs(2);

/// How long after the last change a note is saved: long enough that a burst of typing is one
/// write, short enough that little is ever unsaved.
pub const AUTOSAVE: Duration = Duration::from_millis(600);

/// How long changes on disk are gathered after the first before they are taken in: a
/// twentieth of a second, as in the earlier editor.
pub const WATCH_GATHER: Duration = Duration::from_millis(50);
