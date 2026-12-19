"""The app's icon: a partial-derivative sign written on graph paper, the pen
still on the page, drawn as one square picture.

The square is the icon on both devices, each system rounding its corners: the
iPad's asset catalog holds it, and so does the Mac's `AppIcon.icon`, the form
macOS 26 takes an app's icon in, which the installer compiles with `actool`
(macOS sets an icon of the older kind on a light plate of its own). The
window's icon, and Linux's, is the square within the rounded outline, with its
shadow, as `icon.png`. Run with `uv run python tools/icon.py`; it writes the
picture's source, `src/programs/app/icon/icon.svg`, and from it the rest.
Rendering goes through Quick Look, which draws SVG as Safari does, and
ImageMagick.
"""

import json
from math import sin
from pathlib import Path
from shutil import copy
from subprocess import run
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parent.parent
ICON = ROOT / "src/programs/app/icon"
CATALOG = ROOT / "platforms/apple/pinax/Assets.xcassets"

SIZE = 1024

# The desk, the paper, the ink, and the pen.
WALNUT = ("#6b4429", "#4a2c19", "#33200f")
PAPER = ("#fbf7ec", "#efe7d2")
GRID = "#8fa9d1"
MARGIN = "#d77a76"
INK = "#1c2c5e"
BARREL = ("#3a4c7e", "#1d2a4f", "#0e1630")
GOLD = ("#f6dc8e", "#c9973a", "#7d5718")

# Where the nib touches the page, and the angle the pen rises at toward the
# upper right, in degrees above the horizontal.
TIP = (559, 492)
RISE = 38


# ============================================================================
# The picture
# ============================================================================


def grain() -> str:
    """Faint lines along the desk's wood, wavering a little."""
    lines = []
    for n in range(46):
        y = -40 + 24 * n + 9 * sin(1.7 * n)
        amplitude = 6 + 5 * sin(0.9 * n)
        points = " ".join(
            f"{x},{y + amplitude * sin(x / (140 + 13 * (n % 5)) + n):.1f}"
            for x in range(-40, SIZE + 80, 40)
        )
        opacity = 0.05 + 0.05 * (n % 3)
        shade = "#000" if n % 2 else "#d9a878"
        lines.append(
            f'<polyline points="{points}" fill="none" stroke="{shade}" '
            f'stroke-width="{2 + n % 4}" stroke-opacity="{opacity:.2f}"/>'
        )
    return "\n    ".join(lines)


def paper() -> str:
    """The sheet of graph paper: its shadow, the sheet, its grid, and the
    margin rule, turned a little on the desk."""
    left, top, width, height = 150, 250, 700, 560
    step = 28
    verticals = "".join(
        f'<line x1="{left + x}" y1="{top}" x2="{left + x}" y2="{top + height}"/>'
        for x in range(step, width, step)
    )
    horizontals = "".join(
        f'<line x1="{left}" y1="{top + y}" x2="{left + width}" y2="{top + y}"/>'
        for y in range(step, height, step)
    )
    margin = left + 3 * step + 10
    sheet = f'x="{left}" y="{top}" width="{width}" height="{height}" rx="4"'

    return f"""<g transform="rotate(-9 512 530)">
    <rect {sheet} fill="#000" opacity="0.45" filter="url(#paper-shadow)" transform="translate(10 18)"/>
    <rect {sheet} fill="url(#paper)"/>
    <g stroke="{GRID}" stroke-width="2" stroke-opacity="0.55">{verticals}{horizontals}</g>
    <line x1="{margin}" y1="{top}" x2="{margin}" y2="{top + height}" stroke="{MARGIN}" stroke-width="3"/>
    <line x1="{margin + 7}" y1="{top}" x2="{margin + 7}" y2="{top + height}" stroke="{MARGIN}" stroke-width="2" stroke-opacity="0.7"/>
  </g>"""


def letter() -> str:
    """The partial-derivative sign, in ink, its stroke ending where the nib
    rests."""
    return (
        f'<text x="355" y="680" fill="{INK}" '
        f'font-family="Baskerville, Times New Roman, serif" font-style="italic" '
        f'font-size="480" transform="rotate(-9 512 530)">∂</text>'
    )


