"""Beresta's birch-bark letter, drawn in ink with morphis.

A sheet of birch bark, the kind the people of Novgorod wrote their letters on, with
мышлю, тѣмь же пишу ("I think, therefore I write") scratched into it by a stylus. The
bark is painted as a texture and a height, both on one raster: its color, mottled and
banded, the fine horizontal grain, the dark lenticels, the scratched letters, and a
ragged edge. A morphis Patch carries the raster onto a curled, slightly twisted sheet,
and an ink Sketch draws the sheet's mesh in color, shaded by a raking light so the
scratches show, with a pen line around its edge.

Two pictures are written beside this file: `birch-bark.png`, the drawing, and one
`birch-bark-<name>.png` for each background in the configuration, the drawing
softened and laid faintly into that color. Everything that shapes them is in
`birch-bark.toml`.

Run with `uv run python birch_bark.py` from this folder.
"""

import tomllib
from itertools import pairwise
from math import radians
from pathlib import Path

from contourpy import contour_generator
from imageio.v3 import imread, imwrite
from morphis.elements.metric import euclidean_metric
from morphis.manifold.domain import Interval
from morphis.manifold.patch import Patch
from morphis.visuals.ink import PARCHMENT, Camera, Sketch
from numpy import (
    arange,
    array,
    asarray,
    clip,
    concatenate,
    cos,
    gradient,
    interp,
    linspace,
    maximum,
    minimum,
    ogrid,
    roll,
    sin,
    sqrt,
    stack,
    zeros,
)
from numpy.random import Generator, default_rng
from numpy.typing import NDArray
from scipy.ndimage import gaussian_filter, gaussian_filter1d, map_coordinates

HERE = Path(__file__).resolve().parent
CONFIG = HERE / "birch-bark.toml"
DRAWING = HERE / "birch-bark.png"


# =============================================================================
# The letters
# =============================================================================


def arc(center, radii, start, stop, count=9) -> list[tuple[float, float]]:
    """Points along an ellipse from angle start to stop, in degrees."""
    angles = linspace(radians(start), radians(stop), count)
    points = [(center[0] + radii[0] * cos(a), center[1] + radii[1] * sin(a)) for a in angles]

    return points


def bowl(stem: float, width: float) -> list[tuple[float, float]]:
    """The lower bowl of Ъ, Ь, and Ѣ, closing on the stem at x = stem."""
    right = stem + width
    points = [
        (stem, 0.56),
        (right - 0.12, 0.56),
        *arc((right - 0.14, 0.28), (0.14, 0.28), 80, -80, 7),
    ]
    points += [(stem, 0.0)]

    return points


# Each letter as a stylus would scratch it: its width and its strokes, in units of its
# height, from the baseline up. The shapes are the early Cyrillic of the birch-bark
# letters: Л as a peak, Є round, Ю a stem joined to an O, Ы written ЪІ.
GLYPHS = {
    "М": (0.74, [[(0.0, 0.0), (0.04, 1.0), (0.37, 0.42), (0.7, 1.0), (0.74, 0.0)]]),
    "Ы": (
        0.82,
        [[(0.0, 1.0), (0.16, 1.0), (0.16, 0.0)], bowl(0.16, 0.4), [(0.8, 1.0), (0.8, 0.0)]],
    ),
    "Ш": (0.74, [[(0.0, 1.0), (0.0, 0.0), (0.74, 0.0), (0.74, 1.0)], [(0.37, 1.0), (0.37, 0.0)]]),
    "Л": (0.7, [[(0.0, 0.0), (0.35, 1.0), (0.7, 0.0)]]),
    "Ю": (
        0.9,
        [
            [(0.0, 1.0), (0.0, 0.0)],
            [(0.0, 0.52), (0.26, 0.52)],
            arc((0.58, 0.5), (0.32, 0.5), 0, 360, 17),
        ],
    ),
    "Т": (0.72, [[(0.0, 1.0), (0.72, 1.0)], [(0.36, 1.0), (0.36, 0.0)]]),
    "Ѣ": (0.66, [[(0.2, 1.22), (0.2, 0.0)], [(0.0, 0.92), (0.44, 0.92)], bowl(0.2, 0.44)]),
    "Ь": (0.52, [[(0.06, 1.0), (0.06, 0.0)], bowl(0.06, 0.44)]),
    "Ж": (0.86, [[(0.43, 1.0), (0.43, 0.0)], [(0.0, 1.0), (0.86, 0.0)], [(0.86, 1.0), (0.0, 0.0)]]),
    "Е": (0.6, [arc((0.42, 0.5), (0.42, 0.5), 62, 298, 13), [(0.02, 0.5), (0.44, 0.5)]]),
    "П": (0.68, [[(0.0, 0.0), (0.0, 1.0), (0.68, 1.0), (0.68, 0.0)]]),
    "И": (0.68, [[(0.0, 1.0), (0.0, 0.0), (0.68, 1.0), (0.68, 0.0)]]),
    "У": (0.7, [[(0.0, 1.0), (0.36, 0.38)], [(0.7, 1.0), (0.22, -0.34)]]),
}


