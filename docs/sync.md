# History and Sync

How a pinax project keeps its own version history and stays in step across devices, over whatever
storage the writer chooses, without a server to run and without pinax being the only way to touch the
files. The store, the scan, merging, the synced-folder adapter, and the commands are built; the parts
still to come are listed at the end.

![The working folder is scanned into a revision store; each device pushes its own log to a storage adapter and pulls the others'.](figures/sync-flow.svg)

## What it must do

- **The folder is the truth.** Notes stay plain files in an ordinary folder. Helix, a figure script,
  `cp` and `mv`, and Finder work on them directly, and whatever they do is versioned and synced as if
  pinax had done it. Nothing lives only inside the app.
- **History belongs to the project.** Every earlier state of every file can be recovered, each change
  records which device made it and when, and two devices that edited the same note apart are merged,
  with any overlap shown to the writer rather than resolved by a duplicate file.
- **Any storage will do.** The same history syncs through iCloud Drive, a bucket on AWS or Backblaze,
  MinIO on a server at home, or WebDAV. Changing provider means copying objects, never converting the
  history.
- **No server of our own is required,** and none of the design depends on one.
- **The project's prefixes decide what is shared.** Content and `+` paths are versioned and synced;
  `_` paths stay on the device that has them.

## The two parts

The design splits in two: a revision store, which is ours and the same everywhere, and a storage
adapter beneath it, which is the only part that knows about a provider. The store borrows git's model
(immutable objects named by the hash of their content, revisions that name their parents, merges from
a common ancestor) without using git itself, which is built around deliberate commits of a whole
repository, is awkward to carry to an iPad, and cannot sit safely inside a synced folder.

### The revision store

The store holds three kinds of object, each immutable and named by the hash of its bytes, so that an
object is written once and two devices that write the same content write the same name:

- a **blob**, the content of one file, text or binary;
- a **snapshot**, the list of paths in the project with the blob each one holds;
- a **revision**, which names its snapshot, its parent revisions (one, or two for a merge), the device
  that made it, and the time.

Each device keeps a **log**, the sequence of revisions it has made, and appends only to its own. The
history of the project is the graph the logs form together through their parent links. Because a
regenerated figure that has not changed hashes to the blob it already had, it costs nothing, and one
that has changed costs one new blob.

How finely history is kept is ours to choose rather than a consequence of the tool. Saves made within
one stretch of writing coalesce into a single revision, closed after a few minutes without a change;
keystroke-level undo stays in the editor and is never stored; and history older than a set age can be
thinned, keeping one revision a day, then one a week, since every revision is a whole snapshot and none
depends on the revisions removed between them. A revision can be named (`sent to referees`), and named
revisions are never thinned; they are pinax's saved versions, replacing the tarball snapshots the
earlier compiler kept.

### Scanning the folder

Revisions are made from the folder, not from edits in the app. A scan compares the folder with the last
state it recorded, an index of each path's size, modification time, and hash, and turns the
differences into a revision. Size and time decide which files might have changed, and only those are
read and hashed, so a scan of an unchanged project of thousands of files reads none of them.

- **While pinax is open,** the watcher already reports every change within a few tens of milliseconds,
  and the scan runs on the paths it reports.
- **When pinax opens a project,** one full scan records whatever was done while it was closed.
- **Without the app,** the same engine runs as `pinax sync`, or as a small agent at login, for days spent
  entirely in Helix.

A file gone from one path and present at another with the same blob is a **move**. One that moved and
was edited at once is matched by similarity, as git detects renames, so its history follows it.

### Merging

Two devices that changed the project apart produce two revisions with a common ancestor in the graph.
The merge works path by path against that ancestor: a path changed on one side only takes that side, a
path changed on both is merged line by line, and a path whose two changes overlap is a **conflict**. A
conflict never becomes a second file in the folder. The file keeps the local text, the store records
the incoming text beside it, and pinax shows the two versions of the passage for the writer to choose
or combine; `pinax sync --status` lists conflicts for work outside the app. A binary file changed on both
sides keeps the local version, with the other recoverable from the history.

### Applying incoming changes

A merged revision is written into the folder file by file, each write atomic, so an editor or script
reading a file never sees part of one. Before writing a path, the engine scans it: a file changed since
the last scan (in Helix, say, a moment ago) is merged with the incoming change rather than replaced.
Nothing is ever written over a change the store has not seen.

## The storage adapter

Because objects never change and each device writes only its own log, a provider needs only:

- `put(key, bytes)`, storing a file under a key; writing an object that exists is harmless;
- `get(key)`, reading one, or nothing when it has not arrived;
- `has(key)`, so a blob already there is not sent again;
- `list(prefix)`, the keys under `logs/`: a sync reads the logs and fetches only the objects their
  revisions name, so storage never has to list its objects;
- `watch()`, optional and not built yet, a notice that something is new, where the provider offers
  one; until then a sync runs when asked, or every few seconds with `pinax sync --every`.

No two devices ever write the same file, so the storage needs no locking and no conflict handling of
its own, and eventual consistency is enough: an object that has not arrived yet is found by a later
`list`. In storage, objects sit under `objects/` by the first characters of their name and logs under
`logs/<device>/`. That is little enough for each provider to be a small adapter:

- a **synced folder**, iCloud Drive, Dropbox, or Syncthing, where the storage is a directory the
  provider mirrors;
- an **S3-style bucket**, AWS, Backblaze, or MinIO on a server at home;
- **WebDAV**, or a small server of our own, the one case that can offer an instant `watch()` on any
  device.

Objects can be encrypted on the device before `put`, with a key the devices share, so a provider
holds only ciphertext. That matters most for a commercial bucket, and costs the synced-folder case
nothing.

## What is versioned and synced

| Path | Versioned and synced |
| --- | --- |
| Content (notes and directories that compile) | yes |
| `+` files and directories (`+figures`, `+code`, `+papers`, `+notes`) | yes |
| `.pinax/*.toml`, the profiles | yes |
| `+document.toml` | yes |
| `_` files and directories | no, they stay on the device |
| `.pinax/build/` | no, it is regenerated |
| `.git`, `.obsidian`, and other hidden directories | no |

The rule lives in one place, shared by the compiler, the history, and the sync, so the three cannot
disagree and a change of prefix (`_` to `-`) is a change to one definition. Moving a file into `_`
takes it out of the synced set: other devices see it deleted, while this device keeps its copy.
Moving a file out of `_` brings it to the other devices as a new file.

## Where it runs

The history is part of the one engine (`engine/history`): the store, the scan, the merge, and the
adapters. The app links it, the `pinax sync` command links it, and the iPad app links it through the
Swift bindings, so every device runs the same code on the same format. The app adds what only an interface can: a history of each note
with its devices and times, a view of conflicts, and naming a revision.

## As built

### On the device

The store is `.pinax/history/`, which the path rule keeps on the device:

| Path | What it holds |
| --- | --- |
| `objects/ab/cdef…` | every object, under the first two characters of its 64-character BLAKE3 name |
| `logs/<device>` | this device's log, and a copy of each other device's from the last sync |
| `index` | each shared file's blob, size, and modification time, as the last scan found it |
| `device.toml` | this device's identity (made once, at random) and the name it is shown by (the host name) |
| `settings.toml` | the folder the project syncs through, and `session_minutes` |
| `sent` | the revisions already in storage |
| `conflicts` | the conflicts left to settle, each with the incoming and the ancestral blob |

Objects are plain text apart from blobs, which are a file's bytes as they are. A snapshot is a header
line, `pinax snapshot`, then one line per file, `<blob> <path>`, with `/` between names. A revision is
`pinax revision`, then `snapshot`, one `parent` line per parent, `device`, and `time` in seconds since
1970. A log is a line per event: `device <name>`, `head <revision>` when the device's head moves to a
revision it made or took from another device, and `name <revision> <name>` when the writer names
one. Only the last `head` matters for syncing; the rest is the device's own record.

### Recording

`History::record` scans the folder and, when the snapshot differs from the head's, makes a revision.
A change within `session_minutes` (ten by default) of the last revision joins it, the new revision
taking the old one's parents and the old one dropping out of the log, unless the last was named, sent,
or a merge. Naming, syncing, and restoring therefore each close a session, and a restore always
records a revision of its own, so the state it replaced is never lost. An empty project with no
history records nothing, so a new device takes the others' history instead of merging with nothing.

### Syncing

`History::sync` records the folder, then reads every other device's log from storage, fetching the
objects its revisions name, each stored only after everything it names, so a revision in the store
always has its whole history beside it; an object that has not arrived yet waits for a later sync. For
each other device's head: one this device already descends from is skipped, one ahead of this device
is taken as it stands, and one apart from it is merged against the common ancestor (of the shared
ancestors, those nearest, and of those the latest), the merge recorded as a revision with both heads
as parents. Last, this device's unsent revisions go to storage, parents first, each with only the
blobs its parents lacked, and then its log.

Merging follows a file one side moved: by the same blob at a new path, or, when it was also edited,
by a text whose lines are at least 60 percent alike. A file deleted on one side and changed on the
other is kept, and reported.

## Decisions taken

These were open, and are settled for now, each easy to revisit:

- **Sessions** last until ten minutes pass without a change (`session_minutes` in `settings.toml`).
  Thinning is not built: nothing is removed from the history yet.
- **Text merges by line**, which is by paragraph in a note, since a paragraph is one line. Two
  devices that change the same paragraph, or add paragraphs at the same place (both at the end of
  a note, say), conflict.
- **Devices** are named by their host name and identified by an id made once. A device joins by
  syncing through the same folder; with no encryption yet, there is no key to hand over.
- **Every device keeps the whole history.** Leaving old blobs in storage to fetch on demand waits for
  the iPad.

## Open decisions

- Built PDFs written beside their notes are content by the path rule, so they are versioned and
  synced, every build a new blob. Whether they should be, or should go to `_` or `.pinax/build/`.
- The thinning schedule, and how encryption keys reach a new device.

## Order of work

1. The path rule, shared with the compiler (see [projects.md](projects.md)). *Done.*
2. The store and the scan, with history and named revisions on one device, and no sync. *Done.*
3. Merging, tested against constructed histories before any storage is involved. *Done.*
4. The synced-folder adapter, then the S3 adapter, then `watch()` where a provider has it. *The
   synced folder is done.*
5. `pinax sync` and the login agent. *`pinax sync`, with `--every` for an agent to run, is done; the
   agent itself is not.*
6. Encryption and thinning.
7. The iPad.
