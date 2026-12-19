//! Integration tests for the ORM actor. Reading uses the repository's own
//! `requirements` folder; changing uses a folder in the system temp folder,
//! since changes are written to the files.
use std::path::{Path, PathBuf};
use std::time::Duration;

use data_files::requirement::load_all;
use data_files::{project, Config, Error, Orm, PIndex, RIndex, Requirements};

/// The crate lives in `rust/data-files`; the `requirements` folder is two
/// levels up, so searching from here finds it.
fn crate_dir() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn project_config_file() -> std::path::PathBuf {
    crate_dir().join("../../requirements/config/config.toml")
}

#[tokio::test]
async fn actor_returns_config_from_file() {
    let orm = Orm::open_from(crate_dir()).unwrap();
    let config = orm.config().await.unwrap();
    assert_eq!(config, Config::load(&project_config_file(), &mut Vec::new()));
}

#[tokio::test]
async fn clones_share_the_same_actor() {
    let orm = Orm::open_from(crate_dir()).unwrap();
    let other = orm.clone();
    assert_eq!(other.config().await.unwrap(), orm.config().await.unwrap());
}

#[tokio::test]
async fn reports_missing_requirements_dir() {
    let root = crate_dir().ancestors().last().unwrap();
    let err = Orm::open_from(root).unwrap_err();
    assert!(matches!(err, Error::RequirementsNotFound { .. }));
}

/// The project's requirements, read directly from its files.
fn project_requirements() -> Requirements {
    let dir = crate_dir().join("../../requirements/requirements");
    let config = Config::load(&project_config_file(), &mut Vec::new());
    load_all(&dir, &config.requirements.types, &mut Vec::new())
}

#[tokio::test]
async fn actor_returns_requirements_from_files() {
    let orm = Orm::open_from(crate_dir()).unwrap();
    let all = orm.requirements().await.unwrap();
    assert!(!all.is_empty());
    assert_eq!(all, project_requirements());
}

#[tokio::test]
async fn actor_returns_one_requirement_by_index() {
    let orm = Orm::open_from(crate_dir()).unwrap();
    let (r, expected) = project_requirements().into_iter().next().unwrap();
    assert_eq!(orm.requirement(r).await.unwrap(), Some(expected));

    let missing = RIndex::new(RIndex::MAX).unwrap();
    assert_eq!(orm.requirement(missing).await.unwrap(), None);
}

/// Every entry in the repository's requirement files loads; none is skipped.
#[tokio::test]
async fn actor_loads_every_entry_in_the_project_files() {
    let orm = Orm::open_from(crate_dir()).unwrap();
    let dir = crate_dir().join("../../requirements/requirements");
    let in_files = std::fs::read_dir(&dir)
        .unwrap()
        .map(|entry| std::fs::read_to_string(entry.unwrap().path()).unwrap())
        .map(|text| {
            // Top-level keys look like `r00000001:` in the first column.
            text.lines()
                .filter(|line| line.starts_with('r') && line.ends_with(':'))
                .count()
        })
        .sum::<usize>();
    assert_eq!(orm.requirements().await.unwrap().len(), in_files);
}

/// A requirements folder in the temp folder, deleted at the end of the test.
struct TempFolder(PathBuf);

impl TempFolder {
    /// A folder with r00000001 and r00000002 in `service.yml`, and an empty
    /// `software.yml`.
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("data-files-orm-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (file, text) in [
            ("config/config.toml", "[requirements]\ntypes = [\"service\", \"software\"]\n"),
            (
                "requirements/service.yml",
                "r00000001:\n  type: service\n  requirement: One.\n\nr00000002:\n  type: service\n  requirement: Two.\n",
            ),
            ("requirements/software.yml", ""),
        ] {
            let path = dir.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        std::fs::create_dir_all(dir.join("projects")).unwrap();
        Self(dir)
    }

    fn orm(&self) -> Orm {
        Orm::open_folder(&self.0, data_files::Options::default()).unwrap()
    }

    fn read(&self, kind: &str) -> String {
        std::fs::read_to_string(self.0.join("requirements").join(format!("{kind}.yml"))).unwrap()
    }
}

impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn r(n: u32) -> RIndex {
    RIndex::new(n).unwrap()
}

