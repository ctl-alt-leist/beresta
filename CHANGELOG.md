# Changelog

Beresta's versions, each with what it brought. Versions follow [Semantic Versioning](https://semver.org); before 1.0, a
minor version may change the source format, the profiles, or the command.

## Unreleased

- **Pinax is now Beresta**: the app, the `beresta` command, the Python package `import beresta`, the project folder
  `.beresta/`, the built-in profiles `beresta:article` and `beresta:book`, and the variables `BERESTA_CONFIG_DIR` and
  `BERESTA_STATE_DIR`. A project made before moves by renaming its `.pinax/` folder `.beresta/`.
- **Any folder opens calmly**, a project or not: the tree is read breadth first up to ten thousand files, a folder past
  that when it is opened, and a link only when opened.
- **The iPad** has the Mac's menus in its menu bar, a hardware keyboard's keys, any folder Files reaches as the vault,
  and pinch to zoom.

## 0.1.0 (2026-12-19)

The first public version, as Pinax.

- **The engine** reads a project as one document, numbers its sections, equations, figures, references, and citations,
  sets its math by TeX's rules from an OpenType math font, breaks its paragraphs by total fit with hyphenation, and
  writes it to PDF.
- **The app**, on macOS and the iPad, edits a note in place with the engine drawing it, shows its pages as they print,
  checks its spelling against an English dictionary and a lexicon of mathematics and physics, and keeps its history.
- **Profiles** for Beresta's own article and book, and a library of journals' and publishers' styles.
- **History and sync** over a folder, an S3 bucket, or WebDAV.
- **The `beresta` command** and the **Python package** over the same engine.
