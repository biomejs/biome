use crate::TestArgs as Args;
use crate::snap_test::{SnapshotPayload, assert_cli_snapshot};
use crate::{run_cli, run_cli_with_dyn_fs};
use biome_console::BufferConsole;
use biome_fs::{MemoryFileSystem, TemporaryFs};
use camino::Utf8Path;

#[test]
fn set_config_path_to_directory() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("src/index.js");
    fs.insert(file_path.into(), "a['b']  =  42;".as_bytes());

    let config_path = Utf8Path::new("config/biome.jsonc");
    fs.insert(
        config_path.into(),
        r#"{
  "assist": {
    "enabled": true
  },
  "linter": {
    "enabled": false
  },
  "formatter": {
    "enabled": true,
  },
  "javascript": {
    "formatter": {
      "quoteStyle": "single", // comment
    }
  }
}"#
        .as_bytes(),
    );

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--config-path=config", "src"].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "set_config_path_to_directory",
        fs,
        console,
        result,
    ));
}

#[test]
fn set_config_path_to_file() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("src/index.js");
    fs.insert(file_path.into(), "a['b']  =  42;".as_bytes());

    let config_path = Utf8Path::new("config/a.jsonc");
    fs.insert(
        config_path.into(),
        r#"{
  "assist": {
    "enabled": true
  },
  "linter": {
    "enabled": false
  },
  "formatter": {
    "enabled": true,
  },
  "javascript": {
    "formatter": {
      "quoteStyle": "single", // comment
    }
  }
}"#
        .as_bytes(),
    );

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--config-path=config/a.jsonc", "src"].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "set_config_path_to_file",
        fs,
        console,
        result,
    ));
}

#[test]
fn raises_an_error_when_the_config_file_is_not_json() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let config_path = Utf8Path::new("biome.yml");
    fs.insert(config_path.into(), r#"blah: foo"#.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--config-path=biome.yml", "src"].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "raises_an_error_when_the_config_file_is_not_json",
        fs,
        console,
        result,
    ));
}

#[test]
fn raises_an_error_for_no_configuration_file_found() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file = Utf8Path::new("file.js");
    fs.insert(
        file.into(),
        r#"function name() { return "lorem" }"#.as_bytes(),
    );

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--config-path=config", file.as_str()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "raises_an_error_for_no_configuration_file_found",
        fs,
        console,
        result,
    ));
}

/// Parser options must apply when the configuration file is passed with an
/// absolute path to a directory that doesn't contain the working directory.
/// The memory file system has no working directory, so this needs a real one.
#[test]
fn applies_parser_options_from_absolute_config_path_outside_working_directory() {
    let mut fs = TemporaryFs::new("applies_parser_options_from_absolute_config_path");
    let config_path = fs.create_file(
        "external/biome.json",
        r#"{ "css": { "parser": { "tailwindDirectives": true } } }"#,
    );
    fs.append_to_working_directory("project");
    let css_path = fs.create_file("a.css", ".a {\n\t@apply flex;\n}\n");

    let mut console = BufferConsole::default();
    let result = run_cli_with_dyn_fs(
        Box::new(fs.create_os()),
        &mut console,
        Args::from(
            [
                "format",
                &format!("--config-path={config_path}"),
                css_path.as_str(),
            ]
            .as_slice(),
        ),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}\n{console:#?}");
}

/// A relative path in a configuration file outside the working directory still
/// starts from the folder of the configuration file.
#[test]
fn resolves_relative_paths_from_absolute_config_path_outside_working_directory() {
    let mut fs = TemporaryFs::new("resolves_relative_paths_from_absolute_config_path");
    let config_path = fs.create_file(
        "external/biome.json",
        r#"{ "tailwind": { "stylesheet": "./theme.css" } }"#,
    );
    fs.create_file("external/theme.css", "@theme {\n\t--color-brand: red;\n}\n");
    fs.append_to_working_directory("project");
    let css_path = fs.create_file("a.css", ".a {\n\t@apply flex;\n}\n");

    let mut console = BufferConsole::default();
    let result = run_cli_with_dyn_fs(
        Box::new(fs.create_os()),
        &mut console,
        Args::from(
            [
                "format",
                &format!("--config-path={config_path}"),
                css_path.as_str(),
            ]
            .as_slice(),
        ),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}\n{console:#?}");
    assert!(
        !format!("{console:?}").contains("stylesheet"),
        "the stylesheet should be found next to the configuration file\n{console:#?}"
    );
}
