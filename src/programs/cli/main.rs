//! The `beresta` command: the engine without a window.

mod commands;

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use beresta::document::model::Document;
use beresta::history::History;
use beresta::project::{Project, ProjectError};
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
        /// List the conflicts left to settle in the project.
        #[arg(long, conflicts_with_all = ["resolve", "background"])]
        status: bool,
        /// Mark the conflict at this file as settled.
        #[arg(long, value_name = "FILE", conflicts_with = "background")]
        resolve: Option<PathBuf>,
        /// Sync in the background from login on, or stop.
        #[arg(long, value_name = "SWITCH")]
        background: Option<Switch>,
    },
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
    fn open(&self) -> Result<Project, ProjectError> {
        Project::open(&self.path, self.profile.as_deref())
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
    #[error("could not write the output: {0}")]
    Output(#[from] std::io::Error),
}

fn run(command: &Command) -> Result<ExitCode, Failure> {
    let mut output = std::io::stdout().lock();
    let status = match command {
        Command::Toc { target, depth } => commands::toc::run(&target.open()?, *depth, &mut output),
        Command::Files { target } => commands::files::run(&target.open()?, &mut output),
        Command::Profiles { target } => commands::profiles::run(&target.open()?, &mut output),
        Command::Build { target } => {
            let build = beresta::build::build(&target.path, target.profile.as_deref())?;
            commands::build::report(&build, &mut output)
        }
        Command::Check { target } => {
            let project = target.open()?;
            let document = Document::read(&project)?;
            commands::check::run(&project, &document, &mut output)
        }
        Command::Format { target } => {
            commands::format::run(&target.open()?, &target.path, &mut output)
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
        Command::Sync {
            path,
            start,
            stop,
            watch,
            status,
            resolve,
            background,
        } => {
            let here = PathBuf::from(".");
            let at = path.as_ref().unwrap_or(&here);
            Ok(match (watch, status, resolve, background) {
                _ if *start || *stop => commands::sync::start_or_stop(at, *start, &mut output)?,
                (true, ..) => commands::sync::watch(&mut output)?,
                (_, true, ..) => commands::sync::status(at, &mut output)?,
                (_, _, Some(file), _) => commands::sync::resolve(file, &mut output)?,
                (.., Some(switch)) => {
                    commands::sync::background(*switch == Switch::On, &mut output)?
                }
                _ => commands::sync::once(path.as_deref(), &mut output)?,
            })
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
