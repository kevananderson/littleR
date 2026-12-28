//! Object-relational mapping (ORM) support for data files.
//! This module opens, provides access, and writes the various
//! data files used by the application.
//!
//! The data is owned by a single actor task. [`Orm`] is a cheap, cloneable
//! handle that sends requests to the actor over a tokio channel and awaits
//! the reply, so there is only ever one reader or writer of the data.
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{mpsc, oneshot};
use tokio::time::Instant;

use crate::config::{same_type_name, Config, FieldValues, Owner, PROJECT_NAME};
use crate::error::{Error, Result};
use crate::history::{self, ChangedProjects, History, Item};
use crate::problem::{self, Problem, Severity};
use crate::project::{self, PIndex, Project, Projects};
use crate::requirement::{self, RIndex, Requirement, Requirements};
use crate::yml;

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
/// How long after the first change the changed files are written.
const WRITE_DELAY: Duration = Duration::from_secs(1);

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
    /// The requirements folder.
    root: Arc<Path>,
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

    /// Like [`Orm::open_with`], but if no `requirements` folder is found, use
    /// a new one in `start`. Nothing is created until [`Orm::init`] is called
    /// or a requirement is changed.
    pub fn open_or_new(start: &Path, options: Options) -> Result<Self> {
        let root = match find_requirements_dir(start) {
            Err(Error::RequirementsNotFound { start }) => start.join(REQUIREMENTS_DIR),
            found => found?,
        };
        Self::load(&root, options)
    }

    /// Use `folder` as the requirements folder, without searching, and load
    /// the data as [`Orm::open_with`] does. The folder must exist.
    pub fn open_folder(folder: &Path, options: Options) -> Result<Self> {
        if !folder.is_dir() {
            return Err(Error::FolderNotFound {
                path: folder.to_path_buf(),
            });
        }
        Self::load(folder, options)
    }

    /// Load the data files in the requirements folder `root` and start the actor.
    fn load(root: &Path, options: Options) -> Result<Self> {
        let Loaded {
            config,
            requirements,
            projects,
            problems,
        } = read_files(root);
        if options.lint {
            problem::print_report(&problems);
        }

        let (sender, receiver) = mpsc::channel(CHANNEL_CAPACITY);
        let actor = OrmActor {
            root: root.to_path_buf(),
            config,
            requirements,
            projects,
            problems,
            receiver,
            changed: BTreeSet::new(),
            write_at: None,
            history: History::new(history::DEPTH),
        };
        tokio::spawn(actor.run());

        Ok(Self {
            sender,
            root: root.into(),
        })
    }

    /// The requirements folder.
    pub fn folder(&self) -> &Path {
        &self.root
    }

    /// The folder the requirements folder is in: the project's root, which
    /// the code path of the config is relative to.
    pub fn project_folder(&self) -> &Path {
        self.root.parent().unwrap_or(&self.root)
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
    /// The change is kept so it can be undone, under `scope`: the place it
    /// was made, such as a page. See [`Orm::undo`]. A change that changes
    /// nothing is not kept.
    ///
    /// `change` is applied by the actor, so no other request can come in
    /// between reading and changing the requirement. It can refuse the change
    /// by returning why.
    ///
    /// The file of its type is written one second after the first change
    /// that has not been written yet; see also [`Orm::write_changes`]. If its
    /// type changes, the file of the old type is written too.
    ///
    /// Fails if there is no requirement with index `r`, if `change` refuses,
    /// if the changed requirement is not valid (see [`Requirement::problem`])
    /// or if its new type is not configured; the requirement then stays as
    /// it was.
    pub async fn change_requirement<F>(
        &self,
        r: RIndex,
        scope: impl Into<String>,
        change: F,
    ) -> Result<Requirement>
    where
        F: FnOnce(&mut Requirement) -> std::result::Result<(), String> + Send + 'static,
    {
        let change = Box::new(change);
        let scope = scope.into();
        self.ask(|reply| Request::ChangeRequirement {
            r,
            scope,
            change,
            reply,
        })
        .await?
    }

    /// Change the project with index `p`, and get the changed copy, as
    /// [`Orm::change_requirement`] does for a requirement.
    ///
    /// The project's file is written one second after the first change that
    /// has not been written yet.
    ///
    /// Fails if there is no project with index `p`, if `change` refuses, or
    /// if the changed project is not valid (see [`Project::problem`]); the
    /// project then stays as it was.
    pub async fn change_project<F>(
        &self,
        p: PIndex,
        scope: impl Into<String>,
        change: F,
    ) -> Result<Project>
    where
        F: FnOnce(&mut Project) -> std::result::Result<(), String> + Send + 'static,
    {
        let change = Box::new(change);
        let scope = scope.into();
        self.ask(|reply| Request::ChangeProject {
            p,
            scope,
            change,
            reply,
        })
        .await?
    }

    /// Change the config, and get the changed copy. `change` may change the
    /// requirements and the projects too, as renaming or removing a type or
    /// a field does; every value is then made to follow the formatting rules
    /// of the changed config.
    ///
    /// The change is kept so it can be undone, under `scope`, as for
    /// [`Orm::change_requirement`]. The highest indexes ever used are never
    /// changed by it, nor by undoing it. The config file is written, with
    /// the files of the types whose requirements changed, one second after
    /// the first change that has not been written yet. The file of a type
    /// taken off the list is deleted then, as it holds no requirement.
    ///
    /// Fails, changing nothing, if `change` refuses or if the changed config
    /// is not valid with the changed requirements (see [`Config::problem`]).
    pub async fn change_config<F>(&self, scope: impl Into<String>, change: F) -> Result<Config>
    where
        F: FnOnce(&mut Config, &mut Requirements, &mut Projects) -> std::result::Result<(), String>
            + Send
            + 'static,
    {
        let change = Box::new(change);
        let scope = scope.into();
        self.ask(|reply| Request::ChangeConfig {
            scope,
            change,
            reply,
        })
        .await?
    }

    /// Add a new requirement, and get its r index: one more than the highest
    /// r index ever used. The `[index]` section of the config file is written
    /// with it first; if that fails, nothing is added. Its labels are made to
    /// follow the formatting rules. Adding it cannot be undone. Its file is written
    /// as for any change.
    ///
    /// Fails if the requirement is not valid (see [`Requirement::problem`]),
    /// if its type is not configured, or if no r index is left.
    pub async fn create_requirement(&self, requirement: Requirement) -> Result<RIndex> {
        self.ask(|reply| Request::CreateRequirement { requirement, reply })
            .await?
    }

    /// Delete the requirement with index `r`, and take it out of every
    /// project that holds it; the requirements directly below it there take
    /// its place. Get the projects it was taken out of, in index order.
    ///
    /// The highest indexes ever used are written to the `[index]` section of
    /// the config file first, so the index is not used again; if that fails,
    /// nothing is deleted. The delete cannot be undone. Its files are written
    /// as for any change.
    ///
    /// Fails if there is no requirement with index `r`.
    pub async fn delete_requirement(&self, r: RIndex) -> Result<Vec<PIndex>> {
        self.ask(|reply| Request::DeleteRequirement { r, reply })
            .await?
    }

    /// Make every value of a requirement and every project name follow the
    /// formatting rules of the config, and get how many requirements and
    /// projects changed. Their files are written as for any change, but the
    /// changes are not kept for undo.
    ///
    /// Call it once the user accepts the problems found when the files were
    /// opened, which include a warning for each value that does not follow
    /// the rules.
    pub async fn clean_values(&self) -> Result<usize> {
        self.ask(|reply| Request::CleanValues { reply }).await
    }

    /// Read every file of the requirements folder again, as when the ORM was
    /// opened, in place of what it holds: the configuration, the
    /// requirements, the projects and the problems. The undo history starts
    /// empty. Changes not written yet are lost, so call it only when none
    /// can have been made, such as before the problems are acknowledged.
    pub async fn reread(&self) -> Result<()> {
        self.ask(|reply| Request::Reread { reply }).await
    }

    /// Undo the latest change made in `scope` that is not undone yet, and get
    /// the requirement or project it changed, as it is now. `None` if there
    /// is nothing to undo.
    ///
    /// The last [`history::DEPTH`] changes, of every scope together, are
    /// kept. Fails, changing nothing, if the requirement or project is no
    /// longer as it was after the change, because it was changed in some
    /// other way since. A redo fails the same way if it is no longer as it was
    /// before the change.
    pub async fn undo(&self, scope: impl Into<String>) -> Result<Option<Item>> {
        let scope = scope.into();
        self.ask(|reply| Request::Step {
            scope,
            undo: true,
            reply,
        })
        .await?
    }

    /// Redo the change undone last in `scope`, and get the requirement or
    /// project it changed, as it is now. `None` if there is nothing to redo:
    /// nothing was undone, or a change was made in the scope since.
    pub async fn redo(&self, scope: impl Into<String>) -> Result<Option<Item>> {
        let scope = scope.into();
        self.ask(|reply| Request::Step {
            scope,
            undo: false,
            reply,
        })
        .await?
    }

    /// Write the changed files now, instead of waiting for the timer. Call it
    /// before the program ends, so no change is lost.
    ///
    /// A file that cannot be written stays changed, and is tried again the
    /// next time.
    pub async fn write_changes(&self) -> Result<()> {
        self.ask(|reply| Request::WriteChanges { reply }).await?
    }

    /// Create the missing folders of the requirements folder, and write the
    /// missing default files: the config file, and the `<type>.yml` file of
    /// each configured type. Files that exist are not changed.
    ///
    /// Returns the folders and files created.
    pub async fn init(&self) -> Result<Vec<PathBuf>> {
        self.ask(|reply| Request::Init { reply }).await?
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
/// A change to a project. Returns why it is refused, if it is.
type ProjectChange = Box<dyn FnOnce(&mut Project) -> std::result::Result<(), String> + Send>;
/// A change to the config, and to the requirements with it. Returns why it
/// is refused, if it is.
type ConfigChange = Box<
    dyn FnOnce(&mut Config, &mut Requirements, &mut Projects) -> std::result::Result<(), String>
        + Send,
>;

/// A file the actor writes.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum File {
    /// The config file.
    Config,
    /// The `<type>.yml` file of a requirement type.
    Type(String),
    /// The file of a project.
    Project(PIndex),
}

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
        scope: String,
        change: Change,
        reply: oneshot::Sender<Result<Requirement>>,
    },
    CreateRequirement {
        requirement: Requirement,
        reply: oneshot::Sender<Result<RIndex>>,
    },
    DeleteRequirement {
        r: RIndex,
        reply: oneshot::Sender<Result<Vec<PIndex>>>,
    },
    /// Undo or redo.
    Step {
        scope: String,
        undo: bool,
        reply: oneshot::Sender<Result<Option<Item>>>,
    },
    ChangeProject {
        p: PIndex,
        scope: String,
        change: ProjectChange,
        reply: oneshot::Sender<Result<Project>>,
    },
    ChangeConfig {
        scope: String,
        change: ConfigChange,
        reply: oneshot::Sender<Result<Config>>,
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
    WriteChanges {
        reply: oneshot::Sender<Result<()>>,
    },
    CleanValues {
        reply: oneshot::Sender<usize>,
    },
    Init {
        reply: oneshot::Sender<Result<Vec<PathBuf>>>,
    },
    Reread {
        reply: oneshot::Sender<()>,
    },
}

