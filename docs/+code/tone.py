"""The tone: how a page printed in a profile's colors is shown in a scheme of paper and ink.

A profile's colors are print colors, meant for white paper. A scheme names the paper the
screen shows instead, and the ink that print's black becomes. Every print color is placed
between the two by the share of black's contrast it has on white, measured with APCA, so a
caption that is three-quarters as strong as body text in print is three-quarters as strong
in the scheme, whichever way round the scheme is. Its hue is kept, its chroma scaled by the
scheme, and the neutral it sits on takes the paper's and the ink's tint, so grays belong to
the paper they are on.
"""

from dataclasses import dataclass

from color import gamut_map, oklab_to_rgb, rgb_to_oklab, to_linear
from numpy import asarray, cbrt, clip, stack, where
from numpy.typing import NDArray

# =============================================================================
# The scheme
# =============================================================================


@dataclass(frozen=True)
class Scheme:
    """Paper and ink, in OKLab, and how print's colors are carried onto them.

    paper: what white becomes
    ink: what black becomes
    chroma: the share of each color's chroma kept
    lightness: "contrast" to keep each color's share of black's APCA contrast, or
        "linear" to place it by OKLab lightness alone, for comparison
    """

    paper: NDArray
    ink: NDArray
    chroma: float = 1.0
    lightness: str = "contrast"

    @property
    def is_dark(self) -> bool:
        """Whether its ink is lighter than its paper."""
        dark = bool(self.ink[0] > self.paper[0])

        return dark


def scheme(paper: str, ink: str, chroma: float = 1.0, lightness: str = "contrast") -> Scheme:
    """A scheme from hex codes."""
    from color import hex_to_rgb

    made = Scheme(
        paper=rgb_to_oklab(hex_to_rgb(paper)),
        ink=rgb_to_oklab(hex_to_rgb(ink)),
        chroma=chroma,
        lightness=lightness,
    )

    return made


# =============================================================================
# Contrast as a share
# =============================================================================


def strength(text_y: NDArray, paper_y: NDArray) -> NDArray:
    """APCA's contrast before its offset and its cutoff, signed by polarity, so it is smooth
    through zero: the faintest tint of a background still has a little."""
    text_y = asarray(text_y, dtype=float)
    paper_y = asarray(paper_y, dtype=float)
    normal = 1.14 * (paper_y**0.56 - text_y**0.57)
    reverse = 1.14 * (paper_y**0.65 - text_y**0.62)
    signed = where(paper_y >= text_y, normal, reverse)

    return signed


def text_y(signed: NDArray, paper_y: NDArray, is_dark: bool) -> NDArray:
    """The screen luminance of text with this signed strength on this paper: `strength`
    solved for the text."""
    signed = asarray(signed, dtype=float)
    if is_dark:
        y = clip(paper_y**0.65 - signed / 1.14, 0.0, None) ** (1 / 0.62)
    else:
        y = clip(paper_y**0.56 - signed / 1.14, 0.0, None) ** (1 / 0.57)

    return y


def gray_lightness(y: NDArray) -> NDArray:
    """The OKLab lightness of the gray whose APCA screen luminance is `y`."""
    value = clip(asarray(y), 0.0, 1.0) ** (1 / 2.4)
    lightness = cbrt(to_linear(value))

    return lightness


def gray_y(lightness: NDArray) -> NDArray:
    """The APCA screen luminance of the gray of OKLab lightness `lightness`."""
    from color import from_linear

    value = from_linear(clip(asarray(lightness), 0.0, 1.0) ** 3)
    y = clip(value, 0.0, 1.0) ** 2.4

    return y


# =============================================================================
# The tone
# =============================================================================


def strength_in(text_y: NDArray, paper_y: NDArray, is_dark: bool) -> NDArray:
    """`strength` in the polarity `is_dark` names, whichever of the two is lighter."""
    if is_dark:
        signed = 1.14 * (paper_y**0.65 - asarray(text_y) ** 0.62)
    else:
        signed = 1.14 * (paper_y**0.56 - asarray(text_y) ** 0.57)

    return signed


def depth(rgb: NDArray, mode: str) -> NDArray:
    """How far toward black each print color stands from white paper: 0 for white, 1 for
    black, by its gray's share of black's contrast, or by lightness alone."""
    lightness = rgb_to_oklab(rgb)[..., 0]
    if mode == "contrast":
        share = strength(gray_y(lightness), 1.0) / strength(0.0, 1.0)
    else:
        share = 1.0 - lightness

    return clip(share, 0.0, 1.0)


def tone_lab(rgb: NDArray, chosen: Scheme) -> NDArray:
    """The OKLab colors print's `rgb` become in the scheme, before the gamut is minded."""
    rgb = asarray(rgb, dtype=float)
    lab = rgb_to_oklab(rgb)
    share = depth(rgb, chosen.lightness)
    paper_l, ink_l = chosen.paper[0], chosen.ink[0]
    if chosen.lightness == "contrast":
        # From the paper's own strength, which APCA's unequal exponents leave a little off
        # zero, to the ink's, in the scheme's polarity.
        paper_y = gray_y(paper_l)
        bare = strength_in(paper_y, paper_y, chosen.is_dark)
        full = strength_in(gray_y(ink_l), paper_y, chosen.is_dark)
        lightness = gray_lightness(text_y(bare + share * (full - bare), paper_y, chosen.is_dark))
        along = (lightness - paper_l) / (ink_l - paper_l)
    else:
        lightness = paper_l + share * (ink_l - paper_l)
        along = share
    along = clip(along, 0.0, 1.0)[..., None]
    tint = (1 - along) * chosen.paper[1:] + along * chosen.ink[1:]
    ab = chosen.chroma * lab[..., 1:] + tint
    toned = stack([lightness, ab[..., 0], ab[..., 1]], axis=-1)

    return toned


def tone(rgb: NDArray, chosen: Scheme) -> NDArray:
    """The sRGB colors print's `rgb` become in the scheme."""
    toned = oklab_to_rgb(gamut_map(tone_lab(rgb, chosen)))

    return toned


def tone_image(pixels: NDArray, chosen: Scheme) -> NDArray:
    """An image of print, toned: rows by columns by RGB in [0, 255], through a lookup of
    33 steps a side, as the app tones its pictures."""
    from scipy.ndimage import map_coordinates

    side = 33
    grid = asarray([[[(r, g, b) for b in range(side)] for g in range(side)] for r in range(side)], dtype=float) / (
        side - 1
    )
    table = tone(grid, chosen)
    position = pixels[..., :3].astype(float) / 255 * (side - 1)
    coordinates = [position[..., n] for n in range(3)]
    channels = [map_coordinates(table[..., c], coordinates, order=1) for c in range(3)]
    toned = (clip(stack(channels, axis=-1), 0, 1) * 255).round().astype("uint8")

    return toned
