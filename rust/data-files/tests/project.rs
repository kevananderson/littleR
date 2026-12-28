//! Integration tests for reading and writing project `.yml` files.
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use data_files::project::{load_all, read_file, write_file, Node, ProjectConfig};
use data_files::{Config, Error, PIndex, Project, RIndex, Requirement, Requirements, Severity};

/// A fresh, empty folder in the system temp folder for one test.
fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("data-files-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Requirements r00000001 to r00000009.
fn requirements() -> Requirements {
    let requirement = Requirement {
        kind: "service".into(),
        requirement: "The system shall work.".into(),
        component: String::new(),
        labels: BTreeSet::new(),
        ..Requirement::default()
    };
    (1..=9)
        .map(|n| (RIndex::new(n).unwrap(), requirement.clone()))
        .collect()
}

fn node(number: u32, children: Vec<Node>) -> Node {
    Node {
        r: RIndex::new(number).unwrap(),
        children,
    }
}

fn leaf(number: u32) -> Node {
    node(number, vec![])
}

fn project(organization: Vec<Node>) -> Project {
    Project {
        config: ProjectConfig {
            name: "Test".into(),
            ..Default::default()
        },
        organization,
    }
}

/// Write `organization` (YAML list items) to a project file and read it back.
fn read_tree(test: &str, organization: &str) -> Vec<Node> {
    let dir = temp_dir(test);
    let path = dir.join("p000001.yml");
    let text = format!("config:\n  name: Test\norganization:\n{organization}");
    std::fs::write(&path, text).unwrap();
    let project = read_file(&path, &Config::default(), &requirements(), &mut Vec::new()).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    project.organization
}

#[test]
fn write_then_read_round_trips() {
    let dir = temp_dir("project-round-trip");
    let path = dir.join("p000001.yml");
    let written = project(vec![
        leaf(3),
        node(1, vec![node(5, vec![leaf(4)]), leaf(2)]),
    ]);
    write_file(&path, &written, &[]).unwrap();
    assert_eq!(
        read_file(&path, &Config::default(), &requirements(), &mut Vec::new()),
        Some(written)
    );

    // A project without requirements is valid too.
    write_file(&path, &project(vec![]), &[]).unwrap();
    assert_eq!(
        read_file(&path, &Config::default(), &requirements(), &mut Vec::new()),
        Some(project(vec![]))
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn writing_an_empty_name_fails_and_keeps_the_file() {
    let dir = temp_dir("project-empty-name");
    let path = dir.join("p000001.yml");
    let good = project(vec![leaf(1)]);
    write_file(&path, &good, &[]).unwrap();

    let mut unnamed = good.clone();
    unnamed.config.name.clear();
    assert!(matches!(
        write_file(&path, &unnamed, &[]),
        Err(Error::Yaml { .. })
    ));
    assert_eq!(
        read_file(&path, &Config::default(), &requirements(), &mut Vec::new()),
        Some(good)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A field the config does not name is an error, and the project skipped.
#[test]
fn unknown_project_fields_are_errors() {
    let dir = temp_dir("project-unknown-config");
    let path = dir.join("p000001.yml");
    let text = "config:\n  owner: someone\n  name: Test\norganization:\n- r00000001\n";
    std::fs::write(&path, text).unwrap();
    let mut problems = Vec::new();
    assert_eq!(
        read_file(&path, &Config::default(), &requirements(), &mut problems),
        None
    );
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0].severity, Severity::Error);
    assert_eq!(problems[0].title, "unknown project field `owner`");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The configured project fields are read, checked and written in their
/// order, after the name.
#[test]
fn project_fields_are_read_checked_and_written_in_order() {
    let dir = temp_dir("project-fields");
    let path = dir.join("p000001.yml");
    let config: Config = toml::from_str(
        "[projects]\nfields = [\"phase\", \"name\", \"owner\", \"organization\"]\n\n\
         [field.projects.phase]\nformat = \"select\"\noptions = [\"Draft\", \"Active\"]\nrequired = true\n\n\
         [field.projects.owner]\nformat = \"text\"\n\n\
         [field.projects.organization]\nformat = \"long text\"\n",
    )
    .unwrap();
    let text = "config:\n  organization: A team.\n  name: Test\n  phase: Done\norganization:\n- r00000001\n";
    std::fs::write(&path, text).unwrap();
    let mut problems = Vec::new();
    let read = read_file(&path, &config, &requirements(), &mut problems).unwrap();
    let titles: Vec<_> = problems
        .iter()
        .map(|p| (p.severity, p.title.as_str()))
        .collect();
    assert_eq!(
        titles,
        [(
            Severity::Warning,
            "the project's `phase` is `Done`, which is not one of its options"
        )]
    );
    assert_eq!(read.config.fields["organization"], "A team.");
    let mut written = read.clone();
    written.config.fields.insert("owner".into(), "Kevan".into());
    written.config.fields.remove("phase");
    write_file(&path, &written, &config.projects.fields).unwrap();
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "config:\n  name: Test\n  owner: Kevan\n  organization: A team.\n\norganization:\n- r00000001\n"
    );
    problems.clear();
    read_file(&path, &config, &requirements(), &mut problems).unwrap();
    assert_eq!(
        problems[0].title,
        "the project has no value in the required field `phase`"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn missing_requirement_is_dropped_and_its_children_move_up() {
    let tree = read_tree(
        "project-missing",
        "\
- r00000001:
  - r00000099:
    - r00000002
    - r00000003:
      - r00000004
  - r00000005
- r00000098
- r00000006
",
    );
    let expected = vec![
        node(1, vec![leaf(2), node(3, vec![leaf(4)]), leaf(5)]),
        leaf(6),
    ];
    assert_eq!(tree, expected);
}

#[test]
fn repeated_requirement_keeps_the_first() {
    let tree = read_tree(
        "project-repeat",
        "\
- r00000001:
  - r00000002
  - r00000001:
    - r00000003
- r00000002:
  - r00000004
",
    );
    assert_eq!(tree, vec![node(1, vec![leaf(2), leaf(3)]), leaf(4)]);
}

#[test]
fn invalid_items_are_dropped() {
    let tree = read_tree(
        "project-invalid",
        "- r1\n- 5\n-\n- r00000001: not a list\n- r00000002:\n- r00000003\n",
    );
    assert_eq!(tree, vec![leaf(1), leaf(2), leaf(3)]);
}

#[test]
fn load_all_shares_requirements_and_skips_bad_files() {
    let dir = temp_dir("project-load-all");
    let good = "config:\n  name: Test\norganization:\n- r00000001\n";
    for (name, text) in [
        ("p000001.yml", good),
        ("p000002.yml", good),
        ("p3.yml", good),                                // not a p index
        ("p000004.yml", "organization:\n- r00000001\n"), // no config
        ("p000005.yml", "config: [not: valid"),          // not YAML
        ("notes.txt", good),                             // not a .yml file
    ] {
        std::fs::write(dir.join(name), text).unwrap();
    }

    let projects = load_all(&dir, &Config::default(), &requirements(), &mut Vec::new());
    let keys: BTreeSet<PIndex> = projects.keys().copied().collect();
    assert_eq!(
        keys,
        BTreeSet::from([1, 2].map(|n| PIndex::new(n).unwrap()))
    );
    assert!(projects.values().all(|p| p.organization == vec![leaf(1)]));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn missing_folder_loads_nothing() {
    assert!(load_all(
        Path::new("this/folder/does/not/exist"),
        &Config::default(),
        &requirements(),
        &mut Vec::new()
    )
    .is_empty());
}