/// Owns the data. Runs as a tokio task until every [`Orm`] handle is dropped.
struct OrmActor {
    /// The requirements folder.
    root: PathBuf,
    config: Config,
    requirements: Requirements,
    projects: Projects,
    /// The problems found when the files were opened.
    problems: Vec<Problem>,
    receiver: mpsc::Receiver<Request>,
    /// The files that must be written.
    changed: BTreeSet<File>,
    /// When to write them.
    write_at: Option<Instant>,
    /// The changes, to undo and redo.
    history: History,
}

impl OrmActor {
    async fn run(mut self) {
        loop {
            let request = match self.write_at {
                Some(at) => tokio::select! {
                    request = self.receiver.recv() => request,
                    () = tokio::time::sleep_until(at) => {
                        // A failure is logged, and tried again later.
                        let _ = self.write_changes();
                        continue;
                    }
                },
                None => self.receiver.recv().await,
            };
            match request {
                Some(request) => self.handle(request),
                None => break,
            }
        }
        // Every handle was dropped; write what is left.
        let _ = self.write_changes();
    }

    fn handle(&mut self, request: Request) {
        // A failed send means the caller stopped waiting; that is not an error here.
        match request {
            Request::GetConfig { reply } => {
                let _ = reply.send(self.config.clone());
            }
            Request::Reread { reply } => {
                let loaded = read_files(&self.root);
                self.config = loaded.config;
                self.requirements = loaded.requirements;
                self.projects = loaded.projects;
                self.problems = loaded.problems;
                self.changed.clear();
                self.write_at = None;
                self.history = History::new(history::DEPTH);
                let _ = reply.send(());
            }
            Request::GetRequirements { reply } => {
                let _ = reply.send(self.requirements.clone());
            }
            Request::GetRequirement { r, reply } => {
                let _ = reply.send(self.requirements.get(&r).cloned());
            }
            Request::ChangeRequirement {
                r,
                scope,
                change,
                reply,
            } => {
                let _ = reply.send(self.change_requirement(r, scope, change));
            }
            Request::ChangeProject {
                p,
                scope,
                change,
                reply,
            } => {
                let _ = reply.send(self.change_project(p, scope, change));
            }
            Request::ChangeConfig {
                scope,
                change,
                reply,
            } => {
                let _ = reply.send(self.change_config(scope, change));
            }
            Request::CreateRequirement { requirement, reply } => {
                let _ = reply.send(self.create_requirement(requirement));
            }
            Request::DeleteRequirement { r, reply } => {
                let _ = reply.send(self.delete_requirement(r));
            }
            Request::Step { scope, undo, reply } => {
                let _ = reply.send(self.step(&scope, undo));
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
            Request::WriteChanges { reply } => {
                let _ = reply.send(self.write_changes());
            }
            Request::CleanValues { reply } => {
                let _ = reply.send(self.clean_values());
            }
            Request::Init { reply } => {
                let _ = reply.send(self.init());
            }
        }
    }
}

impl OrmActor {
    fn change_requirement(
        &mut self,
        r: RIndex,
        scope: String,
        change: Change,
    ) -> Result<Requirement> {
        let Some(current) = self.requirements.get_mut(&r) else {
            return Err(Error::RequirementNotFound(r));
        };
        // Change a copy, so that a refused change leaves no trace.
        let mut changed = current.clone();
        let refused = |reason: String| Error::InvalidRequirement { r, reason };
        change(&mut changed).map_err(refused)?;
        changed.expand_indexes();
        self.config.clean_requirement(&mut changed);
        if let Some(reason) = changed.problem() {
            return Err(refused(reason.into()));
        }
        if let Some(reason) = self.config.requirement_problem(Some(current), &changed) {
            return Err(refused(reason));
        }
        let types = &self.config.requirements.types;
        if changed.kind != current.kind && !types.contains(&changed.kind) {
            return Err(refused(format!(
                "The type `{}` is not configured.",
                changed.kind
            )));
        }
        if changed == *current {
            return Ok(changed);
        }
        let before = std::mem::replace(current, changed.clone());
        self.mark_changed(File::Type(before.kind.clone()));
        self.mark_changed(File::Type(changed.kind.clone()));
        let after = Item::Requirement(r, changed.clone());
        self.history
            .record(scope, Item::Requirement(r, before), after);
        Ok(changed)
    }

