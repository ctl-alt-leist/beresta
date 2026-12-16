# pinax

pinax organizes, edits, compiles, versions, and syncs a writer's notes: Markdown with TeX math, in an
ordinary folder, set by one engine that draws both the live editor and the printed PDF, so the two
cannot disagree. It runs on macOS and Linux, and on the iPad after.

- **Projects are folders.** A directory holding `.pinax/` is a project; its outline (Parts, chapters,
  appendices, front matter) comes from the names in its file tree, and `+document.toml` says what the
  document is. Any program can edit the files, and pinax sees the change at once.
- **The source format** is Markdown with math, figures, numbered equations, references, and citations.
  See [docs/4. Source Format.md](docs/4.%20Source%20Format.md).
- **Profiles** set every visual value in TOML, from the notebook's look to journal presets.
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
uv sync        # build the Python package into .venv, for `import pinax`
```

---

Built with the help of Claude.
