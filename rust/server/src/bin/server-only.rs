//! Runs the user interface server and opens it in the default browser.
//!
//! Run it from anywhere inside the project with `just server-only [FOLDER]`.
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Parser;
use data_files::{Options, Orm};
use server::Server;

/// Start the user interface server and open it in the default browser.
#[derive(Parser)]
struct Args {
    /// Use this folder as the requirements folder, instead of searching for
    /// one from the working directory. Without it, and with no requirements
    /// folder found, one is made in the working directory.
    folder: Option<PathBuf>,
}

#[tokio::main]
async fn main() -> ExitCode {
    let args = Args::parse();
    // Show everything from `info` up, unless RUST_LOG says otherwise.
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    match serve(args.folder.as_deref()).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            println!("server-only failed: {e}");
            ExitCode::FAILURE
        }
    }
}

async fn serve(folder: Option<&Path>) -> Result<(), Box<dyn std::error::Error>> {
    let orm = match folder {
        Some(folder) => Orm::open_folder(folder, Options::default())?,
        None => Orm::open_or_new(Path::new("."), Options::default())?,
    };
    let server = Server::new(orm).await?;
    let url = server.url();
    log::info!("littleR is running at {url} (press Ctrl+C to stop)");
    if let Err(e) = open::that_detached(&url) {
        log::warn!("cannot open the browser: {e}");
    }
    server.run().await?;
    Ok(())
}