def pen(shadow: bool) -> str:
    """The fountain pen, drawn along its own axis from the nib's point
    outward, then laid with its point at the tip and its barrel rising to
    the upper right. As a shadow, it is the same outline in black, set down
    and to the left of the pen and blurred."""
    nib = "M 0 0 C 30 -6, 80 -20, 128 -24 L 128 24 C 80 20, 30 6, 0 0 Z"
    section = "M 124 -26 L 214 -30 L 214 30 L 124 26 Z"
    ring = "M 210 -33 L 236 -33 L 236 33 L 210 33 Z"
    barrel = "M 232 -36 L 1000 -40 L 1000 40 L 232 36 Z"
    place = f"translate({TIP[0]} {TIP[1]}) rotate({-RISE})"
    outline = "".join(f'<path d="{d}"/>' for d in (nib, section, ring, barrel))
    drawn = f"""<g transform="{place}">
    <path d="{barrel}" fill="url(#barrel)"/>
    <path d="{barrel}" fill="url(#barrel-light)"/>
    <path d="{section}" fill="url(#section)"/>
    <path d="{ring}" fill="url(#gold)"/>
    <path d="{nib}" fill="url(#gold)"/>
    <path d="M 4 0 L 76 0" stroke="#4a3210" stroke-width="2.5"/>
    <circle cx="80" cy="0" r="5.5" fill="#4a3210"/>
    <path d="M 96 -12 C 104 -4, 104 4, 96 12" fill="none" stroke="#7d5718" stroke-width="2" stroke-opacity="0.8"/>
    <path d="M 290 -36 L 290 36" stroke="#000" stroke-opacity="0.25" stroke-width="2"/>
  </g>"""
    cast = f"""<g transform="translate(-26 30) {place}" fill="#000" opacity="0.4"
     filter="url(#pen-shadow)">{outline}</g>"""

    return cast if shadow else drawn


def defs() -> str:
    """The gradients and the blurs the picture is drawn with."""
    return f"""<defs>
    <radialGradient id="desk" cx="0.42" cy="0.36" r="0.85">
      <stop offset="0" stop-color="{WALNUT[0]}"/>
      <stop offset="0.6" stop-color="{WALNUT[1]}"/>
      <stop offset="1" stop-color="{WALNUT[2]}"/>
    </radialGradient>
    <linearGradient id="paper" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="{PAPER[0]}"/>
      <stop offset="1" stop-color="{PAPER[1]}"/>
    </linearGradient>
    <linearGradient id="barrel" x1="0" y1="-40" x2="0" y2="40" gradientUnits="userSpaceOnUse">
      <stop offset="0" stop-color="{BARREL[2]}"/>
      <stop offset="0.28" stop-color="{BARREL[0]}"/>
      <stop offset="0.62" stop-color="{BARREL[1]}"/>
      <stop offset="1" stop-color="{BARREL[2]}"/>
    </linearGradient>
    <linearGradient id="barrel-light" x1="0" y1="-40" x2="0" y2="40" gradientUnits="userSpaceOnUse">
      <stop offset="0.16" stop-color="#fff" stop-opacity="0"/>
      <stop offset="0.24" stop-color="#fff" stop-opacity="0.38"/>
      <stop offset="0.34" stop-color="#fff" stop-opacity="0"/>
    </linearGradient>
    <linearGradient id="section" x1="0" y1="-30" x2="0" y2="30" gradientUnits="userSpaceOnUse">
      <stop offset="0" stop-color="#05070d"/>
      <stop offset="0.3" stop-color="#3b4152"/>
      <stop offset="1" stop-color="#05070d"/>
    </linearGradient>
    <linearGradient id="gold" x1="0" y1="-34" x2="0" y2="34" gradientUnits="userSpaceOnUse">
      <stop offset="0" stop-color="{GOLD[2]}"/>
      <stop offset="0.3" stop-color="{GOLD[0]}"/>
      <stop offset="0.65" stop-color="{GOLD[1]}"/>
      <stop offset="1" stop-color="{GOLD[2]}"/>
    </linearGradient>
    <filter id="paper-shadow" x="-0.2" y="-0.2" width="1.4" height="1.4">
      <feGaussianBlur stdDeviation="16"/>
    </filter>
    <filter id="pen-shadow" x="-0.3" y="-0.3" width="1.6" height="1.6">
      <feGaussianBlur stdDeviation="12"/>
    </filter>
  </defs>"""


