//! Integration tests for reading and writing requirement `.yml` files.
use std::collections::BTreeSet;
use std::path::PathBuf;

use data_files::requirement::{file_path, load_all, read_file, write_file};
use data_files::{RIndex, Requirement, Requirements};

/// A fresh, empty folder in the system temp folder for one test.
fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("data-files-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn types() -> Vec<String> {
    ["service", "software", "interface"].map(String::from).to_vec()
}

fn r(n: u32) -> RIndex {
    RIndex::new(n).unwrap()
}

fn requirement(kind: &str, title: &str) -> Requirement {
    Requirement {
        kind: kind.into(),
        title: title.into(),
        requirement: "The system shall work.".into(),
        description: String::new(),
        assumptions: String::new(),
        component: String::new(),
        label: BTreeSet::from(["gui".to_string()]),
    }
}

#[test]
fn write_then_read_round_trips() {
    let dir = temp_dir("round-trip");
    let path = file_path(&dir, "service");
    let reqs = Requirements::from([
        (r(1), requirement("service", "One")),
        (r(12), requirement("service", "Twelve")),
    ]);

    write_file(&path, &reqs).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("r00000001:\n"));
    assert!(text.contains("\n\nr00000012:\n"));

    assert_eq!(read_file(&path, "service", &types()), reqs);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bad_entries_are_skipped_and_good_ones_kept() {
    let dir = temp_dir("bad-entries");
    let path = file_path(&dir, "service");
    std::fs::write(
        &path,
        "\
r00000001:
  type: service
  title: Good
r1:
  type: service
new1:
  type: service
r00000003:
  type: software
r00000004:
  type: unknown
r00000005:
  type: service
  surprise: field
r00000006:
  type: service
  parent_idx:
  - r00000001
",
    )
    .unwrap();

    let reqs = read_file(&path, "service", &types());
    // Only r00000001 is valid. r00000006 is skipped for its parent_idx link.
    assert_eq!(reqs.keys().copied().collect::<Vec<_>>(), vec![r(1)]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn missing_empty_and_invalid_files_load_nothing() {
    let dir = temp_dir("missing-files");
    assert!(read_file(&file_path(&dir, "service"), "service", &types()).is_empty());

    std::fs::write(file_path(&dir, "software"), "").unwrap();
    assert!(read_file(&file_path(&dir, "software"), "software", &types()).is_empty());

    std::fs::write(file_path(&dir, "interface"), "r00000001: [not: valid").unwrap();
    assert!(read_file(&file_path(&dir, "interface"), "interface", &types()).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn load_all_reads_every_type_and_skips_duplicates() {
    let dir = temp_dir("load-all");
    write_file(
        &file_path(&dir, "service"),
        &Requirements::from([(r(1), requirement("service", "Service one"))]),
    )
    .unwrap();
    // r00000001 again, in another file: skipped. r00000002 is new: kept.
    write_file(
        &file_path(&dir, "software"),
        &Requirements::from([
            (r(1), requirement("software", "Duplicate")),
            (r(2), requirement("software", "Software two")),
        ]),
    )
    .unwrap();

    let all = load_all(&dir, &types());
    assert_eq!(all.len(), 2);
    assert_eq!(all[&r(1)].title, "Service one");
    assert_eq!(all[&r(2)].kind, "software");
    let _ = std::fs::remove_dir_all(&dir);
}
