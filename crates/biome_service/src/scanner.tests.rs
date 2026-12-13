use biome_configuration::Configuration;
use biome_configuration::vcs::{VcsClientKind, VcsConfiguration};
use biome_deserialize::json::deserialize_from_json_str;
use biome_fs::{BiomePath, FileSystem, MemoryFileSystem, OsFileSystem};
use biome_json_parser::JsonParserOptions;
use camino::{Utf8Path, Utf8PathBuf};
use parking_lot::Mutex;
#[cfg(unix)]
use rustc_hash::FxHashSet;
use std::sync::Arc;

use crate::WatcherInstruction;
use crate::Workspace;
use crate::WorkspaceServer;
use crate::projects::ProjectKey;
#[cfg(unix)]
use crate::scanner::Scanner;
use crate::scanner::{ScannerWatcherBridge, WorkspaceScannerBridge, WorkspaceWatcherBridge};
use crate::settings::ModuleGraphResolutionKind;
use crate::test_utils::setup_workspace_and_open_project;
use crate::test_utils::setup_workspace_and_open_project_and_get_watcher_instruction_receiver;
use crate::workspace::{
    CloseProjectParams, ConfigurationHook, GetFileContentParams, OpenProjectParams, ScanKind, ScanProjectParams,
    UpdateSettingsParams,
};

#[test]
fn scan_project_result_does_not_expose_source_file_candidates() {
    const SOURCE: &str = "const value = 1;";

    let fs = MemoryFileSystem::default();
    let file_path = Utf8PathBuf::from("/project/file.js");
    fs.insert(file_path.clone(), SOURCE);

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/project");

    let result = workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: false,
        })
        .unwrap();

    let content = workspace
        .get_file_content(GetFileContentParams {
            project_key,
            path: BiomePath::new(file_path),
        })
        .unwrap();

    assert_eq!(content, SOURCE);
    assert!(result.configuration_files.is_empty());
}

#[test]
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn scanner_doesnt_show_errors_for_inaccessible_files() {
    use std::os::unix::fs::PermissionsExt;

    let mut fs = biome_fs::TemporaryFs::new("scanner_doesnt_show_errors_for_inaccessible_files");
    fs.create_file("a.js", "import 'foo';");

    let permissions = PermissionsExt::from_mode(0o000);
    std::fs::set_permissions(format!("{}/a.js", fs.cli_path()), permissions)
        .expect("Cannot set permissions");

    let (workspace, project_key) = setup_workspace_and_open_project(fs.create_os(), fs.cli_path());

    let result = workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: false,
        })
        .unwrap();

    assert!(result.diagnostics.is_empty());

    let result = workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: true,
        })
        .unwrap();

    assert_eq!(result.diagnostics.len(), 1);
}

#[test]
#[cfg(unix)]
fn scanner_watches_external_symlink_directories() {
    use std::os::unix::fs::symlink;

    let mut fs = biome_fs::TemporaryFs::new("scanner_watches_external_symlink_directories");
    fs.create_file("project/file.js", "statement();");
    fs.create_file("external/linked.js", "statement();");
    let project_path = fs.working_directory.join("project");
    let external_path = fs.working_directory.join("external");
    symlink(&external_path, project_path.join("linked")).unwrap();

    let (workspace, project_key, watcher_rx) =
        setup_workspace_and_open_project_and_get_watcher_instruction_receiver(
            fs.create_os(),
            project_path.as_str(),
        );
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: true,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: false,
        })
        .unwrap();

    let instructions = watcher_rx.try_iter().collect::<Vec<_>>();
    assert!(
        instructions.iter().any(|instruction| {
            matches!(
                instruction,
                WatcherInstruction::WatchFolders(paths) if paths.contains(&external_path)
            )
        }),
        "watcher instructions: {instructions:?}"
    );
    drop(workspace);
    std::fs::remove_dir_all(fs.working_directory).unwrap();
}

