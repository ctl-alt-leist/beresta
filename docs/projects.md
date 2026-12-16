# Projects

A pinax project is an ordinary folder of Markdown notes, images, scripts, and data. The folder is the
truth: Helix, a figure script, `cp` and `mv`, and Finder work on it directly, and pinax is one way of
editing among several. Nothing about a project lives only inside the app. This document describes how
pinax reads a folder as a project: which directory is its root, which files are content, in what order
and with what roles they compile, which profile governs them, and where images and the bibliography
are found. The rules live in `engine/project`, in one place, shared by compilation, the editor, the
history, and the sync.

## The project root

**A project is a directory that contains a `.pinax/` directory.** Any file or directory inside it
belongs to the nearest `.pinax/` above it, so the command and the app can start from anywhere within a
project and find its root by walking up.

```
My Project/
  .pinax/
    book.toml          a compilation profile (how the document is set)
    journal.toml       another profile; may extend book.toml
    build/             build scratch, regenerated, never versioned
  +document.toml       document information (what the document is)
  +figures/            images the document uses
  i. Preface.md        front matter
  I. Foundations/      a Part
    1. Introduction/   a chapter
      1. First Section.md
  a. Notation/         an appendix
```

Two files do the work. **Profiles carry the how**: style, layout, typography, numbering, bibliography,
and output, in `.pinax/<name>.toml`. A project may hold several, and one is chosen at build time with
`--as <name>`. **`+document.toml` carries the what**: the `[document]` table with `title`, `subtitle`,
`authors`, `date`, `keywords`, and `type`. `type` names the default profile (`book`, `article`, or any
name the project defines) and falls back to `book`.

A sub-document, such as an audio version in `+audio/` or a paper in `+papers/`, that should build on
its own gets its own `.pinax/` and `+document.toml`, which stops the walk up at the sub-document.

## The path rule

Two prefixes govern an open, writer-chosen set of files and directories, and one further set of names
is never content:

- **`+name` is auxiliary.** It is not part of the main document's content, but the build may use it
  (`+figures/`), it may build on its own (`+audio/`, `+papers/`), and it is versioned and synced.
- **`_name` is scratch.** It is ignored entirely: not compiled, not resolved as an image, not versioned,
  and not synced. It suits drafts, archives, and reference copies of old work.
- **`README.md`, `CLAUDE.md`** (in any case), **`*.audio.md`** variants, and **every hidden path**
  (`.git`, `.obsidian`, `.claude`) are never content. `.pinax/` itself holds profiles, which are
  versioned, and `build/`, which is not.

| Path | Compiled | Versioned and synced |
| --- | --- | --- |
| Content: notes and the directories that hold them | yes | yes |
| `+` files and directories | no, used by the build or built alone | yes |
| `+document.toml`, `.pinax/*.toml` | configuration | yes |
| `_` files and directories | no | no, they stay on the device |
| `.pinax/build/` | no | no, it is regenerated |
| other hidden paths | no | no |

The rule has one definition, so the compiler, the history, and the sync cannot disagree, and changing
a prefix (`_` to `-`, under consideration) is a change in one place.

## Structure from the file tree

The document's outline comes from the names of its directories. Nothing structural is declared in a
profile: the profile styles the tiers, and the tree defines them. A note is written with plain `#` and
`##` headings, and they are set at the depth its place in the tree implies.

| Name | Role | Heading levels added |
| --- | --- | --- |
| `I.`, `II.` (uppercase Roman) | Part, set on a divider page | none |
| `1.`, `2.` (Arabic) | chapter, set with a title page | one |
| `1.`, `2.` inside a chapter | sub-chapter, with an inline heading | one |
| `i.`, `ii.` (lowercase Roman) | front matter | one |
| `a.`, `b.` (a single letter) | appendix, lettered | one |
| anything else | a plain directory | none |

Single letters overlap with Roman numerals, and the rules settle the overlap the same way everywhere:

- A single lowercase `i.`, `v.`, or `x.` is front matter, the numerals a preface realistically reaches;
  every other single lowercase letter is an appendix.
- A single uppercase Roman letter (`I.`, `V.`, `X.`) is a Part when a sibling is a multi-letter Roman
  Part (`II.`), and otherwise an appendix.
- A name opening with `0.` or containing "front matter" is front matter; a name containing "appendi" is
  an appendix.
- Appendices use lowercase letters by the writer's convention.

An appendix labels its equations by its letter, so `a. Notation.md` numbers them (a.1), (a.2), and
so does every note inside a lettered appendix directory, `A. Reference/1. Integrals.md` numbering
(A.1), (A.2); a note's own letter comes before its directory's.

## Order

