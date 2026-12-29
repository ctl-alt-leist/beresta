# /// script
# requires-python = ">=3.12"
# dependencies = ["fonttools", "pypdf"]
# ///
"""Set beresta's specimen book of math fonts, `docs/+figures/math-fonts.pdf`.

Each font of `fonts.toml` is fetched from CTAN, its package cached under
`target/fonts/`, and set by beresta itself: a scratch project carries the math
font and its text face in its own `.beresta/fonts/`, so the page shows exactly
those fonts whatever this machine has installed, and `sample.md` is built
through beresta's default profile with the project's fonts laid over it. The
pages are joined into one book, a bookmark to each font, and a table of them
is printed for `docs/2. Developer Guide/6. Presentation.md`.

Run from the repository root, with the network the first time:

    cargo build --release -p beresta-cli
    uv run tools/fonts/specimens.py [path/to/beresta]
"""

import subprocess
import sys
import tempfile
import tomllib
import zipfile
from pathlib import Path
from urllib.request import urlopen

from fontTools.ttLib import TTFont
from pypdf import PdfWriter

ROOT = Path(__file__).resolve().parents[2]
HERE = ROOT / "tools" / "fonts"
CACHE = ROOT / "target" / "fonts"
BOOK = ROOT / "docs" / "+figures" / "math-fonts.pdf"
CTAN = "https://mirrors.ctan.org/fonts"

LICENSES = [
    ("Open Font License", "SIL Open Font License"),
    ("OFL", "SIL Open Font License"),
    ("GUST", "GUST Font License"),
    ("LaTeX Project Public License", "LaTeX Project Public License"),
    ("LPPL", "LaTeX Project Public License"),
    ("GNU General Public License", "GPL with the font exception"),
]


# =============================================================================
# Fonts
# =============================================================================


def package_zip(package: str) -> Path:
    """The CTAN package's archive, fetched once into the cache."""
    path = CACHE / f"{package}.zip"
    if not path.exists():
        CACHE.mkdir(parents=True, exist_ok=True)
        with urlopen(f"{CTAN}/{package}.zip") as response:
            path.write_bytes(response.read())

    return path


def extract(package: str, member: str, folder: Path) -> Path:
    """The file `member` of `package`, written into `folder`."""
    with zipfile.ZipFile(package_zip(package)) as archive:
        data = archive.read(f"{package}/{member}")
    path = folder / Path(member).name
    path.write_bytes(data)

    return path


def family(path: Path) -> str:
    """The family the font names itself by, as beresta matches it."""
    names = TTFont(path)["name"]
    found = names.getDebugName(16) or names.getDebugName(1) or path.stem

    return found


def license_of(path: Path) -> str:
    """The font's license, as its own name table states it."""
    names = TTFont(path)["name"]
    text = " ".join(filter(None, [names.getDebugName(13), names.getDebugName(0)]))
    named = [label for marker, label in LICENSES if marker in text]
    found = named[0] if named else "see the package"

    return found


# =============================================================================
# Pages
# =============================================================================


def document(title: str, math: str, text: str | None) -> str:
    """The `+document.toml` of a specimen: beresta's default profile, its
    fonts replaced by the specimen's."""
    serif = f'serif = ["{text}"]\n' if text else ""
    result = (
        f'[document]\ntitle = "{title}"\nprofile = "beresta:book"\n\n'
        f'[style.typography.fonts]\n{serif}math = ["{math}"]\n'
    )

    return result


def page(entry: dict, scratch: Path, beresta: Path) -> tuple[Path, dict]:
    """The specimen page of `entry`, built by beresta, and what the table
    says of it."""
    project = scratch / entry["package"] / entry["name"].replace(",", "")
    fonts = project / ".beresta" / "fonts"
    fonts.mkdir(parents=True)
    (project / ".beresta" / "profiles").mkdir()

    math_path = extract(entry["package"], entry["math"], fonts)
    text_paths = [extract(*source.split(":", 1), fonts) for source in entry["text"]]
    math = family(math_path)
    text = family(text_paths[0]) if text_paths else None
    shown_text = text or "Times New Roman"
    license_name = entry.get("license") or license_of(math_path)

    (project / "+document.toml").write_text(document(entry["name"], math, text))
    sample = (HERE / "sample.md").read_text()
    heading = (
        f"# {entry['name']}\n\n"
        f"*{entry['note'][0].upper()}{entry['note'][1:]}. "
        f"Math in {math}, text in {shown_text}; {license_name}, "
        f"from CTAN's fonts/{entry['package']}.*\n\n"
    )
    note = project / "1. Specimen.md"
    note.write_text(heading + sample)
    subprocess.run([beresta, "build", note], check=True, capture_output=True)
    row = {
        "name": entry["name"],
        "math": math,
        "text": shown_text,
        "license": license_name,
        "package": entry["package"],
    }

    return note.with_suffix(".pdf"), row


def table(rows: list[dict]) -> str:
    """The fonts as a table for the documentation, by page."""
    lines = [
        "| Page | Math font (family name) | Set with | License | CTAN |",
        "| --- | --- | --- | --- | --- |",
    ]
    lines += [
        f"| {number} | `{row['math']}` | {row['text']} | {row['license']} | "
        f"`fonts/{row['package']}` |"
        for number, row in enumerate(rows, start=1)
    ]
    result = "\n".join(lines)

    return result


# =============================================================================
# Main
# =============================================================================


def main() -> None:
    beresta = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/beresta"
    entries = tomllib.loads((HERE / "fonts.toml").read_text())["font"]
    writer = PdfWriter()
    rows = []
    with tempfile.TemporaryDirectory() as scratch:
        for entry in entries:
            pdf, row = page(entry, Path(scratch), beresta)
            writer.append(pdf, outline_item=entry["name"])
            rows.append(row)
            print(f"set {entry['name']}", file=sys.stderr)
        BOOK.parent.mkdir(parents=True, exist_ok=True)
        writer.write(BOOK)

    print(table(rows))


if __name__ == "__main__":
    main()
