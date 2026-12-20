"""Draws the documents' diagrams as SVG into docs/+figures, in one palette that reads on light and dark pages.

Run it with `uv run python tools/figures.py` after changing a diagram here. Text is a muted gray, the main flow a muted blue,
what comes back a muted red, and nothing has a background, so GitHub's light and dark themes and beresta's pages all show
the same figure. sync-flow.svg is drawn by hand in the same palette.
"""

import itertools
from pathlib import Path
from textwrap import wrap
from xml.sax.saxutils import escape

OUT = Path(__file__).resolve().parents[1] / "docs" / "+figures"

INK = "#6e7781"
LINE = "#8c959f"
BLUE = "#4a7ab5"
RED = "#b5574b"
SERIF = "Charter, 'Iowan Old Style', Georgia, 'Times New Roman', serif"
MONO = "Menlo, Consolas, 'DejaVu Sans Mono', monospace"

TITLE = 14  # a box's title, in mono
BODY = 13  # a box's description, in serif
SERIF_WIDTH = 0.5  # of the size, for wrapping
LEAD = 17


class Figure:
    def __init__(self, width, height):
        self.width, self.height = width, height
        self.parts = []

    def add(self, text):
        self.parts.append(text)

    def text(
        self,
        x,
        y,
        words,
        size=BODY,
        color=INK,
        anchor="start",
        family=None,
        weight=None,
        italic=False,
    ):
        family = f' font-family="{family}"' if family else ""
        weight = f' font-weight="{weight}"' if weight else ""
        style = ' font-style="italic"' if italic else ""
        self.add(
            f'<text x="{x:.0f}" y="{y:.0f}" font-size="{size}" fill="{color}" text-anchor="{anchor}"'
            f"{family}{weight}{style}>{escape(words)}</text>"
        )

    def lines(self, x, y, lines, size=BODY, color=INK, anchor="start", italic=False):
        for n, line in enumerate(lines):
            self.text(x, y + n * LEAD, line, size, color, anchor, italic=italic)

    def box(self, x, y, w, title, body="", accent=INK, tinted=True):
        """A box: a title in mono, its description wrapped beneath; returns its height."""
        chars = int((w - 28) / (BODY * SERIF_WIDTH))
        lines = wrap(body, chars) if body else []
        h = 22 + TITLE + (8 + LEAD * len(lines) if lines else 0)
        fill = f'fill="{LINE}" fill-opacity="0.10"' if tinted else 'fill="none"'
        self.add(
            f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="6" {fill} stroke="{LINE}" stroke-width="1.2"/>'
        )
        self.text(x + 14, y + 11 + TITLE, title, TITLE, accent, family=MONO)
        self.lines(x + 14, y + 11 + TITLE + 8 + 13, lines)

        return h

    def frame(self, x, y, w, h, label):
        self.add(
            f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="10" fill="none" stroke="{LINE}" '
            f'stroke-width="1.2" stroke-dasharray="5 4"/>'
        )
        self.text(x + 16, y + 24, label, 13, INK, italic=True)

    def arrow(self, points, color=BLUE, both=False, dashed=False):
        path = " ".join(
            f"{'M' if n == 0 else 'L'} {x:.0f} {y:.0f}" for n, (x, y) in enumerate(points)
        )
        marker = "red" if color == RED else "blue" if color == BLUE else "ink"
        start = f' marker-start="url(#{marker})"' if both else ""
        dash = ' stroke-dasharray="4 3"' if dashed else ""
        self.add(
            f'<path d="{path}" fill="none" stroke="{color}" stroke-width="1.6"{dash}{start} '
            f'marker-end="url(#{marker})"/>'
        )

    def write(self, name):
        markers = "".join(
            f'<marker id="{key}" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" '
            f'orient="auto-start-reverse"><path d="M 0 0 L 10 5 L 0 10 z" fill="{color}"/></marker>'
            for key, color in [("blue", BLUE), ("red", RED), ("ink", LINE)]
        )
        svg = (
            f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {self.width} {self.height}" '
            f'width="{self.width}" height="{self.height}" font-family="{SERIF}">\n'
            f"<defs>{markers}</defs>\n" + "\n".join(self.parts) + "\n</svg>\n"
        )
        (OUT / name).write_text(svg)


def stack(figure, x, y, w, boxes, gap=34):
    """Boxes one under another; returns each one's (top, height)."""
    placed = []
    for title, body in boxes:
        h = figure.box(x, y, w, title, body)
        placed.append((y, h))
        y += h + gap

    return placed


def down(figure, x, placed, color=BLUE):
    for (top, h), (next_top, _) in itertools.pairwise(placed):
        figure.arrow([(x, top + h + 2), (x, next_top - 3)], color)


