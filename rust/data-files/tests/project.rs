//! Integration tests for reading and writing project `.yml` files.
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use data_files::project::{load_all, read_file, write_file, Node, ProjectConfig};
use data_files::{Error, PIndex, Project, RIndex, Requirement, Requirements, Severity};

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
        title: String::new(),
        requirement: "The system shall work.".into(),
        description: String::new(),
        assumptions: String::new(),
        component: String::new(),
        label: BTreeSet::new(),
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
    let project = read_file(&path, &requirements(), &mut Vec::new()).unwrap();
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
    write_file(&path, &written).unwrap();
    assert_eq!(
        read_file(&path, &requirements(), &mut Vec::new()),
        Some(written)
    );

    // A project without requirements is valid too.
    write_file(&path, &project(vec![])).unwrap();
    assert_eq!(
        read_file(&path, &requirements(), &mut Vec::new()),
        Some(project(vec![]))
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn writing_an_empty_name_fails_and_keeps_the_file() {
    let dir = temp_dir("project-empty-name");
    let path = dir.join("p000001.yml");
    let good = project(vec![leaf(1)]);
    write_file(&path, &good).unwrap();

    let mut unnamed = good.clone();
    unnamed.config.name.clear();
    assert!(matches!(
        write_file(&path, &unnamed),
        Err(Error::Yaml { .. })
    ));
    assert_eq!(
        read_file(&path, &requirements(), &mut Vec::new()),
        Some(good)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn unknown_config_parameters_are_ignored_with_a_warning() {
    let dir = temp_dir("project-unknown-config");
    let path = dir.join("p000001.yml");
    let text = "config:\n  owner: someone\n  name: Test\n  5: x\norganization:\n- r00000001\n";
    std::fs::write(&path, text).unwrap();
    let mut problems = Vec::new();
    assert_eq!(
        read_file(&path, &requirements(), &mut problems),
        Some(project(vec![leaf(1)]))
    );
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(problems.iter().all(|p| p.severity == Severity::Warning));
    assert!(problems[0].title.contains("`owner`"));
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

    let projects = load_all(&dir, &requirements(), &mut Vec::new());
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
        &requirements(),
        &mut Vec::new()
    )
    .is_empty());
}