#[test]
#[cfg(unix)]
fn scanner_skips_dependency_folders_behind_symlinks() {
    use std::os::unix::fs::symlink;

    // This is the layout that pnpm creates. Every package has a real folder
    // inside `node_modules/.pnpm`, and symbolic links make it available to the
    // project and to the packages that depend on it.
    let mut fs = biome_fs::TemporaryFs::new("scanner_skips_dependency_folders_behind_symlinks");
    fs.create_file("project/index.ts", r#"import { a } from "a";"#);
    fs.create_file(
        "project/node_modules/.pnpm/a@1.0.0/node_modules/a/package.json",
        r#"{ "name": "a", "version": "1.0.0", "types": "index.d.ts", "dependencies": { "b": "1.0.0" } }"#,
    );
    fs.create_file(
        "project/node_modules/.pnpm/a@1.0.0/node_modules/a/index.d.ts",
        "export declare const a: string;",
    );
    fs.create_file(
        "project/node_modules/.pnpm/b@1.0.0/node_modules/b/package.json",
        r#"{ "name": "b", "version": "1.0.0" }"#,
    );
    let project_path = fs.working_directory.join("project");
    let store_path = project_path.join("node_modules/.pnpm");
    let package_a = store_path.join("a@1.0.0/node_modules/a");
    let package_b = store_path.join("b@1.0.0/node_modules/b");
    symlink(&package_a, project_path.join("node_modules/a")).unwrap();
    symlink(&package_b, store_path.join("a@1.0.0/node_modules/b")).unwrap();

    let (workspace, project_key, _watcher_rx) =
        setup_workspace_and_open_project_and_get_watcher_instruction_receiver(
            fs.create_os(),
            project_path.as_str(),
        );
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: true,
            force: false,
            scan_kind: ScanKind::TypeAware,
            verbose: false,
        })
        .unwrap();

    for package_path in [&package_a, &package_b] {
        let manifest_path = package_path.join("package.json");
        assert!(
            workspace.is_indexed(&manifest_path),
            "{manifest_path} should be indexed through its real folder"
        );
        // A scan that follows the links registers every link as another path
        // to the package, and reports its changes once for each of them.
        assert_eq!(
            workspace
                .scanner
                .logical_paths_for_watcher_event(&manifest_path),
            vec![manifest_path]
        );
    }
    assert!(
        workspace.is_indexed(&package_a.join("index.d.ts")),
        "the import of `a` should resolve through the link to its real folder"
    );
    drop(workspace);
    std::fs::remove_dir_all(fs.working_directory).unwrap();
}

#[test]
fn scanner_does_not_watch_dependency_folders_without_watching() {
    let mut fs =
        biome_fs::TemporaryFs::new("scanner_does_not_watch_dependency_folders_without_watching");
    fs.create_file("project/index.ts", r#"import { a } from "a";"#);
    fs.create_file(
        "project/node_modules/a/package.json",
        r#"{ "name": "a", "version": "1.0.0", "types": "index.d.ts" }"#,
    );
    fs.create_file(
        "project/node_modules/a/index.d.ts",
        "export declare const a: string;",
    );
    let project_path = fs.working_directory.join("project");

    let (workspace, project_key, watcher_rx) =
        setup_workspace_and_open_project_and_get_watcher_instruction_receiver(
            fs.create_os(),
            project_path.as_str(),
        );
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::TypeAware,
            verbose: false,
        })
        .unwrap();

    assert!(
        workspace.is_indexed(&project_path.join("node_modules/a/index.d.ts")),
        "the scan should index the dependency"
    );
    let instructions = watcher_rx.try_iter().collect::<Vec<_>>();
    assert!(
        instructions.is_empty(),
        "a scan that doesn't watch shouldn't send watcher instructions: {instructions:?}"
    );
    drop(workspace);
    std::fs::remove_dir_all(fs.working_directory).unwrap();
}

