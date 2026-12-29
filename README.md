# Beresta

Beresta is a writing system for science: it organizes, edits, typesets, versions, and syncs a folder of notes written in
Markdown with TeX math. One engine draws both the live editor and the printed PDF, so the page you write on is the page
that prints.

![Beresta showing a paper set in the Physical Review style](docs/+figures/app.png)

*Beresta* is Russian for birch bark, on which the people of medieval Novgorod scratched their letters, notes, and
lessons with a stylus, some thousand of which survive. The one behind Beresta's empty desk, drawn in `art/`, reads in
Old East Slavic, in early Cyrillic letters:

> МЫШЛЮ ТѢМЬ ЖЕ ПИШУ
>
> *I think; by that indeed I write.*

## What it is

- **The app** (macOS and iPad) edits a note in place. Every equation, figure, table, citation, and cross-reference is
  drawn where it stands, set as it will print, and the source of whatever the cursor touches opens for editing. A
  sidebar holds the project's files; the pages view shows the document as it prints.
- **The engine** is one Rust library that reads a project, numbers it as one document (sections, equations, figures,
  references, citations), lays it out with TeX's rules for math and paragraphs, and draws it to the screen or to PDF.
- **The `beresta` command** builds, checks, formats, and syncs projects from the terminal, and the **Python package**,
  `import beresta`, is begun, to open the engine to figure scripts; today it gives only the version.

## How it works

- **A project is a folder.** A directory holding `.beresta/` is a project. Its outline (parts, chapters, appendices,
  front matter) comes from the names in its file tree, and `+document.toml` says what the document is. Any program can
  edit the files, and Beresta sees the change at once. See [Projects](docs/2.%20Developer%20Guide/3.%20Projects.md).
- **The source is Markdown** with math, figures, numbered equations, references, and citations, and nothing else
  added without need. See [Source Format](docs/2.%20Developer%20Guide/4.%20Source%20Format.md).
- **Profiles set the look.** Every visual value is a TOML key, and a profile sets them for a kind of document: Beresta's
  own article and book, and a library of journals' (Physical Review, JHEP, SciPost, Quantum, and others), each read from
  its LaTeX class. See [Presentation](docs/2.%20Developer%20Guide/6.%20Presentation.md).
- **History and sync are built in.** Each project keeps its own history on every device and syncs through a folder a
  cloud drive mirrors, with no server to run. The projects stay wherever the writer keeps them, out of iCloud; only their
  histories pass through iCloud Drive › Beresta, to the Mac and the iPad alike. See
  [History and Sync](docs/2.%20Developer%20Guide/8.%20History%20and%20Sync.md).
- **A library to read and cite from.** The papers and books a writer reads are kept in one library folder, searched by
  words and tags and gathered into groups, opened to read, and cited into a note, its entry copied into the project. It
  syncs as a project does. See [The Library](docs/2.%20Developer%20Guide/12.%20The%20Library.md).

A sample article written and set in Beresta, *Hilbert Space as a Phase Space*, is in `docs/+samples/`: its
[source](docs/+samples/Hilbert%20Space%20as%20a%20Phase%20Space/Hilbert%20Space%20as%20a%20Phase%20Space.md) and the
[PDF](docs/+samples/Hilbert%20Space%20as%20a%20Phase%20Space.pdf) Beresta made of it.

## Where it is going

Beresta is meant to be the one place a scientist writes: notes that grow into papers and books, set to the standard of
TeX without leaving the page, kept in plain files that outlast any program, and in step across every device they work
on. It is young and changing quickly; [the plan](docs/2.%20Developer%20Guide/1.%20Plan.md) has the order of work and where it stands.

## Installing

Beresta is built from a clone of this repository. Find your system below; each part is complete on its own. Running the
install again from a newer clone updates Beresta in place.

### macOS and Linux

