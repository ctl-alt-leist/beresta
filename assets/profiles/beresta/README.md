# beresta's own profiles

These are the profiles beresta comes with, written here so they can be read and
copied: `beresta:article`, which sets a document when none is named, and
`beresta:book`. beresta reads its own copies, built into it, and rewrites this
folder whenever it differs from them, so an edit made here does not last.

To change one, copy it into `profiles/` in beresta's configuration folder for
every project, or into a project's `.beresta/profiles/` for that project, and
change the copy. A copy may extend the profile it came from and set only what
differs:

```toml
# .beresta/profiles/article.toml
extends = "beresta:article"

[typography]
base_size = "12pt"
```

A profile's name says where it is kept, before a colon: `beresta:` for these,
`external:` for the journals' and publishers' beside them, `user:` for the
project's own and yours. A name without one is looked for in the same order,
the project's and yours first. Names are read in any case, so `Beresta:Article`
is `beresta:article`. `base.toml` is not a profile to choose: it lists every key
a profile may set, and every profile rests on it.
