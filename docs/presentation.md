# Presentation

Every visual value pinax uses is a TOML key. The default profile, `assets/defaults/profile.toml`,
lists them all, each with a comment, and a project's profile overrides any of them. The one layout engine that draws the editor,
the reader, the pages, and the PDF reads the merged values, so the editor shows the page the PDF
prints, at the printed text width and with the profile's typography. Nothing visual is hardcoded.

## The controls

The defaults are grouped by what they shape:

| Table | Controls |
| --- | --- |
| `[typography]` | body size, line height, alignment, hyphenation, paragraph spacing and indent, ligatures, widows and orphans |
| `[typography.fonts]` | the font stacks (`serif`, `sans`, `mono`) that the roles `body_font`, `heading_font`, and `code_font` name |
| `[typography.headings]` | heading font, weight, color, and per-level size, alignment, style, case, and numbering |
| `[typography.code]` | code size and face |
| `[math]` | math scale and alignment, and `row_gap`, the space that `\\ \\` makes |
| `[equations]` | numbering of display equations, `by_section`, `reference_text`, `number_inset` |
| `[layout]`, `[layout.margins]` | paper, orientation, and margins |
| `[layout.spacing]`, `[layout.design]` | space around sections and equations, section rules, page numbers, running heads |
| `[layout.lists]`, `[layout.tables]`, `[layout.footnotes]`, `[layout.quotes]` | the parts they name |
| `[layout.figures]` | figure and caption widths, caption style, labels, and `reference_text` |
| `[styling]` | colors: text, headings, links and citations, code, captions |
| `[bibliography]` | `references_file`, the bibliography (see [projects.md](projects.md)) |
| `[editor]` | the editor alone: theme, zoom, colors of revealed source, syntax colors; the compiler ignores it |

Lengths may be written in pt, px, cm, mm, in, em, or rem, where a rem is 16px. Keys ending in `_text`
are text placed on the page ("Fig.", "Eq."). `[editor.dark]` overlays any table for the dark theme,
so `[editor.dark.styling]` recolors the page when `[editor] theme = "dark"`.

Paragraphs take no indent unless a profile sets `[typography] paragraph_indent`, and numbering of every
kind is off unless the profile switches it on.

## Journal presets

pinax ships two presets, `pinax:physical-review` (REVTeX 4.2 with the `aps`, `10pt`, and `twocolumn`
options) and `pinax:jhep` (`jheppub.sty` on LaTeX's article class), with values read from the class
files rather than recalled. A project tries one through a second profile, leaving its own untouched:

```toml
# .pinax/journal.toml
extends = ["book.toml", "pinax:physical-review"]
```

and builds with `pinax build <project> --as journal`, while the app can view any note through it.

The comparison that produced the presets sets the two journals beside the notebook's look:

| | Physical Review | JHEP | the notebook |
| --- | --- | --- | --- |
| Body | 10pt on 11.5pt | about 11pt, leading 1.1 | 11pt Times on 1.55 |
| Measure | two columns of 246pt | one, 0.72 of the paper | one of 16.6cm |
| Paragraphs | indent, no space between | indent, no space between | space between |
| Sections | small, bold, centered, uppercase, "I." | large, bold, flush left, "1" | large sans in navy |
| Captions | small roman, "FIG. 1." | small, **Figure 1.** | italic, unlabeled |
| Equations | (1), or (2.1) by section | (2.1) | unnumbered |

The notebook's look follows from what the earlier tools made available rather than from a decision
about how a physics document should be set: its line is about twice the comfortable measure, its
hierarchy comes from size and color rather than from case, weight, and number, its paragraphs are
separated twice, and its math is scaled up against Times because the math face did not match the text.
Its defaults reproduce it exactly, and the presets show the alternatives.

## What owning the typesetter makes possible

The earlier compiler printed through a browser and could not reach several things a journal page has.
pinax sets its own pages, so these become rules of its layout engine rather than limits, and they are
on its road:

- Line breaking that optimizes the whole paragraph, with hyphenation, stretch and shrink in every
  space, and margin protrusion.
- A math face that matches the text: Computer Modern with Computer Modern math at the text size, or a
  Times-like text with STIX Two Math, for the Physical Review look.
- Footnotes at the foot of the page, and floats placed at the top or bottom of a column.
- Display spacing that stretches to balance a page.
- A title block with authors and affiliations, an abstract, and two columns, which need small additions
  to `+document.toml` agreed with the writer.

The source keeps its own conventions while the profile decides their print: `\\ \\` stays in the
source and `math.row_gap` sets the space it makes.
