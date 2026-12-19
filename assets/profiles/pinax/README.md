# pinax's own profiles

These are the profiles pinax comes with, written here so they can be read and
copied: `pinax:article`, which sets a document when none is named, and
`pinax:book`. pinax reads its own copies, built into it, and rewrites this
folder whenever it differs from them, so an edit made here does not last.

To change one, copy it into `profiles/` in pinax's configuration folder for
every project, or into a project's `.pinax/profiles/` for that project, and
change the copy. A copy may extend the profile it came from and set only what
differs:

```toml
# .pinax/profiles/article.toml
extends = "pinax:article"

[typography]
base_size = "12pt"
```

A profile's name says where it is kept, before a colon: `pinax:` for these,
`external:` for the journals' and publishers' beside them, `user:` for the
project's own and yours. A name without one is looked for in the same order,
the project's and yours first. Names are read in any case, so `Pinax:Article`
is `pinax:article`. `base.toml` is not a profile to choose: it lists every key
a profile may set, and every profile rests on it.
