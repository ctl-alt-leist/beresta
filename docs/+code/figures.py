"""The figures of `docs/2. Developer Guide/13. Themes.md`, drawn from the theme the app builds in.

    uv run python figures.py [STILLS]

writes `themes-*.svg` into `docs/+figures/`. With STILLS, a folder of the app's own frames
made by the `appearance` example (see that file), it also lays out `themes-app.png`, the
paper shown at places along the slider.
"""

import sys
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt
from color import apca, apca_y, hex_to_rgb, oklab_to_oklch, oklab_to_rgb, rgb_to_hex
from matplotlib.colors import ListedColormap
from matplotlib.patches import FancyArrowPatch, Rectangle
from morphis.visuals.ink.theme import INK
from numpy import asarray, linspace, meshgrid, stack, zeros_like
from path import at, keyframes
from theme import load, names
from tone import scheme, strength, tone

FIGURES = Path(__file__).resolve().parents[1] / "+figures"

# =============================================================================
# The look: pen on paper, as morphis draws
# =============================================================================

PAPER = "#ffffff"
INKED = rgb_to_hex(asarray(INK.ink))
GRAPHITE = [rgb_to_hex(asarray(gray)) for gray in INK.graphite]
BLUE = rgb_to_hex(asarray(INK.accents["blue"]))
RED = rgb_to_hex(asarray(INK.accents["red"]))
SEPIA = rgb_to_hex(asarray(INK.accents["sepia"]))


def style() -> None:
    """Palatino throughout, as TeX Gyre Pagella where it is installed, thin graphite lines,
    no box."""
    from matplotlib import font_manager

    for found in Path.home().joinpath("Library/Fonts").glob("texgyrepagella-*.otf"):
        font_manager.fontManager.addfont(str(found))
    plt.rcParams.update(
        {
            "font.family": "serif",
            "font.serif": ["TeX Gyre Pagella", "DejaVu Serif"],
            "mathtext.fontset": "custom",
            "mathtext.rm": "TeX Gyre Pagella",
            "mathtext.it": "TeX Gyre Pagella:italic",
            "mathtext.bf": "TeX Gyre Pagella:bold",
            "font.size": 10,
            "axes.edgecolor": GRAPHITE[2],
            "axes.labelcolor": INKED,
            "axes.linewidth": 0.6,
            "axes.spines.top": False,
            "axes.spines.right": False,
            "xtick.color": GRAPHITE[3],
            "ytick.color": GRAPHITE[3],
            "xtick.major.width": 0.5,
            "ytick.major.width": 0.5,
            "xtick.major.size": 3,
            "ytick.major.size": 3,
            "text.color": INKED,
            "figure.facecolor": PAPER,
            "axes.facecolor": PAPER,
            "savefig.facecolor": PAPER,
            "svg.fonttype": "path",
        }
    )


def save(figure, name: str) -> None:
    """Writes the figure into `docs/+figures/`."""
    path = FIGURES / name
    figure.savefig(path, bbox_inches="tight", pad_inches=0.06)
    plt.close(figure)
    print(path)


def gray(lightness):
    """The sRGB of the gray of OKLab lightness `lightness`."""
    lightness = asarray(lightness, dtype=float)
    lab = stack([lightness, zeros_like(lightness), zeros_like(lightness)], axis=-1)

    return oklab_to_rgb(lab)


# =============================================================================
# The plane of schemes
# =============================================================================


