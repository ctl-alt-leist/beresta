//! The `pinax` command.

use clap::Parser;

/// Organizes, compiles, versions, and syncs pinax projects.
#[derive(Parser)]
#[command(name = "pinax", version = pinax::VERSION)]
struct Arguments {}

fn main() {
    Arguments::parse();
}
