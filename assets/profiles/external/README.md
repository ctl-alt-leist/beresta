# The external profiles

Profiles for journals, publishers, and known book designs, each read from the
journal's or designer's own LaTeX class: every value is commented with the
macro it comes from, and what beresta cannot yet set is said at the top of each.
beresta reads its own copies, built into it, and rewrites this folder whenever
it differs from them, so an edit made here does not last.

| Name                       | For                                                   |
| -------------------------- | ----------------------------------------------------- |
| `external:aip`             | AIP journals (REVTeX `aip`), J. Math. Phys.           |
| `external:ams`             | AMS journals (`amsart`)                               |
| `external:classic-thesis`  | André Miede's classicthesis                           |
| `external:elsevier`        | Elsevier (`elsarticle`), Nucl. Phys. B, Phys. Lett. B |
| `external:jhep`            | Journal of High Energy Physics (`jheppub`)            |
| `external:physical-review` | Physical Review (REVTeX `aps`)                        |
| `external:quantum`         | Quantum (`quantumarticle`)                            |
| `external:scipost`         | the SciPost journals (`SciPost.cls`)                  |
| `external:springer-nature` | Springer Nature (`sn-jnl`): EPJ C, CMP, GRG           |
| `external:tufte`           | Edward Tufte's book design (`tufte-book`)             |

Use one from a profile of the project's own, so that profile is untouched:

```toml
# .beresta/profiles/journal.toml
extends = "external:physical-review"
```

and build with `beresta build <project> --as journal`, or name it directly with
`--as external:physical-review`.