    fn change_project(
        &mut self,
        p: PIndex,
        scope: String,
        change: ProjectChange,
    ) -> Result<Project> {
        let Some(current) = self.projects.get_mut(&p) else {
            return Err(Error::ProjectNotFound(p));
        };
        // Change a copy, so that a refused change leaves no trace.
        let mut changed = current.clone();
        let refused = |reason: String| Error::InvalidProject { p, reason };
        change(&mut changed).map_err(refused)?;
        changed.expand_indexes();
        self.config.clean_project(&mut changed);
        if let Some(reason) = changed.problem(&self.requirements) {
            return Err(refused(reason));
        }
        if let Some(reason) = self.config.project_problem(Some(current), &changed) {
            return Err(refused(reason));
        }
        if changed == *current {
            return Ok(changed);
        }
        let before = std::mem::replace(current, changed.clone());
        self.mark_changed(File::Project(p));
        let after = Item::Project(p, changed.clone());
        self.history.record(scope, Item::Project(p, before), after);
        Ok(changed)
    }

    fn change_config(&mut self, scope: String, change: ConfigChange) -> Result<Config> {
        // Change copies, so that a refused change leaves no trace.
        let mut config = self.config.clone();
        let mut requirements = self.requirements.clone();
        let mut projects = self.projects.clone();
        let refused = |reason: String| Error::InvalidConfig { reason };
        change(&mut config, &mut requirements, &mut projects).map_err(refused)?;
        config.index = self.config.index.clone();
        for requirement in requirements.values_mut() {
            config.clean_requirement(requirement);
        }
        for project in projects.values_mut() {
            config.clean_project(project);
        }
        if let Some(reason) = config.problem(&requirements, &projects) {
            return Err(refused(reason));
        }
        let changed: Requirements = (requirements.into_iter())
            .filter(|(r, requirement)| self.requirements.get(r) != Some(requirement))
            .collect();
        // A change to a config does not add or take away projects.
        let changed_projects: ChangedProjects = (projects.into_iter())
            .filter(|(p, project)| self.projects.get(p).is_some_and(|before| before != project))
            .collect();
        if config == self.config && changed.is_empty() && changed_projects.is_empty() {
            return Ok(config);
        }
        let before: Requirements = (changed.keys())
            .filter_map(|r| self.requirements.get(r).map(|req| (*r, req.clone())))
            .collect();
        let before_projects: ChangedProjects = (changed_projects.keys())
            .filter_map(|p| self.projects.get(p).map(|project| (*p, project.clone())))
            .collect();
        let before = Item::Config(Box::new(self.config.clone()), before, before_projects);
        let after = Item::Config(
            Box::new(config.clone()),
            changed.clone(),
            changed_projects.clone(),
        );
        self.apply_config(config.clone(), changed, changed_projects);
        self.history.record(scope, before, after);
        Ok(config)
    }

