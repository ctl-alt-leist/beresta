"""Extract the structure of the earlier compiler's PDF of the sample.

The reference is what pinax's build of the sample is held to: the headings
in order, the equation numbers in order, and each figure's number and
printed width. It is read from a PDF the earlier compiler made, with
poppler's pdftotext and pdftohtml, and written as reference.json beside
this script. See README.md for how the PDF is made.

    python tests/fidelity/extract_reference.py reference.pdf docs/+sample
"""

import json
import re
import subprocess
import sys
from pathlib import Path

# pdftohtml's XML measures in pixels at 1.5 per point.
PIXELS_PER_POINT = 1.5


def plain(text: str) -> str:
    """Text with its whitespace collapsed and its quotes and dashes plain."""
    text = re.sub(r"\s+", " ", text)
    for curly, straight in [("’", "'"), ("‘", "'"), ("“", '"'), ("”", '"'), ("–", "-"), ("—", "-")]:
        text = text.replace(curly, straight)

    return text


def source_headings(sample: Path) -> list[str]:
    """Every heading the sample's notes write, in reading order."""
    headings = []
    for note in sorted(sample.rglob("*.md"), key=reading_order):
        for line in note.read_text().splitlines():
            match = re.match(r"^#{1,6} (.+)$", line)
            if match:
                headings.append(plain(match.group(1).strip()))

    return headings


def reading_order(path: Path) -> tuple[int, str]:
    """Numbered notes first, then lettered appendices, as the file tree orders them."""
    prefix = path.name.split(".")[0]
    rank = 0 if prefix.isdigit() else 1
    key = (rank, f"{int(prefix):04d}" if prefix.isdigit() else prefix)

    return key


def in_order(headings: list[str], text: str) -> list[str]:
    """The headings found in `text`, each after the one before it."""
    found = []
    position = 0
    for heading in headings:
        at = text.find(heading, position)
        if at >= 0:
            found.append(heading)
            position = at + len(heading)

    return found


def main() -> None:
    pdf = Path(sys.argv[1])
    sample = Path(sys.argv[2])
    text = subprocess.run(
        ["pdftotext", "-layout", str(pdf), "-"], capture_output=True, text=True, check=True
    ).stdout
    images = subprocess.run(
        ["pdftohtml", "-xml", "-stdout", "-q", "-nodrm", str(pdf)],
        capture_output=True,
        text=True,
        check=False,
    ).stdout

    equations = re.findall(r"(\([0-9a-z]+\.[0-9]+\))\s*$", text, flags=re.MULTILINE)
    figure_numbers = [int(number) for number in re.findall(r"Figure (\d+)\.", text)]
    widths = [
        round(int(width) / PIXELS_PER_POINT, 1)
        for width in re.findall(r'<image [^>]*width="(\d+)"', images)
    ]
    reference = {
        "headings": in_order(source_headings(sample), plain(text)),
        "equations": equations,
        "figures": [
            {"number": number, "width": width}
            for number, width in zip(figure_numbers, widths, strict=True)
        ],
    }

    output = Path(__file__).with_name("reference.json")
    output.write_text(json.dumps(reference, indent=2, ensure_ascii=False) + "\n")
    print(
        f"{len(reference['headings'])} headings, {len(equations)} equations, "
        f"{len(figure_numbers)} figures"
    )


if __name__ == "__main__":
    main()
