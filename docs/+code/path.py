"""The path from dark to light: a scheme for every place on the slider.

A theme names schemes at three stops, dark at 0, soft at 1/2, and light at 1. Between two
stops of the same polarity the path is a smooth curve through them, each of paper's and
ink's OKLab coordinates and the chroma drawn by a monotone cubic. Between two stops of
opposite polarity it cannot be continuous: paper's lightness minus ink's changes sign, so a
continuous path would pass a place where the two are equally light and nothing could be
read. There the path has a seam. Each side runs from its stop toward the other's paper for
as long as its own ink stays legible on it, at least `FLOOR` of APCA contrast, and the
writer crosses the seam from the last legible scheme of one polarity to the first of the
other.
"""

from dataclasses import dataclass, replace
from itertools import pairwise

from color import apca, oklab_to_oklch, oklab_to_rgb, oklch_to_oklab
from numpy import asarray, clip, diff, sign, zeros_like
from numpy.linalg import norm
from numpy.typing import NDArray
from tone import Scheme

FLOOR = 75.0  # the least APCA contrast body text keeps anywhere along the path


@dataclass(frozen=True)
class Stop:
    """A scheme at a place on the slider."""

    at: float
    scheme: Scheme


def contrast(chosen: Scheme) -> float:
    """The APCA contrast of the scheme's ink on its paper, unsigned."""
    lc = abs(float(apca(oklab_to_rgb(chosen.ink), oklab_to_rgb(chosen.paper))))

    return lc


WARMTH = 0.045  # how far the paper bows into its hue between two stops: OKLCH chroma


def polar(lab: NDArray) -> NDArray:
    """OKLab as lightness, chroma, and hue in degrees."""
    return oklab_to_oklch(lab)


def bowed(first: NDArray, second: NDArray, share: float, warmth: float) -> NDArray:
    """The paper `share` of the way from `first` to `second`, both OKLab: lightness and
    chroma straight, hue the way round that is shorter, taken from whichever has one when
    the other is a gray, and chroma raised by a parabola that peaks halfway, as tall as
    `warmth` times the lightness crossed, so a paper dimming toward another passes through
    warm tones and never through dull gray."""
    one, two = polar(first), polar(second)
    hue_one = one[2] if one[1] > GRAY else two[2]
    hue_two = two[2] if two[1] > GRAY else hue_one
    turn = (hue_two - hue_one + 180) % 360 - 180
    lightness = (1 - share) * one[0] + share * two[0]
    chroma = (1 - share) * one[1] + share * two[1]
    chroma += 4 * share * (1 - share) * warmth * abs(two[0] - one[0])
    hue = hue_one + share * turn
    lab = oklch_to_oklab(asarray([lightness, chroma, hue]))

    return lab


GRAY = 0.004  # chroma below which a color has no hue worth keeping


def toward(start: Scheme, other: Scheme, share: float, warmth: float = WARMTH) -> Scheme:
    """`start` with its paper moved `share` of the way to `other`'s along the bowed path, its
    ink and chroma kept."""
    paper = bowed(start.paper, other.paper, share, warmth)

    return replace(start, paper=paper)


def edge(start: Scheme, other: Scheme, floor: float = FLOOR, warmth: float = WARMTH) -> Scheme:
    """The last scheme on the way from `start` toward `other`'s paper whose ink is still
    legible: the side of the seam that belongs to `start`."""
    low, high = 0.0, 1.0
    for _ in range(40):
        middle = 0.5 * (low + high)
        if contrast(toward(start, other, middle, warmth)) >= floor:
            low = middle
        else:
            high = middle
    reached = toward(start, other, low, warmth)

    return reached


def keyframes(stops: list[Stop], floor: float = FLOOR, warmth: float = WARMTH) -> list[list[Stop]]:
    """The stops grouped into runs of one polarity, each run ending, where the next is of
    the other polarity, at its edge, the seam between the two stops where the slider keeps
    one pace across it."""
    runs = [[stops[0]]]
    for before, after in pairwise(stops):
        if before.scheme.is_dark == after.scheme.is_dark:
            runs[-1].append(after)
        else:
            # The seam falls where the slider keeps one pace across it: in proportion to
            # how far each side's paper travels to it.
            near = edge(before.scheme, after.scheme, floor, warmth)
            far = edge(after.scheme, before.scheme, floor, warmth)
            before_travel = float(norm(near.paper - before.scheme.paper))
            after_travel = float(norm(after.scheme.paper - far.paper))
            share = before_travel / (before_travel + after_travel)
            seam = before.at + share * (after.at - before.at)
            runs[-1].append(Stop(seam, near))
            runs.append([Stop(seam, far), after])

    return runs


def slopes(x: NDArray, y: NDArray) -> NDArray:
    """Fritsch and Carlson's tangents for a monotone cubic through the points: no overshoot,
    so a coordinate that rises from stop to stop never dips between them."""
    secants = diff(y) / diff(x)
    tangents = zeros_like(y)
    tangents[0], tangents[-1] = secants[0], secants[-1]
    for n in range(1, len(y) - 1):
        left, right = secants[n - 1], secants[n]
        if sign(left) == sign(right) and left != 0:
            tangents[n] = 3 * (left + right) / ((2 * right + left) / left + (right + 2 * left) / right)

    return tangents


def hermite(x: NDArray, y: NDArray, at: float) -> float:
    """The monotone cubic through the points, at `at`."""
    tangents = slopes(x, y)
    n = int(clip((x <= at).sum() - 1, 0, len(x) - 2))
    width = x[n + 1] - x[n]
    u = (at - x[n]) / width
    value = (
        (2 * u**3 - 3 * u**2 + 1) * y[n]
        + (u**3 - 2 * u**2 + u) * width * tangents[n]
        + (-2 * u**3 + 3 * u**2) * y[n + 1]
        + (u**3 - u**2) * width * tangents[n + 1]
    )

    return float(value)


def at(stops: list[Stop], place: float, floor: float = FLOOR, warmth: float = WARMTH) -> Scheme:
    """The scheme at `place` along the path through `stops`: within a run of one polarity,
    a monotone cubic carries the place to a share between neighboring keyframes, so the
    pace eases through each stop, and the paper and ink move between them along the bowed
    path."""
    runs = keyframes(stops, floor, warmth)
    run = next((run for run in runs if place <= run[-1].at), runs[-1])
    if len(run) == 1:
        found = run[0].scheme
    else:
        x = asarray([stop.at for stop in run])
        index = asarray([float(n) for n in range(len(run))])
        position = hermite(x, index, float(clip(place, x[0], x[-1])))
        n = int(clip(position // 1, 0, len(run) - 2))
        share = float(clip(position - n, 0.0, 1.0))
        first, second = run[n].scheme, run[n + 1].scheme
        found = replace(
            first,
            paper=bowed(first.paper, second.paper, share, warmth),
            ink=bowed(first.ink, second.ink, share, 0.0),
            chroma=(1 - share) * first.chroma + share * second.chroma,
        )

    return found
