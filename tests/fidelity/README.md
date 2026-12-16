# Fidelity

pinax's layout of the sample in `docs/+sample` is held to the earlier compiler's PDF of the same
chapter. The two typesetters break lines and pages differently, so the comparison is of what a reader
cites and finds rather than of pixels: the headings in order, every equation's number in order, and
each figure's number and printed width. `cargo test --test fidelity` runs it.

`reference.json` holds the reference. It was made from the earlier editor's copy of the sample
(`docs/+sample` on its `sync-design` branch), compiled by the earlier compiler's `doc` command, and
read with poppler:

```bash
cp -R <the earlier editor's repository>/docs/+sample /tmp/reference-sample
(cd /tmp/reference-sample && doc . -o /tmp/reference.pdf)
uv run python tests/fidelity/extract_reference.py /tmp/reference.pdf docs/+sample
```

The reference changes only when the sample's text does. Beyond the test, a side-by-side look at the
two PDFs judges what numbers cannot: spacing, figure placement, and the look of the math.
