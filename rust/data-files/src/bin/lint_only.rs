//! Prints every problem in the requirements of the project in the working
//! directory, and exits with 1 if there are any.
//!
//! Run it from anywhere inside the project with `just lint-only`.
use std::path::Path;
use std::process::ExitCode;

use data_files::{Options, Orm, Result};

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    match lint().await {
        Ok(true) => ExitCode::SUCCESS,
        // The problems were printed when the files were opened.
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            println!("lint failed: {e}");
            ExitCode::FAILURE
        }
    }
}

async fn lint() -> Result<bool> {
    Orm::open_with(Path::new("."), Options { lint: true })?.check().await
}
