# Contributing

Beresta is developed in the open by a small group, with its owner reviewing every change. The
[Developer Guide](docs/2.%20Developer%20Guide/1.%20Plan.md), the second half of `docs/`, is the guide to working on it,
read in order from the plan, which holds the decisions made, the order of work, and where it stands. Two of its chapters
govern every change: [Code Standards](docs/2.%20Developer%20Guide/9.%20Code%20Standards.md), the principles and rules
the code and its writing follow, and [Development](docs/2.%20Developer%20Guide/10.%20Development.md), the path a change
takes. In brief:

- **A branch for each piece of work**, named for it and cut from `main`, which moves only by merging a pull request.

- **Tested and linted.** Each behavior has a test, confirmed to fail without the change it covers; `make test` and
  `make lint` pass (`tools\make.ps1 test` and `lint` on Windows), and the docs say what the code now does.

- **A few reader-sized commits.** Correct earlier commits with `git commit --fixup` and fold them with
  `git rebase --autosquash main`, so the branch reads as a few whole steps, each with an imperative subject and a body
  that says why.

- **The project's files alone**, in UTF-8 with LF line endings. What your editor, assistant, or system keeps for itself
  stays on your machine, in a global ignore file. `make tidy` checks the files and the commits as CI does.

- **A pull request against `main`**, from its template. It merges by rebase once CI passes on macOS, Linux, and Windows
  and the owner has approved it.

- **A new construct in the source format, a new dependency of note, or a change to the toolchain** is proposed in an
  issue first.

Commits, code, and pull requests name their human authors alone. Contributions are licensed under the project's terms,
MIT or Apache 2.0 at the recipient's option.
