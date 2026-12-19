# CLAUDE.md

## The name

This project is **pinax**. It replaces two earlier programs, a Python compiler (`~/Repository/doctor/`)
and a Tauri/TypeScript editor (`~/Repository/doctor-rs/`), and their name is not used here: not in code,
documents, commands, paths, or profiles. The project anchor is `.pinax/`, the command `pinax`, the
built-in profiles `pinax:<name>` and `external:<name>`, the Python package `import pinax`. Refer to the predecessors as "the earlier compiler" and
"the earlier editor". The writer also has an unrelated repository named **plexis**; "plexis" said while
working here means pinax.

## Orientation

- `docs/1. Plan.md`: decisions, constraints, the order of work, and the current milestone. Read it first.
- `docs/2. Architecture.md`: the engine and the repository. The rest of `docs/` is numbered in
  reading order, and `docs/` is itself a pinax project (the `book` profile). It must read as plain
  Markdown on GitHub too: no pinax-only constructs, figures as `![…](+figures/name.svg)`, and no
  hand-numbered sections, which the profile numbers.
- The earlier editor (`~/Repository/doctor-rs/`, branch `sync-design`) is the last and best statement of
  the behavior. Its TypeScript in `src/` is the specification to port into Rust, and its tests in
  `tests/e2e/` list the behaviors. Where the earlier compiler and the earlier editor disagree, the editor
  is right. The earlier compiler's PDF output is the reference for `tests/fidelity/`.

## Constraints

- **Never touch `~/Notebook/`**: do not open, compile, or edit it with pinax, even to check something,
  until the writer says to convert it. Use `docs/+sample/` or a scratch project in the scratchpad.
- Work on a branch named for the work, never on `main`; merge it into `main` when it is complete,
  tested, and linted. Fold small commits into reader-sized chunks before merging, imperative subject,
  body saying why. No push unless asked; no pull request without showing it first.
- **No AI attribution** in code, comments, commits, or pull requests: no Co-Authored-By lines. The one
  acknowledgment is the last line of README.md.
- No new source-format constructs without the writer's direction.
- No TypeScript or JavaScript.

## Commands

```bash
make build | test | lint | format | install
cargo run -q -- <args>          # the pinax command, from the workspace
uv sync && uv run pytest        # the Python package
```

`make lint` must pass (rustfmt, clippy pedantic with warnings as errors, ruff). The Python extension
module is built by maturin through `uv sync`, not by plain `cargo build`; the Makefile sets
`PYO3_PYTHON` to `.venv/bin/python` for workspace-wide clippy.

## Conventions

`docs/9. Code Standards.md` is binding. In brief: Python naming in every language; returns at the bottom
with no early returns; second minus first; indices `k`, `m`, `n`, never `i`, `j`, or `idx`; comments
say why; `thiserror`, no `unwrap` on user data or I/O, no `unsafe`, no `.clone()` to please the borrow
checker, `///` on every public item. Nothing is done until it is tested, and a test is confirmed to fail
without its fix. Documentation changes with the code.

## Writing

Plain, connected sentences, the claim first. Never "honest" as a frame, never "load-bearing", "key
insight", or "delve"; no manufactured significance. Few em-dashes; no sentence opening with And or But.
In the terminal, math is Unicode pseudo-LaTeX, not `$…$`.
