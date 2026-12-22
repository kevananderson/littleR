//! The server that answers requests for the user interface.
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;

use data_files::Orm;
use tokio::net::TcpListener;
use tokio::sync::Notify;

use crate::error::{Error, Result};
use crate::pages::router_with_exit;

/// The user interface server. It accepts connections from this computer only.
///
/// ```no_run
/// # async fn example() -> Result<(), Box<dyn std::error::Error>> {
/// let orm = data_files::Orm::new()?;
/// let server = server::Server::new(orm).await?;
/// println!("listening on {}", server.url());
/// server.run().await?;
/// # Ok(())
/// # }
/// ```
pub struct Server {
    orm: Orm,
    listener: TcpListener,
    address: SocketAddr,
}

impl Server {
    /// Create a server that gets its data from `orm`, and reserve the port
    /// set in the config. Connections are answered once [`Server::run`] is
    /// called.
    pub async fn new(orm: Orm) -> Result<Self> {
        let port = orm.config().await?.server.port;
        // The loopback address cannot be reached from other computers.
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let bind_error = |source| Error::Bind { address, source };
        let listener = TcpListener::bind(address).await.map_err(bind_error)?;
        // Port 0 means any free port, so ask which one it is.
        let address = listener.local_addr().map_err(bind_error)?;
        Ok(Self {
            orm,
            listener,
            address,
        })
    }

    /// The address of the index page, such as `http://127.0.0.1:3000/`.
    pub fn url(&self) -> String {
        format!("http://{}/", self.address)
    }

    /// Answer requests until Ctrl+C or the Exit button is pressed, then write
    /// the changes that are not written yet.
    pub async fn run(self) -> Result<()> {
        let orm = self.orm.clone();
        let exit = Arc::new(Notify::new());
        let pressed = exit.clone();
        axum::serve(self.listener, router_with_exit(self.orm, exit))
            .with_graceful_shutdown(async move {
                let ctrl_c = async {
                    // If Ctrl+C cannot be watched, wait for the Exit button only.
                    if tokio::signal::ctrl_c().await.is_err() {
                        std::future::pending::<()>().await;
                    }
                };
                tokio::select! {
                    () = ctrl_c => {}
                    () = pressed.notified() => {}
                }
            })
            .await
            .map_err(Error::Run)?;
        orm.write_changes().await?;
        Ok(())
    }
}
