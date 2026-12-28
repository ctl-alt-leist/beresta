//! The scan: the project folder against the index of what it last held, read
//! into a snapshot. Size and modification time decide which files may have
//! changed, and only those are read and hashed, so scanning an unchanged
//! project reads no file.

use crate::files::PROJECT_DIRECTORY;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use unicode_normalization::UnicodeNormalization;

use crate::files::write_atomically;
use crate::history::HistoryError;
use crate::history::store::{ObjectName, Snapshot, Store};
use crate::project::paths::Membership;
use crate::project::unsynced::{Rule, SyncRules, is_package};

/// What the index knows of one file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IndexEntry {
    /// Its length in bytes.
    pub size: u64,
    /// Its modification time in nanoseconds since 1970; zero when it was
    /// too recent to trust, so the next scan reads it again.
    pub modified: u64,
    /// The blob of its contents.
    pub blob: ObjectName,
}

/// The files as the last scan found them, and those on their way.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Index {
    /// Paths from the project root, `/` between names.
    pub entries: BTreeMap<String, IndexEntry>,
    /// The paths whose media another device recorded and has yet to
    /// arrive, with its blob. The folder keeps what it held there, the
    /// older version or nothing, until it does.
    pub pending: BTreeMap<String, ObjectName>,
}

const INDEX_FILE: &str = "index";
const PENDING_FILE: &str = "pending";

impl Index {
    /// The index in `store`, empty when there is none.
    ///
    /// # Errors
    ///
    /// It cannot be read, or a line is not an index line.
    pub fn load(store: &Store) -> Result<Self, HistoryError> {
        let path = store.directory().join(INDEX_FILE);
        let text = if path.exists() {
            fs::read_to_string(&path).map_err(|source| HistoryError::io(&path, source))?
        } else {
            String::new()
        };
        let entries = text
            .lines()
            .map(|line| {
                let mut fields = line.splitn(4, ' ');
                let mut next = || {
                    fields
                        .next()
                        .ok_or_else(|| HistoryError::Corrupt(format!("an index line: {line}")))
                };
                let blob = next()?.parse()?;
                let size = next()?.parse().unwrap_or(0);
                let modified = next()?.parse().unwrap_or(0);
                let path = next()?.to_owned();

                Ok((
                    path,
                    IndexEntry {
                        size,
                        modified,
                        blob,
                    },
                ))
            })
            .collect::<Result<_, HistoryError>>()?;
        let pending_path = store.directory().join(PENDING_FILE);
        let pending_text = if pending_path.exists() {
            fs::read_to_string(&pending_path)
                .map_err(|source| HistoryError::io(&pending_path, source))?
        } else {
            String::new()
        };
        let pending = pending_text
            .lines()
            .map(|line| {
                let (blob, path) = line
                    .split_once(' ')
                    .ok_or_else(|| HistoryError::Corrupt(format!("a pending line: {line}")))?;
                Ok((path.to_owned(), blob.parse()?))
            })
            .collect::<Result<_, HistoryError>>()?;

        Ok(Self { entries, pending })
    }

    /// Writes the index into `store`.
    ///
    /// # Errors
    ///
    /// It cannot be written.
    pub fn save(&self, store: &Store) -> Result<(), HistoryError> {
        let mut text = String::new();
        for (path, entry) in &self.entries {
            let _ = writeln!(
                text,
                "{} {} {} {path}",
                entry.blob, entry.size, entry.modified
            );
        }

        let mut pending = String::new();
        for (path, blob) in &self.pending {
            let _ = writeln!(pending, "{blob} {path}");
        }
        write_atomically(&store.directory().join(PENDING_FILE), pending.as_bytes())?;

        write_atomically(&store.directory().join(INDEX_FILE), text.as_bytes())
            .map_err(HistoryError::from)
    }

