# The Source Format

pinax's source is Markdown with a small set of extensions for scientific writing. The extensions follow
two rules: a construct that is not plain text is marked, and the same mark always means the same thing.
This document is the specification. The cases in `tests/conformance/` pin its rules and are the
engine's first tests, and the sample project in `docs/sample/` is written in it.

The format is young and will change, though its shape is settled. No construct is added without the
writer's direction.

## The Markdown it extends

The base is CommonMark with the GitHub extensions the writer already uses: tables, strikethrough
(`~~…~~`), task lists, and autolinks. Raw HTML blocks pass through as HTML. On top of that base the
format adds math, settings, directives, references and citations, wikilinks, embeds, and footnotes.

| Syntax | Meaning |
| --- | --- |
| `$…$` | inline math |
| `$$…$$` | display math; at the start of a line, a display equation |
| `[@key]` | a citation or a reference |
| `[[Page]]` | a wikilink to another note |
| `![[image.svg]]` | an image embed |
| `[^id]`, `[^id]:` | a footnote reference and its definition |
| `::: kind …` and `:::` | a block directive |
| `:: kind …` | a one-line instruction |
| `{#handle  key = value}` | settings on a construct |

## Principles

**`#` names a thing, `@` points at it.** A construct gets a handle where it is defined, as `#gauss` in
its settings, and is referred to anywhere by its kind and handle, `[@eq:gauss]`. The settings sit on the
construct, so the handle needs no kind of its own, and a figure goes by its image's file name unless it
is given one. Citations work the same way: a bibliography entry's handle is `page-1993` and a citation
is `[@page-1993]`. A reference always carries a kind before a colon (`fig:`, `eq:`); bibliography
handles never contain a colon, so the two cannot collide, and a reader of the raw text sees what a
reference points at.

**Square brackets mark inline constructs.** `[@…]` points, `[^…]` is a footnote. The marker after the
opening bracket says what the bracket holds, and further inline constructs will follow the pattern.
Math stays `$…$` and `$$…$$`, since a closing bracket cannot be told from the brackets inside math.

**`:::` opens a block, `::` gives a one-line instruction.** Every construct beyond Markdown is a kind
word after one of these, so new constructs add vocabulary, not punctuation.

**Settings are TOML.** Braces hold an optional handle and TOML `key = value` pairs, the language of the
profiles. Any key a profile sets for a kind (`[layout.figures] width`, `[equations] numbered`) can be
set on one construct under the same name; unset keys fall back to the profile, then to pinax's
defaults. Most constructs need none: the profile sets the defaults, and settings are for the exception.

## Math

Inline math follows pandoc's rules for a single `$`: the opener is not followed by whitespace, the
closer is not preceded by whitespace and not followed by a digit, and `\$` is an escaped dollar, so
"$5 and $10" stays text. `$$…$$` inside a paragraph is displayed math set within the paragraph.

A display block begins with a line that starts with `$$`. One block may hold several equations,
written `$$a$$ $$b$$` on one line or separated by a `$$$$` line that closes one equation and opens the
next. A block continues past blockquote markers, which are removed from the TeX.

Two rules apply to the TeX before it is typeset, both pinned by cases:

- **Numbered environments are set starred** (`environment-cases.json`): `align`, `equation`,
  `gather`, and `alignat` become `align*` and so on, so that a multi-line display takes one number, its
  own, and no row numbers. `aligned` and the starred forms are untouched.

- **The row gap** (`row-gap-cases.json`): the source writes an empty row, `\\ \\`, between the rows
  of an aligned derivation so that it breathes in the source. When the profile sets `math.row_gap`, a
  run of breaks becomes one break followed by that gap for each extra break (`\\[3pt]`, `\\[6pt]`), so
  the printed spacing is the profile's choice while the source keeps its convention. A single break and
  an explicit gap are left alone.

## Settings

```
{#handle  key = value, key = value}
```

- A group may begin with `#handle`, a name alone (`#gauss`, not `#eq:gauss`). The rest is TOML entries
  separated by commas or line breaks, so a group may run over several lines; values are TOML (`0.6`,
  `"text"`, `{ width = 0.95 }`).
- A group stands on a directive's opening line, or is attached to a construct's closing mark (`:::`,
  `$$`): right after it, after a space, or opening the next line. A `{` there always begins settings,
  and the group must end its line. Malformed settings are reported, and the construct is still
  recognized.
- When a directive carries settings on both lines, the closing line's are laid over the opening's.

Settings stay outside the construct's content: inside math, `{…}` is TeX. The cases are in
`settings-cases.json`.

## Directives

A block directive:

```
::: kind argument

body

:::{#handle  key = value}
```

