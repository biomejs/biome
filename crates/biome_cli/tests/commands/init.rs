use crate::TestArgs as Args;
use crate::run_cli;
use crate::snap_test::{SnapshotPayload, assert_cli_snapshot};
use biome_console::BufferConsole;
use biome_fs::{FileSystem, MemoryFileSystem};
use camino::Utf8Path;

#[test]
fn creates_config_file() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let (fs, result) = run_cli(fs, &mut console, Args::from(["init"].as_slice()));
    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "creates_config_file",
        fs,
        console,
        result,
    ));
}

#[test]
fn enables_vcs_and_ignore_dist() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    fs.insert(".gitignore".into(), "".as_bytes());
    fs.insert("dist".into(), "".as_bytes());

    let (fs, result) = run_cli(fs, &mut console, Args::from(["init"].as_slice()));
    assert!(result.is_ok(), "run_cli returned {result:?}");

    let content = fs.read_file_from_path(Utf8Path::new("biome.json")).unwrap();
    assert!(content.contains("\t\"files\": {\n\t\t\"includes\": [\"**\", \"!!**/dist\"]\n\t}"));
    assert!(content.ends_with("}\n"));

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "enables_vcs_and_ignore_dist",
        fs,
        console,
        result,
    ));
}

#[test]
fn enables_vcs_inside_git_repository() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    fs.insert(".git/HEAD".into(), "ref: refs/heads/main\n".as_bytes());

    let (fs, result) = run_cli(fs, &mut console, Args::from(["init"].as_slice()));
    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "enables_vcs_inside_git_repository",
        fs,
        console,
        result,
    ));
}

#[test]
fn enables_vcs_with_git_flag() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let (fs, result) = run_cli(fs, &mut console, Args::from(["init", "--git"].as_slice()));
    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "enables_vcs_with_git_flag",
        fs,
        console,
        result,
    ));
}

#[test]
fn creates_config_jsonc_file() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let (fs, result) = run_cli(fs, &mut console, Args::from(["init", "--jsonc"].as_slice()));
    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "creates_config_jsonc_file",
        fs,
        console,
        result,
    ));
}

#[test]
fn creates_config_file_when_biome_installed_via_package_manager() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("./node_modules/@biomejs/biome/configuration_schema.json");
    fs.insert(file_path.into(), *b"{}");

    let (fs, result) = run_cli(fs, &mut console, Args::from(["init"].as_slice()));

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "creates_config_file_when_biome_installed_via_package_manager",
        fs,
        console,
        result,
    ));
}

#[test]
fn does_not_create_config_file_if_json_exists() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("biome.json");
    fs.insert(file_path.into(), *b"{}");

    let (fs, result) = run_cli(fs, &mut console, Args::from(["init"].as_slice()));

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "does_not_create_config_file_if_json_exists",
        fs,
        console,
        result,
    ));
}

#[test]
fn does_not_create_config_file_if_jsonc_exists() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("biome.jsonc");
    fs.insert(file_path.into(), *b"{}");

    let (fs, result) = run_cli(fs, &mut console, Args::from(["init"].as_slice()));

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "does_not_create_config_file_if_jsonc_exists",
        fs,
        console,
        result,
    ));
}
