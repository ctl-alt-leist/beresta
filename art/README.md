# Art

Beresta's artwork, made in code so it can be made again and improved. This folder is its own
uv project, apart from the app's, so drawing never adds to what the app needs.

## The birch-bark letter

Beresta is the Russian word for birch bark, and the medieval city of Novgorod wrote its letters
on it: a sheet of inner bark, the letters scratched in with a stylus. `birch_bark.py` draws one
such letter in ink with [morphis](https://pypi.org/project/morphis/). The bark is painted as a
texture and a height: its color, mottled and banded, the fine grain, the dark lenticels, the
scratched letters, and a ragged edge. A morphis `Patch` lays that onto a curled, slightly
twisted sheet, which an ink `Sketch` draws from the icon's angle, a raking light bringing out
the scratches, and a pen tracing each scratch and the sheet's edge.

The letter reads мышлю, тѣмь же пишу, Old East Slavic for "I think, therefore I write", in
the early Cyrillic of the birch-bark letters. Ы is written ЪІ.

```bash
cd art
uv run python birch_bark.py
```

It writes two pictures:

- `birch-bark.png`, the drawing;
- `birch-bark-desk.png`, the same drawing softened and laid faintly into the app's desk color,
  to sit behind the app with no note open.

Everything that shapes them, from the words and the bark's palette to the bend, the view and the
background's strength, is in `birch-bark.toml`. Each background there is a name and a color,
so a theme's own background is one more entry.
