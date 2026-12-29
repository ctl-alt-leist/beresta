//! The `beresta` command: the engine without a window.

mod commands;

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use beresta::document::model::Text;
use beresta::history::History;
use beresta::project::{Document, ProjectError};
use clap::{Args, Parser, Subcommand};

/// Organizes, compiles, versions, and syncs beresta projects.
#[derive(Parser)]
#[command(name = "beresta", version = beresta::VERSION)]
struct Arguments {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Print the project as a table of contents, in document order.
    Toc {
        #[command(flatten)]
        target: Target,
        /// Show directories this many levels deep.
        #[arg(long, short = 'L')]
        depth: Option<usize>,
    },
    /// List the notes that compile, in the order they compile.
    Files {
        #[command(flatten)]
        target: Target,
    },
    /// Show the profile in force, where its settings come from, and the
    /// document's information.
    Profiles {
        #[command(flatten)]
        target: Target,
    },
    /// Compile the project, or a directory or note inside it, to a PDF
    /// written beside it.
    Build {
        #[command(flatten)]
        target: Target,
        /// Set a note or directory as a document of its own, numbered from
        /// the start, rather than as it falls in the whole document.
        #[arg(long)]
        alone: bool,
    },
    /// Move a note or folder into a folder, renumbering the names it leaves
    /// and the names it joins so their numerals keep the order, and mending
    /// the links to what moved.
    Move {
        /// The note or folder to move.
        item: PathBuf,
        /// The folder it goes into, which may be its own.
        folder: PathBuf,
        /// Its place among the folder's numbered names of its role, from 1;
        /// after the last when not given.
        #[arg(long)]
        at: Option<usize>,
        /// Number it as one of the folder's appendices.
        #[arg(long)]
        appendix: bool,
    },
    /// Rename a note or folder, mending the links to it by path, by name,
    /// and by title.
    Rename {
        /// The note or folder.
        item: PathBuf,
        /// Its new name; a note's `.md` may be left off.
        name: String,
    },
    /// Number a folder's Parts, chapters, appendices, and front matter from
    /// one without a gap, keeping their order, and mend the links to what
    /// was renamed.
    Renumber {
        /// The folder.
        #[arg(default_value = ".")]
        folder: PathBuf,
    },
    /// Make a new empty note, or a folder, in its place among the names: a
    /// numbered name takes its number's place, renumbering the names after
    /// it and mending the links to them.
    New {
        /// The note, or folder, to make; `.md` is added to a note's name.
        path: PathBuf,
        /// Make a folder rather than a note.
        #[arg(long)]
        folder: bool,
        /// Number a plain name as a chapter at this place, from 1.
        #[arg(long)]
        at: Option<usize>,
        /// Number it as one of the folder's appendices.
        #[arg(long)]
        appendix: bool,
    },
    /// Move a note or folder to the Trash, renumbering the names after it
    /// and mending the links to them.
    Trash {
        /// The note or folder.
        item: PathBuf,
    },
    /// Report problems in the project's configuration and contents.
    Check {
        #[command(flatten)]
        target: Target,
    },
    /// Wrap the paragraphs of the notes, the project's or those at or under
    /// the path, to the line length.
    Format {
        #[command(flatten)]
        target: Target,
    },
    /// Record the project as it stands and list its revisions, latest
    /// first; or name the revision it stands at, or show what one changed.
    History {
        /// A file or directory inside the project.
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Name the revision the project now stands at.
        #[arg(long, value_name = "NAME", conflicts_with_all = ["show", "file"])]
        name: Option<String>,
        /// Show what a revision changed, by its name or the start of its id.
        #[arg(long, value_name = "REVISION", conflicts_with = "file")]
        show: Option<String>,
        /// List only the revisions that changed this file.
        #[arg(long, value_name = "FILE")]
        file: Option<PathBuf>,
    },
    /// Bring the project, or some of its files, back to an earlier revision;
    /// the state replaced stays in the history.
    Restore {
        /// The revision, by its name or the start of its id.
        revision: String,
        /// Files to bring back; the whole project when none are given.
        files: Vec<PathBuf>,
        /// A file or directory inside the project, when the files do not
        /// say which.
        #[arg(long, default_value = ".")]
        project: PathBuf,
    },
    /// Record each project, take in other devices' changes, and leave this
    /// device's for them: every project this device syncs, or the one
    /// holding the path given.
    Sync {
        /// A file or directory inside the one project to sync, or at or
        /// under the projects to start or stop syncing.
        path: Option<PathBuf>,
        /// Start syncing the project here, or every project under here.
        #[arg(long, conflicts_with_all = ["stop", "watch", "status", "resolve", "background"])]
        start: bool,
        /// Stop syncing the project here, or every project under here.
        #[arg(long, conflicts_with_all = ["watch", "status", "resolve", "background"])]
        stop: bool,
        /// Keep syncing, as soon as anything changes, until stopped.
        #[arg(long, conflicts_with_all = ["path", "status", "resolve", "background"])]
        watch: bool,
        /// With --watch, stop when standard input closes: the app that runs
        /// the background sync on Windows holds it open while it lives.
        #[arg(long, hide = true, requires = "watch")]
        until_input_closes: bool,
        /// List the conflicts left to settle in the project.
        #[arg(long, conflicts_with_all = ["resolve", "background"])]
        status: bool,
        /// List what the project leaves out of its sync, and the rule that
        /// leaves each out.
        #[arg(long, conflicts_with_all = ["start", "stop", "watch", "status", "resolve", "background"])]
        unsynced: bool,
        /// Mark the conflict at this file as settled.
        #[arg(long, value_name = "FILE", conflicts_with = "background")]
        resolve: Option<PathBuf>,
        /// Sync in the background from login on, or stop.
        #[arg(long, value_name = "SWITCH")]
        background: Option<Switch>,
    },
    /// The device's folders: shown, or set, or put back to their defaults.
    Settings {
        /// Sync through this folder, where devices meet.
        #[arg(long, value_name = "FOLDER")]
        sync_folder: Option<PathBuf>,
        /// Have projects from other devices arrive in this folder.
        #[arg(long, value_name = "FOLDER")]
        projects_folder: Option<PathBuf>,
        /// Put a folder back to its default.
        #[arg(long, value_name = "FOLDER", value_enum)]
        reset: Vec<FolderSetting>,
    },
    /// The library of works to read and cite: what is in it, with no
    /// action named.
    Library {
        /// The library's folder; the one in the projects folder when none is
        /// given.
        #[arg(long, global = true, value_name = "FOLDER")]
        at: Option<PathBuf>,
        #[command(subcommand)]
        action: Option<LibraryAction>,
    },
}