    /// Make `config` the config, keeping the highest indexes ever used, and
    /// put in the `requirements` and `projects` it changed, marking the files
    /// to write.
    fn apply_config(
        &mut self,
        mut config: Config,
        requirements: Requirements,
        projects: ChangedProjects,
    ) {
        config.index = self.config.index.clone();
        let old = std::mem::replace(&mut self.config, config);
        let old_types: BTreeSet<_> = old.requirements.types.into_iter().collect();
        let new_types: BTreeSet<_> = self.config.requirements.types.iter().cloned().collect();
        let mut kinds: BTreeSet<String> = old_types
            .symmetric_difference(&new_types)
            .cloned()
            .collect();
        // The fields are written in their order, so a change to them is a
        // change to every file.
        if old.requirements.fields != self.config.requirements.fields {
            kinds.extend(new_types);
            kinds.extend(self.requirements.values().map(|req| req.kind.clone()));
        }
        for (r, requirement) in requirements {
            kinds.insert(requirement.kind.clone());
            if let Some(before) = self.requirements.insert(r, requirement) {
                kinds.insert(before.kind);
            }
        }
        for (p, project) in projects {
            self.projects.insert(p, project);
            self.mark_changed(File::Project(p));
        }
        // So are the project fields.
        if old.projects.fields != self.config.projects.fields {
            let all: Vec<PIndex> = self.projects.keys().copied().collect();
            all.into_iter()
                .for_each(|p| self.mark_changed(File::Project(p)));
        }
        self.mark_changed(File::Config);
        kinds
            .into_iter()
            .for_each(|kind| self.mark_changed(File::Type(kind)));
    }

