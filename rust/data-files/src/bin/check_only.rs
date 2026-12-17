//! Checks the requirements of the project in the working directory, prints
//! whether they pass, and exits with 1 if they do not.
//!
//! Run it from anywhere inside the project with `just check-only`.
use std::process::ExitCode;

use data_files::{Orm, Result};

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    match check().await {
        Ok(true) => {
            println!("check passed: no problems found");
            ExitCode::SUCCESS
        }
        Ok(false) => {
            println!("check failed: problems found; run lint to see them");
            ExitCode::FAILURE
        }
        Err(e) => {
            println!("check failed: {e}");
            ExitCode::FAILURE
        }
    }
}

async fn check() -> Result<bool> {
    Orm::new()?.check().await
}