# ============================================================================
# The pipeline, in brief
# ============================================================================


def pipeline():
    stages = [
        ("files", ["the notes"]),
        ("project", ["which files,", "their order", "and roles"]),
        ("format", ["a syntax tree", "with spans"]),
        ("model", ["typed blocks", "and inlines"]),
        ("resolution", ["numbers,", "references,", "citations, assets"]),
        ("layout", ["lines, figures,", "pages"]),
        ("render", ["the screen,", "the PDF"]),
    ]
    w, gap = 112, 30
    figure = Figure(20 + len(stages) * w + (len(stages) - 1) * gap + 20, 150)
    for n, (name, notes) in enumerate(stages):
        x = 20 + n * (w + gap)
        figure.add(
            f'<rect x="{x}" y="20" width="{w}" height="40" rx="6" fill="{LINE}" fill-opacity="0.10" '
            f'stroke="{LINE}" stroke-width="1.2"/>'
        )
        figure.text(x + w / 2, 45, name, TITLE, BLUE, "middle", family=MONO)
        figure.lines(x + w / 2, 86, notes, 12.5, INK, "middle")
        if n > 0:
            figure.arrow([(x - gap + 2, 40), (x - 3, 40)])
    figure.write("pipeline.svg")


# ============================================================================
# From a note to the PDF
# ============================================================================


def build():
    figure = Figure(960, 1000)
    left, right, lw, rw = 50, 510, 400, 400
    h = figure.box(
        left, 20, lw, "project folder", "the notes, +document.toml, +figures/", tinted=False
    )
    figure.box(
        right, 20, rw, ".beresta/ profile and defaults", "fonts, sizes, spacing", tinted=False
    )
    top = 20 + h + 40

    columns = [
        ("project/", "find the project and its notes in order: parts, chapters, sections"),
        (
            "format/",
            (
                "read each note's markdown: headings, paragraphs, lists, figures, citations, links; "
                "math is kept as raw LaTeX, not read yet"
            ),
        ),
        ("model/", "one document tree: numbering, references, footnotes, equations"),
        ("layout/flow", "walk the tree, and set text into lines and pages"),
    ]
    placed = stack(figure, left, top + 50, lw, columns)
    down(figure, left + lw / 2, placed)
    figure.arrow([(left + lw / 2, 20 + h + 2), (left + lw / 2, placed[0][0] - 3)])

    flow_top, flow_h = placed[-1]
    helpers = [
        (
            "layout/text",
            "shape the text with the text font; break it into lines (total fit, hyphenation)",
        ),
        (
            "tex/",
            "the LaTeX reader: row gaps, align into align*, then the commands parsed into the math tree",
        ),
        (
            "math/layout",
            (
                "independent of the syntax: the math font's MATH table for sizes, shifts, and gaps; TeX's spacing; "
                "grown delimiters; scripts placed by the ink"
            ),
        ),
    ]
    helper = stack(figure, right, flow_top, rw, helpers, gap=48)
    (text_top, _text_h), (tex_top, tex_h), (math_top, math_h) = helper

    # The profile reaches the flow.
    profile_x = right + rw / 2
    figure.arrow(
        [
            (profile_x, 20 + h + 2),
            (profile_x, flow_top - 28),
            (left + lw - 40, flow_top - 28),
            (left + lw - 40, flow_top - 3),
        ],
        INK,
    )
    # Paragraph text, and math, go out to their helpers.
    figure.arrow([(left + lw + 2, text_top + 24), (right - 3, text_top + 24)])
    figure.text((left + lw + right) / 2, text_top + 17, "text", 12.5, INK, "middle", italic=True)
    figure.arrow(
        [
            (left + lw + 2, flow_top + flow_h - 12),
            (left + lw + 30, flow_top + flow_h - 12),
            (left + lw + 30, tex_top + 24),
            (right - 3, tex_top + 24),
        ]
    )
    figure.text(left + lw + 36, tex_top + 18 - 30, "math", 12.5, INK, italic=True)
    figure.arrow([(profile_x, tex_top + tex_h + 2), (profile_x, math_top - 3)])
    figure.text(
        profile_x + 10,
        (tex_top + tex_h + math_top) / 2 + 5,
        "the math tree",
        12.5,
        INK,
        italic=True,
    )
    # The math box comes back to the flow.
    back = math_top + math_h / 2
    figure.arrow(
        [(right - 2, back), (left + lw - 60, back), (left + lw - 60, flow_top + flow_h + 3)], RED
    )
    figure.lines(
        left + 60,
        back - 20,
        ["the math box: a word in", "its line, or a display,", "centered and numbered"],
        12.5,
        RED,
        italic=True,
    )

    pages_top = math_top + math_h + 40
    later = stack(
        figure,
        left,
        pages_top,
        lw,
        [
            (
                "layout/pages",
                "pages of placed items: glyph runs, rules, images; figures float, widows and orphans kept",
            ),
            ("render/pdf", "write the PDF, with its fonts' subsets embedded, and its images"),
        ],
    )
    down(figure, left + lw / 2, later)
    figure.arrow([(left + 30, flow_top + flow_h + 2), (left + 30, pages_top - 3)])
    end = later[-1][0] + later[-1][1]
    figure.frame(30, top, 900, end + 24 - top, "the beresta engine")
    figure.arrow([(left + lw / 2, end + 2), (left + lw / 2, end + 60)])
    figure.text(
        left + lw / 2,
        end + 82,
        "the PDF, written beside what was built",
        13.5,
        INK,
        "middle",
        italic=True,
    )
    figure.height = end + 100
    figure.write("build.svg")