    fn create_requirement(&mut self, mut requirement: Requirement) -> Result<RIndex> {
        let next = self.config.index.last_r.map_or(1, |r| r.number() + 1);
        let Some(r) = RIndex::new(next) else {
            return Err(Error::NoIndexLeft);
        };
        let refused = |reason: String| Error::InvalidRequirement { r, reason };
        requirement.expand_indexes();
        self.config.clean_requirement(&mut requirement);
        if let Some(reason) = requirement.problem() {
            return Err(refused(reason.into()));
        }
        if let Some(reason) = self.config.requirement_problem(None, &requirement) {
            return Err(refused(reason));
        }
        if !self.config.requirements.types.contains(&requirement.kind) {
            return Err(refused(format!(
                "The type `{}` is not configured.",
                requirement.kind
            )));
        }
        let mut index = self.config.index.clone();
        index.last_r = Some(r);
        index.write_into(&config_path(&self.root))?;
        self.config.index = index;
        self.mark_changed(File::Type(requirement.kind.clone()));
        self.requirements.insert(r, requirement);
        Ok(r)
    }

    fn delete_requirement(&mut self, r: RIndex) -> Result<Vec<PIndex>> {
        let Some(kind) = self.requirements.get(&r).map(|req| req.kind.clone()) else {
            return Err(Error::RequirementNotFound(r));
        };
        self.config.index.write_into(&config_path(&self.root))?;
        self.requirements.remove(&r);
        self.mark_changed(File::Type(kind));
        let mut removed_from: Vec<PIndex> = (self.projects.iter_mut())
            .filter_map(|(p, project)| project.remove(r).ok().map(|()| *p))
            .collect();
        removed_from.sort();
        for &p in &removed_from {
            self.mark_changed(File::Project(p));
        }
        Ok(removed_from)
    }