#[test]
#[cfg(unix)]
fn watcher_projects_events_to_every_symlink_alias() {
    use std::os::unix::fs::symlink;

    let mut fs = biome_fs::TemporaryFs::new("watcher_projects_events_to_every_symlink_alias");
    fs.create_file("project/file.js", "statement();");
    fs.create_file("external/linked.js", "statement();");
    let project_path = fs.working_directory.join("project");
    let external_path = fs.working_directory.join("external");
    let first_alias = project_path.join("first");
    let second_alias = project_path.join("second");
    symlink(&external_path, &first_alias).unwrap();
    symlink(&external_path, &second_alias).unwrap();

    let (watcher_tx, watcher_rx) = crossbeam::channel::unbounded();
    let scanner = Scanner::new(watcher_tx);
    scanner.watch_folders(
        &fs.create_os(),
        FxHashSet::from_iter([first_alias.clone(), second_alias.clone()]),
    );

    let Ok(WatcherInstruction::WatchFolders(physical_paths)) = watcher_rx.try_recv() else {
        panic!("expected watcher folders");
    };
    assert_eq!(
        physical_paths,
        FxHashSet::from_iter([external_path.clone()])
    );
    for physical_path in &physical_paths {
        assert!(scanner.insert_watched_folder(physical_path.clone()));
    }

    let physical_file = external_path.join("linked.js");
    std::fs::remove_file(&physical_file).unwrap();
    let mut projected = scanner.logical_paths_for_watcher_event(&physical_file);
    let mut expected = vec![
        first_alias.join("linked.js"),
        second_alias.join("linked.js"),
    ];
    expected.sort();
    assert_eq!(projected, expected);

    let mut unwatched = Vec::new();
    scanner.remove_watch_aliases(&first_alias, |path| unwatched.push(path.to_path_buf()));
    assert!(unwatched.is_empty());
    assert!(!scanner.is_watched(&first_alias));
    assert!(scanner.is_watched(&second_alias));
    projected = scanner.logical_paths_for_watcher_event(&physical_file);
    assert_eq!(projected, vec![second_alias.join("linked.js")]);

    scanner.remove_watch_aliases(&second_alias, |path| unwatched.push(path.to_path_buf()));
    assert_eq!(unwatched, vec![external_path]);
    drop(scanner);
    std::fs::remove_dir_all(fs.working_directory).unwrap();
}

#[test]
#[cfg(unix)]
fn watcher_projects_events_through_nested_physical_roots() {
    use std::os::unix::fs::symlink;

    let mut fs = biome_fs::TemporaryFs::new("watcher_nested_physical_roots");
    fs.create_file("project/root.js", "statement();");
    fs.create_file("project/very/root.js", "statement();");
    fs.create_file("external/sub/linked.js", "statement();");
    let project_path = fs.working_directory.join("project");
    let external_path = fs.working_directory.join("external");
    let nested_alias = project_path.join("b");
    let parent_alias = project_path.join("very/deep");
    symlink(external_path.join("sub"), &nested_alias).unwrap();
    symlink(&external_path, &parent_alias).unwrap();

    let (watcher_tx, watcher_rx) = crossbeam::channel::unbounded();
    let scanner = Scanner::new(watcher_tx);
    scanner.watch_folders(
        &fs.create_os(),
        FxHashSet::from_iter([nested_alias.clone(), parent_alias.clone()]),
    );

    let Ok(WatcherInstruction::WatchFolders(physical_paths)) = watcher_rx.try_recv() else {
        panic!("expected watcher folders");
    };
    assert_eq!(
        physical_paths,
        FxHashSet::from_iter([external_path.clone(), external_path.join("sub")])
    );
    for physical_path in physical_paths {
        assert!(scanner.insert_watched_folder(physical_path));
    }

    assert_eq!(
        scanner.logical_paths_for_watcher_event(&external_path.join("sub/linked.js")),
        vec![
            nested_alias.join("linked.js"),
            parent_alias.join("sub/linked.js"),
        ]
    );

    drop(scanner);
    std::fs::remove_dir_all(fs.working_directory).unwrap();
}