    /// The snapshot the index describes: the folder's files, each pending
    /// path at what it awaits.
    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        let mut files: BTreeMap<String, ObjectName> = self
            .entries
            .iter()
            .map(|(path, entry)| (path.clone(), entry.blob))
            .collect();
        files.extend(
            self.pending
                .iter()
                .map(|(path, blob)| (path.clone(), *blob)),
        );

        Snapshot { files }
    }

    /// Records a file at `path`, read from `file`, whose blob is `blob`.
    ///
    /// # Errors
    ///
    /// The file's metadata cannot be read.
    pub fn record(
        &mut self,
        path: &str,
        file: &Path,
        blob: ObjectName,
    ) -> Result<(), HistoryError> {
        let metadata = fs::metadata(file).map_err(|source| HistoryError::io(file, source))?;
        let entry = IndexEntry {
            size: metadata.len(),
            modified: trusted_time(&metadata),
            blob,
        };
        self.entries.insert(path.to_owned(), entry);

        Ok(())
    }

    /// Whether the file at `file` still holds what the index records for
    /// `path`, read again when its size or time leaves that in doubt.
    ///
    /// # Errors
    ///
    /// The file exists and cannot be read.
    pub fn is_current(&self, path: &str, file: &Path) -> Result<bool, HistoryError> {
        let recorded = self.entries.get(path);
        let current = match (recorded, fs::metadata(file)) {
            (None, Err(_)) => true,
            (None, Ok(_)) | (Some(_), Err(_)) => false,
            (Some(entry), Ok(metadata)) => {
                let is_unchanged = metadata.len() == entry.size
                    && entry.modified != 0
                    && nanoseconds(&metadata) == entry.modified;
                is_unchanged || {
                    let bytes = crate::files::kept_bytes(file)?;
                    ObjectName::of(&bytes) == entry.blob
                }
            }
        };

        Ok(current)
    }
}

/// Scans the project at `root` into a snapshot, storing the blob of every
/// file that changed, and brings `index` up to date.
///
/// # Errors
///
/// A directory or a changed file cannot be read, or a blob stored.
pub fn scan(root: &Path, store: &Store, index: &mut Index) -> Result<Snapshot, HistoryError> {
    let (files, left) = walk(root)?;
    // A file held back for its size keeps what synced of it before, so it
    // is never taken for deleted, and it is not read while it waits.
    let mut found: BTreeMap<String, IndexEntry> = left
        .iter()
        .filter(|(_, rule)| matches!(rule, Rule::Large { .. }))
        .filter_map(|(path, _)| index.entries.get(path).map(|entry| (path.clone(), *entry)))
        .collect();
    for (path, file) in files {
        let metadata = fs::metadata(&file).map_err(|source| HistoryError::io(&file, source))?;
        let known = index.entries.get(&path).filter(|entry| {
            entry.modified != 0
                && entry.size == metadata.len()
                && entry.modified == nanoseconds(&metadata)
        });
        let entry = if let Some(entry) = known {
            *entry
        } else {
            IndexEntry {
                size: metadata.len(),
                modified: trusted_time(&metadata),
                blob: store_kept(store, &file)?,
            }
        };
        found.insert(path, entry);
    }
    // A pending path waits on while its file holds what it held when the
    // wait began; one changed here is an edit, and the edit is kept.
    let before = std::mem::replace(&mut index.entries, found);
    index.pending.retain(|path, _| {
        before.get(path).map(|entry| entry.blob) == index.entries.get(path).map(|entry| entry.blob)
    });

    Ok(index.snapshot())
}

/// Stores the file at `file` as the history keeps it: an owned text file in
/// the one form, any other copied as it is.
fn store_kept(store: &Store, file: &Path) -> Result<ObjectName, HistoryError> {
    let stored = if crate::files::is_owned_text(file) {
        store.put(&crate::files::kept_bytes(file)?)?
    } else {
        store.put_file(file)?
    };

    Ok(stored)
}