    /// Undo or redo a change in `scope`.
    fn step(&mut self, scope: &str, undo: bool) -> Result<Option<Item>> {
        if let Some(stepped) = self.step_config(scope, undo) {
            return stepped;
        }
        let found = if undo {
            self.history.next_undo(scope)
        } else {
            self.history.next_redo(scope)
        };
        let Some(change) = found else {
            return Ok(None);
        };
        let (from, to) = if undo {
            (&change.after, &change.before)
        } else {
            (&change.before, &change.after)
        };
        let what = if undo { "undone" } else { "redone" };
        let to = to.clone();
        let files = match (from, &to) {
            (Item::Requirement(r, from), Item::Requirement(_, to)) => {
                let r = *r;
                let Some(current) = self
                    .requirements
                    .get_mut(&r)
                    .filter(|current| *current == from)
                else {
                    let reason = format!(
                        "The requirement was changed elsewhere, so the change cannot be {what}."
                    );
                    return Err(Error::InvalidRequirement { r, reason });
                };
                let old_kind = std::mem::replace(current, to.clone()).kind;
                [File::Type(old_kind), File::Type(to.kind.clone())].to_vec()
            }
            (Item::Project(p, from), Item::Project(_, to)) => {
                let p = *p;
                let Some(current) = self.projects.get_mut(&p).filter(|current| *current == from)
                else {
                    let reason = format!(
                        "The project was changed elsewhere, so the change cannot be {what}."
                    );
                    return Err(Error::InvalidProject { p, reason });
                };
                *current = to.clone();
                vec![File::Project(p)]
            }
            _ => unreachable!("a change is to one requirement or one project; see step_config"),
        };
        change.undone = undo;
        files.into_iter().for_each(|file| self.mark_changed(file));
        Ok(Some(to))
    }

