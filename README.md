# pinax

pinax organizes, edits, compiles, versions, and syncs a writer's notes: Markdown with TeX math, in an
ordinary folder, set by one engine that draws both the live editor and the printed PDF, so the two
cannot disagree. It runs on macOS and Linux, and on the iPad after.

- **Projects are folders.** A directory holding `.pinax/` is a project; its outline (Parts, chapters,
  appendices, front matter) comes from the names in its file tree, and `+document.toml` says what the
  document is. Any program can edit the files, and pinax sees the change at once.
- **The source format** is Markdown with math, figures, numbered equations, references, and citations.
  See [docs/4. Source Format.md](docs/4.%20Source%20Format.md).
- **Profiles** set every visual value in TOML, from the notebook's look to a journal's, and are named
  and shared: a project's own, the writer's, or pinax's.
- **History and sync** are built in, over a synced folder, an S3 bucket, or WebDAV, with no server
  required.

pinax is being built; [docs/1. Plan.md](docs/1.%20Plan.md) has the order of work and where it stands, and
[docs/](docs/README.md) the rest of the design.

## Building

pinax needs Rust (stable) and [uv](https://docs.astral.sh/uv/).

```bash
make build     # the pinax command, in release
make test      # Rust tests and the Python package's tests
make lint      # rustfmt, clippy (pedantic), and ruff
make install   # install the pinax command with cargo
make install-app  # build, and install (or update) /Applications/pinax.app
uv sync        # build the Python package into .venv, for `import pinax`
```

Run `make install-app` again after any change to update the app. It replaces the installed bundle's
contents in place, so a Dock item pointing at it keeps working; if the app is open, it quits (saving
first) and reopens on the new build. `tools/install-app.sh --no-build` installs the last build without
rebuilding. On Linux the same command installs the program to `~/.local/bin` with a desktop entry.

The app reopens the last vault and the note last open in it. From the workspace, `pinax-app <folder>`
opens a folder as the vault and `pinax-app <note>` a note in its vault; `PINAX_STATE_DIR` keeps what
the app remembers somewhere else, for a second copy beside the installed one.

## Keys

| Key | Action |
| --- | --- |
| ⌘O / ⌘P | Open note |
| ⌘⇧O | Open another vault |
| ⌘S | Save now (notes also save as you pause) |
| ⌘\ | Show or hide the sidebar (or ☰ in the title bar) |
| ⌘F | Find in the note; Enter or ⌘G for the next match, ⇧Enter or ⌘⇧G for the one before, Escape to close |
| ⌘⇧F | Search every note in the vault, in the sidebar; the arrows and Enter open a hit |
| ⌘⇧P | Show the note's pages as they print, or the note again (or *view* in the status bar) |
| ⌘= / ⌘- / ⌘0 | Zoom in, out, back to the note's own size |
| ⌘B / ⌘I / ⌘⇧X / ⌘⇧C | Bold, italic, strikethrough, code; again inside one removes it |
| ⌘E / ⌘⇧E | Inline math / display equation |
| ⌘K | Link |
| ⌘L / ⌘⇧L | Bulleted / numbered list |
| ⌘1 … ⌘6 / ⌘0 | Heading level / plain paragraph |
| ⌘⇧. | Quote |

---

Built with the help of Claude.