/// What to do with the library.
#[derive(Subcommand)]
enum LibraryAction {
    /// List the works whose handle, year, authors, title, publication, or
    /// tags hold every word given.
    Find {
        /// Words, each to be found in a work.
        words: Vec<String>,
        #[command(flatten)]
        among: Among,
    },
    /// List the tags among the works a search finds, the most carried first.
    Tags {
        /// Words, each to be found in a work.
        words: Vec<String>,
        #[command(flatten)]
        among: Among,
    },
    /// Report works whose files are missing, words the vocabulary lacks,
    /// handles given twice, and files no work names.
    Check,
    /// Show the renames a name pattern would make, such as
    /// {year}_{authors}_{title}; with --apply, make them.
    Names {
        /// The pattern; the library's own when none is given.
        pattern: Option<String>,
        /// Rename the files, and keep the pattern as the library's.
        #[arg(long)]
        apply: bool,
    },
    /// List the groups, or show, make, change, or delete one.
    Group {
        /// The group's name.
        name: Option<String>,
        /// Add these works, by handle, making the group when it is new.
        #[arg(long, num_args = 1.., requires = "name")]
        add: Vec<String>,
        /// Take these works out.
        #[arg(long, num_args = 1.., requires = "name")]
        remove: Vec<String>,
        /// Give the group this name.
        #[arg(long, requires = "name")]
        rename: Option<String>,
        /// Delete the group; its works and their files stay.
        #[arg(long, requires = "name", conflicts_with_all = ["add", "remove", "rename"])]
        delete: bool,
    },
    /// Cite a work in a project: copy its entry into the project's
    /// references.
    Cite {
        /// The work's handle.
        handle: String,
        /// A file or directory inside the project.
        #[arg(long, default_value = ".")]
        project: PathBuf,
    },
}

/// Which works a search looks among.
#[derive(Args)]
struct Among {
    /// Only works carrying this tag; given again, every tag.
    #[arg(long = "tag", value_name = "TAG")]
    tags: Vec<String>,
    /// Only the books.
    #[arg(long, conflicts_with = "articles")]
    books: bool,
    /// Only what is not a book.
    #[arg(long)]
    articles: bool,
    /// Only the works of this group.
    #[arg(long)]
    group: Option<String>,
}

impl Among {
    fn query(&self, words: &[String]) -> beresta::library::Query {
        beresta::library::Query {
            text: words.join(" "),
            tags: self.tags.clone(),
            shelf: commands::library::shelf(self.books, self.articles),
            group: self.group.clone(),
        }
    }
}