# ============================================================================
# Keeping history and syncing
# ============================================================================


def history():
    figure = Figure(960, 1000)
    left, lw = 70, 430
    h = figure.box(
        left,
        20,
        lw,
        "project folder",
        "the editor, Helix, scripts, and Finder all write here",
        tinted=False,
    )
    top = 20 + h + 40
    stages = [
        (
            "scan/",
            (
                "walk the folder; the path rule says what is shared (content, + paths, profiles; never _ or hidden); "
                "size and time against the index pick what to read; changed files are hashed into blobs"
            ),
        ),
        (
            "History::record",
            (
                "a snapshot of every path's blob; a revision naming it and its parent, appended to this device's log, "
                "or joined to the open revision while it is recent, unnamed, and unsent"
            ),
        ),
        (".beresta/history/", "objects/, logs/, index, sent, conflicts, home.toml, lock"),
        (
            "History::take",
            (
                "for each other device's head: already ours, nothing; ahead of ours, take its state; apart from ours, "
                "merge from the common ancestor, path by path, text by line, with overlaps kept as conflicts"
            ),
        ),
        (
            "History::apply",
            (
                "write what changed into the folder, each file atomically; a file changed since the scan is merged "
                "with what arrives, never replaced"
            ),
        ),
        (
            "send",
            "revisions not yet sent, parents first, with the blobs their parents lacked; then the log",
        ),
    ]
    placed = stack(figure, left, top + 50, lw, stages)
    down(figure, left + lw / 2, placed[:3])
    down(figure, left + lw / 2, placed[3:5], RED)
    down(figure, left + lw / 2, placed[4:])
    figure.arrow([(left + lw / 2, 20 + h + 2), (left + lw / 2, placed[0][0] - 3)])
    end = placed[-1][0] + placed[-1][1]
    figure.frame(40, top, 490, end + 24 - top, "the beresta engine: history/")

    # Storage, beside the engine.
    store_top, _store_h = placed[2]
    sx, sw = 690, 240
    sy, sh = store_top, end - store_top
    figure.add(
        f'<rect x="{sx}" y="{sy}" width="{sw}" height="{sh}" rx="6" fill="{LINE}" fill-opacity="0.10" '
        f'stroke="{LINE}" stroke-width="1.2"/>'
    )
    figure.text(sx + 14, sy + 25, "storage", TITLE, INK, family=MONO)
    figure.lines(sx + 14, sy + 50, ["objects/ab/cdef…", "logs/<device>"], 12.5, INK)
    figure.lines(
        sx + 14, sy + 94, ["a synced folder today;", "later S3 and WebDAV"], 12.5, INK, italic=True
    )

    take_top, _ = placed[3]
    receive = take_top - 17
    figure.arrow(
        [(sx - 2, receive), (left + lw / 2 + 40, receive), (left + lw / 2 + 40, take_top - 3)], RED
    )
    figure.lines(
        552,
        receive - 44,
        ["other devices' logs,", "then the objects", "they need"],
        12.5,
        RED,
        italic=True,
    )
    send_top, send_h = placed[5]
    figure.arrow([(left + lw + 2, send_top + send_h / 2), (sx - 3, send_top + send_h / 2)])
    figure.lines(
        552, send_top + send_h / 2 - 30, ["this device's", "revisions"], 12.5, BLUE, italic=True
    )

    # What is applied goes back into the folder.
    apply_top, apply_h = placed[4]
    figure.arrow(
        [
            (left - 2, apply_top + apply_h / 2),
            (left - 45, apply_top + apply_h / 2),
            (left - 45, 20 + h / 2),
            (left - 3, 20 + h / 2),
        ],
        RED,
    )
    figure.height = end + 44
    figure.write("history.svg")


# ============================================================================
# Development
# ============================================================================