**Document order** is the order the notes compile in, and it is read from the roles, so a name's
place and its role cannot disagree. Within a directory: front matter, then Parts, then chapters, then
appendices (by letter, so `c.` is the third, not the hundredth), then unnumbered names, then `+` and
`_` names last. Names compare naturally:
a run of digits is read as its number, so 7 precedes 10, and a chain of Roman numerals opening a name
and marked by a period, as in `X.IV` or `IV.`, is read by value, so `X.IV` precedes `X.V`. A word that
happens to be Roman letters, such as `MIX`, is left alone.

**File-tree order** is the order the app's file tree shows: directories before files, names opening
with a symbol (`+figures`, `_archive`) before names opening with a letter or digit, and then document
order.

## Profiles

A profile is found from the project root: `+document.toml` names it through `type`, and
`.pinax/<name>.toml` is loaded. A profile may extend others, `extends = "base.toml"` or a list, each
resolved relative to the profile's own file and merged beneath it, table by table, so that the
extending profile wins. A built-in preset is named `pinax:<name>` (`pinax:physical-review`,
`pinax:jhep`); presets live in `assets/defaults/profiles/` and are built into pinax. Every key a
profile leaves unset comes from the default profile, `assets/defaults/profile.toml`, which lists every
key a profile may set. A key a profile sets that the default profile lacks, or a value of the wrong
kind (a number where a length string belongs), is reported by `pinax profiles` and `pinax check`, so a
typo or a key from another tool never passes silently. How the keys shape the page is in
[presentation.md](presentation.md).

When neither `--as` nor `type` names a profile, `book` is used, and a project without
`.pinax/book.toml` is set with the defaults alone. A profile that is named must exist.

The app can view a note through any profile in its project without changing `+document.toml`, the way
`--as` builds through one.

## The bibliography

A profile names its bibliography in `[bibliography] references_file`, a path resolved against the
**project root**, not against `.pinax/`. The file is often a symlink into the writer's reading library,
outside the project. It holds a `[[papers]]` array whose entries carry at least `handle`, `authors`,
`year`, and `title`; a citation `[@handle]` resolves against it. Because it may live outside the
project, it is watched where it really is (see below).

## Images

A figure's image is found by walking up from the note's directory to the project root, trying each
level's `+figures/` and then `+images/`, nearest first, and failing those, the path relative to the
note (the full rule is in [source-format.md](source-format.md)). An image pasted or dropped into a
note is saved to the nearest `+figures/` that exists, or a new one beside the note, under a lowercase,
hyphenated name: the file's own name, or a dated name for an anonymous paste, with `-2`, `-3` added to
keep it unique.

## Watching

A change made by any other program shows in pinax within about 50 ms. The project is watched
recursively, with changes debounced for 40 ms and taken in one batch at a time, so a burst (a checkout,
a sync) is handled once rather than once per file. Changes under hidden directories other than `.pinax`
are dropped. A project opened through a symlink reports its paths under the name it was opened by.
Files read from outside the project, the bibliography above all, are watched in their real directories
and reported under the names pinax knows them by. Images are fetched again when they change, so a
figure regenerated by a script never shows stale.

## Writing files

Every write is atomic: the content goes to a temporary file in the same directory, which is then renamed
over the target, so an editor or script reading the file never sees part of a write.

## The command

`pinax` works on a target path, a file or a directory (the current directory by default), and finds
its project by walking up. Every command takes `--as <profile>`.

| Command | What it does |
| --- | --- |
| `pinax toc [target] [--depth n]` | print the project as a table of contents, in document order with roles |
| `pinax files [target]` | list exactly the notes that compile, in order, one path per line |
| `pinax profiles [target]` | show the profile in force, where its settings come from, the document's information, and the bibliography |
| `pinax check [target]` | report problems, and exit with a failure when there are any |
| `pinax build [target]` | compile the project, or a directory or note in it, to a PDF beside it |
| `pinax history [target] [--file f]` | record the folder, then list its revisions, latest first, or only those that changed `f` |
| `pinax history --name <name>` | record the folder and name the revision it stands at |
| `pinax history --show <revision>` | list what a revision added, changed, and removed |
| `pinax restore <revision> [files…]` | bring back the files, or the whole project, as they were; the state replaced stays in the history |
| `pinax sync [target] [--to folder]` | record, take in other devices' changes, and send this device's; `--to` sets the folder to sync through |
| `pinax sync --status`, `--resolve f` | list the conflicts left to settle, or mark the one at `f` settled |
| `pinax sync --every n` | keep syncing, `n` seconds apart, for a login agent |

A revision is named by a name the writer gave it or by the start of its id. `pinax check` grows with
the model: unknown references and citations, and missing images. See [sync.md](sync.md) for the
history.