/// A folder among the device's settings, as `--reset` names it.
#[derive(Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
enum FolderSetting {
    SyncFolder,
    ProjectsFolder,
}

impl FolderSetting {
    /// The engine's setting it names.
    fn setting(self) -> beresta::history::Setting {
        match self {
            Self::SyncFolder => beresta::history::Setting::SyncFolder,
            Self::ProjectsFolder => beresta::history::Setting::ProjectsFolder,
        }
    }
}

/// On or off.
#[derive(Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
enum Switch {
    On,
    Off,
}

/// The project a command works on.
#[derive(Args)]
struct Target {
    /// A file or directory inside the project; its project is found by
    /// walking up to the directory holding .beresta/.
    #[arg(default_value = ".")]
    path: PathBuf,
    /// The profile to use instead of the one +document.toml names.
    #[arg(long = "as", value_name = "PROFILE")]
    profile: Option<String>,
}

impl Target {
    fn open(&self) -> Result<Document, ProjectError> {
        Document::open(&self.path, self.profile.as_deref())
    }

    /// What the target reaches, each opened as its document: every
    /// document of the project when it is the project's root, else the
    /// document it is in.
    fn documents(&self) -> Result<Vec<(Document, PathBuf)>, ProjectError> {
        let root = beresta::project::find_root(&self.path)?;
        let is_root = std::path::absolute(&self.path)
            .ok()
            .and_then(|path| path.canonicalize().ok())
            .zip(root.canonicalize().ok())
            .is_some_and(|(path, root)| path == root);
        let targets = if is_root {
            beresta::project::documents(&root)
                .into_iter()
                .map(|base| root.join(base))
                .collect()
        } else {
            vec![self.path.clone()]
        };

        targets
            .into_iter()
            .map(|target| {
                Document::open(&target, self.profile.as_deref()).map(|project| (project, target))
            })
            .collect()
    }
}

