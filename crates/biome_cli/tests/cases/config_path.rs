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

#[test]
fn applies_parser_options_from_absolute_external_config_path() {
    let mut project_fs = TemporaryFs::new("applies_parser_options_from_abs_ext_project");
    let mut external_cfg_fs = TemporaryFs::new("applies_parser_options_from_abs_ext_cfg");

    let css_path = project_fs.create_file("a.css", ".a {\n\t@apply flex;\n}\n");
    let top_level_cfg = external_cfg_fs.create_file(
        "biome.json",
        r#"{ "css": { "parser": { "tailwindDirectives": true } } }"#,
    );

    let mut console = BufferConsole::default();
    let result = run_cli_with_dyn_fs(
        Box::new(project_fs.create_os()),
        &mut console,
        Args::from(
            [
                "format",
                "--config-path",
                top_level_cfg.as_str(),
                css_path.as_str(),
            ]
            .as_slice(),
        ),
    );
    assert!(
        result.is_ok(),
        "top-level parser options from external absolute config failed: {result:?}"
    );

    let overrides_cfg = external_cfg_fs.create_file(
        "overrides.json",
        r#"{ "overrides": [{ "includes": ["**/*.css"], "css": { "parser": { "tailwindDirectives": true } } }] }"#,
    );
    let mut override_console = BufferConsole::default();
    let override_result = run_cli_with_dyn_fs(
        Box::new(project_fs.create_os()),
        &mut override_console,
        Args::from(
            [
                "format",
                "--config-path",
                overrides_cfg.as_str(),
                css_path.as_str(),
            ]
            .as_slice(),
        ),
    );
    assert!(
        override_result.is_ok(),
        "override parser options from external absolute config failed: {override_result:?}"
    );
}
