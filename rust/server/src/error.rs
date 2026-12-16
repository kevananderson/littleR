//! Error type for the server crate.
use std::net::SocketAddr;

/// Errors that can occur while starting or running the server.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The data files could not be accessed.
    #[error(transparent)]
    Data(#[from] data_files::Error),

    /// The address could not be reserved, for example because the port is in use.
    #[error("cannot listen on {address}: {source}")]
    Bind {
        address: SocketAddr,
        #[source]
        source: std::io::Error,
    },

    /// The server stopped because of an error.
    #[error("the server stopped: {0}")]
    Run(#[source] std::io::Error),
}

/// Result type used throughout the crate.
pub type Result<T> = std::result::Result<T, Error>;