**1. Prerequisites.** [git](https://git-scm.com) and [Rust](https://rustup.rs) (stable, installed with rustup), then
your system's build tools:

```bash
xcode-select --install                                                                                    # macOS
sudo apt install build-essential pkg-config libgtk-3-dev libxkbcommon-dev libwayland-dev libxcb1-dev      # Debian, Ubuntu
sudo dnf install gcc make pkgconf-pkg-config gtk3-devel libxkbcommon-devel wayland-devel libxcb-devel     # Fedora
```

**2. Install**, in a terminal:

```bash
git clone https://github.com/ctl-alt-leist/beresta.git
cd beresta
make install-app   # the app: /Applications/Beresta.app on a Mac, ~/.local/bin on Linux
make install       # the beresta command on your path, through cargo
```

**On macOS**, an app built on its own Mac is not stopped by Gatekeeper. The first time it opens a folder in iCloud
Drive, Documents, or Desktop, macOS asks to let Beresta reach it: allow it. Without an Apple developer identity the
build is signed ad hoc, and macOS asks again after each new install. Background sync, when it is turned on, adds a login
item, which macOS announces once; it is listed in System Settings ▸ General ▸ Login Items. Xcode itself is needed only
for the iPad app, as [Development](docs/2.%20Developer%20Guide/10.%20Development.md) describes and
[Using the iPad](docs/2.%20Developer%20Guide/11.%20Using%20the%20iPad.md) shows.

**On Linux**, Beresta appears among your applications. It draws through Vulkan, which most desktops have
(`mesa-vulkan-drivers` on Debian and Ubuntu); where the window will not draw, `WGPU_BACKEND=gl beresta-app` draws
through OpenGL. Background sync runs as a systemd service of your own, with no administrator.

### Windows

**1. Prerequisites.** [git](https://git-scm.com) and [Rust](https://rustup.rs) (stable, installed with rustup). Rust on
Windows needs the [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with
**Desktop development with C++**, which rustup offers to install.

**2. Install**, in PowerShell:

```powershell
git clone https://github.com/ctl-alt-leist/beresta.git
cd beresta
powershell -ExecutionPolicy Bypass -File tools\install-app.ps1
```

The script builds Beresta and installs it for you alone, with no administrator: the app and the `beresta` command in
`%LOCALAPPDATA%\Programs\Beresta`, Beresta in the Start menu, and the command on your PATH in a new terminal.
PowerShell refuses scripts by default, and `-ExecutionPolicy Bypass` lets this one run, this once, without changing the
setting. Microsoft Defender may slow the first build while it scans it. Background sync runs as a scheduled task of
your own, with no administrator.

**To uninstall**, add `-Uninstall` to the same line; your notes and settings are kept.

### The Python package

[uv](https://docs.astral.sh/uv/) is needed only for the Python package: `uv sync`, from the clone, builds it into
`.venv` for `import beresta`.

## Using it

```bash
beresta build <project>        # the PDF, written beside what was built
beresta check <project>        # problems in the notes, references, and profiles
beresta format <project>       # tables aligned and lines wrapped
beresta sync --start           # sync the projects here
beresta sync --background on   # and keep them in step from login on
beresta-app <folder>           # open a folder in the app, where beresta-app is on the path
```

The [User Guide](docs/1.%20User%20Guide/1.%20Getting%20Started.md), the first half of `docs/`, is for writers: a first project, the
source format, the app, profiles, history and sync, the library, the iPad, and the terminal.

<details>
<summary>Keys in the app</summary>

| Key                   | Action                                                       |
| --------------------- | ------------------------------------------------------------ |
| ⌘O / ⌘P               | Open note                                                    |
| ⌘⇧O                   | Open another vault                                           |
| ⌘W                    | Close the note, leaving the desk empty                       |
| ⌘S                    | Save now (notes also save as you pause)                      |
| ⌘\                    | Show or hide the sidebar                                     |
| ⌘F / ⌘⇧F              | Find in the note / search every note                         |
| ⌘⇧E / ⌘⇧P / ⌘⇧R       | The editor, the pages as they print, the reader              |
| ⌘= / ⌘- / ⌘0          | Zoom in, out, back to actual size                            |
| ⌘B / ⌘I / ⌘⇧X / ⌘⇧C   | Bold, italic, strikethrough, code                            |
| ⌘M / ⌘⇧M              | Inline math / display equation                               |
| ⌘K                    | Link                                                         |
| ⌘1 … ⌘6               | Heading level                                                |
| ⌘⇧.                   | Quote                                                        |
| ⌘E                    | Export                                                       |
| ⌘⇧L                   | The library                                                  |

</details>

## Developing

```bash
make build    # the beresta command and the app, in release
make test     # the Rust tests and the Python package's
make lint     # rustfmt, clippy (pedantic), and ruff
make format   # rustfmt and ruff
make tidy     # the repository's files and the branch's commits, as CI checks them
```

On Windows, `powershell -ExecutionPolicy Bypass -File tools\make.ps1 <target>` runs the same targets.

The design is in the [Developer Guide](docs/2.%20Developer%20Guide/1.%20Plan.md), the second half of `docs/`, read in order from the plan; the docs are themselves a Beresta project and
build into one book. How a change travels from a branch through a pull request to `main` is in
[Development](docs/2.%20Developer%20Guide/10.%20Development.md), and the rules the code follows are in
[Code Standards](docs/2.%20Developer%20Guide/9.%20Code%20Standards.md); [CONTRIBUTING.md](CONTRIBUTING.md) gathers them in brief. Changes are
recorded in [CHANGELOG.md](CHANGELOG.md).

## License

Beresta is licensed under either the [MIT License](LICENSE-MIT) or the [Apache License 2.0](LICENSE-APACHE), at your
option. The fonts, dictionary, and word lists it carries keep their own licenses, beside them in `assets/`.

---

Built with the help of Claude.