#[test]
#[cfg(unix)]
fn watcher_moves_retargeted_symlink_aliases_to_the_new_target() {
    use std::os::unix::fs::symlink;

    let mut fs = biome_fs::TemporaryFs::new("watcher_moves_retargeted_symlink_aliases");
    fs.create_file("project/root.js", "statement();");
    fs.create_file("old/sub/file.js", "statement();");
    fs.create_file("new/sub/file.js", "statement();");
    let link = fs.working_directory.join("project/link");
    let old_target = fs.working_directory.join("old");
    let new_target = fs.working_directory.join("new");
    symlink(&old_target, &link).unwrap();

    let (watcher_tx, watcher_rx) = crossbeam::channel::unbounded();
    let scanner = Scanner::new(watcher_tx);
    let os = fs.create_os();
    scanner.watch_folders(&os, FxHashSet::from_iter([link.clone(), link.join("sub")]));
    let Ok(WatcherInstruction::WatchFolders(physical_paths)) = watcher_rx.try_recv() else {
        panic!("expected watcher folders");
    };
    for physical_path in physical_paths {
        assert!(scanner.insert_watched_folder(physical_path));
    }

    std::fs::remove_file(&link).unwrap();
    symlink(&new_target, &link).unwrap();
    scanner.watch_folders(&os, FxHashSet::from_iter([link.clone(), link.join("sub")]));

    let instructions = watcher_rx.try_iter().collect::<Vec<_>>();
    assert!(
        instructions.iter().any(|instruction| matches!(
            instruction,
            WatcherInstruction::UnwatchUnusedFolders(paths)
                if *paths == FxHashSet::from_iter([old_target.clone(), old_target.join("sub")])
        )),
        "watcher instructions: {instructions:?}"
    );
    let old_file = old_target.join("sub/file.js");
    assert_eq!(
        scanner.logical_paths_for_watcher_event(&old_file),
        vec![old_file]
    );
    assert_eq!(
        scanner.logical_paths_for_watcher_event(&new_target.join("sub/file.js")),
        vec![link.join("sub/file.js")]
    );
    assert!(scanner.remove_unused_watched_folder(&old_target));
    assert!(!scanner.remove_unused_watched_folder(&new_target));

    drop(scanner);
    std::fs::remove_dir_all(fs.working_directory).unwrap();
}

fn git_settings_with_root(root: Option<&str>) -> Configuration {
    Configuration {
        vcs: Some(VcsConfiguration {
            use_ignore_file: Some(true.into()),
            enabled: Some(true.into()),
            client_kind: Some(VcsClientKind::Git),
            root: root.map(String::from),
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[test]
fn watched_scan_indexes_a_project_whose_vcs_watch_was_acknowledged_early() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        Utf8PathBuf::from("/project/.git/HEAD"),
        "ref: refs/heads/main\n",
    );
    fs.insert(Utf8PathBuf::from("/project/.gitignore"), "ignored.js\n");
    fs.insert(Utf8PathBuf::from("/project/package.json"), "{}");

    let (workspace, project_key, _watcher_rx) =
        setup_workspace_and_open_project_and_get_watcher_instruction_receiver(fs, "/project");
    workspace
        .update_settings(UpdateSettingsParams {
            project_key,
            workspace_directory: Some(BiomePath::new("/project")),
            configuration: git_settings_with_root(None),
            extended_configurations: Default::default(),
            module_graph_resolution_kind: ModuleGraphResolutionKind::ModulesAndTypes,
        })
        .unwrap();
    // The watcher can acknowledge the folder of the root ignore file, which is the project
    // folder, before the scan reaches its setup phase.
    workspace
        .scanner
        .insert_watched_folder(Utf8PathBuf::from("/project"));

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: true,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: false,
        })
        .unwrap();

    assert!(workspace.is_indexed(Utf8Path::new("/project/package.json")));
}

#[test]
#[cfg(unix)]
fn scan_reports_an_unreadable_nested_ignore_file_and_keeps_indexing() {
    use std::os::unix::fs::PermissionsExt;

    let mut fs = biome_fs::TemporaryFs::new("scan_reports_an_unreadable_nested_ignore_file");
    fs.create_file(".git/HEAD", "ref: refs/heads/main\n");
    fs.create_file(".gitignore", "");
    fs.create_file("pkg/.gitignore", "ignored.js\n");
    fs.create_file("package.json", "{}");
    let nested_ignore_file = fs.working_directory.join("pkg/.gitignore");
    std::fs::set_permissions(&nested_ignore_file, PermissionsExt::from_mode(0o000)).unwrap();

    let (workspace, project_key) = setup_workspace_and_open_project(fs.create_os(), fs.cli_path());
    workspace
        .update_settings(UpdateSettingsParams {
            project_key,
            workspace_directory: Some(BiomePath::new(&fs.working_directory)),
            configuration: git_settings_with_root(None),
            extended_configurations: Default::default(),
            module_graph_resolution_kind: ModuleGraphResolutionKind::ModulesAndTypes,
        })
        .unwrap();
    let result = workspace.scan_project(ScanProjectParams {
        project_key,
        watch: false,
        force: false,
        scan_kind: ScanKind::Project,
        verbose: false,
    });
    std::fs::set_permissions(&nested_ignore_file, PermissionsExt::from_mode(0o644)).unwrap();

    let result = result.expect("an unreadable ignore file doesn't abort the scan");
    assert!(!result.diagnostics.is_empty());
    assert!(workspace.is_indexed(&fs.working_directory.join("package.json")));
    drop(workspace);
    std::fs::remove_dir_all(fs.working_directory).unwrap();
}

