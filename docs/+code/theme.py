"""Beresta's own theme, read from the file the app builds in, so the figures draw the path
the app takes."""

import tomllib
from pathlib import Path

from path import Stop
from tone import Scheme, scheme

THEME = Path(__file__).resolve().parents[2] / "assets" / "themes" / "beresta.toml"


def load() -> tuple[list[Stop], dict]:
    """The theme's stops, from dark to light and placed evenly along the slider, and its
    settings."""
    settings = tomllib.loads(THEME.read_text())
    listed = settings["stops"]
    last = max(len(listed) - 1, 1)
    stops = [
        Stop(n / last, scheme(stop["paper"], stop["ink"], stop.get("chroma", 1.0))) for n, stop in enumerate(listed)
    ]

    return stops, settings


def names() -> list[str]:
    """The stops' names, in their order, as the card labels them."""
    _, settings = load()

    return [stop["name"].lower() for stop in settings["stops"]]


def stop_schemes() -> dict[str, Scheme]:
    """The stops' schemes by name."""
    stops, _ = load()

    return dict(zip(names(), (stop.scheme for stop in stops)))