/// Change the title of a requirement.
async fn retitle(orm: &Orm, n: u32, title: &str) {
    let title = title.to_string();
    orm.change_requirement(r(n), "test", move |req| {
        req.title = title;
        Ok(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn actor_changes_a_requirement() {
    let folder = TempFolder::new("change");
    let orm = folder.orm();
    let r = r(1);
    let mut changed = orm.requirement(r).await.unwrap().unwrap();
    changed.title = "Changed by a test".into();
    let answer = orm
        .change_requirement(r, "test", |req| {
            req.title = "Changed by a test".into();
            Ok(())
        })
        .await
        .unwrap();
    assert_eq!(answer, changed);
    assert_eq!(orm.requirement(r).await.unwrap(), Some(changed.clone()));

    // An invalid or refused change, or a missing requirement, changes nothing.
    let err = orm
        .change_requirement(r, "test", |req| {
            req.title = "Not kept".into();
            req.requirement.clear();
            Ok(())
        })
        .await
        .unwrap_err();
    assert!(matches!(err, Error::InvalidRequirement { .. }), "{err}");
    let err = orm
        .change_requirement(r, "test", |req| {
            req.title = "Not kept".into();
            Err("no".into())
        })
        .await
        .unwrap_err();
    assert!(matches!(&err, Error::InvalidRequirement { reason, .. } if reason == "no"), "{err}");
    let err = orm
        .change_requirement(r, "test", |req| {
            req.kind = "other".into();
            Ok(())
        })
        .await
        .unwrap_err();
    assert!(matches!(&err, Error::InvalidRequirement { reason, .. } if reason == "The type `other` is not configured."), "{err}");
    assert_eq!(orm.requirement(r).await.unwrap(), Some(changed));
    let missing = RIndex::new(RIndex::MAX).unwrap();
    let err = orm.change_requirement(missing, "test", |_| Ok(())).await.unwrap_err();
    assert!(matches!(err, Error::RequirementNotFound(_)), "{err}");
}

#[tokio::test]
async fn actor_returns_projects_from_files() {
    let orm = Orm::open_from(crate_dir()).unwrap();
    let dir = crate_dir().join("../../requirements/projects");
    let expected = project::load_all(&dir, &project_requirements(), &mut Vec::new());
    assert!(!expected.is_empty());
    assert_eq!(orm.projects().await.unwrap(), expected);

    let (p, project) = expected.into_iter().next().unwrap();
    assert_eq!(orm.project(p).await.unwrap(), Some(project));
    let missing = PIndex::new(PIndex::MAX).unwrap();
    assert_eq!(orm.project(missing).await.unwrap(), None);
}

#[tokio::test(start_paused = true)]
async fn changes_are_written_a_second_after_the_first_change() {
    let folder = TempFolder::new("timer");
    let before = folder.read("service");
    let orm = folder.orm();
    retitle(&orm, 1, "First").await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    // A later change does not restart the timer.
    retitle(&orm, 2, "Second").await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(folder.read("service"), before);

    tokio::time::sleep(Duration::from_millis(200)).await;
    let written = folder.read("service");
    assert!(written.contains("  title: First\n") && written.contains("  title: Second\n"), "{written}");

    // No change, no write.
    std::fs::write(folder.0.join("requirements/service.yml"), "untouched").unwrap();
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(folder.read("service"), "untouched");
}

#[tokio::test]
async fn changing_the_type_writes_both_files() {
    let folder = TempFolder::new("type");
    let orm = folder.orm();
    orm.change_requirement(r(2), "test", |req| {
        req.kind = "software".into();
        Ok(())
    })
    .await
    .unwrap();
    orm.write_changes().await.unwrap();
    assert_eq!(folder.read("service"), "r00000001:\n  type: service\n  requirement: One.\n");
    assert_eq!(folder.read("software"), "r00000002:\n  type: software\n  requirement: Two.\n");
}

#[tokio::test]
async fn changes_are_written_when_every_handle_is_dropped() {
    let folder = TempFolder::new("drop");
    let orm = folder.orm();
    retitle(&orm, 1, "Last").await;
    drop(orm);
    for _ in 0..100 {
        if folder.read("service").contains("Last") {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the change was not written: {}", folder.read("service"));
}

#[tokio::test]
async fn changes_are_undone_and_redone_in_their_scope() {
    let folder = TempFolder::new("undo");
    let orm = folder.orm();
    let title = |orm: Orm, n| async move { orm.requirement(r(n)).await.unwrap().unwrap().title };
    orm.change_requirement(r(1), "page 1", |req| {
        req.title = "A".into();
        Ok(())
    })
    .await
    .unwrap();
    orm.change_requirement(r(2), "page 2", |req| {
        req.title = "B".into();
        Ok(())
    })
    .await
    .unwrap();
    orm.change_requirement(r(1), "page 1", |req| {
        req.kind = "software".into();
        Ok(())
    })
    .await
    .unwrap();
    // A change that changes nothing is not kept.
    orm.change_requirement(r(1), "page 1", |_| Ok(())).await.unwrap();

    // Undoing the type change moves the requirement back to its file.
    let (undone, now) = orm.undo("page 1").await.unwrap().unwrap();
    assert_eq!((undone, now.kind.as_str(), now.title.as_str()), (r(1), "service", "A"));
    orm.undo("page 1").await.unwrap().unwrap();
    assert_eq!(title(orm.clone(), 1).await, "");
    assert_eq!(orm.undo("page 1").await.unwrap(), None);
    // The other page keeps its change.
    assert_eq!(title(orm.clone(), 2).await, "B");

    orm.redo("page 1").await.unwrap().unwrap();
    assert_eq!(title(orm.clone(), 1).await, "A");
    // A new change on the page ends its redo.
    orm.change_requirement(r(1), "page 1", |req| {
        req.title = "C".into();
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(orm.redo("page 1").await.unwrap(), None);

    orm.write_changes().await.unwrap();
    assert!(folder.read("service").contains("  title: C\n"));
}

#[tokio::test]
async fn a_change_made_elsewhere_is_not_undone() {
    let folder = TempFolder::new("undo-elsewhere");
    let orm = folder.orm();
    for (scope, title) in [("page", "A"), ("elsewhere", "B")] {
        orm.change_requirement(r(1), scope, move |req| {
            req.title = title.into();
            Ok(())
        })
        .await
        .unwrap();
    }
    let err = orm.undo("page").await.unwrap_err();
    assert!(matches!(err, Error::InvalidRequirement { .. }), "{err}");
    assert_eq!(orm.requirement(r(1)).await.unwrap().unwrap().title, "B");
}
