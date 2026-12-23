"""Color science for Beresta's themes: sRGB, OKLab and OKLCH, contrast, and gamut.

Every function takes and returns numpy arrays whose last axis is the three components, so
one call converts a single color or a whole image. sRGB components are in [0, 1].

OKLab is Björn Ottosson's perceptual space (2020): L is lightness from 0 (black) to 1
(white), and a and b are the green-red and blue-yellow opponent axes. OKLCH is the same
space in polar form, C the chroma and h the hue angle in degrees. Contrast is measured two
ways: the WCAG 2 ratio of relative luminances, and APCA, the Accessible Perceptual
Contrast Algorithm (0.0.98G-4g), whose Lc is signed by polarity, positive for dark text on
light paper and negative for light text on dark.
"""

from numpy import (
    arctan2,
    asarray,
    cbrt,
    clip,
    cos,
    degrees,
    hypot,
    radians,
    sin,
    stack,
    where,
)
from numpy.typing import NDArray

# =============================================================================
# sRGB and OKLab
# =============================================================================

LINEAR_TO_LMS = asarray(
    [
        [0.4122214708, 0.5363325363, 0.0514459929],
        [0.2119034982, 0.6806995451, 0.1073969566],
        [0.0883024619, 0.2817188376, 0.6299787005],
    ]
)
LMS_TO_OKLAB = asarray(
    [
        [0.2104542553, 0.7936177850, -0.0040720468],
        [1.9779984951, -2.4285922050, 0.4505937099],
        [0.0259040371, 0.7827717662, -0.8086757660],
    ]
)
OKLAB_TO_LMS = asarray(
    [
        [1.0, 0.3963377774, 0.2158037573],
        [1.0, -0.1055613458, -0.0638541728],
        [1.0, -0.0894841775, -1.2914855480],
    ]
)
LMS_TO_LINEAR = asarray(
    [
        [4.0767416621, -3.3077115913, 0.2309699292],
        [-1.2684380046, 2.6097574011, -0.3413193965],
        [-0.0041960863, -0.7034186147, 1.7076147010],
    ]
)


def hex_to_rgb(code: str) -> NDArray:
    """'#rrggbb' as sRGB in [0, 1]."""
    value = code.lstrip("#")
    rgb = asarray([int(value[2 * n : 2 * n + 2], 16) / 255 for n in range(3)])

    return rgb


def rgb_to_hex(rgb: NDArray) -> str:
    """sRGB in [0, 1] as '#rrggbb', clipped into the cube."""
    channels = (clip(asarray(rgb), 0.0, 1.0) * 255).round().astype(int)
    code = "#" + "".join(f"{channel:02x}" for channel in channels)

    return code


def to_linear(rgb: NDArray) -> NDArray:
    """sRGB's transfer function undone."""
    rgb = asarray(rgb, dtype=float)
    linear = where(rgb <= 0.04045, rgb / 12.92, ((rgb + 0.055) / 1.055) ** 2.4)

    return linear


def from_linear(linear: NDArray) -> NDArray:
    """sRGB's transfer function applied."""
    linear = asarray(linear, dtype=float)
    safe = clip(linear, 0.0, None)
    rgb = where(linear <= 0.0031308, 12.92 * linear, 1.055 * safe ** (1 / 2.4) - 0.055)

    return rgb


def rgb_to_oklab(rgb: NDArray) -> NDArray:
    """sRGB to OKLab."""
    lms = to_linear(rgb) @ LINEAR_TO_LMS.T
    lab = cbrt(lms) @ LMS_TO_OKLAB.T

    return lab


def oklab_to_linear(lab: NDArray) -> NDArray:
    """OKLab to linear sRGB, unclipped, so a color outside the gamut shows as a component
    outside [0, 1]."""
    lms = (asarray(lab) @ OKLAB_TO_LMS.T) ** 3
    linear = lms @ LMS_TO_LINEAR.T

    return linear


def oklab_to_rgb(lab: NDArray) -> NDArray:
    """OKLab to sRGB, clipped into the cube."""
    rgb = clip(from_linear(oklab_to_linear(lab)), 0.0, 1.0)

    return rgb


def oklab_to_oklch(lab: NDArray) -> NDArray:
    """OKLab to OKLCH, the hue in degrees."""
    lab = asarray(lab)
    lch = stack(
        [lab[..., 0], hypot(lab[..., 1], lab[..., 2]), degrees(arctan2(lab[..., 2], lab[..., 1])) % 360],
        axis=-1,
    )

    return lch


def oklch_to_oklab(lch: NDArray) -> NDArray:
    """OKLCH to OKLab."""
    lch = asarray(lch)
    angle = radians(lch[..., 2])
    lab = stack([lch[..., 0], lch[..., 1] * cos(angle), lch[..., 1] * sin(angle)], axis=-1)

    return lab


def in_gamut(lab: NDArray, tolerance: float = 1e-4) -> NDArray:
    """Whether each OKLab color is inside the sRGB cube."""
    linear = oklab_to_linear(lab)
    inside = ((linear >= -tolerance) & (linear <= 1 + tolerance)).all(axis=-1)

    return inside


