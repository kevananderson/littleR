//! Integration tests for the ORM actor. Reading uses the repository's own
//! `requirements` folder; changing uses a folder in the system temp folder,
//! since changes are written to the files.
use std::path::{Path, PathBuf};
use std::time::Duration;

use data_files::project::Node;
use data_files::requirement::load_all_with_config;
use data_files::{project, Config, Error, Item, Orm, PIndex, RIndex, Requirements};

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
    let in_file = Config::load(&project_config_file(), &mut Vec::new());
    // The highest indexes are raised to those in the files.
    let highest = project_requirements().keys().max().copied();
    assert_eq!(config.index.last_r, in_file.index.last_r.max(highest));
    let no_index = |config: Config| Config {
        index: Default::default(),
        ..config
    };
    assert_eq!(no_index(config), no_index(in_file));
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
    load_all_with_config(&dir, &config, &mut Vec::new())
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
    /// A folder with r00000001 and r00000002 in `service.yml`, an empty
    /// `software.yml`, and project p000001, named Test, holding r00000001.
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("data-files-orm-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (file, text) in [
            ("config/config.toml", "[requirements]\ntypes = [\"service\", \"software\"]\n"),
            (
                "requirements/service.yml",
                "r00000001:\n  type: service\n  requirement: One.\n\nr00000002:\n  type: service\n  requirement: Two.\n",
            ),
            ("requirements/software.yml", ""),
            ("projects/p000001.yml", "config:\n  name: Test\n\norganization:\n- r00000001\n"),
        ] {
            let path = dir.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        Self(dir)
    }

    fn orm(&self) -> Orm {
        Orm::open_folder(&self.0, data_files::Options::default()).unwrap()
    }

    fn read(&self, kind: &str) -> String {
        std::fs::read_to_string(self.0.join("requirements").join(format!("{kind}.yml"))).unwrap()
    }

    fn read_project(&self) -> String {
        std::fs::read_to_string(self.0.join("projects/p000001.yml")).unwrap()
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

fn p(n: u32) -> PIndex {
    PIndex::new(n).unwrap()
}

/// Change the title of a requirement.
async fn retitle(orm: &Orm, n: u32, title: &str) {
    let title = title.to_string();
    orm.change_requirement(r(n), "test", move |req| {
        req.set_field("title", title);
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
    changed.set_field("title", "Changed by a test".into());
    let answer = orm
        .change_requirement(r, "test", |req| {
            req.set_field("title", "Changed by a test".into());
            Ok(())
        })
        .await
        .unwrap();
    assert_eq!(answer, changed);
    assert_eq!(orm.requirement(r).await.unwrap(), Some(changed.clone()));

    // An invalid or refused change, or a missing requirement, changes nothing.
    let err = orm
        .change_requirement(r, "test", |req| {
            req.set_field("title", "Not kept".into());
            req.requirement.clear();
            Ok(())
        })
        .await
        .unwrap_err();
    assert!(matches!(err, Error::InvalidRequirement { .. }), "{err}");
    let err = orm
        .change_requirement(r, "test", |req| {
            req.set_field("title", "Not kept".into());
            Err("no".into())
        })
        .await
        .unwrap_err();
    assert!(
        matches!(&err, Error::InvalidRequirement { reason, .. } if reason == "no"),
        "{err}"
    );
    let err = orm
        .change_requirement(r, "test", |req| {
            req.kind = "other".into();
            Ok(())
        })
        .await
        .unwrap_err();
    assert!(
        matches!(&err, Error::InvalidRequirement { reason, .. } if reason == "The type `other` is not configured."),
        "{err}"
    );
    assert_eq!(orm.requirement(r).await.unwrap(), Some(changed));
    let missing = RIndex::new(RIndex::MAX).unwrap();
    let err = orm
        .change_requirement(missing, "test", |_| Ok(()))
        .await
        .unwrap_err();
    assert!(matches!(err, Error::RequirementNotFound(_)), "{err}");
}

#[tokio::test]
async fn actor_returns_projects_from_files() {
    let orm = Orm::open_from(crate_dir()).unwrap();
    let dir = crate_dir().join("../../requirements/projects");
    let expected = project::load_all(
        &dir,
        &Config::default(),
        &project_requirements(),
        &mut Vec::new(),
    );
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
    assert!(
        written.contains("  title: First\n") && written.contains("  title: Second\n"),
        "{written}"
    );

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
    assert_eq!(
        folder.read("service"),
        "r00000001:\n  type: service\n  requirement: One.\n"
    );
    assert_eq!(
        folder.read("software"),
        "r00000002:\n  type: software\n  requirement: Two.\n"
    );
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
    let title = |orm: Orm, n| async move {
        orm.requirement(r(n))
            .await
            .unwrap()
            .unwrap()
            .title()
            .to_string()
    };
    orm.change_requirement(r(1), "page 1", |req| {
        req.set_field("title", "A".into());
        Ok(())
    })
    .await
    .unwrap();
    orm.change_requirement(r(2), "page 2", |req| {
        req.set_field("title", "B".into());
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
    orm.change_requirement(r(1), "page 1", |_| Ok(()))
        .await
        .unwrap();

    // Undoing the type change moves the requirement back to its file.
    let Some(Item::Requirement(undone, now)) = orm.undo("page 1").await.unwrap() else {
        panic!("a requirement should be undone");
    };
    assert_eq!(
        (undone, now.kind.as_str(), now.title()),
        (r(1), "service", "A")
    );
    orm.undo("page 1").await.unwrap().unwrap();
    assert_eq!(title(orm.clone(), 1).await, "");
    assert_eq!(orm.undo("page 1").await.unwrap(), None);
    // The other page keeps its change.
    assert_eq!(title(orm.clone(), 2).await, "B");

    orm.redo("page 1").await.unwrap().unwrap();
    assert_eq!(title(orm.clone(), 1).await, "A");
    // A new change on the page ends its redo.
    orm.change_requirement(r(1), "page 1", |req| {
        req.set_field("title", "C".into());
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
            req.set_field("title", title.into());
            Ok(())
        })
        .await
        .unwrap();
    }
    let err = orm.undo("page").await.unwrap_err();
    assert!(matches!(err, Error::InvalidRequirement { .. }), "{err}");
    assert_eq!(orm.requirement(r(1)).await.unwrap().unwrap().title(), "B");
}

fn p1() -> PIndex {
    PIndex::new(1).unwrap()
}

#[tokio::test]
async fn projects_are_changed_written_and_undone() {
    let folder = TempFolder::new("project");
    let orm = folder.orm();
    let changed = orm
        .change_project(p1(), "project page", |project| {
            project.config.name = "Renamed".into();
            project.organization.push(Node {
                r: r(2),
                children: vec![],
            });
            Ok(())
        })
        .await
        .unwrap();
    assert_eq!(changed.indexes(), [r(1), r(2)]);
    orm.write_changes().await.unwrap();
    assert_eq!(
        folder.read_project(),
        "config:\n  name: Renamed\n\norganization:\n- r00000001\n- r00000002\n"
    );

    let Some(Item::Project(p, now)) = orm.undo("project page").await.unwrap() else {
        panic!("a project should be undone");
    };
    assert_eq!(
        (p, now.config.name.as_str(), now.indexes()),
        (p1(), "Test", vec![r(1)])
    );
    orm.write_changes().await.unwrap();
    assert_eq!(
        folder.read_project(),
        "config:\n  name: Test\n\norganization:\n- r00000001\n"
    );
    assert!(matches!(
        orm.redo("project page").await.unwrap(),
        Some(Item::Project(..))
    ));
    assert_eq!(
        orm.project(p1()).await.unwrap().unwrap().config.name,
        "Renamed"
    );
}

/// A project field added with its values is written in the project file;
/// renaming it renames the values, and undoing that puts them back.
#[tokio::test]
async fn project_fields_change_with_the_config() {
    use data_files::config::{FieldConfig, FieldValues};
    let folder = TempFolder::new("project-fields");
    let orm = folder.orm();
    let rename = |from: &'static str, to: &'static str| {
        move |config: &mut Config, _: &mut Requirements, projects: &mut data_files::Projects| {
            let fields = &mut config.projects.fields;
            let at = fields.iter().position(|name| name == from).unwrap();
            fields[at] = to.into();
            let table = config.field.projects.0.remove(from).unwrap();
            config.field.projects.0.insert(to.into(), table);
            for project in projects.values_mut() {
                if let Some(value) = project.config.fields.remove(from) {
                    project.config.fields.insert(to.into(), value);
                }
            }
            Ok(())
        }
    };
    orm.change_config("config", |config, _, projects| {
        config.projects.fields.push("phase".into());
        (config.field.projects.0).insert("phase".into(), FieldConfig::default());
        projects
            .get_mut(&p1())
            .unwrap()
            .set_value("phase", "Design".into());
        Ok(())
    })
    .await
    .unwrap();
    orm.write_changes().await.unwrap();
    assert_eq!(
        folder.read_project(),
        "config:\n  name: Test\n  phase: Design\n\norganization:\n- r00000001\n"
    );
    // A value in a field the config does not have is refused.
    let refused = orm
        .change_config("config", |_, _, projects| {
            let project = projects.get_mut(&p1()).unwrap();
            project.set_value("nope", "x".into());
            Ok(())
        })
        .await
        .unwrap_err();
    assert!(refused.to_string().contains("nope"), "{refused}");

    orm.change_config("config", rename("phase", "stage"))
        .await
        .unwrap();
    orm.write_changes().await.unwrap();
    assert_eq!(
        folder.read_project(),
        "config:\n  name: Test\n  stage: Design\n\norganization:\n- r00000001\n"
    );
    orm.undo("config").await.unwrap();
    let project = orm.project(p1()).await.unwrap().unwrap();
    assert_eq!(project.value("phase"), "Design");
    assert_eq!(project.value("stage"), "");
    orm.write_changes().await.unwrap();
    assert!(folder.read_project().contains("  phase: Design\n"));
}

/// Reading the files again takes what was changed in them by hand, with its
/// problems, and starts the undo history empty.
#[tokio::test]
async fn files_are_read_again() {
    let folder = TempFolder::new("reread");
    let orm = folder.orm();
    retitle(&orm, 1, "Changed").await;
    orm.write_changes().await.unwrap();
    std::fs::write(
        folder.0.join("projects/p000001.yml"),
        "config:\n  name: By hand\n\norganization:\n- r00000099\n",
    )
    .unwrap();
    assert!(orm.problems().await.unwrap().is_empty());
    orm.reread().await.unwrap();
    let project = orm.project(p1()).await.unwrap().unwrap();
    assert_eq!(project.config.name, "By hand");
    let problems = orm.problems().await.unwrap();
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0].title, "requirement r00000099 does not exist");
    assert!(orm.undo("test").await.unwrap().is_none());
}

#[tokio::test]
async fn a_new_requirement_gets_the_next_index() {
    let folder = TempFolder::new("create");
    let orm = folder.orm();
    let new = |kind: &str, text: &str| data_files::Requirement {
        kind: kind.into(),
        requirement: text.into(),
        labels: ["b".to_string(), "a".to_string()].into(),
        ..Default::default()
    };
    // Refused: no requirement text, or a type that is not configured.
    assert!(matches!(
        orm.create_requirement(new("service", "")).await,
        Err(Error::InvalidRequirement { .. })
    ));
    assert!(matches!(
        orm.create_requirement(new("other", "Three.")).await,
        Err(Error::InvalidRequirement { .. })
    ));
    assert_eq!(
        orm.create_requirement(new("software", "Three."))
            .await
            .unwrap(),
        r(3)
    );
    let config = std::fs::read_to_string(folder.0.join("config/config.toml")).unwrap();
    assert!(
        config.ends_with("[index]\nlast-r = \"r00000003\"\nlast-p = \"p000001\"\n"),
        "{config}"
    );
    orm.write_changes().await.unwrap();
    assert_eq!(
        folder.read("software"),
        "r00000003:\n  type: software\n  requirement: Three.\n  labels:\n  - a\n  - b\n"
    );
    // A deleted index is not used again.
    orm.delete_requirement(r(3)).await.unwrap();
    assert_eq!(
        orm.create_requirement(new("service", "Four."))
            .await
            .unwrap(),
        r(4)
    );
}

#[tokio::test]
async fn a_deleted_requirement_leaves_its_file_and_projects() {
    let folder = TempFolder::new("delete");
    let orm = folder.orm();
    // r00000002 below r00000001 in the project.
    orm.change_project(p1(), "project page", |project| {
        project.organization[0].children.push(Node {
            r: r(2),
            children: vec![],
        });
        Ok(())
    })
    .await
    .unwrap();

    assert_eq!(orm.delete_requirement(r(1)).await.unwrap(), [p1()]);
    assert_eq!(orm.requirement(r(1)).await.unwrap(), None);
    // The highest indexes ever used are written before anything is deleted.
    let config = std::fs::read_to_string(folder.0.join("config/config.toml")).unwrap();
    assert_eq!(
        config,
        "[requirements]\ntypes = [\"service\", \"software\"]\n\n[index]\nlast-r = \"r00000002\"\nlast-p = \"p000001\"\n"
    );
    orm.write_changes().await.unwrap();
    assert_eq!(
        folder.read("service"),
        "r00000002:\n  type: service\n  requirement: Two.\n"
    );
    // The requirement below it takes its place.
    assert_eq!(
        folder.read_project(),
        "config:\n  name: Test\n\norganization:\n- r00000002\n"
    );
    // The change to the project no longer matches it, so it is not undone.
    assert!(orm.undo("project page").await.is_err());

    // Deleting the highest keeps it as the highest ever used.
    assert_eq!(orm.delete_requirement(r(2)).await.unwrap(), [p1()]);
    assert_eq!(orm.project(p1()).await.unwrap().unwrap().indexes(), []);
    assert_eq!(orm.config().await.unwrap().index.last_r, Some(r(2)));
    assert!(matches!(
        orm.delete_requirement(r(2)).await,
        Err(Error::RequirementNotFound(_))
    ));
    // Opened again, the highest ever used is read from the config file.
    orm.write_changes().await.unwrap();
    drop(orm);
    let config = folder.orm().config().await.unwrap();
    assert_eq!(config.index.last_r, Some(r(2)));
    assert_eq!(config.index.last_p, Some(p1()));
}

#[tokio::test]
async fn an_invalid_project_change_changes_nothing() {
    let folder = TempFolder::new("project-invalid");
    let orm = folder.orm();
    let refusal = |change: fn(&mut data_files::Project)| {
        let orm = orm.clone();
        async move {
            let changed = orm.change_project(p1(), "test", move |p| {
                change(p);
                Ok(())
            });
            match changed.await {
                Err(Error::InvalidProject { reason, .. }) => reason,
                other => panic!("expected a refusal, got {other:?}"),
            }
        }
    };
    assert_eq!(
        refusal(|p| p.config.name = " ".into()).await,
        "The project needs a name."
    );
    assert_eq!(
        refusal(|p| p.organization.push(Node {
            r: r(1),
            children: vec![]
        }))
        .await,
        "r00000001 is already in this project."
    );
    assert_eq!(
        refusal(|p| p.organization.push(Node {
            r: r(9),
            children: vec![]
        }))
        .await,
        "Requirement r00000009 does not exist."
    );
    assert_eq!(
        orm.project(p1()).await.unwrap().unwrap().config.name,
        "Test"
    );
    assert_eq!(orm.undo("test").await.unwrap(), None);
    let missing = PIndex::new(PIndex::MAX).unwrap();
    let err = orm
        .change_project(missing, "test", |_| Ok(()))
        .await
        .unwrap_err();
    assert!(matches!(err, Error::ProjectNotFound(_)), "{err}");
}

#[tokio::test]
async fn labels_follow_the_label_rules() {
    let folder = TempFolder::new("labels");
    std::fs::write(
        folder.0.join("config/config.toml"),
        "[requirements]\ntypes = [\"service\", \"software\"]\n\n[field.requirements.labels]\ncase = \"lower\"\ndash-only = true\n",
    )
    .unwrap();
    std::fs::write(
        folder.0.join("requirements/service.yml"),
        "r00000001:\n  type: service\n  requirement: One.\n  labels:\n  - Menu/GUI\n  - ok\n\nr00000002:\n  type: service\n  requirement: Two.\n",
    )
    .unwrap();
    let orm = folder.orm();
    // A label that breaks the rules is a warning, and stays as it is.
    let problems = orm.problems().await.unwrap();
    assert!(
        problems
            .iter()
            .any(|p| p.title
                == "the label `Menu/GUI` of r00000001 does not follow the formatting rules"),
        "{problems:?}"
    );
    let labels = |orm: Orm, n| async move { orm.requirement(r(n)).await.unwrap().unwrap().labels };
    assert!(labels(orm.clone(), 1).await.contains("Menu/GUI"));

    // A new label follows the rules.
    orm.change_requirement(r(2), "test", |req| {
        req.labels.insert("Big Deal!".into());
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(
        labels(orm.clone(), 2).await,
        ["big deal-".to_string()].into()
    );

    // Cleaning makes the old ones follow them too, and writes them.
    assert_eq!(orm.clean_values().await.unwrap(), 1);
    assert_eq!(orm.clean_values().await.unwrap(), 0);
    orm.write_changes().await.unwrap();
    let written = folder.read("service");
    assert!(
        written.contains("  labels:\n  - menu-gui\n  - ok\n"),
        "{written}"
    );
    // Cleaning is not a change of a page, so it is not undone.
    assert!(orm.undo("other").await.unwrap().is_none());
}

/// Short r indexes are written in full in every field but the requirement,
/// and in labels; a project's name also expands p indexes. A requirement may
/// not name a requirement in its requirement field, nor a project anywhere.
#[tokio::test]
async fn indexes_are_expanded_and_checked() {
    let folder = TempFolder::new("indexes");
    let orm = folder.orm();
    let changed = (orm.change_requirement(r(2), "test", |req| {
        req.set_field("title", "Like r1".into());
        req.set_field("description", "See r12 and r0.".into());
        req.labels.insert("r3".into());
        Ok(())
    }))
    .await
    .unwrap();
    assert_eq!(changed.title(), "Like r00000001");
    assert_eq!(changed.field("description"), "See r00000012 and r0.");
    assert!(changed.labels.contains("r00000003"));
    for (field, text) in [
        ("requirement", "Not r00000001."),
        ("description", "In p000001."),
    ] {
        let refused = orm
            .change_requirement(r(2), "test", move |req| {
                match field {
                    "requirement" => req.requirement = text.into(),
                    _ => req.set_field("description", text.into()),
                }
                Ok(())
            })
            .await;
        assert!(
            matches!(refused, Err(Error::InvalidRequirement { .. })),
            "{field}"
        );
    }
    // A short r index in the requirement field is left as it is, and allowed.
    let kept = (orm.change_requirement(r(2), "test", |req| {
        req.requirement = "Two r2.".into();
        Ok(())
    }))
    .await
    .unwrap();
    assert_eq!(kept.requirement, "Two r2.");
    let p1 = data_files::PIndex::new(1).unwrap();
    let project = (orm.change_project(p1, "test", |project| {
        project.config.name = "Test p2 r1".into();
        Ok(())
    }))
    .await
    .unwrap();
    assert_eq!(project.config.name, "Test p000002 r00000001");
    let new = data_files::Requirement {
        kind: "service".into(),
        requirement: "Three.".into(),
        fields: [("title".to_string(), "After r2".to_string())].into(),
        ..Default::default()
    };
    let created = orm.create_requirement(new).await.unwrap();
    assert_eq!(
        orm.requirement(created).await.unwrap().unwrap().title(),
        "After r00000002"
    );
}

/// Renaming a type renames it in its requirements, its color and its file;
/// undoing it puts everything back. The highest indexes are left alone.
#[tokio::test]
async fn a_type_is_renamed_with_its_requirements_and_file() {
    let folder = TempFolder::new("rename-type");
    let orm = folder.orm();
    let last_r = orm.config().await.unwrap().index.last_r;
    orm.change_config("config", |config, requirements, _| {
        let types = &mut config.requirements.types;
        let at = types.iter().position(|kind| kind == "service").unwrap();
        types[at] = "Business need".into();
        let color = config.color.kind.remove("service").unwrap_or_default();
        config.color.kind.insert("Business need".into(), color);
        for requirement in requirements.values_mut() {
            if requirement.kind == "service" {
                requirement.kind = "Business need".into();
            }
        }
        Ok(())
    })
    .await
    .unwrap();
    orm.write_changes().await.unwrap();
    assert!(!folder.0.join("requirements/service.yml").exists());
    assert_eq!(
        folder.read("Business need"),
        "r00000001:\n  type: Business need\n  requirement: One.\n\nr00000002:\n  type: Business need\n  requirement: Two.\n"
    );
    let written = std::fs::read_to_string(folder.0.join("config/config.toml")).unwrap();
    assert!(
        written.contains(r#"types = ["Business need", "software"]"#),
        "{written}"
    );

    let Some(Item::Config(config, requirements, _)) = orm.undo("config").await.unwrap() else {
        panic!("the config change is undone");
    };
    assert_eq!(config.requirements.types, ["service", "software"]);
    assert_eq!(config.index.last_r, last_r);
    assert_eq!(requirements.len(), 2);
    orm.write_changes().await.unwrap();
    assert!(!folder.0.join("requirements/Business need.yml").exists());
    assert!(folder.read("service").contains("  type: service\n"));
}

/// A type that still has requirements cannot be taken off the list, nor can
/// the last type; an unused one is, and its file is deleted.
#[tokio::test]
async fn a_type_in_use_is_not_removed() {
    let folder = TempFolder::new("remove-type");
    let orm = folder.orm();
    let remove = |kind: &'static str| {
        move |config: &mut Config, _: &mut Requirements, _: &mut data_files::Projects| {
            config.requirements.types.retain(|other| other != kind);
            Ok(())
        }
    };
    let refused = orm
        .change_config("config", remove("service"))
        .await
        .unwrap_err();
    assert_eq!(
        refused.to_string(),
        "the configuration cannot be changed: 2 requirements are of the type `service`, which would not be in the list."
    );
    orm.change_config("config", remove("software"))
        .await
        .unwrap();
    orm.write_changes().await.unwrap();
    assert!(!folder.0.join("requirements/software.yml").exists());
    assert!(folder.0.join("requirements/service.yml").exists());
}

/// Turning a label rule on makes every label follow it, and undoing it puts
/// the labels back.
#[tokio::test]
async fn label_rules_rewrite_the_labels() {
    let folder = TempFolder::new("label-rules");
    let orm = folder.orm();
    orm.change_requirement(r(1), "test", |req| {
        req.labels = ["Data/Storage".to_string(), "data-storage".to_string()].into();
        Ok(())
    })
    .await
    .unwrap();
    orm.change_config("config", |config, _, _| {
        let labels = config
            .field
            .requirements
            .0
            .entry("labels".into())
            .or_default();
        labels.case = data_files::config::Case::Lower;
        labels.dash_only = true;
        Ok(())
    })
    .await
    .unwrap();
    let labels = orm.requirement(r(1)).await.unwrap().unwrap().labels;
    assert_eq!(labels.into_iter().collect::<Vec<_>>(), ["data-storage"]);
    orm.undo("config").await.unwrap();
    let labels = orm.requirement(r(1)).await.unwrap().unwrap().labels;
    assert_eq!(labels.len(), 2);
}

/// Setting a rule puts the values and project names in line, and undo
/// puts them back; the keyword and the project rules are checked on load.
#[tokio::test]
async fn formatting_rules_rewrite_values_and_project_names() {
    let folder = TempFolder::new("formatting");
    std::fs::write(
        folder.0.join("config/config.toml"),
        "[requirements]\ntypes = [\"service\", \"software\"]\nkeyword = \"shall\"\n\n\
         [field.requirements.title]\nformat = \"text\"\n\n\
         [field.requirements.description]\nformat = \"long text\"\n\n\
         [field.projects.name]\ncase = \"lower\"\n",
    )
    .unwrap();
    let orm = folder.orm();
    let problems = orm.problems().await.unwrap();
    let titles: Vec<_> = problems.iter().map(|p| p.title.as_str()).collect();
    assert!(
        titles.contains(&"the requirement field of r00000001 does not contain `shall`"),
        "{titles:?}"
    );
    assert!(
        titles.contains(&"the name of p000001 does not follow the formatting rules"),
        "{titles:?}"
    );
    assert_eq!(orm.clean_values().await.unwrap(), 1);
    let name = |orm: Orm| async move { orm.project(p(1)).await.unwrap().unwrap().config.name };
    assert_eq!(name(orm.clone()).await, "test");

    orm.change_requirement(r(1), "test", |req| {
        req.set_field("title", "the end.".into());
        req.set_field("description", "kept.".into());
        Ok(())
    })
    .await
    .unwrap();
    orm.change_config("config", |config, _, _| {
        let title = config.field.requirements.0.get_mut("title").unwrap();
        title.case = data_files::config::Case::TitleAll;
        title.no_end_punctuation = true;
        config.field.projects.0.insert(
            "name".into(),
            data_files::config::FieldConfig {
                case: data_files::config::Case::TitleAll,
                ..Default::default()
            },
        );
        Ok(())
    })
    .await
    .unwrap();
    let requirement = orm.requirement(r(1)).await.unwrap().unwrap();
    assert_eq!(requirement.field("title"), "The End");
    assert_eq!(requirement.field("description"), "kept.");
    assert_eq!(name(orm.clone()).await, "Test");
    orm.write_changes().await.unwrap();
    assert!(folder.read_project().contains("name: Test"));
    orm.undo("config").await.unwrap();
    assert_eq!(
        orm.requirement(r(1)).await.unwrap().unwrap().field("title"),
        "the end."
    );
    assert_eq!(name(orm.clone()).await, "test");
}

/// A config change is not undone once the config was changed some other way.
#[tokio::test]
async fn a_config_changed_elsewhere_is_not_undone() {
    let folder = TempFolder::new("config-elsewhere");
    let orm = folder.orm();
    let port = |port: u16| {
        move |config: &mut Config, _: &mut Requirements, _: &mut data_files::Projects| {
            config.server.port = port;
            Ok(())
        }
    };
    orm.change_config("a", port(4000)).await.unwrap();
    orm.change_config("b", port(5000)).await.unwrap();
    let refused = orm.undo("a").await.unwrap_err();
    assert!(
        refused.to_string().contains("changed elsewhere"),
        "{refused}"
    );
    assert!(orm.undo("b").await.unwrap().is_some());
    assert_eq!(orm.config().await.unwrap().server.port, 4000);
}

/// A required field cannot be emptied, nor left out of a new requirement;
/// a select field takes only its options.
#[tokio::test]
async fn required_and_select_fields_are_checked() {
    let folder = TempFolder::new("required-field");
    let orm = folder.orm();
    orm.change_config("config", |config, _, _| {
        config.requirements.fields.push("priority".into());
        config.field.requirements.0.insert(
            "priority".into(),
            data_files::config::FieldConfig {
                format: data_files::config::Format::Select,
                options: vec!["high".into(), "low".into()],
                required: true,
                ..Default::default()
            },
        );
        Ok(())
    })
    .await
    .unwrap();
    // r00000001 has no priority, yet can still be changed.
    orm.change_requirement(r(1), "test", |req| {
        req.set_field("title", "T".into());
        Ok(())
    })
    .await
    .unwrap();
    let refused = orm
        .change_requirement(r(1), "test", |req| {
            req.set_field("priority", "mid".into());
            Ok(())
        })
        .await;
    assert!(
        matches!(&refused, Err(Error::InvalidRequirement { reason, .. }) if reason == "`mid` is not one of the options of `priority`."),
        "{refused:?}"
    );
    orm.change_requirement(r(1), "test", |req| {
        req.set_field("priority", "high".into());
        Ok(())
    })
    .await
    .unwrap();
    let refused = orm
        .change_requirement(r(1), "test", |req| {
            req.set_field("priority", String::new());
            Ok(())
        })
        .await;
    assert!(
        matches!(&refused, Err(Error::InvalidRequirement { reason, .. }) if reason == "The field `priority` is required."),
        "{refused:?}"
    );
    let new = data_files::Requirement {
        kind: "service".into(),
        requirement: "New.".into(),
        ..Default::default()
    };
    assert!(orm.create_requirement(new).await.is_err());
}

/// The fields are written in the order of the config, so changing the order
/// writes every file again.
#[tokio::test]
async fn files_follow_the_order_of_the_fields() {
    let folder = TempFolder::new("field-order");
    let orm = folder.orm();
    orm.change_requirement(r(1), "test", |req| {
        req.set_field("title", "T".into());
        Ok(())
    })
    .await
    .unwrap();
    orm.write_changes().await.unwrap();
    assert!(folder
        .read("service")
        .starts_with("r00000001:\n  type: service\n  title: T\n  requirement: One.\n"));
    orm.change_config("config", |config, _, _| {
        let fields = &mut config.requirements.fields;
        fields.retain(|name| name != "title");
        fields.push("title".into());
        Ok(())
    })
    .await
    .unwrap();
    orm.write_changes().await.unwrap();
    assert!(
        folder
            .read("service")
            .starts_with("r00000001:\n  type: service\n  requirement: One.\n  title: T\n"),
        "{}",
        folder.read("service")
    );
}
