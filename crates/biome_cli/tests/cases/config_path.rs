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

/// Creates a package whose `biome.json` excludes `fixtures`, and a nested
/// configuration that disables the linter in `fixtures/nested`.
fn create_monorepo_with_fixtures(fs: &mut TemporaryFs) {
    fs.create_file("biome.json", r#"{ "root": true }"#);
    fs.create_file(
        "packages/app/biome.json",
        r#"{
  "root": false,
  "files": { "includes": ["**", "!fixtures"] }
}"#,
    );
    fs.create_file(
        "packages/app/fixtures/nested/biome.json",
        r#"{
  "root": false,
  "linter": { "enabled": false },
  "formatter": { "enabled": false }
}"#,
    );
    fs.create_file("packages/app/fixtures/bad.js", "debugger;\n");
    fs.create_file("packages/app/fixtures/nested/bad.js", "debugger;\n");
}

#[test]
fn config_path_takes_precedence_over_sibling_in_package() {
    let mut console = BufferConsole::default();
    let mut fs = TemporaryFs::new("config_path_takes_precedence_over_sibling_in_package");
    create_monorepo_with_fixtures(&mut fs);
    fs.create_file(
        "packages/app/biome.fixtures.json",
        r#"{
  "root": false,
  "files": { "includes": ["fixtures/**"] },
  "formatter": { "enabled": false }
}"#,
    );
    fs.append_to_working_directory("packages/app");

    let result = run_cli_with_dyn_fs(
        Box::new(fs.create_os()),
        &mut console,
        Args::from(["check", "--config-path=biome.fixtures.json", "fixtures"].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "config_path_takes_precedence_over_sibling_in_package",
        fs.create_mem(),
        console,
        result,
    ));
}

#[test]
fn root_config_path_takes_precedence_over_sibling_in_package() {
    let mut console = BufferConsole::default();
    let mut fs = TemporaryFs::new("root_config_path_takes_precedence_over_sibling_in_package");
    create_monorepo_with_fixtures(&mut fs);
    fs.create_file(
        "packages/app/biome.fixtures.json",
        r#"{
  "root": true,
  "files": { "includes": ["fixtures/**"] },
  "formatter": { "enabled": false }
}"#,
    );
    fs.append_to_working_directory("packages/app");

    let result = run_cli_with_dyn_fs(
        Box::new(fs.create_os()),
        &mut console,
        Args::from(["check", "--config-path=biome.fixtures.json", "fixtures"].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "root_config_path_takes_precedence_over_sibling_in_package",
        fs.create_mem(),
        console,
        result,
    ));
}

#[test]
fn config_path_in_subfolder_takes_precedence_over_package_config() {
    let mut console = BufferConsole::default();
    let mut fs = TemporaryFs::new("config_path_in_subfolder_takes_precedence_over_package_config");
    create_monorepo_with_fixtures(&mut fs);
    fs.create_file(
        "packages/app/configs/fixtures.json",
        r#"{
  "root": false,
  "files": { "includes": ["fixtures/**"] },
  "formatter": { "enabled": false }
}"#,
    );
    fs.append_to_working_directory("packages/app");

    let result = run_cli_with_dyn_fs(
        Box::new(fs.create_os()),
        &mut console,
        Args::from(["check", "--config-path=configs/fixtures.json", "fixtures"].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "config_path_in_subfolder_takes_precedence_over_package_config",
        fs.create_mem(),
        console,
        result,
    ));
}

/// The globs of a nested configuration resolve against its own folder, even
/// when the same file is also the one that `--config-path` supplies.
#[test]
fn config_path_to_nested_default_file_keeps_its_globs() {
    let mut console = BufferConsole::default();
    let mut fs = TemporaryFs::new("config_path_to_nested_default_file_keeps_its_globs");
    fs.create_file("biome.json", r#"{ "root": true }"#);
    fs.create_file(
        "packages/app/biome.json",
        r#"{
  "root": false,
  "files": { "includes": ["src/**"] },
  "formatter": { "enabled": false }
}"#,
    );
    fs.create_file("packages/app/src/bad.js", "debugger;\n");

    let result = run_cli_with_dyn_fs(
        Box::new(fs.create_os()),
        &mut console,
        Args::from(
            [
                "check",
                "--config-path=packages/app/biome.json",
                "packages/app",
            ]
            .as_slice(),
        ),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "config_path_to_nested_default_file_keeps_its_globs",
        fs.create_mem(),
        console,
        result,
    ));
}

#[test]
fn config_path_in_package_accepts_a_stylesheet_of_the_monorepo() {
    let mut console = BufferConsole::default();
    let mut fs = TemporaryFs::new("config_path_in_package_accepts_a_stylesheet_of_the_monorepo");
    fs.create_file("biome.json", r#"{ "root": true }"#);
    fs.create_file("shared.css", "@theme { --color-brand: red; }\n");
    fs.create_file(
        "packages/app/biome.custom.json",
        r#"{
  "root": false,
  "tailwind": { "stylesheet": "../../shared.css" }
}"#,
    );
    fs.create_file("packages/app/index.js", "debugger;\n");
    fs.append_to_working_directory("packages/app");

    let result = run_cli_with_dyn_fs(
        Box::new(fs.create_os()),
        &mut console,
        Args::from(["lint", "--config-path=biome.custom.json", "index.js"].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "config_path_in_package_accepts_a_stylesheet_of_the_monorepo",
        fs.create_mem(),
        console,
        result,
    ));
}
