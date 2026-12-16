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

## Math fonts

Math is set from an OpenType math font, one carrying a MATH table, named by the `math` stack of
`[typography.fonts]`. The default stack is TeX Gyre Termes Math, then STIX Two Math, XITS Math,
NewComputerModern Math, and Latin Modern Math, so the first installed is used. Each pairs with a text
face, and a profile sets both:

| Math font (family name) | Text face to pair it with | Look |
| --- | --- | --- |
| `TeX Gyre Termes Math` | `TeX Gyre Termes`, or `Times New Roman` | Times; slim display integrals; the default |
| `STIX Two Math` | `Times New Roman` | Times, heavier; wide integrals, so `integral_font = "integrals"` takes STIX Integrals D |
| `XITS Math` | `XITS` | the earlier STIX design, lighter than STIX Two |
| `Libertinus Math` | `Libertinus Serif` | Linux Libertine: warm, a book face |
| `TeX Gyre Pagella Math` | `TeX Gyre Pagella` | Palatino: open and classical |
| `Garamond-Math` | `EB Garamond` | old-style Garamond; the thinnest coverage of symbols |
| `NewComputerModern Math` | `NewComputerModern` | Computer Modern, the look of LaTeX |

STIX Two Math and STIX Integrals D come with macOS. The others are free (the GUST Font License or the
SIL Open Font License) and are installed from CTAN, `mirrors.ctan.org/fonts/`: `tex-gyre-math/opentype/`
holds the two TeX Gyre math fonts, `tex-gyre/opentype/` their text faces, `xits/` XITS,
`libertinus-fonts/otf/` Libertinus, `garamond-math/` and `ebgaramond/opentype/` the Garamonds, and
`newcomputermodern/otf/` New Computer Modern. A profile chooses a pairing:

```toml
[typography.fonts]
serif = ["Libertinus Serif"]
math = ["Libertinus Math"]
```

Bold math (`\mathbf`, `\boldsymbol`) is drawn from the math font's own bold alphabets, so no bold
math font is needed.

## What owning the typesetter makes possible

The earlier compiler printed through a browser and could not reach several things a journal page has.
pinax sets its own pages, so these become rules of its layout engine rather than limits, and they are
on its road:

- Line breaking that optimizes the whole paragraph, with hyphenation, stretch and shrink in every
  space, and margin protrusion.
- A math face that matches the text: Computer Modern with Computer Modern math at the text size, or a
  Times-like text with STIX Two Math, for the Physical Review look.
- Footnotes at the foot of the page, which pinax now sets, and floats placed by the section rule in
  [document-model.md](document-model.md).
- Display spacing that stretches to balance a page.
- A title block with authors and affiliations, an abstract, and two columns, which need small additions
  to `+document.toml` agreed with the writer.

The source keeps its own conventions while the profile decides their print: `\\ \\` stays in the
source and `math.row_gap` sets the space it makes.
