# Changelog

Pinax's versions, each with what it brought. Versions follow [Semantic Versioning](https://semver.org); before 1.0, a
minor version may change the source format, the profiles, or the command.

## 0.1.0 (2026-12-19)

The first public version.

- **The engine** reads a project as one document, numbers its sections, equations, figures, references, and citations,
  sets its math by TeX's rules from an OpenType math font, breaks its paragraphs by total fit with hyphenation, and
  writes it to PDF.
- **The app**, on macOS and the iPad, edits a note in place with the engine drawing it, shows its pages as they print,
  checks its spelling against an English dictionary and a lexicon of mathematics and physics, and keeps its history.
- **Profiles** for Pinax's own article and book, and a library of journals' and publishers' styles.
- **History and sync** over a folder, an S3 bucket, or WebDAV.
- **The `pinax` command** and the **Python package** over the same engine.
