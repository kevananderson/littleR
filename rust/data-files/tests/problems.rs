//! Integration tests for finding problems in the data files, and for the
//! check-only and lint-only programs.
//!
//! Every test makes its own project in the system temp folder. The
//! repository's `requirements` folder must stay free of problems.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use data_files::{Options, Orm, Problem, Severity};

const CONFIG: &str = "requirements/config/config.toml";
const SERVICE: &str = "requirements/requirements/service.yml";
const SOFTWARE: &str = "requirements/requirements/software.yml";
const PROJECT: &str = "requirements/projects/p000001.yml";

/// A project without problems: each file and its contents.
const GOOD: [(&str, &str); 4] = [
    (
        CONFIG,
        "[requirements]\ntypes = [\"service\", \"software\"]\n",
    ),
    (
        SERVICE,
        "\
r00000001:
  type: service
  title: One
  requirement: The first.
  labels:
  - a
  - b

# A comment belongs to the entry below it.
r00000002:
  type: service
  requirement: The second.
",
    ),
    (
        SOFTWARE,
        "r00000003:\n  type: software\n  requirement: In no project.\n",
    ),
    (
        PROJECT,
        "config:\n  name: Test\n\norganization:\n- r00000001:\n  - r00000002\n",
    ),
];

/// A project in the temp folder, deleted at the end of the test.
struct TestProject(PathBuf);

impl TestProject {
    /// Make a good project.
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("data-files-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let project = Self(dir);
        for (file, text) in GOOD {
            project.write(file, text);
        }
        project
    }