A one-line instruction:

```
:: kind argument  {key = value}
```

- `kind` is a lowercase word (`figure`, `example`, `columns`).
- `argument` is the rest of the header line before any settings: a file name, a title, a count.
- The body runs to a line opening with `:::`, which may carry settings. Blank lines around and within
  the body are part of it. Each kind decides what its body means.
- Settings may also stand on the opening line: `::: kind argument  {#handle  key = value}`.
- Directives inside fenced code are text.

The cases are in `directive-cases.json` and `block-cases.json`.

## Display equations

```
$$
∇ \cdot E = ρ
$$
{#gauss}
```

- A display equation is a `$$` block that begins a line at the top level of a note, outside any other
  construct. Its settings are attached to the closing `$$`: `$$ {#gauss}`, `$${…}`, or a group opening
  the next line.
- `[equations] numbered` decides whether display equations are numbered, `by_section` whether the
  count restarts with each section, (2.1), (2.2), and `reference_text` what a reference prints before
  the label. One equation sets its own `numbered`. The number sits `number_inset` in from the right
  edge of the text. In an appendix the label takes the appendix's letter, (a.1), (a.2).
- `[@eq:gauss]` prints the reference text and the label ("Eq. (3)"). A reference to an unnumbered
  equation prints its handle, flagged.
- `$$…$$` inside a paragraph, in a blockquote, or in a caption is displayed math, not a display
  equation: it takes no number and no settings.
- One number per display: a multi-line display is one equation, whether written with `aligned` or with
  `align`.

## Figures

```
::: figure three-curves-loop.svg

The curves $λ$ and $ξ$ never meet; $γ$ crosses them at four events.

:::{width = 0.6}
```

- The argument names the image. The body is the caption, written as any paragraph is: math, emphasis
  (`*…*`, `**…**`, `***…***`), and references.
- A figure is a `::: figure`. Raw HTML `<figure>` markup passes through as HTML, unnumbered and
  unstyled.
- A figure goes by its image's file name, with or without the extension: the one above is
  `[@fig:three-curves-loop]` or `[@fig:three-curves-loop.svg]`. A handle in its settings names it
  otherwise; when one image appears in two figures, a reference finds the first.
- `width` is the image's width as a fraction of the text width; `caption = { width = …, align = … }`
  sets the caption's. They default to `[layout.figures] width` and `caption_width` (0.8 and 0.9 in the
  defaults). Figures take no frame, so the fractions are exact.
- `alt` is the image's text alternative.
- `span = "page"` sets a figure across every column when the profile sets more than one, its width a
  fraction of the whole text width. It goes at the top of a page: the page it is written on, when
  nothing is on that page yet, otherwise the next. Figures written after it wait behind it.
- Figures are numbered in document order. With `[layout.figures] caption_numbered = true` the caption
  begins with `caption_label_text`, the number, and `caption_separator_text` ("Figure 3. "). A
  reference `[@fig:…]` prints `reference_text` and the number ("Fig. 3") whether or not captions are
  labeled.

### Finding images

The name may be a bare file name, a path inside an asset directory, or a path relative to the note.
Walking up from the note's directory to the project root (the directory holding `.pinax/`), each
level's `+figures/` and then `+images/` is searched for the name; the nearest match wins. A name that
already begins with `+figures/` or `+images/` is looked for as given at each level, not prefixed again.
Failing all of those, the name is taken relative to the note. The cases are in
`image-lookup-cases.json`.

## References and citations

- `[@page-1993]`, `[@epr-1935; @page-1993]`, `[@page-1993, p. 3745]`: citations, resolved against the
  bibliography the profile names.
- `[@fig:three-curves-loop]`: a reference to a construct by its handle, printed per kind ("Fig. 1").
  Citations and references may be mixed in one bracket.
- An unknown handle prints as itself and is flagged.

## Reserved for what comes next

These are agreed in shape and not yet implemented:

- Handles on headings: `## Holonomy {#sec:holonomy}`.
- Blocks: `::: table`, `::: listing`, `::: box`, `::: example`, `::: definition`, `::: theorem`,
  `::: proof`, `::: quote`, `::: abstract`, `::: only <profile>`, `::: macros`.
- Instructions: `:: columns 2`, `:: page-break`, `:: column-break`, `:: space 1em`, `:: contents`,
  `:: references`, `:: appendix`, `:: image name.svg`, `:: include path.md`.

Open, not yet designed:

- Multi-panel figures: several images in one figure, their geometry (rows, columns, relative sizes),
  per-panel labels and captions, and how a reference names one panel. `:: image` lines inside a figure
  are one candidate.
