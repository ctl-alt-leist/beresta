"""Beresta's own theme, read from the file the app builds in, so the figures draw the path
the app takes."""

import tomllib
from pathlib import Path

from path import Stop
from tone import Scheme, scheme

THEME = Path(__file__).resolve().parents[2] / "assets" / "themes" / "beresta.toml"


def load() -> tuple[list[Stop], dict]:
    """The theme's stops, dark, soft, and light, and its settings."""
    settings = tomllib.loads(THEME.read_text())
    places = {"dark": 0.0, "soft": 0.5, "light": 1.0}
    stops = [
        Stop(at, scheme(settings[name]["paper"], settings[name]["ink"], settings[name].get("chroma", 1.0)))
        for name, at in places.items()
    ]

    return stops, settings


def stop_schemes() -> dict[str, Scheme]:
    """The three stops' schemes by name."""
    stops, _ = load()

    return dict(zip(["dark", "soft", "light"], (stop.scheme for stop in stops)))