def plane() -> None:
    """Paper's lightness across, ink's up: APCA's contrast as contours, the band where body
    text cannot be read, the straight path through it, and the theme's path around it."""
    stops, settings = load()
    floor, warmth = settings["floor"], settings["warmth"]
    side = linspace(0.0, 1.0, 241)
    paper_l, ink_l = meshgrid(side, side)
    lc = abs(apca(gray(ink_l), gray(paper_l)))

    figure, axes = plt.subplots(figsize=(5.4, 5.0))
    shade = ListedColormap(["#ece9e4", "#f6f4f1", PAPER])
    axes.contourf(paper_l, ink_l, lc, levels=[0, 60, floor, 200], cmap=shade)
    lines = axes.contour(paper_l, ink_l, lc, levels=[30, 60, floor, 90], colors=GRAPHITE[2], linewidths=0.45)
    axes.clabel(
        lines,
        fmt=lambda level: f"$L_c$ {level:.0f}",
        fontsize=7,
        inline_spacing=2,
        manual=[
            (0.08, 0.95),
            (0.08, 0.84),
            (0.08, 0.76),
            (0.08, 0.56),
            (0.55, 0.06),
            (0.75, 0.06),
            (0.83, 0.12),
            (0.92, 0.3),
        ],
    )
    axes.plot([0, 1], [0, 1], color=GRAPHITE[1], linewidth=0.6, linestyle=(0, (2, 2)))
    axes.text(
        0.30,
        0.25,
        "paper and ink equally light",
        rotation=45,
        fontsize=7.5,
        color=GRAPHITE[3],
        ha="center",
        va="center",
    )

    # The straight path, light's paper and ink drawn evenly to dark's.
    light, dark = stops[-1].scheme, stops[0].scheme
    shares = linspace(0, 1, 50)
    axes.plot(
        [(1 - s) * light.paper[0] + s * dark.paper[0] for s in shares],
        [(1 - s) * light.ink[0] + s * dark.ink[0] for s in shares],
        color=RED,
        linewidth=0.9,
        linestyle=(0, (4, 2)),
    )
    axes.text(
        0.42,
        0.62,
        "the straight path",
        color=RED,
        fontsize=8,
        rotation=-47,
        ha="center",
        va="center",
    )

    # The theme's path: a dot for each place, in its own paper with its ink's ring.
    runs = keyframes(stops, floor, warmth)
    for run in runs:
        places = linspace(run[0].at, run[-1].at, 60)
        chosen = [at(stops, p - 1e-9 if p == run[-1].at else p + 1e-9, floor, warmth) for p in places]
        axes.plot([s.paper[0] for s in chosen], [s.ink[0] for s in chosen], color=INKED, linewidth=1.3)
    for place in linspace(0, 1, 17):
        chosen = at(stops, place, floor, warmth)
        axes.scatter(
            chosen.paper[0],
            chosen.ink[0],
            s=34,
            zorder=4,
            color=rgb_to_hex(oklab_to_rgb(chosen.paper)),
            edgecolors=rgb_to_hex(oklab_to_rgb(chosen.ink)),
            linewidths=1.2,
        )
    seam = runs[0][-1].scheme, runs[1][0].scheme
    arrow = FancyArrowPatch(
        (seam[0].paper[0], seam[0].ink[0]),
        (seam[1].paper[0], seam[1].ink[0]),
        arrowstyle="-|>",
        mutation_scale=9,
        color=SEPIA,
        linewidth=0.9,
        linestyle=(0, (1.5, 1.5)),
        connectionstyle="arc3,rad=-0.25",
        zorder=3,
    )
    axes.add_patch(arrow)
    middle = 0.5 * (seam[0].paper[0] + seam[1].paper[0]), 0.5 * (seam[0].ink[0] + seam[1].ink[0])
    axes.text(middle[0] + 0.1, middle[1] + 0.12, "the seam", color=SEPIA, fontsize=8.5)
    offsets = [(-0.02, -0.07), (0.0, -0.07), (-0.1, 0.03), (-0.12, -0.01)]
    for name, stop, offset in zip(names(), stops, offsets):
        axes.annotate(
            name,
            (stop.scheme.paper[0], stop.scheme.ink[0]),
            fontsize=9.5,
            style="italic",
            xytext=(stop.scheme.paper[0] + offset[0], stop.scheme.ink[0] + offset[1]),
        )

    axes.set(
        xlim=(0, 1.02),
        ylim=(-0.02, 1.02),
        aspect="equal",
        xlabel="paper's lightness, OKLab $L$",
        ylabel="ink's lightness, OKLab $L$",
    )
    axes.text(
        0.62,
        0.50,
        f"$|L_c| < {floor:.0f}$:\nbody text\ncannot be read",
        fontsize=8,
        color=GRAPHITE[3],
        ha="center",
        va="center",
        style="italic",
    )
    save(figure, "themes-plane.svg")


