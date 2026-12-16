//! Runs the user interface server and opens it in the default browser.
//!
//! Run it from anywhere inside the project with `just server-only`.
use data_files::Orm;
use server::Server;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Show everything from `info` up, unless RUST_LOG says otherwise.
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let orm = Orm::new()?;
    let server = Server::new(orm).await?;
    let url = server.url();
    log::info!("littleR is running at {url} (press Ctrl+C to stop)");
    if let Err(e) = open::that_detached(&url) {
        log::warn!("cannot open the browser: {e}");
    }
    server.run().await?;
    Ok(())
}
