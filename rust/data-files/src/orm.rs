//! Object-relational mapping (ORM) support for data files.
//! This module opens, provides access, and writes the various
//! data files used by the application.
//!
//! The data is owned by a single actor task. [`Orm`] is a cheap, cloneable
//! handle that sends requests to the actor over a tokio channel and awaits
//! the reply, so there is only ever one reader or writer of the data.
use std::path::{Path, PathBuf};

use tokio::sync::{mpsc, oneshot};

use crate::config::Config;
use crate::error::{Error, Result};

/// Name of the folder that holds all data files.
const REQUIREMENTS_DIR: &str = "requirements";
/// Location of the config file inside the requirements folder.
const CONFIG_FILE: &[&str] = &["config", "config.toml"];
/// How many requests may wait in the actor's queue.
const CHANNEL_CAPACITY: usize = 32;

/// Handle to the data files. Clone it freely; all clones talk to the same actor.
#[derive(Clone, Debug)]
pub struct Orm {
    sender: mpsc::Sender<Request>,
}

impl Orm {
    /// Find the `requirements` folder starting from the current working
    /// directory, load the data, and start the actor.
    ///
    /// Must be called from inside a tokio runtime.
    pub fn new() -> Result<Self> {
        let cwd = std::env::current_dir().map_err(|source| Error::Io {
            path: PathBuf::from("."),
            source,
        })?;
        Self::open_from(&cwd)
    }

    /// Like [`Orm::new`], but starts the search for the `requirements`
    /// folder at `start` instead of the current working directory.
    pub fn open_from(start: &Path) -> Result<Self> {
        let requirements = find_requirements_dir(start)?;
        let config = Config::load(&config_path(&requirements))?;

        let (sender, receiver) = mpsc::channel(CHANNEL_CAPACITY);
        let actor = OrmActor { config, receiver };
        tokio::spawn(actor.run());

        Ok(Self { sender })
    }

    /// Get a copy of the current configuration.
    pub async fn config(&self) -> Result<Config> {
        let (reply, response) = oneshot::channel();
        self.sender
            .send(Request::GetConfig { reply })
            .await
            .map_err(|_| Error::ActorClosed)?;
        response.await.map_err(|_| Error::ActorClosed)
    }
}

/// Messages the actor understands. Each carries a channel for the reply.
#[derive(Debug)]
enum Request {
    GetConfig { reply: oneshot::Sender<Config> },
}

/// Owns the data. Runs as a tokio task until every [`Orm`] handle is dropped.
struct OrmActor {
    config: Config,
    receiver: mpsc::Receiver<Request>,
}

impl OrmActor {
    async fn run(mut self) {
        while let Some(request) = self.receiver.recv().await {
            self.handle(request);
        }
    }

    fn handle(&mut self, request: Request) {
        match request {
            Request::GetConfig { reply } => {
                // The caller may have stopped waiting; that is not an error here.
                let _ = reply.send(self.config.clone());
            }
        }
    }
}

/// Path to the config file inside a requirements folder.
fn config_path(requirements: &Path) -> PathBuf {
    CONFIG_FILE.iter().fold(requirements.to_path_buf(), |p, part| p.join(part))
}

/// Look in `start` and each of its parents for a `requirements` folder that
/// contains `config/config.toml`.
fn find_requirements_dir(start: &Path) -> Result<PathBuf> {
    start
        .ancestors()
        .map(|dir| dir.join(REQUIREMENTS_DIR))
        .find(|candidate| config_path(candidate).is_file())
        .ok_or_else(|| Error::RequirementsNotFound {
            start: start.to_path_buf(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The crate lives in `rust/data-files`, so searching from here should
    /// find the repository's `requirements` folder two levels up.
    fn crate_dir() -> &'static Path {
        Path::new(env!("CARGO_MANIFEST_DIR"))
    }

    #[test]
    fn finds_requirements_in_a_parent_directory() {
        let found = find_requirements_dir(crate_dir()).unwrap();
        assert!(found.ends_with(REQUIREMENTS_DIR));
        assert!(config_path(&found).is_file());
    }

    #[test]
    fn reports_missing_requirements_dir() {
        let root = crate_dir().ancestors().last().unwrap();
        let err = find_requirements_dir(root).unwrap_err();
        assert!(matches!(err, Error::RequirementsNotFound { .. }));
    }

    #[tokio::test]
    async fn actor_returns_config() {
        let orm = Orm::open_from(crate_dir()).unwrap();
        let config = orm.config().await.unwrap();
        assert!(!config.code_path.as_os_str().is_empty());

        // Clones share the same actor.
        let other = orm.clone();
        assert_eq!(other.config().await.unwrap(), config);
    }
}