/// Every file of the project the path rule shares and its sync rules do not
/// leave out, as a path from the root with `/` between names, and where it
/// is. Symbolic links are left out: what they point to is not the project's.
///
/// # Errors
///
/// A directory cannot be read, or the project's sync rules.
pub fn shared_files(root: &Path) -> Result<Vec<(String, PathBuf)>, HistoryError> {
    walk(root).map(|(files, _)| files)
}

/// The files of the project held back for their size, each with its size
/// and the limit, until the writer keeps them or leaves them out.
///
/// # Errors
///
/// A directory cannot be read, or the project's sync rules.
pub fn held(root: &Path) -> Result<Vec<(String, u64, u64)>, HistoryError> {
    let held = unsynced(root)?
        .into_iter()
        .filter_map(|(path, rule)| match rule {
            Rule::Large { size, limit } => Some((path, size, limit)),
            _ => None,
        })
        .collect();

    Ok(held)
}

/// What the project leaves out of its sync, by its sync rules or by the
/// path rule, each folder once, with the rule that does.
///
/// # Errors
///
/// A directory cannot be read, or the project's sync rules.
pub fn unsynced(root: &Path) -> Result<Vec<(String, Rule)>, HistoryError> {
    walk(root).map(|(_, left)| left)
}

type Walked = (Vec<(String, PathBuf)>, Vec<(String, Rule)>);

/// The files shared, and what the sync rules leave out.
fn walk(root: &Path) -> Result<Walked, HistoryError> {
    let rules = SyncRules::read(root)?;
    let mut files = Vec::new();
    let mut left = Vec::new();
    // Each folder to read, with the count of names from which its paths
    // lie within a package, once one is met, and whether it is itself left
    // out, opened only for a path kept inside it.
    let mut pending = vec![(
        String::new(),
        root.to_path_buf(),
        is_package(root).then_some(0),
        false,
    )];
    while let Some((prefix, directory, package_from, is_left)) = pending.pop() {
        let entries =
            fs::read_dir(&directory).map_err(|source| HistoryError::io(&directory, source))?;
        let depth = prefix.matches('/').count();
        for entry in entries.filter_map(Result::ok) {
            // Recorded with its accents composed, so a name an older Mac
            // wrote decomposed is the same name on every system.
            let name: String = entry.file_name().to_string_lossy().nfc().collect();
            let path = format!("{prefix}{name}");
            let kind = entry.file_type().ok();
            let membership = Membership::of(Path::new(&path));
            let is_directory = kind.is_some_and(|kind| kind.is_dir());
            let is_file = kind.is_some_and(|kind| kind.is_file());
            // A folder holding `.beresta/` is a project of its own, with its
            // own history and sync, so the project around it leaves it out.
            let is_own_project = is_directory
                && membership.is_shared()
                && entry.path().join(PROJECT_DIRECTORY).is_dir();
            let rule = if is_own_project {
                Some(Rule::OwnProject)
            } else {
                membership
                    .is_shared()
                    .then(|| rules.left_out(&path, package_from))
                    .flatten()
                    .or_else(|| {
                        let size = entry.metadata().ok().filter(|_| is_file)?.len();
                        rules.held(&path, size).filter(|_| membership.is_shared())
                    })
            };
            // `.beresta/` is the device's own, but the profiles in it are
            // shared, so it is opened while its other directories are not;
            // a folder left out is opened only for a path kept inside it.
            let opens = is_directory
                && !is_own_project
                && ((membership.is_shared() && (rule.is_none() || rules.reaches_into(&path)))
                    || path == PROJECT_DIRECTORY);
            let is_shared = membership.is_shared() && rule.is_none();
            if opens {
                let inner = package_from.or_else(|| is_package(&entry.path()).then_some(depth + 1));
                pending.push((format!("{path}/"), entry.path(), inner, rule.is_some()));
            } else if is_file && is_shared && !path.contains('\n') {
                files.push((path.clone(), entry.path()));
            }
            // What lies in a folder left out is listed with the folder, and
            // what the path rule keeps out is listed by it, but for the
            // device's own part of `.beresta/`.
            let by_path_rule = match membership {
                Membership::Scratch => Some(Rule::Scratch),
                Membership::Local if !path.starts_with(PROJECT_DIRECTORY) => Some(Rule::Hidden),
                _ => None,
            };
            if let Some(rule) = rule
                .or(by_path_rule)
                .filter(|_| !is_left && (is_directory || is_file))
            {
                left.push((path, rule));
            }
        }
    }
    files.sort();
    left.sort_by(|a, b| a.0.cmp(&b.0));

    Ok((files, left))
}