#[test]
fn closing_a_project_releases_its_vcs_watches_outside_the_project() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        Utf8PathBuf::from("/repo/.git/HEAD"),
        "ref: refs/heads/main\n",
    );
    fs.insert(Utf8PathBuf::from("/repo/.gitignore"), "ignored.js\n");
    fs.insert(Utf8PathBuf::from("/repo/web/file.js"), "statement();");
    fs.insert(Utf8PathBuf::from("/repo/api/file.js"), "statement();");

    let (workspace, web_key, watcher_rx) =
        setup_workspace_and_open_project_and_get_watcher_instruction_receiver(fs, "/repo/web");
    let api_key = workspace
        .open_project(OpenProjectParams {
            path: BiomePath::new("/repo/api"),
            open_uninitialized: true,
        })
        .unwrap()
        .project_key;
    for (project_key, path) in [(web_key, "/repo/web"), (api_key, "/repo/api")] {
        workspace
            .update_settings(UpdateSettingsParams {
                project_key,
                workspace_directory: Some(BiomePath::new(path)),
                configuration: git_settings_with_root(Some("..")),
                extended_configurations: Default::default(),
                module_graph_resolution_kind: ModuleGraphResolutionKind::ModulesAndTypes,
            })
            .unwrap();
        workspace
            .scan_project(ScanProjectParams {
                project_key,
                watch: true,
                force: false,
                scan_kind: ScanKind::Project,
                verbose: false,
            })
            .unwrap();
    }
    let acknowledge = || {
        for instruction in watcher_rx.try_iter() {
            match instruction {
                WatcherInstruction::WatchFolders(paths) => {
                    for path in paths {
                        workspace.scanner.insert_watched_folder(path);
                    }
                }
                WatcherInstruction::UnwatchFolder(path) => {
                    workspace.scanner.remove_watch_aliases(&path, |_| {});
                }
                WatcherInstruction::UnwatchUnusedFolders(paths) => {
                    for path in paths {
                        workspace.scanner.remove_unused_watched_folder(&path);
                    }
                }
                WatcherInstruction::ReindexFile(_) | WatcherInstruction::Stop => {}
            }
        }
    };
    acknowledge();
    assert!(workspace.scanner.is_watched(Utf8Path::new("/repo")));

    workspace
        .close_project(CloseProjectParams {
            project_key: web_key,
        })
        .unwrap();
    acknowledge();
    assert!(workspace.scanner.is_watched(Utf8Path::new("/repo")));

    workspace
        .close_project(CloseProjectParams {
            project_key: api_key,
        })
        .unwrap();
    acknowledge();
    assert!(!workspace.scanner.is_watched(Utf8Path::new("/repo")));
    assert!(
        !workspace
            .scanner
            .is_watched(Utf8Path::new("/repo/.git/info"))
    );
}

fn scan(
    workspace: &impl Workspace,
    project_key: ProjectKey,
    scan_kind: ScanKind,
    force: bool,
    watch: bool,
) {
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch,
            force,
            scan_kind,
            verbose: false,
        })
        .unwrap();
}

#[test]
fn forced_narrower_scan_keeps_the_wider_scan_kind() {
    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from("/project/file.js"), "statement();");
    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/project");

    scan(&workspace, project_key, ScanKind::Project, false, false);
    scan(&workspace, project_key, ScanKind::KnownFiles, true, false);

    assert_eq!(
        workspace.scanner.get_scan_kind_for_project(project_key),
        Some(ScanKind::Project)
    );
}

