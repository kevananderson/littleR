//! Checks the requirements of the project in the working directory, or of a
//! given requirements folder, prints whether they pass, and exits with 1 if
//! they do not.
//!
//! Run it from anywhere inside the project with `just check-only [FOLDER]`.
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Parser;
use data_files::{Options, Orm, Result};

/// Check the requirements and print whether they pass.
#[derive(Parser)]
struct Args {
    /// Use this folder as the requirements folder, instead of searching for
    /// one from the working directory.
    folder: Option<PathBuf>,
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let args = Args::parse();
    match check(args.folder.as_deref()).await {
        Ok(true) => {
            println!("littler check passed: no problems found");
            ExitCode::SUCCESS
        }
        Ok(false) => {
            println!("littler check failed: problems found; run littler lint to see them");
            ExitCode::FAILURE
        }
        Err(e) => {
            println!("littler check failed: {e}");
            ExitCode::FAILURE
        }
    }
}

async fn check(folder: Option<&Path>) -> Result<bool> {
    let options = Options::default();
    match folder {
        Some(folder) => Orm::open_folder(folder, options)?,
        None => Orm::open_with(Path::new("."), options)?,
    }
    .check()
    .await
}
