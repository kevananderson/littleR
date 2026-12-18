//! Integration tests for the ORM actor, using the repository's own
//! `requirements` folder.
use std::path::Path;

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

#[tokio::test]
async fn actor_changes_a_requirement_in_memory_only() {
    let orm = Orm::open_from(crate_dir()).unwrap();
    let (r, mut changed) = project_requirements().into_iter().next().unwrap();
    changed.title = "Changed by a test".into();
    let answer = orm
        .change_requirement(r, |req| {
            req.title = "Changed by a test".into();
            Ok(())
        })
        .await
        .unwrap();
    assert_eq!(answer, changed);
    assert_eq!(orm.requirement(r).await.unwrap(), Some(changed.clone()));
    // The files are not written.
    assert_ne!(project_requirements()[&r], changed);

    // An invalid or refused change, or a missing requirement, changes nothing.
    let err = orm
        .change_requirement(r, |req| {
            req.title = "Not kept".into();
            req.requirement.clear();
            Ok(())
        })
        .await
        .unwrap_err();
    assert!(matches!(err, Error::InvalidRequirement { .. }), "{err}");
    let err = orm
        .change_requirement(r, |req| {
            req.title = "Not kept".into();
            Err("no".into())
        })
        .await
        .unwrap_err();
    assert!(matches!(&err, Error::InvalidRequirement { reason, .. } if reason == "no"), "{err}");
    assert_eq!(orm.requirement(r).await.unwrap(), Some(changed));
    let missing = RIndex::new(RIndex::MAX).unwrap();
    let err = orm.change_requirement(missing, |_| Ok(())).await.unwrap_err();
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
