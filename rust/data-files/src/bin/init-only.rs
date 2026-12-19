//! Creates the requirements folder of the project in the working directory,
//! or a given requirements folder, with the default files that are missing.
//! Files that exist are not changed.
//!
//! Run it from anywhere inside the project with `just init-only`.
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Parser;
use data_files::{Options, Orm, Result};

/// Write the default files that are missing from the requirements folder.
#[derive(Parser)]
struct Args {
    /// Use this folder as the requirements folder, instead of searching for
    /// one from the working directory. Without it, and with no requirements
    /// folder found, one is made in the working directory.
    folder: Option<PathBuf>,
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let args = Args::parse();
    match init(args.folder.as_deref()).await {
        Ok(created) if created.is_empty() => {
            println!("init: nothing to create; every default file exists");
            ExitCode::SUCCESS
        }
        Ok(created) => {
            for path in created {
                println!("init: created {}", path.display());
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            println!("init failed: {e}");
            ExitCode::FAILURE
        }
    }
}

async fn init(folder: Option<&Path>) -> Result<Vec<PathBuf>> {
    let options = Options::default();
    match folder {
        Some(folder) => Orm::open_folder(folder, options)?,
        None => Orm::open_or_new(Path::new("."), options)?,
    }
    .init()
    .await
}
