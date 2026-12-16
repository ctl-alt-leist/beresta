# Code Standards

These are requirements for all code in pinax, in Rust, Python, and Swift. The author is a physicist and
scientific programmer who came to Rust from Python: the values are Python's (readability, explicitness,
composability), and their expression is native to each language.

## Principles

- **Direct, clean, and proper.** Nothing hacky or tricky. If a construct is clever but opaque, rewrite
  it plainly.
- **One source of truth** over two that must agree. A rule (the path rule, the ordering, a style key)
  has one definition, and every reader of it calls that definition.
- **Hierarchical and organized.** A module holds one kind of thing, and the tree of modules reads as
  the architecture.
- **Every replaceable piece behind a narrow interface:** storage, the platform, fonts, output.
- **Manifest logic.** Intent is evident from structure, not from hidden conventions, positional
  assumptions, or dispatch on types. Code reads like the rule it implements.
- **No dead code.** No commented-out blocks, no unused items, no `#[allow(dead_code)]` without a reason
  stated beside it. Version control remembers.
- **0.x has no backwards compatibility:** no shims, aliases, or deprecations. Change the interface.

## Naming

Python's naming, in every language: `snake_case` for functions, variables, fields, and modules;
`PascalCase` for types and traits; `ALL_CAPS` for constants and statics. Files are `snake_case` in Rust
and Python.

- **Descriptive names**: `conductor`, not `cond`; `file_count`, not `n` (except a count whose context is
  unambiguous). Never `idx`.
- **Indices** are `k`, `m`, `n`, and for summation and tensor indices `a`, `b`, `c`, `p`, `q`; never `i`
  or `j`.
- **Mathematical quantities** are named for what they are (`efficiency`, not `epsilon`), and a comment
  may give the symbol.
- **Booleans read as assertions**: `is_visible`, `has_settings`, `can_merge`. Names are positive, never
  `is_not_hidden`.
- **Pairs are symmetric**: open and close, start and end, read and write.
- **Numbered names**: a single letter and a digit take no underscore (`v1`); a word and a digit do
  (`blade_1`), and a `_2` implies a `_1`.

## Shape of functions

- **Returns at the bottom.** No early returns; a blank line before the return in a function of more
  than one statement.

  ```rust
  fn heading_offset(directories: &[Role]) -> usize {
      let offset = directories.iter().filter(|role| role.adds_level()).count();

      offset
  }
  ```

- **Second minus first** for differences: `new - old`, `end - start`. Numeric factors in front:
  `0.5 * (a + b)`.
- **Spaces around operators**, and blank lines between non-trivial branches.
- **Iterators over loops** when the intent is a transformation.
- Section headers (`// ===…===`) may group related functions in a long file.

## Rust

- `rustfmt` and `clippy` with `pedantic`, clean, as the workspace configures (`make lint`).
- Errors are data: `thiserror` for the engine's error types, `Result` and `?` to propagate them. Never
  `unwrap()` or `expect()` on user data or I/O; `expect()` only for invariants that are a programmer's
  error.
- No `unsafe` (the workspace forbids it).
- No `.clone()` to satisfy the borrow checker; fix the design.
- `///` on every public item, `//!` on every module. Doc comments say what an item is and promises.
- Make invalid states unrepresentable: enums with a `match` for states, newtypes for distinct kinds of
  the same primitive (a span is not a length).
- Concrete types in struct fields; `impl From` for conversions.

## Python

- Python 3.12 or later, with modern type hints (`X | None`).
- Explicit imports (`from numpy import cos`), not namespace imports; absolute imports of `pinax`.
- `ruff` for formatting and linting, `uv` for the environment, `pytest` for tests.

## Comments

Comments say why, not what. A comment that restates the code is removed; one that records a reason the
code cannot show (a platform's quirk, the source of a rule, a measured choice) is kept.

## Verification

Nothing is done until it is exercised.

- Each behavior has a test, run. A test is confirmed to fail without the change it covers.
- The source format's rules are tested against `tests/conformance/`, which no change may break.
- For the shell and the rendering, a check in the real app, and screenshots for review.
- What can be measured is measured: outside changes appear in under 250 ms, and the editor holds its
  budgets for startup, typing, and redraw.

## Commits

- Work on a branch, never on `main`. Push only when asked; open a pull request only after showing the
  work.
- Reader-sized commits that may be fixed up later. The subject is imperative and about 50 characters;
  the body says why.
- No attribution to an assistant anywhere: not in code, comments, commits, or pull requests.
- Documentation changes with the code it describes, at the latest before a pull request.
