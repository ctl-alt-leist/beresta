//! History and sync: a revision store on git's model, scanned from the folder,
//! merged three ways, and synced through any storage. See `docs/sync.md`.

pub mod merge;
pub mod scan;
pub mod storage;
pub mod store;
