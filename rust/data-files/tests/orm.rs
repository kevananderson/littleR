//! Integration tests for the ORM actor, using the repository's own
//! `requirements` folder.
use std::path::Path;

use data_files::{Config, Error, Orm};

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
    assert_eq!(config, Config::load(&project_config_file()));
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