def gamut_map(lab: NDArray, steps: int = 16) -> NDArray:
    """Brings each OKLab color into sRGB by lowering its chroma at its own lightness and
    hue, the least change that keeps both, found by bisection."""
    lab = asarray(lab, dtype=float)
    lightness = clip(lab[..., :1], 0.0, 1.0)
    chroma = lab[..., 1:]
    low = 0.0 * lab[..., 0]
    high = 1.0 + low
    fits = in_gamut(lab)
    for _ in range(steps):
        middle = 0.5 * (low + high)
        trial = stack([lightness[..., 0], *(middle * chroma[..., n] for n in range(2))], axis=-1)
        inside = in_gamut(trial)
        low = where(inside, middle, low)
        high = where(inside, high, middle)
    scale = where(fits, 1.0, low)
    mapped = stack([lightness[..., 0], scale * chroma[..., 0], scale * chroma[..., 1]], axis=-1)

    return mapped


# =============================================================================
# Contrast
# =============================================================================


def luminance(rgb: NDArray) -> NDArray:
    """WCAG's relative luminance."""
    linear = to_linear(rgb)
    y = linear @ asarray([0.2126, 0.7152, 0.0722])

    return y


def wcag(text: NDArray, paper: NDArray) -> NDArray:
    """WCAG 2's contrast ratio, from 1 to 21, the same either way round."""
    first = luminance(text) + 0.05
    second = luminance(paper) + 0.05
    ratio = where(first > second, first / second, second / first)

    return ratio


def apca_y(rgb: NDArray) -> NDArray:
    """APCA's screen luminance: a simple 2.4 power, then a soft clamp near black."""
    rgb = clip(asarray(rgb, dtype=float), 0.0, 1.0)
    y = rgb**2.4 @ asarray([0.2126729, 0.7151522, 0.0721750])
    clamped = where(y < 0.022, y + (0.022 - clip(y, None, 0.022)) ** 1.414, y)

    return clamped


def apca_from_y(text_y: NDArray, paper_y: NDArray) -> NDArray:
    """APCA's Lc from the two screen luminances."""
    text_y = asarray(text_y, dtype=float)
    paper_y = asarray(paper_y, dtype=float)
    normal = 1.14 * (paper_y**0.56 - text_y**0.57)
    reverse = 1.14 * (paper_y**0.65 - text_y**0.62)
    lc = where(
        paper_y > text_y,
        where(normal < 0.1, 0.0, 100 * (normal - 0.027)),
        where(reverse > -0.1, 0.0, 100 * (reverse + 0.027)),
    )

    return lc


def apca(text: NDArray, paper: NDArray) -> NDArray:
    """APCA's Lc of `text` on `paper`: positive for dark on light, negative for light on
    dark. About 90 is ideal for body text, 75 the least for it, 60 for larger text."""
    lc = apca_from_y(apca_y(text), apca_y(paper))

    return lc


def apca_text_y(lc: NDArray, paper_y: NDArray) -> NDArray:
    """The screen luminance of text that has contrast `lc` against paper of `paper_y`: APCA
    solved for the text, in whichever polarity the sign of `lc` names."""
    lc = asarray(lc, dtype=float)
    paper_y = asarray(paper_y, dtype=float)
    normal = clip(paper_y**0.56 - (lc / 100 + 0.027) / 1.14, 0.0, None) ** (1 / 0.57)
    reverse = clip(paper_y**0.65 - (lc / 100 - 0.027) / 1.14, 0.0, None) ** (1 / 0.62)
    y = where(lc >= 0, normal, reverse)

    return y


# =============================================================================
# White points
# =============================================================================


def planck_xy(kelvin: float) -> NDArray:
    """The chromaticity of a black body at `kelvin`, by Kim et al.'s cubic fit to the
    Planckian locus (1667 K to 25000 K)."""
    t = float(kelvin)
    if t <= 4000:
        x = -0.2661239e9 / t**3 - 0.2343589e6 / t**2 + 0.8776956e3 / t + 0.179910
    else:
        x = -3.0258469e9 / t**3 + 2.1070379e6 / t**2 + 0.2226347e3 / t + 0.240390
    if t <= 2222:
        y = -1.1063814 * x**3 - 1.34811020 * x**2 + 2.18555832 * x - 0.20219683
    elif t <= 4000:
        y = -0.9549476 * x**3 - 1.37418593 * x**2 + 2.09137015 * x - 0.16748867
    else:
        y = 3.0817580 * x**3 - 5.87338670 * x**2 + 3.75112997 * x - 0.37001483
    xy = asarray([x, y])

    return xy


XYZ_TO_LINEAR = asarray(
    [
        [3.2404542, -1.5371385, -0.4985314],
        [-0.9692660, 1.8760108, 0.0415560],
        [0.0556434, -0.2040259, 1.0572252],
    ]
)


def white(kelvin: float) -> NDArray:
    """The sRGB color of white light at `kelvin`, scaled so its brightest channel is 1."""
    x, y = planck_xy(kelvin)
    xyz = asarray([x / y, 1.0, (1 - x - y) / y])
    linear = XYZ_TO_LINEAR @ xyz
    linear = linear / linear.max()
    rgb = from_linear(linear)

    return rgb
