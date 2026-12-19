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
use crate::problem::{self, Problem};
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

/// How to open the data files.
#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    /// Print every problem found to the standard output, in the style of the
    /// Rust compiler, followed by a summary.
    pub lint: bool,
}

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
        Self::open_from(Path::new("."))
    }

    /// Like [`Orm::new`], but starts the search for the `requirements`
    /// folder at `start` instead of the current working directory.
    pub fn open_from(start: &Path) -> Result<Self> {
        Self::open_with(start, Options::default())
    }

    /// Like [`Orm::open_from`], with options.
    ///
    /// Problems found in the files do not stop them from being opened. They
    /// are written to the log; see also [`Orm::check`] and [`Options::lint`].
    pub fn open_with(start: &Path, options: Options) -> Result<Self> {
        Self::load(&find_requirements_dir(start)?, options)
    }

    /// Use `folder` as the requirements folder, without searching, and load
    /// the data as [`Orm::open_with`] does.
    ///
    /// The folder must exist. Its `config`, `projects` and `requirements`
    /// folders are created if they are missing.
    pub fn open_folder(folder: &Path, options: Options) -> Result<Self> {
        if !folder.is_dir() {
            return Err(Error::FolderNotFound {
                path: folder.to_path_buf(),
            });
        }
        for dir in [CONFIG_FILE[0], PROJECT_FILES_DIR, REQUIREMENT_FILES_DIR] {
            let path = folder.join(dir);
            std::fs::create_dir_all(&path).map_err(|source| Error::Io { path, source })?;
        }
        Self::load(folder, options)
    }

    /// Load the data files in the requirements folder `root` and start the actor.
    fn load(root: &Path, options: Options) -> Result<Self> {
        let mut problems = Vec::new();
        let config = Config::load(&config_path(root), &mut problems);
        let requirements = requirement::load_all(
            &root.join(REQUIREMENT_FILES_DIR),
            &config.requirements.types,
            &mut problems,
        );
        let projects =
            project::load_all(&root.join(PROJECT_FILES_DIR), &requirements, &mut problems);

        // Report them file by file, in the order they are in each file.
        problems.sort_by_key(|p| {
            (p.path.clone(), p.location.as_ref().map(|at| (at.line, at.column)))
        });
        problems.iter().for_each(Problem::log);
        if options.lint {
            problem::print_report(&problems);
        }

        let (sender, receiver) = mpsc::channel(CHANNEL_CAPACITY);
        let actor = OrmActor {
            config,
            requirements,
            projects,
            problems,
            receiver,
        };
        tokio::spawn(actor.run());

        Ok(Self { sender })
    }

    /// Whether the files were opened without finding any problem, neither
    /// errors nor warnings.
    pub async fn check(&self) -> Result<bool> {
        Ok(self.problems().await?.is_empty())
    }

    /// Get a copy of the problems found when the files were opened.
    pub async fn problems(&self) -> Result<Vec<Problem>> {
        self.ask(|reply| Request::GetProblems { reply }).await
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

    /// Change the requirement with index `r`, and get the changed copy.
    ///
    /// `change` is applied by the actor, so no other request can come in
    /// between reading and changing the requirement. It can refuse the change
    /// by returning why.
    ///
    /// Only the ORM's copy changes; the files are not written. Fails if there
    /// is no requirement with index `r`, if `change` refuses, or if the
    /// changed requirement is not valid (see [`Requirement::problem`]); the
    /// requirement then stays as it was.
    pub async fn change_requirement<F>(&self, r: RIndex, change: F) -> Result<Requirement>
    where
        F: FnOnce(&mut Requirement) -> std::result::Result<(), String> + Send + 'static,
    {
        let change = Box::new(change);
        self.ask(|reply| Request::ChangeRequirement { r, change, reply })
            .await?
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

/// A change to a requirement. Returns why it is refused, if it is.
type Change = Box<dyn FnOnce(&mut Requirement) -> std::result::Result<(), String> + Send>;

/// Messages the actor understands. Each carries a channel for the reply.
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
    ChangeRequirement {
        r: RIndex,
        change: Change,
        reply: oneshot::Sender<Result<Requirement>>,
    },
    GetProjects {
        reply: oneshot::Sender<Projects>,
    },
    GetProject {
        p: PIndex,
        reply: oneshot::Sender<Option<Project>>,
    },
    GetProblems {
        reply: oneshot::Sender<Vec<Problem>>,
    },
}

/// Owns the data. Runs as a tokio task until every [`Orm`] handle is dropped.
struct OrmActor {
    config: Config,
    requirements: Requirements,
    projects: Projects,
    /// The problems found when the files were opened.
    problems: Vec<Problem>,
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
            Request::ChangeRequirement { r, change, reply } => {
                let _ = reply.send(self.change_requirement(r, change));
            }
            Request::GetProjects { reply } => {
                let _ = reply.send(self.projects.clone());
            }
            Request::GetProject { p, reply } => {
                let _ = reply.send(self.projects.get(&p).cloned());
            }
            Request::GetProblems { reply } => {
                let _ = reply.send(self.problems.clone());
            }
        }
    }
}

impl OrmActor {
    fn change_requirement(&mut self, r: RIndex, change: Change) -> Result<Requirement> {
        let Some(current) = self.requirements.get_mut(&r) else {
            return Err(Error::RequirementNotFound(r));
        };
        // Change a copy, so that a refused change leaves no trace.
        let mut changed = current.clone();
        let refused = |reason: String| Error::InvalidRequirement { r, reason };
        change(&mut changed).map_err(refused)?;
        if let Some(reason) = changed.problem() {
            return Err(refused(reason.into()));
        }
        *current = changed.clone();
        Ok(changed)
    }
}

/// Path to the config file inside a requirements folder.
fn config_path(requirements: &Path) -> PathBuf {
    CONFIG_FILE.iter().fold(requirements.to_path_buf(), |p, part| p.join(part))
}

/// Look in `start` and each of its parents for a `requirements` folder.
/// The config file inside it is optional; see [`Config::load`].
///
/// The folder has a `requirements` folder of its own, for the `<type>.yml`
/// files. That one is passed over when searching from inside the outer one.
fn find_requirements_dir(start: &Path) -> Result<PathBuf> {
    // A relative path has no parents to search, and links need the full path.
    let start = std::path::absolute(start).map_err(|source| Error::Io {
        path: start.to_path_buf(),
        source,
    })?;
    start
        .ancestors()
        .map(|dir| (dir, dir.join(REQUIREMENTS_DIR)))
        .filter(|(dir, found)| {
            !dir.ends_with(REQUIREMENTS_DIR) || found.join(REQUIREMENT_FILES_DIR).is_dir()
        })
        .map(|(_, found)| found)
        .find(|found| found.is_dir())
        .ok_or_else(|| Error::RequirementsNotFound {
            start: start.clone(),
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
    fn finds_the_outer_folder_from_inside_it() {
        let outer = find_requirements_dir(crate_dir()).unwrap();
        for inside in ["", "config", "projects", "requirements"] {
            assert_eq!(find_requirements_dir(&outer.join(inside)).unwrap(), outer, "{inside:?}");
        }
    }

    #[test]
    fn reports_missing_requirements_dir() {
        let root = crate_dir().ancestors().last().unwrap();
        let err = find_requirements_dir(root).unwrap_err();
        assert!(matches!(err, Error::RequirementsNotFound { .. }));
    }
}