def change():
    figure = Figure(700, 560)
    main_x = 50
    figure.text(main_x, 30, "main", TITLE, BLUE, "middle", family=MONO)

    h = figure.box(110, 60, 300, "git switch -c <the-work>", "a branch named for the work")
    figure.arrow([(main_x + 2, 60 + h / 2), (107, 60 + h / 2)])

    row = 60 + h + 50
    steps = [("edit", 110, 110), ("make test", 270, 140), ("make lint", 460, 140)]
    heights = [figure.box(x, row, w, name) for name, x, w in steps]
    figure.arrow([(160, 60 + h + 2), (160, row - 3)])
    for (_, x, w), (_, next_x, _) in itertools.pairwise(steps):
        figure.arrow([(x + w + 2, row + heights[0] / 2), (next_x - 3, row + heights[0] / 2)])
    bottom = row + heights[0]
    figure.arrow(
        [(530, bottom + 2), (530, bottom + 30), (165, bottom + 30), (165, bottom + 3)], RED
    )
    figure.text(350, bottom + 48, "not yet", 12.5, RED, "middle", italic=True)

    fold = bottom + 80
    h = figure.box(110, fold, 300, "fold the commits", "into a few, each saying why")
    figure.arrow([(600, bottom + 2), (600, fold + h / 2), (413, fold + h / 2)])
    merge = fold + h + 34
    h2 = figure.box(
        110, merge, 300, "git merge --ff-only", "onto main, so its history is the branch's"
    )
    figure.arrow([(260, fold + h + 2), (260, merge - 3)])
    figure.arrow([(107, merge + h2 / 2), (main_x + 3, merge + h2 / 2)])

    out = merge + h2 + 40
    h3 = figure.box(110, out, 250, "make install-app", "the Mac")
    figure.box(400, out, 250, "Xcode ▸ Run", "the iPad")
    figure.arrow([(main_x + 2, out + h3 / 2), (107, out + h3 / 2)])
    figure.arrow(
        [
            (main_x + 2, out + h3 + 16),
            (380, out + h3 + 16),
            (380, out + h3 / 2),
            (397, out + h3 / 2),
        ]
    )
    figure.height = out + h3 + 36
    figure.add(
        f'<line x1="{main_x}" y1="42" x2="{main_x}" y2="{figure.height - 10}" stroke="{BLUE}" '
        f'stroke-width="2.5"/>'
    )
    figure.write("development-change.svg")


def mac():
    figure = Figure(820, 330)
    h = figure.box(30, 130, 210, "make install-app")
    outs = [
        ("cargo build --release", "the app and the beresta command, built for this Mac"),
        (
            "/Applications/beresta.app",
            (
                "replaced in place: Contents/MacOS holds beresta-app, the window, and beresta, the "
                "command the background sync runs"
            ),
        ),
        ("the background sync", "restarted, if it is on, so it runs the new build"),
    ]
    y = 20
    for title, body in outs:
        bh = figure.box(320, y, 470, title, body)
        figure.arrow([(242, 130 + h / 2), (280, 130 + h / 2), (280, y + bh / 2), (317, y + bh / 2)])
        y += bh + 24
    figure.height = y
    figure.write("development-mac.svg")


def ipad():
    figure = Figure(820, 560)
    h = figure.box(
        260,
        20,
        300,
        "platforms/apple",
        "the Xcode project: the engine, built for the iPad, in the Swift app",
    )
    columns = [
        (
            60,
            "from the Mac, with a free Apple ID",
            [
                ("Product ▸ Run", "by cable, or over Wi-Fi once paired"),
                ("on the iPad", "signed for 7 days; Run again to renew"),
            ],
        ),
        (
            440,
            "the Apple Developer Program, $99 a year",
            [
                ("Product ▸ Archive", "and upload to App Store Connect"),
                ("TestFlight", "on the iPad, anywhere; a build lasts 90 days"),
            ],
        ),
    ]
    end = 0
    for x, label, boxes in columns:
        figure.text(x + 160, 20 + h + 62, label, 13.5, INK, "middle", italic=True)
        placed = stack(figure, x, 20 + h + 84, 320, boxes, gap=40)
        down(figure, x + 160, placed)
        figure.arrow(
            [(410, 20 + h + 2), (410, 20 + h + 30), (x + 160, 20 + h + 30), (x + 160, 20 + h + 44)],
            INK,
        )
        end = max(end, placed[-1][0] + placed[-1][1])
    # A week later, the free route is run again.
    first = 20 + h + 84
    figure.arrow([(58, end - 20), (34, end - 20), (34, first + 22), (57, first + 22)], RED)
    figure.height = end + 24
    figure.write("development-ipad.svg")


if __name__ == "__main__":
    pipeline()
    build()
    history()
    change()
    mac()
    ipad()