fn nanoseconds(metadata: &fs::Metadata) -> u64 {
    metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| {
            u64::try_from(since.as_nanos()).unwrap_or(u64::MAX)
        })
}

/// The modification time, or zero when it is too recent to vouch for the
/// contents read with it.
fn trusted_time(metadata: &fs::Metadata) -> u64 {
    let modified = nanoseconds(metadata);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_nanos()).unwrap_or(u64::MAX)
        });

    if now.saturating_sub(modified)
        < u64::try_from(crate::timing::RECENT_CHANGE.as_nanos()).unwrap_or(u64::MAX)
    {
        0
    } else {
        modified
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> tempfile::TempDir {
        let directory = tempfile::tempdir().expect("a temporary directory");
        let root = directory.path();
        for (path, text) in [
            (".beresta/profiles/book.toml", "[layout]\n"),
            (".beresta/build/out.pdf", "built"),
            ("+document.toml", "title = \"T\"\n"),
            ("1. Fibers.md", "# Fibers\n"),
            ("2. Field/1. Links.md", "Links.\n"),
            ("+figures/torus.svg", "<svg/>"),
            ("_archive/old.md", "old"),
            ("_loose.md", "loose"),
            (".DS_Store", ""),
            (".obsidian/app.json", "{}"),
        ] {
            let file = root.join(path);
            fs::create_dir_all(file.parent().expect("a parent")).expect("a directory");
            fs::write(file, text).expect("written");
        }

        directory
    }

    #[test]
    fn the_scan_takes_what_the_path_rule_shares() {
        let directory = project();
        let files: Vec<String> = shared_files(directory.path())
            .expect("the project is read")
            .into_iter()
            .map(|(path, _)| path)
            .collect();

        assert_eq!(
            files,
            [
                "+document.toml",
                "+figures/torus.svg",
                ".beresta/profiles/book.toml",
                "1. Fibers.md",
                "2. Field/1. Links.md",
            ]
        );
    }

    #[test]
    fn a_file_whose_size_and_time_hold_is_not_read_again() {
        let directory = project();
        let root = directory.path();
        let store = Store::open(root).expect("the store opens");
        let mut index = Index::default();
        let first = scan(root, &store, &mut index).expect("scanned");
        // An index that claims a different blob for a file whose size and
        // time it trusts shows whether the file was read.
        let claimed = ObjectName::of(b"claimed");
        // A second past 1970: a time every file system keeps exactly, where
        // Windows keeps times only to a tenth of a microsecond.
        let one_second = 1_000_000_000;
        for entry in index.entries.values_mut() {
            entry.modified = one_second;
            entry.blob = claimed;
        }
        let note = root.join("1. Fibers.md");
        let time = std::time::Duration::from_nanos(one_second);
        fs::File::options()
            .write(true)
            .open(&note)
            .and_then(|file| file.set_modified(UNIX_EPOCH + time))
            .expect("the time is set");
        let second = scan(root, &store, &mut index).expect("scanned");

        assert_eq!(second.files["1. Fibers.md"], claimed);
        assert_eq!(
            second.files["2. Field/1. Links.md"],
            first.files["2. Field/1. Links.md"]
        );
    }
}
