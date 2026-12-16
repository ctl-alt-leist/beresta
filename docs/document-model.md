# The Document Model and the Road to Pages

Every view pinax offers (the editor's live preview, the reader's continuous scroll of a whole project,
the paged view, and the PDF) draws the same thing: a description of the document that is independent
of how it is shown. This file sets out that description, the pipeline around it, and how pages are made
from it.

## The pipeline

```
files ──► format ──► model ──► resolution ──► layout ──► render
          (syntax    (Note)    (numbers,      (lines,    editor  (live preview)
           tree)                references,    pages)     reader  (continuous scroll)
                                citations,                pages   (paged view)
                                assets)                   PDF
```

- **Format** is the grammar of the dialect. Its tree keeps every character, marks included, each with
  its span, which the editor needs in order to hide and reveal markup in place. It is incremental: an
  edit reparses the blocks it touches. Nothing past the model reads the tree.

- **Model** is what a note says. Lowering turns a syntax tree into a `Note`: a list of typed blocks
  (heading, paragraph, display equation, displayed math, figure, directive, list, quote, code, table,
  footnote definition, rule, and HTML), whose text is a list of typed inlines (text, emphasis, strong,
  strikethrough, code, math, link, image, wikilink, citation, footnote reference). Markup is gone,
  settings are parsed, and a figure's caption is inline content, not a string to parse again. Every
  block and inline keeps its source span, so any view can map a point back to the text that made it.
  The model is plain data, so the command, the Python bindings, and the tests read it as readily as the
  editor.

- **Resolution** turns the notes of a project into one document: their order and roles from the file
  tree, the counters that label sections, equations, and figures, what each `[@eq:…]` and `[@fig:…]`
  prints, citations against the bibliography, and image paths. It is a pure function of the notes and
  the profile, computed note by note, so a change to one note recounts only from that note on.

- **Views** draw the resolved document. The editor works at the level of characters and so draws from
  the syntax tree, but every semantic fact it shows (a label, a caption, a figure's width) comes from
  the model and the resolution. The reader, the pages, and the PDF draw from the model alone.

## Numbering

Numbering is off unless the profile switches it on. One pass over a note's model labels its headings,
display equations, and figures by position and records what a reference to each prints. Equations and
figures number through the whole document, so the same pass runs over the project's notes in compiled
order, keeping each note's model while its text is unchanged, and each note's counts continue from
those of the notes before it. A note's sections start at its file number, and with `by_section` its
equations restart with each section, (2.1), (2.2). An appendix labels by its letter, (a.1). A reference
`[@fig:…]` or `[@eq:…]` resolves a construct in any note, the first in document order when two share a
name.

## Layout

The paged view and the PDF are one thing: pinax lays out pages, then shows them or prints them. pinax
makes every decision itself, from shaping glyphs and breaking lines up to placing floats, since no
browser sits beneath it.

1. **Geometry** from the profile: page size, margins, columns, the gap between columns, and the
   running heads.

2. **Measure.** Each block of the model is set at its column's width and measured. Paragraphs report
   their lines, so a page may break between any two of them, subject to the profile's widows and
   orphans; equations, figures, and table rows are atomic; a heading keeps with what follows it.
   Line breaking optimizes the whole paragraph, as TeX does, rather than filling greedily line by line,
   and inline math is glued to the punctuation written against it, so a line never breaks between an
   equation and its period while the math may still break after a relation or an operator.

3. **Paginate.** Blocks flow into columns, and columns into pages. Figures are floats, and a figure
   stays inside the section it was written in. It goes in the first of these places that holds it:

   1. where it was written;
   2. later within its section: the text after it fills the column, and the figure opens the next
      column or page, provided its section is still running there;
   3. earlier within its section: in the same column, right after the section's heading when the
      heading is in that column and otherwise at the column's top, the text it displaces moving on;
   4. the same two places, later and then earlier, within the section one heading level up;
   5. where it was written after all, leaving the rest of the column empty and opening the next
      column with the figure.

   Figures keep the order they were written in, always, and a hard break, a title page, or the end
   of the document ends every section. The profile may only narrow the rule, toward keeping a figure
   near its text and accepting a gap: `[layout.figures] float_reach` is `"parent"` (the whole rule),
   `"section"` (no step 4), or `"here"` (no moving at all, so step 5 at once), and `float_earlier =
   false` removes the earlier places. LaTeX's float placement, which may carry a figure pages away
   or to the end of a chapter, is deliberately not followed. Widows, orphans, footnotes, and spanning elements (a title or a wide figure across both
   columns) are rules of the same paginator. A footnote is set at the foot of the column holding the
   line that first cites it, under a short rule, and the text above stops short of it; a footnote
   cited only in a caption, or never, is set in a closing "Notes" section, since a figure may move
   away from the page that cites it. A page that ends before its columns are full, at a break or at
   the end of the document, has its columns evened out so they end level.

4. **Output.** The laid-out pages are drawn through Vello to the screen and through krilla to PDF, from
   one description, so the two cannot differ.

Because measurement depends only on a block and its width, it is cached by block, and an edit
measures one block again and paginates again from its page on.

## Math

Math is laid out from an OpenType math font by TeX's rules: the MATH table's constants govern
fractions, scripts, radicals, and spacing between atoms, and its variants and assemblies grow
delimiters and accents. Typst's math layout, written in Rust, is a working reference for the same
rules. The TeX the writer uses (the environments, `\mathbb` including digits, `\braket`, `\left` and
`\right`, `aligned` with its row gap) is the vocabulary the math layout must cover, and the sample's
equations are its first test.

## Where this came from

The earlier editor built steps toward this in TypeScript: the model and its lowering, numbering over
the model, one renderer for blocks, the project as a document, and the reader. pinax ports those as
they were, since they are the approved behavior, and builds the layout, the paginator, and the PDF
that the editor never reached, on its own typesetter rather than a browser's.