def picture() -> str:
    """The whole square, as SVG."""
    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="{SIZE}" height="{SIZE}" viewBox="0 0 {SIZE} {SIZE}">
  {defs()}
  <rect width="{SIZE}" height="{SIZE}" fill="url(#desk)"/>
  <g>
    {grain()}
  </g>
  {paper()}
  {letter()}
  {pen(shadow=True)}
  {pen(shadow=False)}
</svg>
"""


# ============================================================================
# Rendering
# ============================================================================


def render(source: Path, out: Path) -> None:
    """Draws `source` as a PNG of the full size, through Quick Look."""
    with TemporaryDirectory() as scratch:
        run(
            ["qlmanage", "-t", "-s", str(SIZE), "-o", scratch, str(source)],
            check=True,
            capture_output=True,
        )
        drawn = Path(scratch) / f"{source.name}.png"
        run(
            ["magick", str(drawn), "-resize", f"{SIZE}x{SIZE}!", "-alpha", "off", str(out)],
            check=True,
        )


def mac_icon(square: Path, out: Path) -> None:
    """The square within the older Mac app outline: 824 of 1024 across, its
    corners rounded at 185, over a soft shadow, as macOS's own icons are."""
    inner = 824
    radius = 185
    offset = (SIZE - inner) // 2
    with TemporaryDirectory() as scratch:
        mask = Path(scratch) / "mask.png"
        shaped = Path(scratch) / "shaped.png"
        run(
            [
                "magick",
                "-size",
                f"{inner}x{inner}",
                "xc:none",
                "-fill",
                "white",
                "-draw",
                f"roundrectangle 0,0,{inner - 1},{inner - 1},{radius},{radius}",
                str(mask),
            ],
            check=True,
        )
        run(
            [
                "magick",
                str(square),
                "-resize",
                f"{inner}x{inner}",
                str(mask),
                "-compose",
                "CopyOpacity",
                "-composite",
                str(shaped),
            ],
            check=True,
        )
        run(
            [
                "magick",
                "-size",
                f"{SIZE}x{SIZE}",
                "xc:none",
                "(",
                str(shaped),
                "-background",
                "black",
                "-shadow",
                "45x14+0+12",
                ")",
                "-geometry",
                f"+{offset - 42}+{offset - 30}",
                "-composite",
                str(shaped),
                "-geometry",
                f"+{offset}+{offset}",
                "-composite",
                str(out),
            ],
            check=True,
        )


def mac_document(square: Path) -> None:
    """The Mac's icon as macOS 26 takes it: the square as one layer, without
    the glass, which macOS masks and shades itself."""
    document = ICON / "AppIcon.icon"
    (document / "Assets").mkdir(parents=True, exist_ok=True)
    copy(square, document / "Assets/square.png")
    contents = {
        "fill": "automatic",
        "groups": [
            {
                "layers": [{"glass": False, "image-name": "square.png", "name": "square"}],
                "shadow": {"kind": "neutral", "opacity": 0.5},
                "translucency": {"enabled": False, "value": 0.5},
            }
        ],
        "supported-platforms": {"squares": "shared"},
    }
    (document / "icon.json").write_text(json.dumps(contents, indent=2) + "\n")


def catalog(square: Path) -> None:
    """The iPad's asset catalog: one 1024 picture, which Xcode sizes."""
    icon_set = CATALOG / "AppIcon.appiconset"
    icon_set.mkdir(parents=True, exist_ok=True)
    copy(square, icon_set / "icon.png")
    contents = {
        "images": [
            {"filename": "icon.png", "idiom": "universal", "platform": "ios", "size": "1024x1024"}
        ],
        "info": {"author": "xcode", "version": 1},
    }
    (icon_set / "Contents.json").write_text(json.dumps(contents, indent=2) + "\n")
    (CATALOG / "Contents.json").write_text(
        json.dumps({"info": {"author": "xcode", "version": 1}}, indent=2) + "\n"
    )


def main() -> None:
    source = ICON / "icon.svg"
    source.write_text(picture())
    with TemporaryDirectory() as scratch:
        square = Path(scratch) / "square.png"
        render(source, square)
        catalog(square)
        mac_document(square)
        mac_icon(square, ICON / "icon.png")


if __name__ == "__main__":
    main()
