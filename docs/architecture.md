# Architecture

pinax is one Rust engine with programs and bindings around it. The engine owns every fact about a
project and its documents: which files belong to it and in what order, what each note says, how the
document is numbered, how it is laid out and drawn, and how its history is kept and synced. The
programs (the app and the command) and the bindings (Python and Swift) are thin, so that every device
and every way of working runs the same code on the same files.

## The repository

All code is in `src/`, grouped by what it is. The engine is one crate whose modules follow the tree;
the programs and bindings are crates beside it. Code that draws to a screen sits behind a cargo
feature, so the command and the Python package do not build the GPU stack.

```
pinax/
├── Cargo.toml                     the Rust workspace
├── pyproject.toml                 the Python package, built by maturin, managed by uv
├── Makefile                       build, test, lint, format, install
│
├── src/
│   ├── engine/                    the `pinax` crate: everything shared
│   │   ├── document/
│   │   │   ├── format/            parsing, settings groups, directives
│   │   │   ├── model/             blocks, inlines, numbering, references, citations
│   │   │   ├── tex/               the LaTeX reader: LaTeX math into the math tree
│   │   │   ├── math/              math layout from the tree, by TeX's rules
│   │   │   ├── layout/            lines, figures, tables, pages
│   │   │   └── render/            the screen and PDF
│   │   ├── project/               files, the path rule, roles and order, profiles, watch, search
│   │   ├── history/
│   │   │   ├── store/             objects, revisions, logs
│   │   │   ├── scan/              the folder against its index
│   │   │   ├── merge/             three-way merges and conflicts
│   │   │   └── storage/           a synced folder, S3, WebDAV
│   │   └── editor/                text, selection, input, live preview
│   │
│   ├── programs/
│   │   ├── app/                   the desktop app (macOS, Linux)
│   │   └── cli/                   the `pinax` command
│   │
│   └── bindings/
│       ├── python/
│       │   ├── native/            Rust (PyO3): the `pinax._native` module
│       │   └── pinax/             Python: `import pinax`
│       └── swift/
│           ├── native/            Rust (UniFFI)
│           └── PinaxKit/          Swift: text input, folder access, the Pencil, the share sheet
│
├── platforms/
│   ├── apple/                     the Xcode project, iPadOS and macOS bundles
│   └── linux/                     packages, the desktop entry
├── assets/                        fonts, style defaults, built-in profiles, the icon
├── docs/                          these documents, and the sample project
└── tests/
    ├── conformance/               the source format's shared cases, and their runner
    ├── projects/                  reading whole projects, and the fixture projects
    ├── cli/                       the pinax command, run as the writer runs it
    ├── fidelity/                  pinax's PDFs against the reference output
    └── python/                    the Python package
```

The engine's built-in defaults (the default profile and the presets) are embedded from `assets/` by
`engine/defaults.rs`, so every program reads one copy of them. Problems that do not stop the work (a
key no one reads, a repeated bibliography handle) are `Issue`s, collected while reading and reported
by the command and the app.

Tests that need no files sit beside the code they test. Tests that read files live in `tests/`: the
engine's integration tests are declared in its manifest with paths there, so the cases and projects
sit beside the tests that read them.

The tree stays hierarchical: a directory holds a kind of thing, and a flat `src/` of many sibling
crates is avoided. A directory appears when the work it holds begins (`programs/app`, `bindings/swift`,
and `platforms/` arrive with their steps in the [plan](plan.md)).

## The pipeline

```
files ──► project ──► format ──► model ──► resolution ──► layout ──► render
          (which     (syntax    (typed    (numbers,      (lines,    screen
           files,     tree with  blocks    references,    figures,   PDF
           order,     spans)     and       citations,     pages)
           roles)                inlines)  assets)
```

- **Project** (`engine/project`) reads the folder: the files that are content, their order and roles
  from the file tree, the profile in force, and the bibliography. See [projects.md](projects.md).

- **Format** (`engine/document/format`) parses a note into a syntax tree that keeps every character,
  marks included, each with its span. The editor needs the marks to hide and reveal them; nothing past
  the model reads the tree. See [source-format.md](source-format.md).

- **Model** (`engine/document/model`) is what a note says: typed blocks and inlines, markup gone,
  settings parsed, every node keeping its source span. **Resolution** turns the notes of a project
  into one document: the counters that label sections, equations, and figures, what each reference
  prints, citations, and image paths. It is a pure function of the notes and the profile, computed
  note by note, so an edit recounts only from the edited note on. See
  [document-model.md](document-model.md).

