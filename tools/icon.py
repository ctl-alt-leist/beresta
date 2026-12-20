"""The app's icon: a partial-derivative sign written on a sheet of fresh birch
bark, beresta, lying crooked on a walnut desk, seen from a shallow angle, the
pen still on the bark where the stroke ends. The sign is the one the earlier
programs wore, kept as their legacy.

The desk and the sheet are planes tilted away from the viewer and seen in
perspective. Their lines, the grain, the sheet's ragged edge and its
lenticels, are projected point by point and stay vectors; the sign, a letter of a
font, is drawn flat and warped onto the sheet as a picture. The pen stands up
off the page, so it is drawn as it is seen.

The square is the icon on both devices, each system rounding its corners: the
iPad's asset catalog holds it, and so does the Mac's `AppIcon.icon`, the form
macOS 26 takes an app's icon in, which the installer compiles with `actool`
(macOS sets an icon of the older kind on a light plate of its own). The
window's icon, and Linux's, is the square within the rounded outline, with its
shadow, as `icon.png`. Run with `uv run python tools/icon.py`. Rendering goes
through Quick Look, which draws SVG as Safari does, and ImageMagick.
"""

import json
from base64 import b64encode
from dataclasses import dataclass
from math import cos, radians, sin
from pathlib import Path
from shutil import copy
from subprocess import run
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parent.parent
ICON = ROOT / "src/programs/app/icon"
CATALOG = ROOT / "platforms/apple/beresta/Assets.xcassets"

SIZE = 1024

# The desk, the bark, the ink, and the pen.
WALNUT = ("#3a2414", "#5a3920", "#6e4a2e")
BARK = ("#f8e6d0", "#ecc9a6")
LENTICEL = "#6b3f2a"
INK = "#1c2c5e"
BARREL = ("#3a4c7e", "#1d2a4f", "#0e1630")
GOLD = ("#f6dc8e", "#c9973a", "#7d5718")

# The view: the planes lean back by TILT, seen from DISTANCE in front of the
# icon, looking at VANISH.
TILT = 62
DISTANCE = 2980
VANISH = (512, 205)

# The pen rises toward the upper right at RISE degrees above the horizontal.
RISE = 38


# ============================================================================
# The view
# ============================================================================


@dataclass(frozen=True)
class Plane:
    """A rectangle lying in the tilted plane: where it sits before the tilt,
    and how far it is turned within the plane, in degrees, about its center."""

    left: float
    top: float
    width: float
    height: float
    turn: float

    def center(self) -> tuple[float, float]:
        return (self.left + 0.5 * self.width, self.top + 0.5 * self.height)

    def project(self, x: float, y: float) -> tuple[float, float, float]:
        """Where the point (x, y) of the rectangle, measured from its top
        left, is seen, and how much nearer than the icon's plane it has
        come, as the factor it is magnified by."""
        cx, cy = self.center()
        dx = self.left + x - cx
        dy = self.top + y - cy
        turn = radians(self.turn)
        tilt = radians(TILT)
        across = dx * cos(turn) - dy * sin(turn)
        down = dx * sin(turn) + dy * cos(turn)
        near = down * sin(tilt)
        point = (cx + across, cy + down * cos(tilt))
        scale = DISTANCE / (DISTANCE - near)
        seen = (
            VANISH[0] + scale * (point[0] - VANISH[0]),
            VANISH[1] + scale * (point[1] - VANISH[1]),
        )

        return (seen[0], seen[1], scale)

    def outline(self, x: float, y: float, width: float, height: float) -> str:
        """The points of a rectangle within this one, as seen."""
        corners = [(x, y), (x + width, y), (x + width, y + height), (x, y + height)]
        points = [self.project(*corner) for corner in corners]

        return " ".join(f"{px:.1f},{py:.1f}" for px, py, _ in points)


DESK = Plane(-745, -1740, 2515, 3480, -6)
SHEET = Plane(147, 149, 671, 795, -30)

# The sign: where its box begins, its size, and where on the sheet its stroke
# ends, under the nib.
GLYPH = (150, 12, 720)
STROKE_END = (458, 366)


# ============================================================================
# The picture
# ============================================================================