def measure(line: str, writing: dict) -> float:
    """How wide a line is written, in letter heights, before the hand's waver."""
    widths = [
        writing["space"] if letter == " " else GLYPHS[letter][0] + writing["tracking"]
        for letter in line
    ]
    result = sum(widths) - writing["tracking"]

    return result


def written(writing: dict, sheet: dict, rows: int, rng: Generator) -> list[NDArray]:
    """The strokes of the writing, as polylines in raster (row, column), each letter
    leaning, sized, and set a little off the line as a hand would. The lines start
    together at the left of a block set in from the sheet's left by a share of the
    room the block leaves."""
    height = writing["height"] * rows
    block = writing["height"] * max(measure(line, writing) for line in writing["lines"])
    room = sheet["aspect"] - 2.0 * sheet["inset"] - block
    left = (sheet["inset"] + writing["place"][0] * room) * rows
    strokes = []
    for n, line in enumerate(writing["lines"]):
        baseline = (writing["place"][1] + n * writing["leading"]) * rows
        x = left
        for letter in line:
            is_space = letter == " "
            if is_space:
                x += writing["space"] * height

            else:
                width, glyph = GLYPHS[letter]
                scale = height * (1.0 + 0.05 * rng.standard_normal())
                lean = radians(writing["tilt"] * rng.standard_normal())
                lift = 0.04 * height * rng.standard_normal()
                for stroke in glyph:
                    points = asarray(stroke, dtype=float)
                    points = points + writing["jitter"] * rng.standard_normal(points.shape)
                    across = points[:, 0] * cos(lean) - points[:, 1] * sin(lean)
                    up = points[:, 0] * sin(lean) + points[:, 1] * cos(lean)
                    strokes.append(
                        stack([baseline - lift - scale * up, x + scale * across], axis=-1)
                    )
                x += (width + writing["tracking"]) * scale

    return strokes


# =============================================================================
# The bark
# =============================================================================


def noise(shape: tuple[int, int], sigma: tuple[float, float], rng: Generator) -> NDArray:
    """Smooth noise of unit spread, its features sigma (rows, columns) across."""
    field = gaussian_filter(rng.standard_normal(shape), sigma)
    result = field / field.std()

    return result


def scratch(field: NDArray, polyline: NDArray, half_width: float, taper: bool = False) -> None:
    """Cut a V-shaped groove along a polyline into field, in place: 1 along the line,
    falling to 0 at half_width. A tapered groove narrows to points at its ends."""
    total = sqrt(((polyline[1:] - polyline[:-1]) ** 2).sum(axis=-1)).sum()
    walked = 0.0
    for start, stop in pairwise(polyline):
        reach = half_width + 2
        low = (minimum(start, stop) - reach).astype(int).clip(0)
        high = (maximum(start, stop) + reach).astype(int) + 1
        rows, columns = ogrid[low[0] : high[0], low[1] : high[1]]
        along = stop - start
        length_squared = max((along**2).sum(), 1e-9)
        fraction = clip(
            ((rows - start[0]) * along[0] + (columns - start[1]) * along[1]) / length_squared, 0, 1
        )
        distance = sqrt(
            (rows - start[0] - fraction * along[0]) ** 2
            + (columns - start[1] - fraction * along[1]) ** 2
        )
        position = (walked + fraction * sqrt(length_squared)) / max(total, 1e-9)
        width = half_width * (
            sqrt(clip(1.0 - (2.0 * position - 1.0) ** 2, 0.05, 1.0)) if taper else 1.0
        )
        window = field[low[0] : high[0], low[1] : high[1]]
        window[...] = maximum(
            window, clip(1.0 - distance / width, 0.0, 1.0)[: window.shape[0], : window.shape[1]]
        )
        walked += sqrt(length_squared)


