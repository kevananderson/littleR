//! Integration tests for reading and writing requirement `.yml` files.
use std::collections::BTreeSet;
use std::path::PathBuf;

use data_files::requirement::{file_path, load_all, read_file, write_file};
use data_files::{Error, RIndex, Requirement, Requirements};

/// A fresh, empty folder in the system temp folder for one test.
fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("data-files-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn types() -> Vec<String> {
    ["service", "software", "interface"]
        .map(String::from)
        .to_vec()
}

/// The fields of the default config.
fn fields() -> Vec<String> {
    data_files::Config::default().requirements.fields
}

fn r(n: u32) -> RIndex {
    RIndex::new(n).unwrap()
}

fn requirement(kind: &str, title: &str) -> Requirement {
    let mut requirement = Requirement {
        kind: kind.into(),
        requirement: "The system shall work.".into(),
        labels: BTreeSet::from(["gui".to_string()]),
        ..Requirement::default()
    };
    requirement.set_field("title", title.into());
    requirement
}

#[test]
fn write_then_read_round_trips() {
    let dir = temp_dir("round-trip");
    let path = file_path(&dir, "service");
    let reqs = Requirements::from([
        (r(1), requirement("service", "One")),
        (r(12), requirement("service", "Twelve")),
    ]);

    write_file(&path, &reqs, &fields()).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("r00000001:\n"));
    assert!(text.contains("\n\nr00000012:\n"));

    assert_eq!(read_file(&path, "service", &types(), &mut Vec::new()), reqs);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The files are written and read by different libraries, so check that they
/// agree on text that needs care.
#[test]
fn difficult_text_round_trips() {
    let dir = temp_dir("difficult-text");
    let path = file_path(&dir, "service");
    let reqs: Requirements = [
        "5",
        "0x1F",
        "1e3",
        "true",
        "no",
        "null",
        "~",
        "colon: here",
        "a #comment",
        "- dash",
        "[section] value",
        "'quoted' and \"quoted\"",
        "*star & anchor",
        "two\nlines",
        "ends with a new line\n",
        "\n  starts with space\n\n\nand ends with lines\n\n",
        "tab\there",
        "back\\slash",
        "caf\u{e9} \u{1f600}",
        "2026-12-16",
        "%percent @at `tick`",
    ]
    .iter()
    .enumerate()
    .map(|(i, text)| {
        let mut req = requirement("service", text);
        req.requirement = text.to_string();
        req.labels = BTreeSet::from([text.to_string()]);
        (r(i as u32), req)
    })
    .collect();

    write_file(&path, &reqs, &fields()).unwrap();
    let mut problems = Vec::new();
    let read = read_file(&path, "service", &types(), &mut problems);
    for (r, req) in &reqs {
        assert_eq!(read.get(r), Some(req));
    }
    assert_eq!(read.len(), reqs.len());
    assert_eq!(problems, vec![]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn writing_an_empty_requirement_fails_and_keeps_the_file() {
    let dir = temp_dir("write-empty");
    let path = file_path(&dir, "service");
    let good = Requirements::from([(r(1), requirement("service", "One"))]);
    write_file(&path, &good, &fields()).unwrap();

    let mut empty = requirement("service", "Two");
    empty.requirement.clear();
    let result = write_file(&path, &Requirements::from([(r(2), empty)]), &fields());

    assert!(matches!(result, Err(Error::Yaml { .. })));
    assert_eq!(read_file(&path, "service", &types(), &mut Vec::new()), good);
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
  requirement: Good
r1:
  type: service
  requirement: Bad index
new1:
  type: service
  requirement: Bad index
r00000004:
  type: service
  title: No requirement
r00000005:
  type: service
  requirement: Unknown field
  surprise: field
r00000006:
  type: service
  requirement: Link to another requirement
  parent_idx:
  - r00000001
r00000007:
  type: service
  requirement: Removed field
  enabled: true
r00000008:
  type: service
  requirement: '  '
r00000009:
  type: ''
  requirement: Empty type
",
    )
    .unwrap();

    let reqs = read_file(&path, "service", &types(), &mut Vec::new());
    // Only r00000001 is valid.
    assert_eq!(reqs.keys().copied().collect::<Vec<_>>(), vec![r(1)]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn entries_load_whatever_their_type() {
    let dir = temp_dir("any-type");
    // One type from another file, and one that is not in the config.
    std::fs::write(
        file_path(&dir, "service"),
        "r00000001:\n  type: software\n  requirement: x\nr00000002:\n  type: unknown\n  requirement: x\n",
    )
    .unwrap();
    // A file named after a type that is not in the config.
    std::fs::write(
        file_path(&dir, "hardware"),
        "r00000003:\n  type: hardware\n  requirement: x\n",
    )
    .unwrap();

    let all = load_all(&dir, &types(), &mut Vec::new());
    assert_eq!(all.len(), 3);
    assert_eq!(all[&r(1)].kind, "software");
    assert_eq!(all[&r(2)].kind, "unknown");
    assert_eq!(all[&r(3)].kind, "hardware");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn missing_empty_and_invalid_files_load_nothing() {
    let dir = temp_dir("missing-files");
    assert!(read_file(
        &file_path(&dir, "service"),
        "service",
        &types(),
        &mut Vec::new()
    )
    .is_empty());

    std::fs::write(file_path(&dir, "software"), "").unwrap();
    assert!(read_file(
        &file_path(&dir, "software"),
        "software",
        &types(),
        &mut Vec::new()
    )
    .is_empty());

    std::fs::write(file_path(&dir, "interface"), "r00000001: [not: valid").unwrap();
    assert!(read_file(
        &file_path(&dir, "interface"),
        "interface",
        &types(),
        &mut Vec::new()
    )
    .is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn load_all_reads_every_type_and_skips_duplicates() {
    let dir = temp_dir("load-all");
    write_file(
        &file_path(&dir, "service"),
        &Requirements::from([(r(1), requirement("service", "Service one"))]),
        &fields(),
    )
    .unwrap();
    // r00000001 again, in another file: skipped. r00000002 is new: kept.
    write_file(
        &file_path(&dir, "software"),
        &Requirements::from([
            (r(1), requirement("software", "Duplicate")),
            (r(2), requirement("software", "Software two")),
        ]),
        &fields(),
    )
    .unwrap();

    let all = load_all(&dir, &types(), &mut Vec::new());
    assert_eq!(all.len(), 2);
    assert_eq!(all[&r(1)].title(), "Service one");
    assert_eq!(all[&r(2)].kind, "software");
    let _ = std::fs::remove_dir_all(&dir);
}