def grain() -> str:
    """Lines along the desk's wood, wavering a little, receding with it."""
    lines = []
    for n in range(150):
        y = 20 + 23 * n + 6 * sin(1.7 * n)
        amplitude = 9 + 7 * sin(0.9 * n)
        points = [
            DESK.project(x, y + amplitude * sin(x / (190 + 17 * (n % 5)) + n))
            for x in range(0, int(DESK.width) + 40, 40)
        ]
        scale = sum(point[2] for point in points) / len(points)
        drawn = " ".join(f"{px:.1f},{py:.1f}" for px, py, _ in points)
        opacity = 0.03 + 0.03 * (n % 3)
        shade = "#000" if n % 2 else "#e0b081"
        lines.append(
            f'<polyline points="{drawn}" fill="none" stroke="{shade}" '
            f'stroke-width="{(1.5 + 1.5 * (n % 3)) * scale**2:.2f}" stroke-opacity="{opacity:.2f}"/>'
        )

    return "\n    ".join(lines)


def wavering(n: int, amplitude: float) -> float:
    """A repeatable small offset for the n-th point along an edge, so the bark's
    edge wanders without a random number."""
    return amplitude * (0.6 * sin(1.9 * n + 0.4) + 0.4 * sin(5.3 * n + 1.1))


def bark_outline() -> list[tuple[float, float]]:
    """The sheet's edge in the sheet's own measure, wandering a little all the
    way round: across the top, down the right, back along the bottom, up the
    left."""
    width, height = SHEET.width, SHEET.height
    step = 24
    across = list(range(0, int(width) + 1, step))
    down = list(range(step, int(height), step))
    points = (
        [(x, wavering(n, 4)) for n, x in enumerate(across)]
        + [(width - wavering(n + 40, 4), y) for n, y in enumerate(down)]
        + [(x, height - wavering(n + 80, 4)) for n, x in enumerate(reversed(across))]
        + [(wavering(n + 120, 4), y) for n, y in enumerate(reversed(down))]
    )

    return points


def lenticels() -> str:
    """The dark dashes birch bark breathes through, lying across the sheet,
    each a thin lens, thickest at its middle."""
    dashes = []
    for n in range(26):
        y = 36 + (SHEET.height - 72) * ((0.618 * n) % 1.0)
        length = 40 + 70 * ((0.37 * n + 0.2) % 1.0)
        x = 30 + (SHEET.width - 60 - length) * ((0.754 * n + 0.1) % 1.0)
        half = 3.2 + 2.0 * ((0.53 * n) % 1.0)
        lens = [(x + length * t, y - half * sin(3.14159 * t)) for t in (0, 0.25, 0.5, 0.75, 1)]
        lens += [(x + length * t, y + half * sin(3.14159 * t)) for t in (0.75, 0.5, 0.25)]
        seen = " ".join(f"{px:.1f},{py:.1f}" for px, py, _ in (SHEET.project(*p) for p in lens))
        dashes.append(f'<polygon points="{seen}"/>')

    return "".join(dashes)


def paper(ink: str) -> str:
    """The sheet of bark: its shadow on the desk, the bark, its lenticels, and
    the sign written on it, `ink` being the warped picture of it."""
    width, height = SHEET.width, SHEET.height
    shadow = Plane(SHEET.left - 17, SHEET.top + 32, width, height, SHEET.turn)
    edge = " ".join(
        f"{px:.1f},{py:.1f}" for px, py, _ in (SHEET.project(*p) for p in bark_outline())
    )

    return f"""<polygon points="{shadow.outline(0, 0, width, height)}" fill="#140a00" opacity="0.5"
    filter="url(#paper-shadow)"/>
  <polygon points="{edge}" fill="url(#bark)"/>
  <polygon points="{edge}" fill="none" stroke="{LENTICEL}" stroke-width="2" stroke-opacity="0.35"/>
  <g fill="{LENTICEL}" fill-opacity="0.7">{lenticels()}</g>
  <image href="{ink}" x="0" y="0" width="{SIZE}" height="{SIZE}"/>"""


def flat_letter() -> str:
    """The sign alone on a square as large as the sheet is tall, black on
    white, to be warped onto the sheet."""
    side = int(SHEET.height)
    x, top, size = GLYPH

    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="{side}" height="{side}" viewBox="0 0 {side} {side}">
  <rect width="{side}" height="{side}" fill="#fff"/>
  <text x="{x}" y="{top + 0.8 * size:.0f}" fill="#000"
    font-family="Baskerville, Times New Roman, serif" font-style="italic"
    font-size="{size}">∂</text>
