//! Creates the requirements folder of the project in the working directory,
//! or a given requirements folder, with the default files that are missing.
//! Files that exist are not changed.
//!
//! With `--sample`, creates the given folder holding a small sample to try
//! things in instead, or changes nothing if the folder exists.
//!
//! Run it from anywhere inside the project with `just init`, or
//! `just init-sandbox` for the sandbox folder.
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Parser;
use data_files::{sample, Options, Orm, Result};

/// Write the default files that are missing from the requirements folder.
#[derive(Parser)]
struct Args {
    /// Use this folder as the requirements folder, instead of searching for
    /// one from the working directory. Without it, and with no requirements
    /// folder found, one is made in the working directory.
    folder: Option<PathBuf>,
    /// Create the folder with sample requirements and a sample project, or do
    /// nothing if it exists.
    #[arg(long, requires = "folder")]
    sample: bool,
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let args = Args::parse();
    if args.sample {
        let folder = args.folder.expect("clap requires the folder");
        return report(sample::create(&folder), || {
            format!("littler init: {} exists; nothing done", folder.display())
        });
    }
    report(init(args.folder.as_deref()).await.map(Some), || {
        "littler init: nothing to create; every default file exists".into()
    })
}

/// Prints the files created, or `nothing` if there were none to create.
fn report(created: Result<Option<Vec<PathBuf>>>, nothing: impl FnOnce() -> String) -> ExitCode {
    match created {
        Ok(Some(created)) if !created.is_empty() => {
            for path in created {
                println!("littler init: created {}", path.display());
            }
            ExitCode::SUCCESS
        }
        Ok(_) => {
            println!("{}", nothing());
            ExitCode::SUCCESS
        }
        Err(e) => {
            println!("littler init failed: {e}");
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