- **TeX** (`engine/document/tex`) reads LaTeX math, as the notes write it between dollar signs, into
  the math tree. `passes` rewrites a display's LaTeX before it is read, as the profile's row gap
  does; `commands` names what LaTeX's commands mean; `parse` builds the tree. It is the only part of
  pinax that knows LaTeX, and it is kept for the notes already written: it grows only as they need,
  and a syntax of pinax's own would be a second reader of the same tree.

- **Math** (`engine/document/math`) sets a math tree as a box from an OpenType math font by TeX's
  rules, knowing nothing of the syntax it was written in. `tree` is what a formula is: atoms,
  scripts, fractions, radicals, delimited groups, accents, and tables; `symbols` gives characters
  the classes TeX spaces them by and the Unicode math alphabets; `layout` reads every distance from
  the font's MATH table, with delimiters and large operators grown from the font's variants and
  assemblies. A large operator keeps its glyph's outline, and its scripts stand just clear of the
  strokes at the heights they span, so a slanted integral's subscript tucks in by its tail. Display
  integrals may come from a separate integral font (STIX Integrals D by default, slimmer than STIX
  Two Math's own), which has no MATH table and so relies on that outline for its scripts. To see
  where things go, the specimen sheet sets the formulas of `tests/specimens/math.txt` large, with
  every atom's box, every glyph's ink, the baselines, and the math axis drawn over them, beside the
  same formulas clean between words of body text:
  `cargo run --example specimen -- tests/specimens/math.txt out.pdf`. Each geometric rule found
  wanting there becomes a test in `math/layout.rs` that measures the boxes.

- **Layout** (`engine/document/layout`) sets the resolved document at the profile's geometry and
  typography: paragraphs into lines, figures at their printed width, tables, footnotes, and pages.
  `flow` sets the blocks as slices; `paginate` fills them into pages, a pure function of the slices
  and the page's height, so its rules are tested on constructed pages. A figure with its caption is
  a float, kept within the section it was written in: where written, else later in its section,
  else earlier in it, else the same one level up, else where written with a gap
  ([document-model.md](document-model.md) gives the rule). Placement by a cost the writer can read
  and tune is still to come. See [presentation.md](presentation.md).

- **Render** (`engine/document/render`) draws laid-out pages, through Vello to the screen and through
  krilla to PDF, from one description of the page.

- **History** (`engine/history`) keeps the project's revisions and syncs them, in four parts and the
  `History` that joins them. `store` holds immutable objects named by their BLAKE3 hash (blobs,
  snapshots, revisions) and each device's log; `scan` reads the folder into a snapshot against an
  index, asking the path rule which files are shared; `merge` joins two snapshots against their
  common ancestor, path by path and text by line; `storage` is the narrow interface to a provider,
  with the synced-folder adapter. `History` records, names, lists, restores, and syncs, and every
  program reaches the history through it. See [sync.md](sync.md).

- **Editor** (`engine/editor`) is the text editor as state: the buffer, the selection, undo, input,
  the editing aids, and the rules of the live preview. It draws through the same layout and render as
  the PDF. See [editor.md](editor.md).

### From a note to the PDF

`pinax build` follows one path through the engine, with no browser or outside tool between the notes
and the PDF. Math rides through the markdown as raw text and is read only when layout reaches it; the
LaTeX reader turns it into a math tree, and math layout returns a box that the text flow places like
a word, or centers as a display.

```
 project folder                                  .pinax/ profile + defaults
 (notes as .md, +document.toml, +figures/)       (fonts, sizes, spacing)
        │                                                  │
        ▼                                                  │
┌─ pinax engine ───────────────────────────────────────────┼────────────┐
│                                                          │            │
│  project/          find the project, its notes in order  │            │
│     │              (parts, chapters, sections)           │            │
│     ▼                                                    │            │
│  format/           read each note's markdown: headings,  │            │
│     │              paragraphs, lists, figures, [@cite],  │            │
│     │              [[links]]; $…$ and $$…$$ are kept     │            │
│     │              as raw LaTeX strings, not read yet    │            │
│     ▼                                                    │            │
│  model/            one document tree: numbering,         │            │
│     │              references, footnotes, equations      │            │
│     ▼                                                    ▼            │
│  layout/flow       walk the tree, set text into lines and pages       │
│     │                                                                 │
│     │  paragraph text ─────► layout/text: shape with the text font,   │
│     │                        break lines (total fit, hyphenation)     │
│     │                                                                 │
│     │  math string ──┐                                                │
│     │                ▼                                                │
│     │        ┌─ tex/ (LaTeX reader, kept for the notes) ─┐            │
│     │        │ passes: \\ \\ row gaps, align → align*    │            │
│     │        │ commands + parse: LaTeX → math tree       │            │
│     │        └──────────────────┬────────────────────────┘            │
│     │                           │   math/tree: atoms, scripts,        │
│     │                           │   fractions, radicals, delimiters,  │
│     │                           │   accents, tables                   │
│     │        ┌─ a later reader ─┤   (the same tree from a syntax      │
│     │        └──────────────────┤    of pinax's own)                  │
│     │                           ▼                                     │
│     │        ┌─ math/layout (independent of syntax) ────────────┐     │
│     │        │ the math font's MATH table: sizes, shifts, gaps  │     │
│     │        │ TeX spacing between classes; grown delimiters;   │     │
│     │        │ display integrals; scripts placed by the ink     │     │
│     │        └──────────────────┬───────────────────────────────┘     │
│     │                           │   math box: width, height, depth,   │
│     │                           │   placed glyphs and rules           │
│     │  ◄────────────────────────┘                                     │
│     │  inline: the box sits in a line like a word                     │
│     │  display: the box is centered, its number at the right          │
│     ▼                                                                 │
│  layout/pages      pages of placed items: glyph runs, rules, images   │
│     │              (figures float, widows and orphans kept)           │
│     ▼                                                                 │
│  render/pdf        write the PDF: embedded font subsets, images       │
│                                                                       │
└───────────────────────────────────────────────────────────────────────┘
        │
        ▼
 the PDF, written beside what was built
```

### Keeping history and syncing

`pinax sync`, and the app when it syncs, runs one pass through the history. The folder is read before
anything is written into it, every object reaches the store only after everything it names, and each
device writes only its own log, so two devices never write the same file in storage.

```
 project folder  ◄── the editor, Helix, scripts, Finder all write here
        │
        ▼
┌─ pinax engine: history/ ──────────────────────────────────────────────┐
│                                                                       │
│  scan/          walk the folder; project/paths says what is shared    │
│     │           (content, + paths, profiles; never _ or hidden);      │
│     │           size and time against the index pick the files to     │
│     │           read; changed files are hashed into blobs             │
│     ▼                                                                 │
│  History::record   a snapshot of every path's blob; a revision        │
│     │              naming it and its parent, appended to this         │
│     │              device's log, or joined to the open revision       │
│     │              when the last is recent, unnamed, and unsent       │
│     ▼                                                                 │
│  store/          .pinax/history/: objects/, logs/, index, sent,       │
│     │            conflicts, device.toml, settings.toml                │
│     │                                                                 │
│     │  receive ◄──── storage/: every other device's log, then the     │
│     │                objects its revisions need, children first       │
│     ▼                                                                 │
│  History::take   per other device's head:                             │
│     │              already ours → nothing                             │
│     │              ahead of ours → take its state                     │
│     │              apart from ours → merge/: common ancestor,         │
│     │                path by path, moves followed, text by line;      │
│     │                overlaps keep the local text, as conflicts       │
│     ▼                                                                 │
│  History::apply  write what changed into the folder, each file        │
│     │            atomically; a file changed since the scan is         │
│     │            merged with what arrives, never replaced             │
│     ▼                                                                 │
│  send ────────►  storage/: revisions not yet sent, parents first,     │
│                  with the blobs their parents lacked; then the log    │
│                                                                       │
└───────────────────────────────────────────────────────────────────────┘
        │
        ▼
 storage: objects/ab/cdef…  logs/<device>   (a synced folder today)
```

## Seams

Every replaceable piece sits behind a narrow interface: the storage under the history (put, get, list,
an optional watch), the platform under the app (windows, text input, folder access), the font source
under layout, and the output under render. One definition serves every reader of a rule, so the path
rule that decides what compiles is the same one that decides what is versioned and synced, and the
style a profile resolves to is the same one the editor and the PDF draw with.

## The programs

The **command**, `pinax`, runs the engine without a window: it lists and checks projects, builds
PDFs, and syncs. The **app** is the editor and the reader in a window, through winit and wgpu, on macOS
and Linux, with the iPad app built from the same engine through the Swift bindings.

## The bindings

The **Python** package, `import pinax`, is the engine through PyO3, so a figure script can build a
project or read a note's model. maturin builds it and uv manages it. The extension module links
against the interpreter that loads it, so it is not part of a plain `cargo build`; `uv sync` builds
it, and the Makefile points PyO3 at the project's interpreter.

The **Swift** layer is the engine through UniFFI, with `PinaxKit` supplying what iPadOS requires of
native code.