</svg>
"""


def pen(tip: tuple[float, float], shadow: bool) -> str:
    """The fountain pen, drawn along its own axis from the nib's point
    outward, then laid with its point at the tip and its barrel rising to
    the upper right. As a shadow, it is the same outline in black, flattened
    onto the paper below and to the left, and blurred."""
    nib = "M 0 0 C 30 -6, 80 -20, 128 -24 L 128 24 C 80 20, 30 6, 0 0 Z"
    section = "M 124 -26 L 214 -30 L 214 30 L 124 26 Z"
    ring = "M 210 -33 L 236 -33 L 236 33 L 210 33 Z"
    barrel = "M 232 -36 L 1000 -40 L 1000 40 L 232 36 Z"
    place = f"translate({tip[0]:.1f} {tip[1]:.1f}) rotate({-RISE})"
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
    cast = f"""<g transform="translate({tip[0]:.1f} {tip[1]:.1f}) rotate({-RISE + 14}) scale(1 0.55)"
     fill="#000" opacity="0.35" filter="url(#pen-shadow)">{outline}</g>"""

    return cast if shadow else drawn


def defs() -> str:
    """The gradients and the blurs the picture is drawn with."""
    return f"""<defs>
    <linearGradient id="desk" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="{WALNUT[0]}"/>
      <stop offset="0.4" stop-color="{WALNUT[1]}"/>
      <stop offset="1" stop-color="{WALNUT[2]}"/>
    </linearGradient>
    <radialGradient id="lamp" cx="0.5" cy="0.6" r="0.6">
      <stop offset="0" stop-color="#ffd6a0" stop-opacity="0.2"/>
      <stop offset="1" stop-color="#ffd6a0" stop-opacity="0"/>
    </radialGradient>
    <linearGradient id="bark" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="{BARK[0]}"/>
      <stop offset="1" stop-color="{BARK[1]}"/>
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
      <feGaussianBlur stdDeviation="18"/>
    </filter>
    <filter id="pen-shadow" x="-0.3" y="-0.3" width="1.6" height="1.6">
      <feGaussianBlur stdDeviation="12"/>
    </filter>
  </defs>"""


def picture(ink: str) -> str:
    """The whole square, as SVG, with `ink` the sign as a data URI."""
    tip = SHEET.project(*STROKE_END)

    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="{SIZE}" height="{SIZE}" viewBox="0 0 {SIZE} {SIZE}">
  {defs()}
  <rect width="{SIZE}" height="{SIZE}" fill="url(#desk)"/>
  <g>
    {grain()}
  </g>
  <rect width="{SIZE}" height="{SIZE}" fill="url(#lamp)"/>
  {paper(ink)}
  {pen(tip, shadow=True)}
  {pen(tip, shadow=False)}
</svg>
"""


def warped_letter(scratch: Path) -> str:
    """The sign drawn flat, its ink cut out of the white and warped onto the
    sheet as seen, as a PNG data URI the size of the icon."""
    side = int(SHEET.height)
    flat = scratch / "letter.svg"
    flat.write_text(flat_letter())
    drawn = scratch / "letter.png"
    render(flat, drawn, side)
    corners = [(0, 0), (side, 0), (side, side), (0, side)]
    pairs = " ".join(
        f"{x},{y} {seen[0]:.2f},{seen[1]:.2f}"
        for (x, y), seen in ((corner, SHEET.project(*corner)) for corner in corners)
    )
    warped = scratch / "ink.png"
    run(
        [
            "magick",
            str(drawn),
            "-colorspace",
            "gray",
            "-negate",
            "-background",
            INK,
            "-alpha",
            "shape",
            "-virtual-pixel",
            "transparent",
            "-define",
            f"distort:viewport={SIZE}x{SIZE}+0+0",
            "-distort",
            "Perspective",
            pairs,
            str(warped),
        ],
        check=True,
    )

    return "data:image/png;base64," + b64encode(warped.read_bytes()).decode()


# ============================================================================
# Rendering
# ============================================================================


def render(source: Path, out: Path, size: int = SIZE) -> None:
    """Draws `source`, a square, as a PNG `size` across, through Quick Look."""
    with TemporaryDirectory() as scratch:
        run(
            ["qlmanage", "-t", "-s", str(size), "-o", scratch, str(source)],
            check=True,
            capture_output=True,
        )
        drawn = Path(scratch) / f"{source.name}.png"
        run(
            ["magick", str(drawn), "-resize", f"{size}x{size}!", "-alpha", "off", str(out)],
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
    with TemporaryDirectory() as scratch:
        source = Path(scratch) / "icon.svg"
        source.write_text(picture(warped_letter(Path(scratch))))
        square = Path(scratch) / "square.png"
        render(source, square)
        catalog(square)
        mac_document(square)
        mac_icon(square, ICON / "icon.png")


if __name__ == "__main__":
    main()