    /// Undo or redo a change to the config in `scope`, if that is the change
    /// to step; `None` if it is not.
    fn step_config(&mut self, scope: &str, undo: bool) -> Option<Result<Option<Item>>> {
        let change = if undo {
            self.history.next_undo(scope)
        } else {
            self.history.next_redo(scope)
        }?;
        let (from, to) = if undo {
            (&change.after, &change.before)
        } else {
            (&change.before, &change.after)
        };
        let (
            Item::Config(from, from_requirements, from_projects),
            Item::Config(to, to_requirements, to_projects),
        ) = (from, to)
        else {
            return None;
        };
        let mut from = (**from).clone();
        from.index = self.config.index.clone();
        let as_it_was = from == self.config
            && (from_requirements.iter())
                .all(|(r, requirement)| self.requirements.get(r) == Some(requirement))
            && (from_projects.iter()).all(|(p, project)| self.projects.get(p) == Some(project));
        if !as_it_was {
            let what = if undo { "undone" } else { "redone" };
            let reason =
                format!("The configuration was changed elsewhere, so the change cannot be {what}.");
            return Some(Err(Error::InvalidConfig { reason }));
        }
        let (to, to_requirements, to_projects) =
            ((**to).clone(), to_requirements.clone(), to_projects.clone());
        change.undone = undo;
        self.apply_config(to, to_requirements.clone(), to_projects.clone());
        Some(Ok(Some(Item::Config(
            Box::new(self.config.clone()),
            to_requirements,
            to_projects,
        ))))
    }

    fn clean_values(&mut self) -> usize {
        let mut files = Vec::new();
        for requirement in self.requirements.values_mut() {
            let mut clean = requirement.clone();
            self.config.clean_requirement(&mut clean);
            if clean != *requirement {
                *requirement = clean;
                files.push(File::Type(requirement.kind.clone()));
            }
        }
        for (p, project) in self.projects.iter_mut() {
            let mut clean = project.clone();
            self.config.clean_project(&mut clean);
            if clean != *project {
                *project = clean;
                files.push(File::Project(*p));
            }
        }
        let count = files.len();
        files.into_iter().for_each(|file| self.mark_changed(file));
        count
    }

    /// Note that a file must be written, and start the timer if it is not
    /// running.
    fn mark_changed(&mut self, file: File) {
        self.changed.insert(file);
        self.write_at
            .get_or_insert_with(|| Instant::now() + WRITE_DELAY);
    }

    /// Write every changed file. Failures are logged; their files stay
    /// changed. Returns the first failure.
    fn write_changes(&mut self) -> Result<()> {
        self.write_at = None;
        let mut first_error = None;
        for file in std::mem::take(&mut self.changed) {
            let written = match &file {
                File::Config => self.config.write(&config_path(&self.root)),
                File::Type(kind) => self.write_type(kind),
                File::Project(p) => self.write_project(*p),
            };
            if let Err(e) = written {
                log::error!("{e}");
                self.changed.insert(file);
                first_error.get_or_insert(e);
            }
        }
        first_error.map_or(Ok(()), Err)
    }

    /// Write a project to its file.
    fn write_project(&self, p: PIndex) -> Result<()> {
        let Some(project) = self.projects.get(&p) else {
            return Ok(());
        };
        let path = project::file_path(&self.root.join(PROJECT_FILES_DIR), p);
        project::write_file(&path, project, &self.config.projects.fields)?;
        log::debug!("wrote {}", path.display());
        Ok(())
    }