    fn write(&self, file: &str, text: &str) {
        let path = self.0.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn delete(&self, file: &str) {
        std::fs::remove_file(self.0.join(file)).unwrap();
    }

    async fn problems(&self) -> Vec<Problem> {
        Orm::open_from(&self.0).unwrap().problems().await.unwrap()
    }

    /// Run a program in a folder of this project. Returns its exit code and
    /// what it wrote to the standard output.
    fn run(&self, program: &str, folder: &str) -> (Option<i32>, String) {
        self.run_with(program, folder, &[])
    }

    /// Like [`TestProject::run`], with arguments for the program.
    fn run_with(&self, program: &str, folder: &str, args: &[&str]) -> (Option<i32>, String) {
        let output = Command::new(program)
            .args(args)
            .current_dir(self.0.join(folder))
            .output()
            .unwrap();
        (
            output.status.code(),
            String::from_utf8(output.stdout).unwrap(),
        )
    }
}

impl Drop for TestProject {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The severity, line and title of each problem. Line 0 means the whole file.
fn brief(problems: &[Problem]) -> Vec<(Severity, usize, &str)> {
    problems
        .iter()
        .map(|p| {
            (
                p.severity,
                p.location.as_ref().map_or(0, |at| at.line),
                p.title.as_str(),
            )
        })
        .collect()
}

use Severity::{Error, Warning};

#[tokio::test]
async fn a_good_project_passes() {
    let project = TestProject::new("good");
    let orm = Orm::open_from(&project.0).unwrap();
    assert_eq!(orm.problems().await.unwrap(), vec![]);
    assert!(orm.check().await.unwrap());
}

/// The repository's own requirements have no problems.
#[tokio::test]
async fn this_project_passes() {
    let orm = Orm::open_from(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
    assert_eq!(orm.problems().await.unwrap(), vec![]);
}

#[tokio::test]
async fn a_warning_is_enough_to_fail() {
    let project = TestProject::new("warning");
    project.write(
        SOFTWARE,
        "r00000003:\n  type: software\n  title:\n  requirement: x\n",
    );
    let orm = Orm::open_from(&project.0).unwrap();
    let problems = orm.problems().await.unwrap();
    assert_eq!(
        brief(&problems),
        [(Warning, 3, "the `title` field of r00000003 is empty")]
    );
    assert!(!orm.check().await.unwrap());
    // The requirement still loads.
    assert_eq!(orm.requirements().await.unwrap().len(), 3);
}

#[tokio::test]
async fn finds_every_error_in_a_requirement_file() {
    let project = TestProject::new("requirement-errors");
    project.write(
        SOFTWARE,
        "\
r3:
  type: software
  requirement: x

r00000004:
  requirement: ''
  surprise: field
  title: 5
  labels: gui

r00000005: text

r00000001:
  type: software
  requirement: In another file.

r00000006:
  type: software
  requirement: x

r00000006:
  type: software
  requirement: Again.

r00000007:
  type: software
  requirement: x
  title: a
  title: b
  description: [a]
  labels:
  - true
",
    );
    let problems = project.problems().await;
    assert_eq!(
        brief(&problems),
        [
            (Error, 1, "invalid r index `r3`"),
            (Error, 5, "r00000004 has no `type` field"),
            (Error, 6, "the `requirement` field of r00000004 is empty"),
            (Error, 7, "r00000004 has an unknown field `surprise`"),
            (Error, 8, "the `title` field of r00000004 is not text"),
            (Error, 9, "the `labels` field of r00000004 is not a list"),
            (Error, 11, "r00000005 has no fields"),
            (Warning, 13, "r00000001 is not in order"),
            (Error, 13, "r00000001 is already defined"),
            (Error, 21, "r00000006 is already defined"),
            (Warning, 29, "r00000007 has more than one `title` field"),
            (
                Error,
                30,
                "the `description` field of r00000007 is not text"
            ),
            (Error, 32, "a label of r00000007 is not text"),
        ]
    );
    // A duplicate says where the first one is.
    let first = project
        .0
        .join("requirements")
        .join("requirements")
        .join("service.yml");
    assert!(
        problems[8].note.contains(&format!("{}:1:1", shown(&first))),
        "{}",
        problems[8].note
    );
}

#[tokio::test]
async fn finds_every_warning_in_a_requirement_file() {
    let project = TestProject::new("requirement-warnings");
    project.write(
        SOFTWARE,
        "\
r00000004:
  type: service
  requirement: x
  component: ''
  labels:
  - b
  - a
  - b
r00000003:
  type: other
  requirement: x
  labels: []
",
    );
    assert_eq!(
        brief(&project.problems().await),
        [
            (
                Warning,
                2,
                "the type `service` of r00000004 does not match its file"
            ),
            (Warning, 4, "the `component` field of r00000004 is empty"),
            (Warning, 7, "the label `a` of r00000004 is not in order"),
            (Warning, 8, "r00000004 has the label `b` more than once"),
            (Warning, 9, "no blank line before r00000003"),
            (Warning, 9, "r00000003 is not in order"),
            (
                Warning,
                10,
                "the type `other` of r00000003 is not in the configuration"
            ),
            (
                Warning,
                10,
                "the type `other` of r00000003 does not match its file"
            ),
            (Warning, 12, "the `labels` field of r00000003 is empty"),
        ]
    );
}

#[tokio::test]
async fn finds_every_problem_in_a_project_file() {
    let project = TestProject::new("project-file");
    project.write(
        PROJECT,
        "\
config:
  owner: someone
  name: Test
organization:
- r00000001
- r1
- r00000099
- r00000001
- r00000002: text
- r00000003
  - r00000002
",
    );
    let problems = project.problems().await;
    assert_eq!(
        brief(&problems),
        [
            (Error, 2, "unknown project field `owner`"),
            (Error, 6, "invalid r index `r1`"),
            (Error, 7, "requirement r00000099 does not exist"),
            (Error, 8, "r00000001 is already in this project"),
            (Error, 9, "expected a list of r indexes"),
            (Error, 10, "invalid r index `r00000003 - r00000002`"),
        ]
    );
    assert!(problems[5].note.contains("must end in a colon"));
}

#[tokio::test]
async fn finds_problems_that_make_a_project_file_invalid() {
    for (name, text, expected) in [
        ("empty", "", (Error, 1, "no `config` section")),
        (
            "list",
            "- config\n",
            (Error, 1, "expected the sections of a project"),
        ),
        (
            "no-name",
            "config:\n",
            (Error, 1, "the project has no name"),
        ),
        (
            "empty-name",
            "config:\n  name: ''\n",
            (Error, 2, "the project's name is empty"),
        ),
        (
            "name-number",
            "config:\n  name: 5\n",
            (Error, 2, "the project's name is not text"),
        ),
        (
            "config-text",
            "config: x\n",
            (Error, 1, "the `config` section has no parameters"),
        ),
        (
            "section",
            "config:\n  name: a\nother:\n",
            (Error, 3, "unknown section `other`"),
        ),
        (
            "organization",
            "config:\n  name: a\norganization: x\n",
            (Error, 3, "the `organization` section is not a list"),
        ),
    ] {
        let project = TestProject::new(&format!("invalid-project-{name}"));
        project.write(PROJECT, text);
        let orm = Orm::open_from(&project.0).unwrap();
        assert_eq!(brief(&orm.problems().await.unwrap()), [expected], "{name}");
        assert!(orm.projects().await.unwrap().is_empty(), "{name}");
    }
}

#[tokio::test]
async fn repeated_requirement_fields_are_dropped_with_a_warning() {
    let project = TestProject::new("requirement-repeats");
    project.write(
        SOFTWARE,
        "\
r00000003:
  type: software
  title: First
  title: Second
  requirement: The first.
  requirement: The second.
  labels:
  - a
  labels:
  - b
",
    );
    let orm = Orm::open_from(&project.0).unwrap();
    assert_eq!(
        brief(&orm.problems().await.unwrap()),
        [
            (Warning, 4, "r00000003 has more than one `title` field"),
            (
                Warning,
                6,
                "r00000003 has more than one `requirement` field"
            ),
            (Warning, 9, "r00000003 has more than one `labels` field"),
        ]
    );
    // The requirement still loads, with the first of each.
    let r = "r00000003".parse().unwrap();
    let requirement = orm.requirement(r).await.unwrap().unwrap();
    assert_eq!(requirement.title(), "First");
    assert_eq!(requirement.requirement, "The first.");
    assert_eq!(requirement.labels.into_iter().collect::<Vec<_>>(), ["a"]);
}

#[tokio::test]
async fn repeats_in_a_project_file_are_dropped_with_a_warning() {
    let project = TestProject::new("project-repeats");
    project.write(
        PROJECT,
        "\
config:
  name: First
  name: Second
organization:
- r00000001
config:
  name: Third
organization:
- r00000002
",
    );
    let orm = Orm::open_from(&project.0).unwrap();
    assert_eq!(
        brief(&orm.problems().await.unwrap()),
        [
            (Warning, 3, "more than one `name` parameter"),
            (Warning, 6, "more than one `config` section"),
            (Warning, 8, "more than one `organization` section"),
        ]
    );
    // The file still loads, with the first of each.
    let projects = orm.projects().await.unwrap();
    let project = projects.values().next().unwrap();
    assert_eq!(project.config.name, "First");
    let listed: Vec<String> = project
        .organization
        .iter()
        .map(|node| node.r.to_string())
        .collect();
    assert_eq!(listed, ["r00000001"]);
}

#[tokio::test]
async fn finds_problems_with_whole_files() {
    let project = TestProject::new("whole-files");
    project.write("requirements/projects/first.yml", "");
    project.delete(SOFTWARE);
    project.write(SERVICE, "r00000001: [not: valid\n");
    project.write(PROJECT, "config:\n  name: Test\n");
    let problems = project.problems().await;
    let found = brief(&problems);
    assert_eq!(found[0], (Error, 0, "invalid p index `first`"));
    assert_eq!((found[1].0, found[1].1), (Error, 1));
    assert!(found[1].2.starts_with("invalid YML: "), "{}", found[1].2);
    assert_eq!(found[2], (Warning, 0, "file not found"));
    assert_eq!(found.len(), 3);
}

#[tokio::test]
async fn finds_problems_with_the_config() {
    let project = TestProject::new("config");
    // The default types include two this project does not have.
    project.write("requirements/requirements/interface.yml", "");
    project.write("requirements/requirements/environment.yml", "");
    project.delete(CONFIG);
    assert_eq!(
        brief(&project.problems().await),
        [(Warning, 0, "file not found")]
    );

    project.write(CONFIG, "# comment\n[server]\nport = 70000\n");
    let problems = project.problems().await;
    assert_eq!(problems.len(), 1, "{problems:?}");
    let at = problems[0].location.as_ref().unwrap();
    assert_eq!((at.line, at.column, at.length), (3, 8, 5));
    assert_eq!(problems[0].severity, Error);
}

#[tokio::test]
async fn finds_missing_folders() {
    let project = TestProject::new("missing-folder");
    std::fs::remove_dir_all(project.0.join("requirements/projects")).unwrap();
    assert_eq!(
        brief(&project.problems().await),
        [(Warning, 0, "folder not found")]
    );
}

/// Collects log messages so a test can check them.
struct TestLogger(Mutex<Vec<(log::Level, String)>>);

static LOGGER: TestLogger = TestLogger(Mutex::new(Vec::new()));

impl log::Log for TestLogger {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        self.0
            .lock()
            .unwrap()
            .push((record.level(), record.args().to_string()));
    }
    fn flush(&self) {}
}

#[tokio::test]
async fn problems_are_logged() {
    log::set_logger(&LOGGER).unwrap();
    log::set_max_level(log::LevelFilter::Trace);

    let project = TestProject::new("logged");
    project.write(
        SOFTWARE,
        "r3:\nr00000004:\n  type: software\n  requirement: x\n",
    );
    project.problems().await;

    // Other tests log at the same time, so look only at this project's messages.
    let path = project
        .0
        .join("requirements")
        .join("requirements")
        .join("software.yml");
    let path = shown(&path);
    let logged = LOGGER.0.lock().unwrap().clone();
    let logged: Vec<_> = logged
        .into_iter()
        .filter(|(_, text)| text.contains(&path))
        .collect();
    assert_eq!(
        logged,
        [
            (
                log::Level::Error,
                format!("{path}:1:1: invalid r index `r3`")
            ),
            (
                log::Level::Warn,
                format!("{path}:2:1: no blank line before r00000004")
            ),
        ]
    );
}

#[test]
fn programs_pass_a_good_project() {
    let project = TestProject::new("programs-good");
    for folder in ["", "requirements/config"] {
        assert_eq!(
            project.run(env!("CARGO_BIN_EXE_check-only"), folder),
            (Some(0), "littler check passed: no problems found\n".into())
        );
        assert_eq!(
            project.run(env!("CARGO_BIN_EXE_lint-only"), folder),
            (Some(0), "littler lint passed: no problems found\n".into())
        );
    }
}

#[test]
fn programs_fail_a_project_with_problems() {
    let project = TestProject::new("programs-bad");
    project.write(
        SOFTWARE,
        "r00000003:\n  type: software\n  requirement: x\n  surprise: field\n\nr00000004:\n  type: service\n  requirement: x\n",
    );
    assert_eq!(
        project.run(env!("CARGO_BIN_EXE_check-only"), ""),
        (
            Some(1),
            "littler check failed: problems found; run littler lint to see them\n".into()
        )
    );

    let (code, output) = project.run(env!("CARGO_BIN_EXE_lint-only"), "");
    let path = project
        .0
        .join("requirements")
        .join("requirements")
        .join("software.yml");
    let path = shown(&path);
    let expected = format!(
        "\
error: r00000003 has an unknown field `surprise`
 --> {path}:4:3
  |
4 |   surprise: field
  |   ^^^^^^^^
  |
  = note: the entry is skipped; the configured fields are type, title, requirement, description, component, labels

warning: the type `service` of r00000004 does not match its file
 --> {path}:7:9
  |
7 |   type: service
  |         ^^^^^^^
  |
  = note: requirements of this type are stored in service.yml

littler lint failed: 1 error and 1 warning found
"
    );
    assert_eq!(output, expected);
    assert_eq!(code, Some(1));
}

#[test]
fn programs_fail_without_a_requirements_folder() {
    let project = TestProject::new("programs-none");
    std::fs::remove_dir_all(project.0.join("requirements")).unwrap();
    for (program, name) in [
        (env!("CARGO_BIN_EXE_check-only"), "check"),
        (env!("CARGO_BIN_EXE_lint-only"), "lint"),
    ] {
        let (code, output) = project.run(program, "");
        assert_eq!(code, Some(1));
        assert!(
            output.starts_with(&format!(
                "littler {name} failed: no requirements folder found in "
            )),
            "{output}"
        );
    }
}

#[tokio::test]
async fn a_given_folder_is_used_without_searching() {
    let project = TestProject::new("given-folder");
    // A folder with another name cannot be found by searching.
    std::fs::rename(project.0.join("requirements"), project.0.join("scratch")).unwrap();
    let orm = Orm::open_folder(&project.0.join("scratch"), Options::default()).unwrap();
    assert_eq!(orm.problems().await.unwrap(), []);
    assert_eq!(orm.requirements().await.unwrap().len(), 3);
}

#[tokio::test]
async fn opening_a_folder_creates_nothing() {
    let project = TestProject::new("given-empty");
    let folder = project.0.join("empty");
    std::fs::create_dir_all(&folder).unwrap();
    let orm = Orm::open_folder(&folder, Options::default()).unwrap();
    let problems = orm.problems().await.unwrap();
    assert!(
        !problems.is_empty() && problems.iter().all(|p| p.severity == Warning),
        "{problems:?}"
    );
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
}

#[tokio::test]
async fn init_writes_the_missing_default_files() {
    let project = TestProject::new("init-empty");
    let folder = project.0.join("empty");
    std::fs::create_dir_all(&folder).unwrap();
    let orm = Orm::open_folder(&folder, Options::default()).unwrap();
    let created = orm.init().await.unwrap();
    let expected: Vec<PathBuf> = [
        "config",
        "projects",
        "requirements",
        "config/config.toml",
        "requirements/service.yml",
        "requirements/software.yml",
        "requirements/interface.yml",
        "requirements/environment.yml",
    ]
    .iter()
    .map(|path| path.split('/').fold(folder.clone(), |p, part| p.join(part)))
    .collect();
    assert_eq!(created, expected);
    assert_eq!(
        std::fs::read_to_string(folder.join("requirements/service.yml")).unwrap(),
        ""
    );

    // The new folder has no problems, and nothing is left to create.
    let orm = Orm::open_folder(&folder, Options::default()).unwrap();
    assert_eq!(orm.problems().await.unwrap(), []);
    assert_eq!(orm.init().await.unwrap(), Vec::<PathBuf>::new());
}

#[tokio::test]
async fn init_does_not_change_existing_files() {
    let project = TestProject::new("init-existing");
    project.write(SERVICE, "not even YML: [");
    let orm = Orm::open_from(&project.0).unwrap();
    assert_eq!(orm.init().await.unwrap(), Vec::<PathBuf>::new());
    assert_eq!(
        std::fs::read_to_string(project.0.join(SERVICE)).unwrap(),
        "not even YML: ["
    );
    for (file, text) in GOOD.iter().filter(|(file, _)| *file != SERVICE) {
        assert_eq!(
            &std::fs::read_to_string(project.0.join(file)).unwrap(),
            text,
            "{file}"
        );
    }
}

#[test]
fn init_only_makes_a_new_requirements_folder() {
    let project = TestProject::new("init-program");
    std::fs::remove_dir_all(project.0.join("requirements")).unwrap();
    let (code, output) = project.run(env!("CARGO_BIN_EXE_init-only"), "");
    assert_eq!(code, Some(0), "{output}");
    let created: Vec<&str> = output.lines().collect();
    assert_eq!(created.len(), 8, "{output}");
    let config = project
        .0
        .join("requirements")
        .join("config")
        .join("config.toml");
    assert!(
        created.contains(&format!("littler init: created {}", config.display()).as_str()),
        "{output}"
    );

    assert_eq!(
        project.run(env!("CARGO_BIN_EXE_lint-only"), ""),
        (Some(0), "littler lint passed: no problems found\n".into())
    );
    assert_eq!(
        project.run(env!("CARGO_BIN_EXE_init-only"), ""),
        (
            Some(0),
            "littler init: nothing to create; every default file exists\n".into()
        )
    );
}

#[tokio::test]
async fn a_given_folder_must_exist() {
    let project = TestProject::new("given-missing");
    let err = Orm::open_folder(&project.0.join("missing"), Options::default()).unwrap_err();
    assert!(
        matches!(err, data_files::Error::FolderNotFound { .. }),
        "{err}"
    );
    assert!(!project.0.join("missing").exists());
}

#[test]
fn programs_take_a_folder() {
    let project = TestProject::new("programs-folder");
    std::fs::rename(project.0.join("requirements"), project.0.join("scratch")).unwrap();
    assert_eq!(
        project.run_with(env!("CARGO_BIN_EXE_check-only"), "", &["scratch"]),
        (Some(0), "littler check passed: no problems found\n".into())
    );
    assert_eq!(
        project.run_with(env!("CARGO_BIN_EXE_lint-only"), "", &["scratch"]),
        (Some(0), "littler lint passed: no problems found\n".into())
    );
    for (program, name) in [
        (env!("CARGO_BIN_EXE_check-only"), "check"),
        (env!("CARGO_BIN_EXE_lint-only"), "lint"),
        (env!("CARGO_BIN_EXE_init-only"), "init"),
    ] {
        assert_eq!(
            project.run_with(program, "", &["missing"]),
            (
                Some(1),
                format!("littler {name} failed: folder not found: missing\n")
            )
        );
    }
}

/// An r index in a requirement field is an error, a p index anywhere in a
/// requirement is a warning, and an r index elsewhere that does not exist is
/// a warning. The requirements still load.
#[tokio::test]
async fn finds_indexes_named_in_requirements() {
    let project = TestProject::new("named-indexes");
    project.write(
        SOFTWARE,
        "\
r00000003:
  type: software
  title: Like r00000001 and r00000009
  requirement: Not r00000002.
  description: Part of p000001.
  labels:
  - p000002
",
    );
    let problems = project.problems().await;
    assert_eq!(
        brief(&problems),
        [
            (
                Warning,
                3,
                "the `title` field of r00000003 names r00000009, which does not exist"
            ),
            (
                Error,
                4,
                "the requirement field of r00000003 names r00000002"
            ),
            (
                Warning,
                5,
                "the `description` field of r00000003 names the project p000001"
            ),
            (
                Warning,
                7,
                "the `labels` field of r00000003 names the project p000002"
            ),
        ]
    );
    let orm = Orm::open_from(&project.0).unwrap();
    assert_eq!(orm.requirements().await.unwrap().len(), 3);
}

/// An r or p index named in a project's fields that does not exist is a
/// warning; one that exists is fine.
#[tokio::test]
async fn finds_missing_indexes_named_in_projects() {
    let project = TestProject::new("project-indexes");
    project.write(
        PROJECT,
        "config:\n  name: Test p000001 r00000001 p000007 r00000099\n\norganization:\n- r00000001\n",
    );
    let problems = project.problems().await;
    assert_eq!(
        brief(&problems),
        [
            (
                Warning,
                0,
                "the `name` of p000001 names r00000099, which does not exist"
            ),
            (
                Warning,
                0,
                "the `name` of p000001 names p000007, which does not exist"
            ),
        ]
    );
}

/// init-only --sample creates a folder holding a sample that passes lint,
/// and changes nothing in a folder that exists.
#[test]
fn init_makes_a_sample_folder() {
    let project = TestProject::new("init-sample");
    let init = env!("CARGO_BIN_EXE_init-only");
    let (code, created) = project.run_with(init, "", &["--sample", "sandbox"]);
    assert_eq!(code, Some(0), "{created}");
    assert_eq!(created.lines().count(), 6, "{created}");
    assert!(created
        .lines()
        .all(|line| line.starts_with("littler init: created sandbox")));
    assert_eq!(
        project.run_with(env!("CARGO_BIN_EXE_lint-only"), "", &["sandbox"]),
        (Some(0), "littler lint passed: no problems found\n".into())
    );
    let config = project.0.join("sandbox/config/config.toml");
    std::fs::write(&config, "changed").unwrap();
    assert_eq!(
        project.run_with(init, "", &["--sample", "sandbox"]),
        (
            Some(0),
            "littler init: sandbox exists; nothing done\n".into()
        )
    );
    assert_eq!(std::fs::read_to_string(config).unwrap(), "changed");
}

/// Labels under the old key still load, with a warning.
#[tokio::test]
async fn labels_under_the_old_key_are_read() {
    let project = TestProject::new("old-labels");
    project.write(
        SOFTWARE,
        "r00000003:\n  type: software\n  requirement: x\n  label:\n  - a\n",
    );
    let orm = Orm::open_from(&project.0).unwrap();
    assert_eq!(
        brief(&orm.problems().await.unwrap()),
        [(Warning, 4, "the labels of r00000003 are under `label`")]
    );
    let r = "r00000003".parse().unwrap();
    let requirement = orm.requirement(r).await.unwrap().unwrap();
    assert_eq!(requirement.labels.into_iter().collect::<Vec<_>>(), ["a"]);
}

/// The fields of the config are read, and required fields and options are
/// checked.
#[tokio::test]
async fn configured_fields_are_read_and_checked() {
    let project = TestProject::new("fields");
    project.write(
        CONFIG,
        "\
[requirements]
types = [\"service\", \"software\"]
fields = [\"type\", \"title\", \"requirement\", \"priority\", \"due date\", \"component\", \"labels\"]

[field.requirements.title]
format = \"text\"

[field.requirements.priority]
format = \"select\"
options = [\"high\", \"low\"]
required = true

[field.requirements.\"due date\"]
format = \"text\"
",
    );
    project.write(
        SOFTWARE,
        "\
r00000003:
  type: software
  requirement: x
  priority: high
  due date: May

r00000004:
  type: software
  requirement: y
  priority: someday

r00000005:
  type: software
  requirement: z
  description: Not a field here.
",
    );
    let orm = Orm::open_from(&project.0).unwrap();
    let problems = orm.problems().await.unwrap();
    let mut found: Vec<_> = brief(&problems)
        .into_iter()
        .filter(|(_, _, title)| !title.contains("r00000001") && !title.contains("r00000002"))
        .collect();
    found.sort_by_key(|(_, line, _)| *line);
    assert_eq!(
        found,
        [
            (
                Warning,
                10,
                "the `priority` field of r00000004 is `someday`, which is not one of its options"
            ),
            (Error, 15, "r00000005 has an unknown field `description`"),
        ]
    );
    // r00000001 has no priority.
    assert!(problems
        .iter()
        .any(|p| p.title == "r00000001 has no value in the required field `priority`"));
    let r = "r00000003".parse().unwrap();
    let requirement = orm.requirement(r).await.unwrap().unwrap();
    assert_eq!(requirement.field("due date"), "May");
    assert_eq!(requirement.field("priority"), "high");
}

/// A config whose fields are not right is put right, with an error.
#[tokio::test]
async fn fields_that_are_not_right_are_reported() {
    let project = TestProject::new("bad-fields");
    project.write(
        CONFIG,
        "[requirements]\ntypes = [\"service\", \"software\"]\nfields = [\"type\", \"title\", \"requirement\", \"labels\"]\n\n[field.requirements.labels]\nformat = \"long text\"\n\n[field.requirements.title]\nformat = \"text\"\n",
    );
    let orm = Orm::open_from(&project.0).unwrap();
    let problems = orm.problems().await.unwrap();
    let titles: Vec<_> = (problems.iter())
        .filter(|p| p.path.ends_with("config.toml"))
        .map(|p| (p.severity, p.title.as_str()))
        .collect();
    assert_eq!(
        titles,
        [
            (Error, "The field `component` must be in the list of fields"),
            (
                Error,
                "The field `labels` is fixed, so its table holds only formatting rules"
            ),
        ]
    );
    let config = orm.config().await.unwrap();
    assert_eq!(
        config.requirements.fields,
        ["type", "title", "requirement", "labels", "component"]
    );
}

/// A config without [field] tables has the default ones for the fields it
/// lists, and none for those it leaves out.
#[tokio::test]
async fn fields_without_tables_take_the_default_ones() {
    let project = TestProject::new("default-tables");
    project.write(
        CONFIG,
        "[requirements]\ntypes = [\"service\", \"software\"]\nfields = [\"type\", \"title\", \"requirement\", \"component\", \"labels\"]\n",
    );
    let orm = Orm::open_from(&project.0).unwrap();
    let problems = orm.problems().await.unwrap();
    assert!(
        !problems.iter().any(|p| p.path.ends_with("config.toml")),
        "{problems:?}"
    );
    let config = orm.config().await.unwrap();
    assert_eq!(
        config.field.requirements.0.keys().collect::<Vec<_>>(),
        ["title"]
    );
}

/// A path as problems show it: with forward slashes only.
fn shown(path: &std::path::Path) -> String {
    path.display().to_string().replace('\\', "/")
}