# =============================================================================
# Contrast's share, not lightness
# =============================================================================


def shares() -> None:
    """For each gray of print, the share of body text's contrast it keeps in dark, placed by
    contrast and placed by lightness alone."""
    stops, _ = load()
    dark = stops[0].scheme
    depths = linspace(0.0, 1.0, 101)
    prints = gray(1.0 - depths)  # print's grays, from white to black
    print_share = strength(apca_y(prints), 1.0) / strength(apca_y(gray(0.0)), 1.0)

    figure, axes = plt.subplots(figsize=(5.4, 3.5))
    axes.plot(print_share, print_share, color=GRAPHITE[1], linewidth=0.6, linestyle=(0, (2, 2)))
    for mode, color, label in [
        ("contrast", INKED, "placed by contrast"),
        ("linear", RED, "placed by lightness"),
    ]:
        chosen = scheme(rgb_to_hex(oklab_to_rgb(dark.paper)), rgb_to_hex(oklab_to_rgb(dark.ink)), lightness=mode)
        toned = tone(prints, chosen)
        paper_y = apca_y(oklab_to_rgb(chosen.paper))
        kept = abs(strength(apca_y(toned), paper_y)) / abs(strength(apca_y(oklab_to_rgb(chosen.ink)), paper_y))
        axes.plot(print_share, kept, color=color, linewidth=1.3, label=label)
    for name, code in [("caption", "#4a5568"), ("markup", "#a3a19a"), ("rule", "#e1e6eb")]:
        share = strength(apca_y(hex_to_rgb(code)), 1.0) / strength(apca_y(gray(0.0)), 1.0)
        axes.axvline(share, color=GRAPHITE[0], linewidth=0.5)
        axes.text(share + 0.01, 0.93, name, fontsize=7.5, color=GRAPHITE[3], rotation=90, va="top")
    axes.set(
        xlim=(0, 1),
        ylim=(0, 1.02),
        xlabel="share of black's contrast, in print",
        ylabel="share of the ink's contrast, in dark",
    )
    axes.legend(frameon=False, fontsize=8.5, loc="lower right")
    save(figure, "themes-shares.svg")


# =============================================================================
# The paper's bow into warm tones
# =============================================================================


def bow() -> None:
    """The paper's path on the light side, from light down to the seam, in OKLCH's lightness
    and chroma: as the theme draws it, bowed into warm tones, and as it would be drawn
    straight, each in the papers it passes."""
    stops, settings = load()
    floor = settings["floor"]
    figure, axes = plt.subplots(figsize=(5.4, 3.3))
    for warmth, label, offset in [(0.0, "straight", -0.0035), (settings["warmth"], "bowed", 0.0045)]:
        seam = keyframes(stops, floor, warmth)[1][0].at
        places = linspace(1.0, seam + 1e-9, 41)
        papers = [at(stops, place, floor, warmth).paper for place in places]
        polar = oklab_to_oklch(asarray(papers))
        axes.plot(polar[:, 0], polar[:, 1], color=GRAPHITE[2], linewidth=0.7, zorder=1)
        for paper, point in zip(papers[::4], polar[::4]):
            axes.scatter(
                point[0],
                point[1],
                s=70,
                zorder=3,
                color=rgb_to_hex(oklab_to_rgb(paper)),
                edgecolors=GRAPHITE[2],
                linewidths=0.5,
            )
        axes.text(polar[-6, 0], polar[-6, 1] + offset, label, fontsize=8.5, style="italic", ha="center", va="center")
    runs = keyframes(stops, floor, settings["warmth"])
    far = runs[1][0].scheme.paper[0]
    for name, stop in zip(names(), stops):
        if not stop.scheme.is_dark:
            axes.axvline(stop.scheme.paper[0], color=GRAPHITE[0], linewidth=0.5, zorder=0)
            axes.text(stop.scheme.paper[0] - 0.004, 0.046, name, fontsize=9, style="italic")
    axes.axvline(far, color=SEPIA, linewidth=0.5, zorder=0)
    axes.text(far + 0.002, 0.046, "seam", fontsize=8.5, color=SEPIA, ha="right")
    axes.set(
        xlabel="paper's lightness, OKLab $L$",
        ylabel="chroma, OKLCH $C$",
        xlim=(far - 0.01, 1.01),
        ylim=(-0.004, 0.05),
    )
    axes.invert_xaxis()
    save(figure, "themes-bow.svg")


