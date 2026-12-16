//! The `pinax` command: the engine without a window.

mod commands;

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
use pinax::document::model::Document;
use pinax::project::{Project, ProjectError};

/// Organizes, compiles, versions, and syncs pinax projects.
#[derive(Parser)]
#[command(name = "pinax", version = pinax::VERSION)]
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
}

/// The project a command works on.
#[derive(Args)]
struct Target {
    /// A file or directory inside the project; its project is found by
    /// walking up to the directory holding .pinax/.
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
    Build(#[from] pinax::build::BuildError),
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
            let build = pinax::build::build(&target.path, target.profile.as_deref())?;
            commands::build::report(&build, &mut output)
        }
        Command::Check { target } => {
            let project = target.open()?;
            let document = Document::read(&project)?;
            commands::check::run(&project, &document, &mut output)
        }
    }?;
    output.flush()?;

    Ok(status)
}

fn main() -> ExitCode {
    let arguments = Arguments::parse();
    let status = run(&arguments.command).unwrap_or_else(|failure| {
        eprintln!("pinax: {failure}");

        ExitCode::FAILURE
    });

    status
}
