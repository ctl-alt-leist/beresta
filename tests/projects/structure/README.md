# Structure

A fixture project for pinax's tests: it exercises the whole structural vocabulary
of the file tree, and it is not part of any real notebook. `README.md` is never
content, so nothing here appears in the document.

```
.pinax/profiles/book.toml   the default profile
.pinax/profiles/article.toml  a second profile, extending book.toml
+document.toml              the document's title, authors, and type
+references.toml            the bibliography, in the reading library's format
+figures/                   images
+papers/  +slides/          auxiliary documents, never swept into the main one
i. Preface.md               front matter
I. Foundations/             a Part
  1. Introduction/          a chapter
  2. Quantum Field Theory/  a chapter
II. Frontiers/              a Part
  3. Black Holes/           a chapter
    3. Toy Models/          a sub-chapter
A. Mathematical Reference/  an appendix
```
