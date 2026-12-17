# pinax's default profiles

These are the profiles pinax comes with, written here so they can be read and
copied. pinax reads its own copies, built into it, and rewrites this folder
whenever it differs from them, so an edit made here does not last.

To change one, copy it up a level, into `~/.config/pinax/profiles/` for every
project or a project's `.pinax/profiles/` for that project, and change the
copy. A copy may extend the default it came from and set only what differs:

```toml
# ~/.config/pinax/profiles/article.toml
extends = "defaults/article"

[typography]
base_size = "12pt"
```

A name is found nearest first: the project's profiles, then yours, then these.
`defaults/<name>` always means the one here. `base.toml` is not a profile to
choose: it lists every key a profile may set, and every profile rests on it.