/// What can stop a command.
#[derive(Debug, thiserror::Error)]
enum Failure {
    #[error(transparent)]
    Project(#[from] ProjectError),
    #[error(transparent)]
    Build(#[from] beresta::build::BuildError),
    #[error(transparent)]
    History(#[from] beresta::history::HistoryError),
    #[error(transparent)]
    Library(#[from] beresta::library::LibraryError),
    #[error(transparent)]
    Arrange(#[from] beresta::ops::arrange::ArrangeError),
    #[error("no library was found: name one with --at")]
    NoLibrary,
    #[error("could not write the output: {0}")]
    Output(#[from] std::io::Error),
}

/// `beresta move`, `rename`, `renumber`, `new`, and `trash`.
fn arrange_action(command: &Command, output: &mut impl Write) -> Result<ExitCode, Failure> {
    let exit = match command {
        Command::Move {
            item,
            folder,
            at,
            appendix,
        } => commands::arrange::move_to(item, folder, *at, *appendix, output)?,
        Command::Rename { item, name } => commands::arrange::rename(item, name, output)?,
        Command::Renumber { folder } => commands::arrange::renumber(folder, output)?,
        Command::New {
            path,
            folder,
            at,
            appendix,
        } => commands::arrange::new(path, *folder, *at, *appendix, output)?,
        Command::Trash { item } => commands::arrange::trash(item, output)?,
        _ => ExitCode::SUCCESS,
    };

    Ok(exit)
}

/// `beresta sync`, in its forms.
fn sync_action(command: &Command, output: &mut impl Write) -> Result<ExitCode, Failure> {
    let exit = match command {
        Command::Sync {
            path,
            start,
            stop,
            watch,
            until_input_closes,
            status,
            unsynced,
            resolve,
            background,
        } => {
            let here = PathBuf::from(".");
            let at = path.as_ref().unwrap_or(&here);
            match (watch, status, resolve, background) {
                _ if *start || *stop => commands::sync::start_or_stop(at, *start, output)?,
                _ if *unsynced => commands::sync::unsynced(at, output)?,
                (true, ..) => commands::sync::watch(*until_input_closes, output)?,
                (_, true, ..) => commands::sync::status(at, output)?,
                (_, _, Some(file), _) => commands::sync::resolve(file, output)?,
                (.., Some(switch)) => commands::sync::background(*switch == Switch::On, output)?,
                _ => commands::sync::once(path.as_deref(), output)?,
            }
        }
        _ => ExitCode::SUCCESS,
    };

    Ok(exit)
}

fn library_action(
    library: &mut beresta::library::Library,
    action: Option<&LibraryAction>,
    output: &mut impl Write,
) -> Result<ExitCode, Failure> {
    use commands::library;

    let status = match action {
        None => library::summary(library, output)?,
        Some(LibraryAction::Find { words, among }) => {
            library::find(library, &among.query(words), output)?
        }
        Some(LibraryAction::Tags { words, among }) => {
            library::tags(library, &among.query(words), output)?
        }
        Some(LibraryAction::Check) => library::check(library, output)?,
        Some(LibraryAction::Names { pattern, apply }) => {
            library::names(library, pattern.as_deref(), *apply, output)?
        }
        Some(LibraryAction::Group {
            name,
            add,
            remove,
            rename,
            delete,
        }) => {
            let change = name.as_deref().map(|name| library::GroupChange {
                name,
                add,
                remove,
                rename: rename.as_deref(),
                delete: *delete,
            });
            library::group(library, change.as_ref(), output)?
        }
        Some(LibraryAction::Cite { handle, project }) => {
            library::cite(library, handle, project, output)?
        }
    };

    Ok(status)
}

fn run(command: &Command) -> Result<ExitCode, Failure> {
    let mut output = std::io::stdout().lock();
    let status = match command {
        Command::Toc { target, depth } => commands::toc::run(&target.open()?, *depth, &mut output),
        Command::Files { target } => commands::files::run(&target.open()?, &mut output),
        Command::Profiles { target } => commands::profiles::run(&target.open()?, &mut output),
        Command::Build { target, alone } => {
            let standing = if *alone {
                beresta::build::Standing::Alone
            } else {
                beresta::build::Standing::InDocument
            };
            let builds =
                beresta::build::build_each(&target.path, target.profile.as_deref(), standing)?;
            builds
                .iter()
                .try_for_each(|build| commands::build::report(build, &mut output).map(drop))?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Check { target } => {
            let mut status = ExitCode::SUCCESS;
            for (project, _) in target.documents()? {
                let document = Text::read(&project)?;
                if commands::check::run(&project, &document, &mut output)? != ExitCode::SUCCESS {
                    status = ExitCode::FAILURE;
                }
            }

            Ok(status)
        }
        Command::Move { .. }
        | Command::Rename { .. }
        | Command::Renumber { .. }
        | Command::New { .. }
        | Command::Trash { .. } => Ok(arrange_action(command, &mut output)?),
        Command::Format { target } => {
            let mut status = ExitCode::SUCCESS;
            for (project, path) in target.documents()? {
                if commands::format::run(&project, &path, &mut output)? != ExitCode::SUCCESS {
                    status = ExitCode::FAILURE;
                }
            }

            Ok(status)
        }
        Command::History {
            path,
            name,
            show,
            file,
        } => {
            let mut history = History::open(path)?;
            Ok(match (name, show) {
                (Some(label), _) => commands::history::name(&mut history, label, &mut output)?,
                (_, Some(revision)) => commands::history::show(&history, revision, &mut output)?,
                _ => commands::history::list(&mut history, file.as_deref(), &mut output)?,
            })
        }
        Command::Restore {
            revision,
            files,
            project,
        } => {
            let start = files.first().unwrap_or(project);
            let mut history = History::open(start)?;
            Ok(commands::history::restore(
                &mut history,
                revision,
                files,
                &mut output,
            )?)
        }
        Command::Sync { .. } => Ok(sync_action(command, &mut output)?),
        Command::Settings {
            sync_folder,
            projects_folder,
            reset,
        } => {
            let set = [
                (beresta::history::Setting::SyncFolder, sync_folder),
                (beresta::history::Setting::ProjectsFolder, projects_folder),
            ];
            let changes: Vec<_> = set
                .into_iter()
                .filter_map(|(setting, folder)| {
                    folder.clone().map(|folder| (setting, Some(folder)))
                })
                .chain(reset.iter().map(|named| (named.setting(), None)))
                .collect();
            Ok(commands::settings::run(&changes, &mut output)?)
        }
        Command::Library { at, action } => {
            let root = match at {
                Some(at) => Some(at.clone()),
                None => beresta::library::of_device(&beresta::history::Settings::load()?),
            };
            let mut library = beresta::library::Library::open(&root.ok_or(Failure::NoLibrary)?)?;
            Ok(library_action(&mut library, action.as_ref(), &mut output)?)
        }
    }?;
    output.flush()?;

    Ok(status)
}

fn main() -> ExitCode {
    let arguments = Arguments::parse();
    let status = run(&arguments.command).unwrap_or_else(|failure| {
        eprintln!("beresta: {failure}");

        ExitCode::FAILURE
    });

    status
}
