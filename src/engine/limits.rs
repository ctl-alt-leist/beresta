//! Every bound beresta keeps to, in one place: how large a file may be to sync unasked, and
//! how far a search of a folder goes before it stops.

/// A megabyte, in bytes.
pub const MEGABYTE: u64 = 1024 * 1024;

/// How large a file may be, in megabytes, to sync without the writer keeping it; a project's
/// sync rules may set another.
pub const LARGE_MEGABYTES: u64 = 50;

/// How many directories a search for projects looks in before it stops: more than any
/// writer's folders hold, and few enough to look through in a moment.
pub const PROJECTS_SEARCHED: usize = 10_000;

/// How many files and folders a vault reads before it waits for the writer to open a folder.
pub const VAULT_READ: usize = 10_000;
