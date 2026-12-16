//! The littleR user interface, served as web pages to the local computer.
mod error;
mod pages;
mod server;

pub use error::{Error, Result};
pub use pages::router;
pub use server::Server;
