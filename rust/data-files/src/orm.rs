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
use crate::project::{self, PIndex, Project, Projects};
use crate::requirement::{self, RIndex, Requirement, Requirements};

/// Name of the folder that holds all data files.
const REQUIREMENTS_DIR: &str = "requirements";
/// Location of the config file inside the requirements folder.
const CONFIG_FILE: &[&str] = &["config", "config.toml"];
/// Folder inside the requirements folder that holds the `<type>.yml` files.
const REQUIREMENT_FILES_DIR: &str = "requirements";
/// Folder inside the requirements folder that holds the project files.
const PROJECT_FILES_DIR: &str = "projects";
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
        let root = find_requirements_dir(start)?;
        let config = Config::load(&config_path(&root));
        let requirements =
            requirement::load_all(&root.join(REQUIREMENT_FILES_DIR), &config.requirements.types);
        let projects = project::load_all(&root.join(PROJECT_FILES_DIR), &requirements);

        let (sender, receiver) = mpsc::channel(CHANNEL_CAPACITY);
        let actor = OrmActor {
            config,
            requirements,
            projects,
            receiver,
        };
        tokio::spawn(actor.run());

        Ok(Self { sender })
    }

    /// Get a copy of the current configuration.
    pub async fn config(&self) -> Result<Config> {
        self.ask(|reply| Request::GetConfig { reply }).await
    }

    /// Get a copy of all requirements, keyed by r index.
    pub async fn requirements(&self) -> Result<Requirements> {
        self.ask(|reply| Request::GetRequirements { reply }).await
    }

    /// Get a copy of one requirement, or `None` if there is none with index `r`.
    pub async fn requirement(&self, r: RIndex) -> Result<Option<Requirement>> {
        self.ask(|reply| Request::GetRequirement { r, reply }).await
    }

    /// Get a copy of all projects, keyed by p index.
    pub async fn projects(&self) -> Result<Projects> {
        self.ask(|reply| Request::GetProjects { reply }).await
    }

    /// Get a copy of one project, or `None` if there is none with index `p`.
    pub async fn project(&self, p: PIndex) -> Result<Option<Project>> {
        self.ask(|reply| Request::GetProject { p, reply }).await
    }

    /// Send a request to the actor and wait for its reply.
    async fn ask<T>(&self, make: impl FnOnce(oneshot::Sender<T>) -> Request) -> Result<T> {
        let (reply, response) = oneshot::channel();
        self.sender
            .send(make(reply))
            .await
            .map_err(|_| Error::ActorClosed)?;
        response.await.map_err(|_| Error::ActorClosed)
    }
}

/// Messages the actor understands. Each carries a channel for the reply.
// Only read requests exist so far; write requests will follow.
#[allow(clippy::enum_variant_names)]
#[derive(Debug)]
enum Request {
    GetConfig {
        reply: oneshot::Sender<Config>,
    },
    GetRequirements {
        reply: oneshot::Sender<Requirements>,
    },
    GetRequirement {
        r: RIndex,
        reply: oneshot::Sender<Option<Requirement>>,
    },
    GetProjects {
        reply: oneshot::Sender<Projects>,
    },
    GetProject {
        p: PIndex,
        reply: oneshot::Sender<Option<Project>>,
    },
}

/// Owns the data. Runs as a tokio task until every [`Orm`] handle is dropped.
struct OrmActor {
    config: Config,
    requirements: Requirements,
    projects: Projects,
    receiver: mpsc::Receiver<Request>,
}

impl OrmActor {
    async fn run(mut self) {
        while let Some(request) = self.receiver.recv().await {
            self.handle(request);
        }
    }

    fn handle(&mut self, request: Request) {
        // A failed send means the caller stopped waiting; that is not an error here.
        match request {
            Request::GetConfig { reply } => {
                let _ = reply.send(self.config.clone());
            }
            Request::GetRequirements { reply } => {
                let _ = reply.send(self.requirements.clone());
            }
            Request::GetRequirement { r, reply } => {
                let _ = reply.send(self.requirements.get(&r).cloned());
            }
            Request::GetProjects { reply } => {
                let _ = reply.send(self.projects.clone());
            }
            Request::GetProject { p, reply } => {
                let _ = reply.send(self.projects.get(&p).cloned());
            }
        }
    }
}

/// Path to the config file inside a requirements folder.
fn config_path(requirements: &Path) -> PathBuf {
    CONFIG_FILE.iter().fold(requirements.to_path_buf(), |p, part| p.join(part))
}

/// Look in `start` and each of its parents for a `requirements` folder.
/// The config file inside it is optional; see [`Config::load`].
fn find_requirements_dir(start: &Path) -> Result<PathBuf> {
    start
        .ancestors()
        .map(|dir| dir.join(REQUIREMENTS_DIR))
        .find(|candidate| candidate.is_dir())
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
}