def edge(count: int, place: float, ragged: float, nicks: int, rng: Generator) -> NDArray:
    """One ragged edge of the sheet: its offset at each of count points, wandering
    by ragged about place, with a few small tears."""
    wander = gaussian_filter1d(rng.standard_normal(count), 0.02 * count)
    wander = (
        wander / wander.std()
        + 0.25 * gaussian_filter1d(rng.standard_normal(count), 0.004 * count) / 0.3
    )
    offset = place + ragged * wander
    for _ in range(nicks):
        at, width = rng.uniform(0.05, 0.95) * count, rng.uniform(0.003, 0.012) * count
        reach = clip(1.0 - abs(linspace(0, count - 1, count) - at) / width, 0.0, 1.0)
        offset = offset + rng.uniform(1.0, 2.5) * ragged * reach

    return offset


def bark(config: dict, rng: Generator) -> dict[str, NDArray]:
    """The sheet painted on its raster: its color (rows, columns, 3), its height, how
    much of each pixel is bark rather than air, and the polylines of the scratched
    strokes and the lenticels, in raster (row, column)."""
    sheet, colors, writing, lenticels = (
        config["sheet"],
        config["bark"],
        config["writing"],
        config["lenticels"],
    )
    rows = sheet["raster"]
    columns = round(rows * sheet["aspect"])
    shape = (rows, columns)
    row, column = ogrid[0:rows, 0:columns]

    # The outline: four ragged edges, as distances in pixels inside each
    inset, ragged = sheet["inset"] * rows, sheet["ragged"] * rows
    top = edge(columns, inset, ragged, sheet["nicks"] // 2, rng)
    bottom = rows - 1 - edge(columns, inset, ragged, sheet["nicks"] // 2, rng)
    left = edge(rows, inset, ragged, 1, rng)
    right = columns - 1 - edge(rows, inset, ragged, 1, rng)
    inside = minimum(
        minimum(row - top[None, :], bottom[None, :] - row),
        minimum(column - left[:, None], right[:, None] - column),
    )
    mask = clip(0.5 + inside, 0.0, 1.0)

    # The writing, the lenticels, and the grain
    strokes = written(writing, sheet, rows, rng)
    letters = zeros(shape)
    for stroke in strokes:
        scratch(letters, stroke, writing["groove"] * rows)
    dashes = []
    marks = zeros(shape)
    for _ in range(lenticels["count"]):
        length = rng.uniform(*lenticels["length"]) * rows
        center = array([rng.uniform(inset, rows - inset), rng.uniform(inset, columns - inset)])
        slope = 0.02 * rng.standard_normal()
        half = 0.5 * length * array([slope, 1.0])
        dash = stack([center - half, center + half])
        thickness = lenticels["thickness"] * rows * rng.uniform(0.6, 1.4)
        ends = dash.round().astype(int).clip(0, [rows - 1, columns - 1])
        is_on_bark = bool((mask[ends[:, 0], ends[:, 1]] > 0.5).all())
        if is_on_bark:
            dashes.append(dash)
            scratch(marks, dash, thickness, taper=True)
    grain = noise(shape, (0.0012 * rows, 0.04 * rows), rng)
    mottle = noise(shape, (0.08 * rows, 0.12 * rows), rng)
    bands = noise(shape, (0.6 * rows, 0.02 * rows), rng)
    width = config["sheet"]["width"]
    height = width * (
        colors["relief"] * grain - writing["depth"] * letters - lenticels["depth"] * marks
    )

    # The color: a tone along the palette, darker in the scratches and toward the edges,
    # then lit by a raking light across the relief so every scratch casts its shade
    middle = ((row / rows - 0.45) ** 2 + (column / columns - 0.58) ** 2 * 1.4) ** 0.5
    tone = (
        colors["tone"]
        + colors["mottle"] * mottle
        + colors["bands"] * bands
        + colors["grain"] * grain
        + colors["glow"] * (0.35 - middle)
        - colors["edge_darkening"] * clip(1.0 - inside / (0.05 * rows), 0.0, 1.0) ** 2
        - colors["scratch_darkening"] * letters
        - colors["lenticel_darkening"] * marks
    )
    palette = asarray(
        [
            [int(code[2 * n + 1 : 2 * n + 3], 16) / 255 for n in range(3)]
            for code in colors["palette"]
        ]
    )
    stops = linspace(0.0, 1.0, len(palette))
    tone = clip(tone, 0.0, 1.0)
    color = stack([interp(tone, stops, palette[:, n]) for n in range(3)], axis=-1)
    pixel = width / columns
    slope_down, slope_across = gradient(gaussian_filter(height, 1.0), pixel)
    normal = stack([-slope_across, slope_down, 0.0 * slope_across + 1.0], axis=-1)
    normal = normal / sqrt((normal**2).sum(axis=-1, keepdims=True))
    light = asarray(colors["light"]) / sqrt((asarray(colors["light"]) ** 2).sum())
    lit = 1.0 + colors["shading"] * (normal @ light - light[2])
    color = clip(color * lit[..., None], 0.0, 1.0)

    return {"color": color, "height": height, "mask": mask, "strokes": strokes, "dashes": dashes}


# =============================================================================
# The sheet in three dimensions
# =============================================================================


def sheet_patch(config: dict, painted: dict[str, NDArray]) -> Patch:
    """The curled sheet as a morphis Patch over (u, v) in the unit square, u across
    the grain, v up it, its relief read from the painted height."""
    sheet, bend = config["sheet"], config["bend"]
    width = sheet["width"]
    height = width / sheet["aspect"]
    relief = gaussian_filter(painted["height"], 0.6)
    rows, columns = relief.shape

    def place(u, v):
        across, up = 2.0 * u - 1.0, 2.0 * v - 1.0
        rise = (
            bend["curl"] * across**2
            + bend["lift"] * across**4
            - bend["sag"] * up**2
            + bend["twist"] * across * up
        )
        lifted = map_coordinates(
            relief, [(1.0 - v) * (rows - 1), u * (columns - 1)], order=1, mode="nearest"
        )

        return [0.5 * width * across, 0.5 * height * up, rise + lifted]

    patch = Patch(place, Interval(0.0, 1.0) * Interval(0.0, 1.0), euclidean_metric(3))

    return patch


def densified(polyline: NDArray, step: float = 2.0) -> NDArray:
    """The polyline with a point every step pixels, so it follows the sheet's curl."""
    lengths = sqrt(((polyline[1:] - polyline[:-1]) ** 2).sum(axis=-1))
    walked = concatenate([[0.0], lengths.cumsum()])
    at = linspace(0.0, walked[-1], max(int(walked[-1] / step), 2))
    result = stack([interp(at, walked, polyline[:, n]) for n in range(2)], axis=-1)

    return result


def coordinates(points: NDArray, shape: tuple[int, int]) -> NDArray:
    """(u, v) of raster (row, column) points."""
    rows, columns = shape
    result = stack([points[:, 1] / (columns - 1), 1.0 - points[:, 0] / (rows - 1)], axis=-1)

    return result


def edged(
    rim: NDArray, vertices: NDArray, sheet: dict, camera: Camera
) -> tuple[NDArray, NDArray, NDArray, list[NDArray]]:
    """The sheet's cut edge: a band hanging the sheet's thickness below its rim.

    Returns the band's points (the rim and the rim lowered), its cells numbered
    after the given vertices, a color per cell, and the runs of the lowered rim
    whose band faces the eye, which the pen draws."""
    count = len(rim)
    lowered = rim - asarray([0.0, 0.0, sheet["thickness"]])
    points = concatenate([rim, lowered])
    first = len(vertices) + arange(count)
    second = len(vertices) + (arange(count) + 1) % count
    walls = stack([first, second, first + count, second + count], axis=-1)
    color = asarray([int(sheet["edge"][2 * n + 1 : 2 * n + 3], 16) / 255 for n in range(3)])
    wall_colors = zeros((count, 3)) + color

    # A piece of the band faces the eye when its outward side does
    along = roll(rim, -1, axis=0) - rim
    outward = stack([along[:, 1], -along[:, 0], 0.0 * along[:, 0]], axis=-1)
    middle = rim.mean(axis=0)
    is_out = (outward * (rim - middle)).sum(axis=-1).mean() > 0
    outward = outward if is_out else -outward
    eye = asarray(camera.focal_point) + camera.distance * camera.view_direction
    is_seen = (outward * (eye - rim)).sum(axis=-1) > 0
    runs = []
    start = None
    for k in range(count + 1):
        is_open = k < count and bool(is_seen[k])
        if is_open and start is None:
            start = k

        elif not is_open and start is not None:
            runs.append(lowered[start : k + 1 if k < count else count])
            start = None

    return points, walls, wall_colors, runs


def draw(config: dict, painted: dict[str, NDArray]) -> tuple[Sketch, tuple[NDArray, NDArray]]:
    """The ink drawing, the sheet's mesh in the bark's colors and its edge in pen, and
    the page it fills, the sheet with a thin margin."""
    sheet, view, render = config["sheet"], config["view"], config["render"]
    shape = painted["mask"].shape
    patch = sheet_patch(config, painted)
    across = sheet["cells"]
    mesh = patch.mesh((across + 1, round(across / sheet["aspect"]) + 1))
    cells = mesh.cells.cells

    # Only the cells on the bark, each in the bark's color at its middle
    sigma = patch.grid((across + 1, round(across / sheet["aspect"]) + 1)).reshape(-1, 2)
    middles = sigma[cells].mean(axis=1)
    at = [(1.0 - middles[:, 1]) * (shape[0] - 1), middles[:, 0] * (shape[1] - 1)]
    is_bark = map_coordinates(painted["mask"], at, order=1) > 0.5
    smoothed = gaussian_filter(
        painted["color"], (0.5 * shape[1] / across, 0.5 * shape[1] / across, 0)
    )
    colors = stack([map_coordinates(smoothed[..., n], at, order=1) for n in range(3)], axis=-1)

    # The edge, traced where the bark meets the air
    lines = contour_generator(z=painted["mask"]).lines(0.5)
    outline = max(lines, key=len)[:, ::-1]  # contourpy gives (column, row)
    rim = patch(coordinates(outline, shape)).data

    camera = Camera(
        azimuth=view["azimuth"],
        elevation=view["elevation"],
        distance=view["distance"],
        fov=view["fov"],
    )
    page, _ = camera.project(rim)
    lower, upper = page.min(axis=0), page.max(axis=0)
    margin = view["margin"] * (upper[0] - lower[0])
    lower, upper = lower - margin, upper + margin
    span = upper - lower
    sketch = Sketch(
        camera=camera,
        theme=PARCHMENT,
        size=(render["width"], render["width"] * span[1] / span[0]),
        seed=config["seed"],
    )
    # The sheet and its cut edge are one surface, so the far edge falls behind the
    # sheet and the near edge in front of it
    points, walls, wall_colors, underside = edged(rim, mesh.vertices.data, sheet, camera)
    sketch.surface(
        concatenate([mesh.vertices.data, points]),
        concatenate([cells[is_bark], walls]),
        colors=[tuple(c) for c in concatenate([colors[is_bark], wall_colors])],
        edges=None,
        light=tuple(view["light"]),
    )
    sketch.curve(
        concatenate([rim, rim[:1]]), weight=render["outline"], level=render["outline_level"]
    )
    for run in underside:
        sketch.curve(run, weight=render["outline"], level=render["outline_level"])
    for polylines, weight, level in (
        (painted["strokes"], render["scratches"], render["scratch_level"]),
        (painted["dashes"], render["lenticels"], render["lenticel_level"]),
    ):
        for polyline in polylines:
            sketch.curve(
                patch(coordinates(densified(polyline), shape)).data, weight=weight, level=level
            )

    return sketch, (lower, upper)


# =============================================================================
# The backgrounds
# =============================================================================


def background(drawing: NDArray, paper: tuple[float, float, float], setting: dict) -> NDArray:
    """The drawing laid faintly into a color: what differs from the paper, softened,
    mostly drained of its color, and kept at strength."""
    hue = asarray([int(setting["color"][2 * n + 1 : 2 * n + 3], 16) / 255 for n in range(3)])
    difference = gaussian_filter(drawing - asarray(paper), (setting["blur"], setting["blur"], 0))
    gray = difference @ asarray([0.299, 0.587, 0.114])
    softened = setting["saturation"] * difference + (1.0 - setting["saturation"]) * gray[..., None]
    result = clip(hue + setting["strength"] * softened, 0.0, 1.0)

    return result


# =============================================================================
# Main
# =============================================================================


def main() -> None:
    config = tomllib.loads(CONFIG.read_text())
    rng = default_rng(config["seed"])
    painted = bark(config, rng)
    sketch, bounds = draw(config, painted)
    sketch.save(DRAWING, dpi=config["render"]["dpi"], bounds=bounds)
    print(f"wrote {DRAWING.name}")

    drawing = imread(DRAWING)[..., :3] / 255.0
    for setting in config["backgrounds"]:
        target = HERE / f"birch-bark-{setting['name']}.png"
        imwrite(
            target, (255 * background(drawing, PARCHMENT.paper, setting)).round().astype("uint8")
        )
        print(f"wrote {target.name}")


if __name__ == "__main__":
    main()