#[test]
fn forced_narrower_watched_scan_keeps_the_wider_watched_scan_kind() {
    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from("/project/file.js"), "statement();");
    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/project");

    scan(&workspace, project_key, ScanKind::Project, false, true);
    scan(
        &workspace,
        project_key,
        ScanKind::ReferencedFiles,
        true,
        true,
    );

    assert_eq!(
        workspace.scanner.get_scan_kind_for_project(project_key),
        Some(ScanKind::Project)
    );
}

#[test]
fn narrower_watched_scan_replaces_a_wider_scan_that_is_not_watched() {
    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from("/project/file.js"), "statement();");
    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/project");

    scan(&workspace, project_key, ScanKind::Project, false, false);
    scan(
        &workspace,
        project_key,
        ScanKind::ReferencedFiles,
        true,
        true,
    );

    assert_eq!(
        workspace.scanner.get_scan_kind_for_project(project_key),
        Some(ScanKind::ReferencedFiles)
    );
}

#[test]
fn folder_created_after_a_narrower_scan_is_indexed_with_the_wider_kind() {
    let mut fs = biome_fs::TemporaryFs::new("folder_created_after_a_narrower_scan");
    fs.create_file("file.js", "statement();");
    let (workspace, project_key) = setup_workspace_and_open_project(fs.create_os(), fs.cli_path());

    scan(&workspace, project_key, ScanKind::Project, false, false);
    scan(&workspace, project_key, ScanKind::KnownFiles, true, false);
    fs.create_file("created/file.js", "statement();");
    ScannerWatcherBridge::new((&workspace.scanner, &workspace))
        .index_folder(&fs.working_directory.join("created"))
        .unwrap();

    assert!(workspace.is_indexed(&fs.working_directory.join("created/file.js")));
    drop(workspace);
    std::fs::remove_dir_all(fs.working_directory).unwrap();
}

#[test]
fn narrower_scan_of_a_project_never_scanned_wider_stores_the_narrower_kind() {
    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from("/project/file.js"), "statement();");
    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/project");

    scan(&workspace, project_key, ScanKind::KnownFiles, false, false);

    assert_eq!(
        workspace.scanner.get_scan_kind_for_project(project_key),
        Some(ScanKind::KnownFiles)
    );
}

#[test]
fn reopened_project_starts_from_the_kind_of_its_new_scan() {
    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from("/project/file.js"), "statement();");
    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/project");
    scan(&workspace, project_key, ScanKind::Project, false, false);

    workspace
        .close_project(CloseProjectParams { project_key })
        .unwrap();
    let project_key = workspace
        .open_project(OpenProjectParams {
            path: BiomePath::new("/project"),
            open_uninitialized: true,
        })
        .unwrap()
        .project_key;
    scan(&workspace, project_key, ScanKind::KnownFiles, false, false);

    assert_eq!(
        workspace.scanner.get_scan_kind_for_project(project_key),
        Some(ScanKind::KnownFiles)
    );
}

