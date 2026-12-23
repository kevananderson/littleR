//! Prints every problem in the requirements of the project in the working
//! directory, or of a given requirements folder, and exits with 1 if there
//! are any.
//!
//! Run it from anywhere inside the project with `just lint-only [FOLDER]`.
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Parser;
use data_files::{Options, Orm, Result};

/// Print every problem found in the requirements.
#[derive(Parser)]
struct Args {
    /// Use this folder as the requirements folder, instead of searching for
    /// one from the working directory.
    folder: Option<PathBuf>,
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let args = Args::parse();
    match lint(args.folder.as_deref()).await {
        Ok(true) => ExitCode::SUCCESS,
        // The problems were printed when the files were opened.
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            println!("littler lint failed: {e}");
            ExitCode::FAILURE
        }
    }
}

async fn lint(folder: Option<&Path>) -> Result<bool> {
    let options = Options { lint: true };
    match folder {
        Some(folder) => Orm::open_folder(folder, options)?,
        None => Orm::open_with(Path::new("."), options)?,
    }
    .check()
    .await
}
