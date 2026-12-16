# The Plan

pinax is one program that organizes, edits, compiles, versions, and syncs a writer's notes, on macOS
and Linux first and on the iPad after. Everything that does work is Rust, in one engine; a thin Swift
layer supplies what iPadOS insists on, and a thin Python layer lets figure scripts and tooling call the
engine. This file is the order of work and the record of where it stands. The design behind it is in
[architecture.md](architecture.md), and each part has its own document listed in the
[index](README.md).

## Where pinax comes from

pinax replaces two earlier programs. The first was a Python compiler that turned a directory of
Markdown notes into a PDF through HTML, KaTeX, and Chromium; it set the source format and the project
conventions, and its output is the reference that pinax's PDFs are compared with until pinax replaces
it. The second was a live-preview editor built with Tauri, TypeScript, CodeMirror, and KaTeX. It is
the last and best statement of everything: the source format as it now stands, the document model, the
numbering, the project as one document, the live preview, the editing aids, the watcher, and the design
for history and sync. Where the two disagree, the editor is right.

The editor's TypeScript is the specification pinax ports from, module by module, and its roughly 360
behavior tests name what pinax must reproduce. Its Rust (the watcher, atomic writes, search, finding a
file's project) is copied and adapted directly. Nothing from either is kept running inside pinax:
there is one parser, one model, and one typesetter.

## Decisions

- **Rust does the work.** Swift only where iPadOS requires native code; Python as a scripting surface
  over the engine. No TypeScript or JavaScript, so no CodeMirror and no KaTeX: the editor and the math
  typesetting are ours.

- **One source of truth for the document.** One engine parses, models, numbers, lays out, and draws,
  on screen and to PDF. The editor's live preview is that engine drawing, so the screen and the PDF
  cannot disagree.

- **Platforms.** winit and wgpu for windows and the GPU, Vello for drawing, krilla for PDF. On the
  iPad the engine is a library behind UniFFI, drawing into a Metal surface that Swift hosts; Swift
  supplies text input (`UITextInput`, so the keyboard, dictation, and autocorrect work), the folder
  picker with lasting access, the share sheet, and the Pencil.

- **Python** through PyO3, built by maturin and managed by uv: `import pinax`.

- **The name is pinax everywhere.** The project anchor is `.pinax/`, the command is `pinax`, the
  built-in presets are `pinax:<name>`, and the Python package is `pinax`. Existing projects are
  converted when the writer decides to convert them, not before.

- **The hard parts are named and not avoided.** TeX math layout from OpenType math fonts, following
  TeX's rules, with Typst's math layout as a working reference; and a text editor with cursor,
  selection, undo, input methods, and live preview.

- **LaTeX is read, not grown.** Math layout works from a math tree that knows no syntax; LaTeX is one
  reader of that tree, kept so the notes already written build, and it gains commands only as those
  notes need them. A math syntax of pinax's own, to replace LaTeX in new writing, comes after the
  document pipeline works, as a second reader of the same tree.

## Constraints

- Never open, compile, or edit `~/Notebook/` with pinax until the writer says to convert it. It is a
  live vault. Work against `docs/sample/` or a scratch project.
- Work on a branch, never on `main`; reader-sized commits in the imperative mood whose body says why;
  no pull request without showing it first; no push unless asked; no attribution to an assistant
  anywhere.
- No new constructs in the source format without the writer's direction.
- Nothing is done until it is exercised: a test for each behavior, run, and for the shell or the
  rendering a check in the real app. A test is confirmed to fail without its fix.

## Order of work

Each step leaves the workspace building, linted, and tested.

0. **Scaffold.** The workspace and the tree, the Python package through maturin, the sample, the
   conformance cases, the style defaults and presets, and these documents. *Done.*

1. **Projects** (`engine/project`). The path rule in one definition; roles from the file tree; the
   document order and the file-tree order; profile discovery with `extends` and the built-in presets;
   the bibliography; atomic writes; the watcher; search. Tests come from the editor's ordering and
   role rules and from `image-lookup-cases.json`. The command gains `pinax toc`, `pinax files`,
   `pinax profiles`, and `pinax check`. *Done for reading a project:* the path rule, roles, order,
   `+document.toml`, profiles with their key checking, the bibliography, image lookup, and the four
   commands. Atomic writes, the watcher, and search come with the first program that writes or
   watches (the build writes its PDF; the app watches).

2. **The source format** (`engine/document/format`). A lossless parser of the dialect that keeps every
   mark and its span, with the pandoc rules for `$`, settings groups, and directives, passing the
   settings, block, directive, environment, and row-gap cases. *Done for the dialect:* blocks
   (CommonMark's, GitHub tables, display math with attached settings, directives, footnote
   definitions) and inlines (pandoc math, emphasis by CommonMark's delimiter rules, links, and the
   bracketed references), passing the settings, directive, and block cases and reading every note of
   the sample whole. The environment and row-gap cases are TeX passes, run against the math passes.

3. **The model** (`engine/document/model`). Lowering to typed blocks and inlines, numbering by section
   and by letter in appendices, reference resolution, citations against the bibliography, and the
   project as one document. The command can print the resolved model of the sample. *Done for
   numbering and references:* the block and inline types, the lowering from the syntax tree, numbering
   of headings, equations (by section, and by letter in appendices), and figures across the project's
   notes, and `pinax check` reporting references and citations that name nothing. Printing the
   resolved model waits for a use.

4. **Compilation** (`math`, `layout`, `render`). Fonts and shaping, paragraphs broken into lines,
   headings, figures at their printed width, tables, footnotes, the paginator, and PDF through krilla;
   TeX math layout from an OpenType math font. `pinax build` on the sample is compared with the earlier
   compiler's output page by page (`tests/fidelity/`). The PDF is written beside what was compiled:
   `pinax build docs/sample` writes `docs/sample.pdf`, and a single note `x.md` writes `x.pdf`.
   *Begun:* `pinax build` sets the sample as an 87-page PDF with its title page, chapter page,
   headings, paragraphs in the profile's fonts, figures at their widths with numbered captions,
   tables, rules, equation numbers, references, and page numbers. Math is set by TeX's rules from the
   profile's OpenType math font, TeX Gyre Termes Math by default, inline and displayed, with `aligned`
   rows, fractions, radicals, grown delimiters, accents, and limits; a command it does not know is
   shown in red and reported. Paragraphs are broken by total fit with English hyphenation, and
   text takes curly quotes, dashes, and ellipses. Widows and orphans follow the profile. A figure
   and its caption float within the section they are written in: where written, else later in the
   section, else earlier in it, else the same one heading level up, else where written with a gap. `tests/fidelity` holds the layout to the earlier compiler's PDF of the
   sample: the same headings in order, the same 156 equation numbers, and the same 30 figures at the
   same widths, within one percent. The two typesetters will not agree pixel for pixel, so beyond
   those numbers fidelity is a side-by-side review of the pages.
   Two columns end level on a chapter's last page, and a figure may span them. Footnotes sit at the
   foot of the page that cites them, and `running_heads` puts the chapter, the
   section, or both atop each numbered page. Every print setting of the default
   profile is read, each level of heading with its own size,
   alignment, weight, slant, and case, and `columns`: text fills a page's columns left to right, as
   `pinax:physical-review` sets it in two.

5. **History** (`engine/history`). The store and the scan on one device, with named revisions in place
   of saved versions; then merging, tested on constructed histories; then the synced-folder and S3
   adapters and `pinax sync`. This is independent of typesetting and can proceed beside step 4.
   *Built:* the store, the scan, recording with revisions that join within a session, naming,
   listing, restoring, the three-way merge with moves followed, the synced-folder adapter, and
   `pinax history`, `pinax restore`, and `pinax sync`, tested as two devices syncing through one
   folder. *Next:* the S3 adapter, `watch()`, encryption, thinning, and the login agent.

6. **The editor and the app** (`engine/editor`, `programs/app`). The editor core is a state machine
   (buffer, selection, undo, commands, the live-preview reveal rules) that runs and is tested without a
   window, so the prototype's behavior tests become ordinary Rust tests. The winit shell, the file
   tree, the reader, and a native self test go on top, on macOS and Linux.

7. **Bindings and the iPad.** The Python bindings beyond the version (`pinax.build`, `pinax.read`);
   then `bindings/swift`, `PinaxKit`, and `platforms/apple`. The iPad needs a full Xcode installation,
   which this machine does not yet have.

8. **Retire the predecessors** once pinax compiles and edits the writer's projects.

9. **Lighter LaTeX** (`engine/document/tex`). Still LaTeX, but the reader does what the writer now
   does by hand: a display with several relations is aligned without `\begin{aligned}`, a line break
   in the display source breaks the row without `\\ \\`, and the thin spaces now written as `\,` (after
   a differential, between distinct objects, around multi-index clusters) are set by rule. What is
   written today keeps working; each lighter form is a rewrite before parsing or a rule in the reader,
   chosen with the writer, since it changes what notes are written in.

10. **A math syntax of pinax's own**, a second reader of the math tree, once the lighter LaTeX has
    shown what the writing wants.

## The first milestone

The goal of the first session (2026-12-15) is the document's organization and its compilation working again in
pinax: steps 1 to 3 complete, and step 4 far enough that `pinax build docs/sample` writes a PDF with
the chapter in order, its headings at their levels, its figures, its numbering, and its references.
Math is the long pole of that step. Text, structure, and figures come first, so the PDF exists and is
checked early, and the math typesetter is built against the sample's equations after that.

## Open decisions

- Which fonts ship with pinax rather than being installed beside it. Seven math fonts are supported
  and documented in [presentation.md](presentation.md); TeX Gyre Termes Math is the default, with
  STIX Two Math, which comes with macOS, as the fallback.
- What becomes of the earlier compiler's other outputs: HTML, DOCX, slides, and audiobook variants.
- The reading library (the catalog of papers that citations resolve against) and whether pinax
  organizes it, beyond reading it as a bibliography.
- From [sync.md](sync.md): how long a writing session lasts, whether text merges by line or by
  paragraph, how devices are added and keys shared, and whether every device keeps all blobs.
- Whether the scratch prefix `_` becomes `-`.