// If this test hangs, it probably recurses on one of the symlinks, such as
// `fixtures/shared/node_modules/common`.
#[test]
fn scanner_only_loads_used_type_definitions_from_node_modules() {
    let fixtures_path = get_fixtures_path("basic");
    let fs = OsFileSystem::new(fixtures_path.clone());

    let (workspace, project_key) = setup_workspace_and_open_project(fs, fixtures_path.as_str());

    workspace
        .update_settings(UpdateSettingsParams {
            project_key,
            configuration: Default::default(),
            workspace_directory: Some(fixtures_path.clone().into()),
            extended_configurations: Default::default(),
            module_graph_resolution_kind: ModuleGraphResolutionKind::ModulesAndTypes,
        })
        .unwrap();

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: false,
        })
        .unwrap();

    assert!(
        workspace.is_indexed(&fixtures_path.join("node_modules/shared/package.json")),
        "package.json should be indexed"
    );

    let d_mts_file_content_result = workspace.get_file_content(GetFileContentParams {
        project_key,
        path: BiomePath::new(format!(
            "{fixtures_path}/node_modules/shared/dist/index.d.mts"
        )),
    });

    assert!(
        d_mts_file_content_result.is_err(),
        "index.d.mts should not be stored (it should *only* be indexed)"
    );

    assert!(
        workspace.is_indexed(&fixtures_path.join("node_modules/shared/dist/index.d.mts")),
        "index.d.mts should be indexed"
    );

    assert!(
        !workspace.is_indexed(&fixtures_path.join("node_modules/shared/dist/index.d.ts")),
        "index.d.ts should not be indexed, because the resolver never pointed here"
    );

    assert!(
        !workspace.is_indexed(&fixtures_path.join("node_modules/shared/dist/index.js")),
        ".js file in dependencies should be ignored"
    );

    assert!(
        !workspace.is_indexed(&fixtures_path.join("node_modules/shared/dist/index.mjs")),
        ".mjs file in dependencies should be ignored"
    );

    assert!(
        !workspace.is_indexed(&fixtures_path.join("node_modules/unused/index.d.ts")),
        "index.d.ts should not be indexed because the dependency is unused"
    );
}

#[test]
fn scanner_ignored_files_are_not_loaded() {
    let fixtures_path = get_fixtures_path("with_ignored_required_files");
    let fs = OsFileSystem::new(fixtures_path.clone());
    let configuration = fs
        .read_file_from_path(fixtures_path.join("biome.jsonc").as_path())
        .unwrap();

    let (workspace, project_key) = setup_workspace_and_open_project(fs, fixtures_path.as_str());

    let configuration = deserialize_from_json_str::<Configuration>(
        configuration.as_str(),
        JsonParserOptions::default().with_allow_comments(),
        "",
    )
    .into_deserialized()
    .unwrap();

    workspace
        .update_settings(UpdateSettingsParams {
            project_key,
            configuration,
            workspace_directory: Some(fixtures_path.clone().into()),
            extended_configurations: Default::default(),
            module_graph_resolution_kind: ModuleGraphResolutionKind::ModulesAndTypes,
        })
        .unwrap();

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: false,
        })
        .unwrap();

    assert!(
        !workspace.is_indexed(&fixtures_path.join("ignoredA/file.js")),
        "ignored file should not be indexed"
    );

    assert!(
        !workspace.is_indexed(&fixtures_path.join("ignoredB/file.js")),
        "ignored file should not be indexed"
    );

    assert!(
        !workspace.is_indexed(&fixtures_path.join("ignoredB/not_ignored.js")),
        "included file should be indexed"
    );
}

#[test]
fn scanner_required_files_are_only_ignored_in_ignored_directories() {
    let fixtures_path = get_fixtures_path("with_ignored_required_files");
    let fs = OsFileSystem::new(fixtures_path.clone());
    let configuration = fs
        .read_file_from_path(fixtures_path.join("biome.jsonc").as_path())
        .unwrap();

    let (workspace, project_key) = setup_workspace_and_open_project(fs, fixtures_path.as_str());

    let configuration = deserialize_from_json_str::<Configuration>(
        configuration.as_str(),
        JsonParserOptions::default().with_allow_comments(),
        "",
    )
    .into_deserialized()
    .unwrap();

    workspace
        .update_settings(UpdateSettingsParams {
            project_key,
            configuration,
            workspace_directory: Some(fixtures_path.clone().into()),
            extended_configurations: Default::default(),
            module_graph_resolution_kind: ModuleGraphResolutionKind::ModulesAndTypes,
        })
        .unwrap();

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: false,
        })
        .unwrap();

    assert!(
        workspace.is_indexed(&fixtures_path.join("package.json")),
        "package.json should be indexed regardless of includes setting"
    );

    assert!(
        !workspace.is_indexed(&fixtures_path.join("dist/package.json")),
        "package.json inside ignored dir should really be ignored"
    );
}

/// Returns the path to the `fixtures/` directory, regardless of working dir.
fn get_fixtures_path(joined: &str) -> Utf8PathBuf {
    let mut path: Utf8PathBuf = std::env::current_dir().unwrap().try_into().unwrap();
    while !path.join("Cargo.lock").exists() {
        path = path
            .parent()
            .expect("couldn't find Cargo.lock")
            .to_path_buf();
    }
    path.join("crates/biome_service/tests/fixtures")
        .join(joined)
}

