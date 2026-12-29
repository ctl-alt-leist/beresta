"""Marks the iPad guide's screenshots with numbered callouts, into docs/+figures.

The home screen is taken in the iPad simulator, which draws SwiftUI; the editor is not, as the simulator lacks a Metal
feature every iPad has, so it is the Mac app's own drawing of the same workspace at an iPad's size in points. The note
is the sample paper, from a copy of `docs/+samples/Hilbert Space as a Phase Space` given a `.beresta/` of its own, so
its profile is read, with `opening_view = "editor"` in the app's settings:

    beresta-app "<copy>/Hilbert Space as a Phase Space.md" --size 1194x810 --snapshot note.png
    beresta-app "…the same note…" --size 1194x810 --paged --snapshot pages.png

Run it with `uv run --with pillow python tools/ipad_guide.py <folder of home.png, note.png, pages.png>`. Each callout is
a place in the screen's points and its number, which the guide's text explains.
"""

import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

OUT = Path(__file__).resolve().parents[1] / "docs" / "+figures"

BLUE = (74, 122, 181)
WHITE = (255, 255, 255)
FONT = "/System/Library/Fonts/Helvetica.ttc"
BADGE = 15  # a callout's radius, in points
WIDTH = 1400  # each figure's width, in pixels

# Each screen: its file, its scale in pixels per point, and its callouts, as the number, where it points, and where
# the badge sits, in points. A badge sits in clear space beside what it marks; a line runs to it only over blank page.
SCREENS = {
    "home": (
        "home.png",
        2,
        [
            (1, (215, 159), (215, 159)),
            (2, (205, 266), (205, 266)),
            (3, (825, 266), (825, 266)),
            (4, (825, 1286), (825, 1286)),
        ],
    ),
    "note": (
        "note.png",
        2,
        [
            (1, (249, 58), (249, 58)),
            (2, (252, 128), (252, 128)),
            (3, (294, 58), (294, 58)),
            (4, (339, 58), (339, 58)),
            (5, (1134, 58), (1134, 58)),
            (6, (1174, 58), (1174, 58)),
            (7, (455, 148), (455, 148)),
            (8, (291, 782), (291, 760)),
            (9, (322, 782), (345, 750)),
            (10, (1100, 782), (1100, 760)),
        ],
    ),
    "pages": (
        "pages.png",
        2,
        [
            (8, (291, 782), (291, 760)),
        ],
    ),
}


def mark(source, scale, callouts):
    """The screenshot at `source` with its callouts drawn, `WIDTH` pixels wide."""
    image = Image.open(source).convert("RGB")
    draw = ImageDraw.Draw(image)
    radius = BADGE * scale
    font = ImageFont.truetype(FONT, int(1.15 * radius))
    for number, (x, y), (bx, by) in callouts:
        target = (x * scale, y * scale)
        badge = (bx * scale, by * scale)
        if target != badge:
            draw.line([badge, target], fill=BLUE, width=2 * scale)
            dot = 3 * scale
            draw.ellipse(
                [target[0] - dot, target[1] - dot, target[0] + dot, target[1] + dot], fill=BLUE
            )
        draw.ellipse(
            [badge[0] - radius, badge[1] - radius, badge[0] + radius, badge[1] + radius],
            fill=BLUE,
            outline=WHITE,
            width=scale,
        )
        draw.text(badge, str(number), fill=WHITE, font=font, anchor="mm")
    height = round(image.height * WIDTH / image.width)

    return image.resize((WIDTH, height), Image.Resampling.LANCZOS)


def main():
    folder = Path(sys.argv[1])
    for name, (source, scale, callouts) in SCREENS.items():
        marked = mark(folder / source, scale, callouts)
        marked.save(OUT / f"ipad-{name}.png", optimize=True)


if __name__ == "__main__":
    main()