    /// Write the requirements of a type to its file. The file of a type no
    /// longer in the list, holding no requirement, is deleted instead, unless
    /// a type in the list has the same file, its name differing only in case.
    fn write_type(&self, kind: &str) -> Result<()> {
        let of_type: Requirements = (self.requirements.iter())
            .filter(|(_, req)| req.kind == kind)
            .map(|(r, req)| (*r, req.clone()))
            .collect();
        let path = self.type_file(kind);
        let types = &self.config.requirements.types;
        if of_type.is_empty() && !types.iter().any(|other| same_type_name(other, kind)) {
            return match std::fs::remove_file(&path) {
                Ok(()) => {
                    log::debug!("deleted {}", path.display());
                    Ok(())
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(source) => Err(Error::Io { path, source }),
            };
        }
        requirement::write_file(&path, &of_type, &self.config.requirements.fields)?;
        log::debug!("wrote {}", path.display());
        Ok(())
    }

    /// The file that holds the requirements of a type.
    fn type_file(&self, kind: &str) -> PathBuf {
        requirement::file_path(&self.root.join(REQUIREMENT_FILES_DIR), kind)
    }

    fn init(&mut self) -> Result<Vec<PathBuf>> {
        let mut created = Vec::new();
        for dir in [CONFIG_FILE[0], PROJECT_FILES_DIR, REQUIREMENT_FILES_DIR] {
            let path = self.root.join(dir);
            if !path.is_dir() {
                std::fs::create_dir_all(&path).map_err(|source| Error::Io {
                    path: path.clone(),
                    source,
                })?;
                created.push(path);
            }
        }
        let path = config_path(&self.root);
        if !path.exists() {
            self.config.write(&path)?;
            created.push(path);
        }
        for kind in self.config.requirements.types.clone() {
            let path = self.type_file(&kind);
            if !path.exists() {
                self.write_type(&kind)?;
                self.changed.remove(&File::Type(kind));
                created.push(path);
            }
        }
        Ok(created)
    }
}

/// Path to the config file inside a requirements folder.
fn config_path(requirements: &Path) -> PathBuf {
    CONFIG_FILE
        .iter()
        .fold(requirements.to_path_buf(), |p, part| p.join(part))
}

/// What is read from the files of a requirements folder.
struct Loaded {
    config: Config,
    requirements: Requirements,
    projects: Projects,
    problems: Vec<Problem>,
}

/// Read the data files in the requirements folder `root`, and write the
/// problems found in them to the log.
fn read_files(root: &Path) -> Loaded {
    let mut problems = Vec::new();
    let config = Config::load(&config_path(root), &mut problems);
    let requirements = requirement::load_all_with_config(
        &root.join(REQUIREMENT_FILES_DIR),
        &config,
        &mut problems,
    );
    let projects = project::load_all(
        &root.join(PROJECT_FILES_DIR),
        &config,
        &requirements,
        &mut problems,
    );
    for (p, project) in &projects {
        let mut clean = project.clone();
        config.clean_project(&mut clean);
        for name in config.fields_of(Owner::Projects) {
            let (value, becomes) = (project.value(name), clean.value(name));
            if value == becomes {
                continue;
            }
            let what = match name.as_str() {
                PROJECT_NAME => "the name".to_string(),
                _ => format!("the `{name}`"),
            };
            problems.push(Problem {
                severity: Severity::Warning,
                title: format!("{what} of {p} does not follow the formatting rules"),
                note: format!(
                    "it becomes `{becomes}` when the problems are accepted in the server; the \
                     config asks for {}",
                    config.project_rules(name).describe()
                ),
                path: yml::file_path(&root.join(PROJECT_FILES_DIR), &p.to_string()),
                location: None,
            });
        }
    }
    let mut config = config;
    let index = &mut config.index;
    index.last_r = index.last_r.max(requirements.keys().max().copied());
    index.last_p = index.last_p.max(projects.keys().max().copied());

    // Report them file by file, in the order they are in each file.
    problems.sort_by_key(|p| {
        (
            p.path.clone(),
            p.location.as_ref().map(|at| (at.line, at.column)),
        )
    });
    problems.iter().for_each(Problem::log);
    Loaded {
        config,
        requirements,
        projects,
        problems,
    }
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
            assert_eq!(
                find_requirements_dir(&outer.join(inside)).unwrap(),
                outer,
                "{inside:?}"
            );
        }
    }

    #[test]
    fn reports_missing_requirements_dir() {
        let root = crate_dir().ancestors().last().unwrap();
        let err = find_requirements_dir(root).unwrap_err();
        assert!(matches!(err, Error::RequirementsNotFound { .. }));
    }
}