# =============================================================================
# The palette along the path
# =============================================================================

ROLES = [
    ("body text", "#1a1a1a"),
    ("heading", "#1a3a5c"),
    ("link, citation", "#4a7298"),
    ("caption", "#4a5568"),
    ("source", "#8a6d3b"),
    ("markup", "#a3a19a"),
    ("selection", "#c9dcf2"),
    ("error", "#b42318"),
    ("keyword", "#8839ef"),
    ("string", "#40a02b"),
    ("number", "#fe640b"),
]


def palette() -> None:
    """The profile's colors toned at every place along the slider: a column of chips for each
    place, on that place's paper."""
    stops, settings = load()
    count = 41
    places = linspace(0, 1, count)
    figure, axes = plt.subplots(figsize=(6.6, 3.2))
    for n, place in enumerate(places):
        chosen = at(stops, place, settings["floor"], settings["warmth"])
        paper = rgb_to_hex(oklab_to_rgb(chosen.paper))
        axes.add_patch(Rectangle((n, 0), 1.02, len(ROLES) + 0.6, color=paper, linewidth=0))
        toned = tone(asarray([hex_to_rgb(code) for _, code in ROLES]), chosen)
        for k, color in enumerate(toned):
            axes.add_patch(
                Rectangle(
                    (n + 0.2, len(ROLES) - k - 0.55),
                    0.6,
                    0.62,
                    color=rgb_to_hex(color),
                    linewidth=0,
                )
            )
    for k, (name, _) in enumerate(ROLES):
        axes.text(-0.6, len(ROLES) - k - 0.24, name, ha="right", va="center", fontsize=7.5)
    for name, stop in zip(names(), stops):
        place = stop.at
        axes.text(place * (count - 1) + 0.5, -0.55, name, ha="center", fontsize=8.5, style="italic")
    seam = keyframes(stops, settings["floor"], settings["warmth"])[0][-1].at
    axes.text(seam * (count - 1) + 0.5, len(ROLES) + 0.95, "seam", ha="center", fontsize=8, color=SEPIA)
    axes.set(xlim=(-0.2, count + 0.2), ylim=(-0.9, len(ROLES) + 1.3))
    axes.axis("off")
    save(figure, "themes-palette.svg")


# =============================================================================
# The app itself
# =============================================================================


def app(stills: Path) -> None:
    """The app's own frames at six places, the desk cropped from each, in a grid."""
    from PIL import Image, ImageDraw, ImageFont

    places = ["0.00", "0.33", "0.51", "0.53", "0.67", "1.00"]
    names = ["dark", "dusk", "before the seam", "after the seam", "dawn", "light"]
    crop = (470, 60, 1920, 1080)
    tile = (crop[2] - crop[0], crop[3] - crop[1])
    scale = 0.5
    size = (int(tile[0] * scale), int(tile[1] * scale))
    gap, label = 18, 34
    sheet = Image.new("RGB", (3 * size[0] + 2 * gap, 2 * (size[1] + label) + gap), "white")
    draw = ImageDraw.Draw(sheet)
    font = ImageFont.truetype(str(Path.home() / "Library/Fonts/texgyrepagella-regular.otf"), 22)
    for n, (place, name) in enumerate(zip(places, names)):
        frame = Image.open(stills / f"{place}.png").convert("RGB").crop(crop).resize(size, Image.LANCZOS)
        x = (n % 3) * (size[0] + gap)
        y = (n // 3) * (size[1] + label + gap)
        sheet.paste(frame, (x, y + label))
        text = f"{place}" + (f"  {name}" if name else "")
        draw.text((x + 2, y + 4), text, fill=INKED, font=font)
    path = FIGURES / "themes-app.png"
    sheet.save(path, optimize=True)
    print(path)


if __name__ == "__main__":
    style()
    plane()
    shares()
    bow()
    palette()
    if len(sys.argv) > 1:
        app(Path(sys.argv[1]))
