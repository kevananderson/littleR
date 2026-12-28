//! Integration tests for loading `config.toml` from disk.
use std::path::{Path, PathBuf};

use data_files::Config;

/// A path in the system temp folder unique to this test.
fn temp_file(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("data-files-{}-{name}", std::process::id()))
}

#[test]
fn reads_values_from_file() {
    let path = temp_file("valid-config.toml");
    std::fs::write(&path, "[directories]\ncode-path = \"src\"").unwrap();
    let config = Config::load(&path, &mut Vec::new());
    let _ = std::fs::remove_file(&path);
    assert_eq!(config.directories.code_path, PathBuf::from("src"));
}

#[test]
fn missing_file_uses_default() {
    let config = Config::load(Path::new("this/file/does/not/exist.toml"), &mut Vec::new());
    assert_eq!(config, Config::default());
}

#[test]
fn unreadable_file_uses_default() {
    // A directory exists but cannot be read as a file.
    let config = Config::load(&std::env::temp_dir(), &mut Vec::new());
    assert_eq!(config, Config::default());
}

#[test]
fn invalid_file_uses_default() {
    let path = temp_file("invalid-config.toml");
    std::fs::write(&path, "[directories]\ncode-path = 5").unwrap();
    let config = Config::load(&path, &mut Vec::new());
    let _ = std::fs::remove_file(&path);
    assert_eq!(config, Config::default());
}

#[test]
fn the_default_config_is_written_in_the_usual_layout() {
    let path = temp_file("written").join("config.toml");
    Config::default().write(&path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let mut problems = Vec::new();
    let read = Config::load(&path, &mut problems);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
    assert_eq!(
        text,
        "\
[directories]
code-path = \"rust\"

[requirements]
types = [\"service\", \"software\", \"interface\", \"environment\"]
fields = [\"type\", \"title\", \"requirement\", \"description\", \"component\", \"labels\"]
columns = [\"type\", \"title\", \"component\", \"labels\"]
pop-up = [\"type\", \"title\", \"requirement\"]

[projects]
fields = [\"name\"]
columns = [\"name\"]
pop-up = [\"name\"]

[server]
port = 3000

[color.type]
environment = \"honeydew\"
interface = \"lavender\"
service = \"lightgoldenrodyellow\"
software = \"azure\"

[field.requirements.title]
format = \"text\"

[field.requirements.description]
format = \"long text\"
"
    );
    assert_eq!((read, problems), (Config::default(), Vec::new()));
}

#[test]
fn a_color_that_is_not_a_color_is_reported_and_not_used() {
    let path = temp_file("bad-color.toml");
    let text = "[color.type]\nservice = \"lavendar\"\nsoftware = \"#abc\"\n";
    std::fs::write(&path, text).unwrap();
    let mut problems = Vec::new();
    let config = Config::load(&path, &mut problems);
    let _ = std::fs::remove_file(&path);
    assert_eq!(config.color.kind.len(), 1);
    assert_eq!(config.color.kind["software"], "#abc");
    let [problem] = problems.as_slice() else {
        panic!("expected one problem: {problems:?}");
    };
    assert_eq!(
        problem.title,
        "`lavendar` is not a color, for the type `service`"
    );
    let at = problem.location.as_ref().unwrap();
    assert_eq!((at.line, at.column, at.length), (2, 11, 10));
}