/// Records the project keys that the configuration hooks of `workspace` receive,
/// until the returned hook drops.
fn record_configuration_changes(
    workspace: &WorkspaceServer,
) -> (ConfigurationHook, Arc<Mutex<Vec<ProjectKey>>>) {
    let changes = Arc::new(Mutex::new(Vec::new()));
    let recorded = changes.clone();
    let hook = workspace.on_configuration_change(move |project_key| {
        recorded.lock().push(project_key);
    });
    (hook, changes)
}

#[test]
fn configuration_hooks_see_changed_and_removed_configuration_files() {
    let mut fs = biome_fs::TemporaryFs::new("configuration_hooks_see_changed_files");
    fs.create_file("biome.json", "{}");
    fs.create_file("file.js", "statement();");
    fs.create_file("lib/biome.json", r#"{ "root": false }"#);
    let (workspace, project_key) = setup_workspace_and_open_project(fs.create_os(), fs.cli_path());
    scan(&workspace, project_key, ScanKind::Project, false, true);
    let (_hook, changes) = record_configuration_changes(&workspace);
    let bridge = ScannerWatcherBridge::new((&workspace.scanner, &workspace));
    let root = fs.working_directory.clone();

    bridge
        .index_file(project_key, BiomePath::new(root.join("file.js")))
        .unwrap();
    assert_eq!(*changes.lock(), []);

    bridge
        .index_file(project_key, BiomePath::new(root.join("biome.json")))
        .unwrap();
    bridge
        .unload_file(&root.join("lib/biome.json"), project_key)
        .unwrap();
    assert_eq!(*changes.lock(), [project_key, project_key]);

    drop(workspace);
    std::fs::remove_dir_all(fs.working_directory).unwrap();
}

#[test]
fn configuration_hooks_see_folders_that_add_or_remove_configurations() {
    let mut fs = biome_fs::TemporaryFs::new("configuration_hooks_see_folders");
    fs.create_file("biome.json", "{}");
    fs.create_file("file.js", "statement();");
    let (workspace, project_key) = setup_workspace_and_open_project(fs.create_os(), fs.cli_path());
    scan(&workspace, project_key, ScanKind::Project, false, true);
    let (_hook, changes) = record_configuration_changes(&workspace);
    let bridge = ScannerWatcherBridge::new((&workspace.scanner, &workspace));
    let package = fs.working_directory.join("package");

    fs.create_file("package/file.js", "statement();");
    bridge.index_folder(&package).unwrap();
    assert_eq!(*changes.lock(), []);

    fs.create_file("package/biome.json", r#"{ "root": false }"#);
    bridge.index_folder(&package).unwrap();
    assert_eq!(*changes.lock(), [project_key]);

    // Scanning the folder again finds no configuration that the project
    // didn't load already.
    bridge.index_folder(&package).unwrap();
    assert_eq!(*changes.lock(), [project_key]);

    std::fs::remove_dir_all(&package).unwrap();
    bridge.unload_path(&package, project_key).unwrap();
    assert_eq!(*changes.lock(), [project_key, project_key]);

    drop(workspace);
    std::fs::remove_dir_all(fs.working_directory).unwrap();
}

#[test]
fn dropping_a_configuration_hook_unregisters_it() {
    let mut fs = biome_fs::TemporaryFs::new("dropping_a_configuration_hook");
    fs.create_file("biome.json", "{}");
    let (workspace, project_key) = setup_workspace_and_open_project(fs.create_os(), fs.cli_path());
    scan(&workspace, project_key, ScanKind::Project, false, true);
    let (hook, changes) = record_configuration_changes(&workspace);

    drop(hook);
    ScannerWatcherBridge::new((&workspace.scanner, &workspace))
        .index_file(
            project_key,
            BiomePath::new(fs.working_directory.join("biome.json")),
        )
        .unwrap();

    assert_eq!(*changes.lock(), []);
    drop(workspace);
    std::fs::remove_dir_all(fs.working_directory).unwrap();
}
