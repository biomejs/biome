//! End-to-end tests of the workspace server.
//!
//! These tests run complete workspace operations, such as project scans, on a
//! simulated file system that records how the workspace uses it. They also
//! control the threads that the operations run on, so that the order in which
//! parallel work runs is deterministic.

use std::sync::Arc;

use biome_deserialize::json::deserialize_from_json_str;
use biome_fs::{BiomePath, MemoryFileSystem};
use biome_json_parser::JsonParserOptions;
use camino::Utf8Path;

use crate::projects::ProjectKey;
use crate::scanner::WorkspaceScannerBridge;
use crate::scanner::test_utils::CountingFs;
use crate::settings::ModuleGraphResolutionKind;
use crate::test_utils::setup_workspace_and_open_project;
use crate::workspace::{
    IgnoreKind, PathIsIgnoredParams, ScanKind, ScanProjectParams, UpdateSettingsParams,
};
use crate::{LocalWorkspace, Workspace};

#[test]
fn scan_opens_dependencies_that_import_each_other_once() {
    const DECLARATIONS: [&str; 3] = [
        "/project/node_modules/dependency/index.d.ts",
        "/project/node_modules/dependency/route.d.ts",
        "/project/node_modules/dependency/router.d.ts",
    ];

    let fs = MemoryFileSystem::default();
    fs.insert("/project/package.json".into(), r#"{ "name": "project" }"#);
    fs.insert(
        "/project/src/index.ts".into(),
        "import type { Router } from 'dependency';",
    );
    fs.insert(
        "/project/node_modules/dependency/package.json".into(),
        r#"{ "name": "dependency", "types": "index.d.ts" }"#,
    );
    fs.insert(
        DECLARATIONS[0].into(),
        "export type { Route } from './route';\nexport type { Router } from './router';",
    );
    fs.insert(
        DECLARATIONS[1].into(),
        "import type { Router } from './router';\nexport type Route = { router: Router };",
    );
    fs.insert(
        DECLARATIONS[2].into(),
        "import type { Route } from './route';\nexport type Router = { routes: Route[] };",
    );

    let fs = Arc::new(CountingFs::new(fs));
    let (workspace, project_key) = setup_workspace_and_open_project(fs.clone(), "/project");
    scan_project_on_one_thread(&workspace, project_key);

    for declaration in DECLARATIONS {
        assert!(workspace.is_indexed(Utf8Path::new(declaration)));
        assert_eq!(fs.open_count(declaration), 1, "opens of {declaration}");
    }
}

#[test]
fn scan_reads_nested_ignore_files_once_and_skips_root_dependency_and_force_ignored_files() {
    let fs = MemoryFileSystem::default();
    for (path, content) in [
        ("/project/.git/info/exclude", "info-excluded.js\n"),
        ("/project/.gitignore", "target/\n"),
        ("/project/info-excluded.js", "export {};"),
        ("/project/packages/app/.gitignore", "generated/\n"),
        ("/project/packages/app/.ignore", "*.ts\n"),
        ("/project/packages/app/src/index.ts", "export {};"),
        ("/project/packages/app/generated/deep/.gitignore", "*.js\n"),
        ("/project/packages/app/generated/deep/a.js", "export {};"),
        ("/project/target/deep/.gitignore", "*.js\n"),
        ("/project/target/deep/b.js", "export {};"),
        ("/project/node_modules/pkg/.ignore", "*.js\n"),
    ] {
        fs.insert(path.into(), content);
    }
    let fs = Arc::new(CountingFs::new(fs));
    let (workspace, project_key) = setup_workspace_and_open_project(fs.clone(), "/project");
    let configuration = deserialize_from_json_str(
        r#"{
            "vcs": { "enabled": true, "clientKind": "git", "useIgnoreFile": true },
            "files": { "includes": ["**", "!packages/app/.gitignore", "!!packages/app/.ignore"] }
        }"#,
        JsonParserOptions::default(),
        "",
    )
    .into_deserialized()
    .unwrap();
    workspace
        .update_settings(UpdateSettingsParams {
            project_key,
            workspace_directory: Some(BiomePath::new("/project")),
            configuration,
            extended_configurations: Default::default(),
            module_graph_resolution_kind: ModuleGraphResolutionKind::ModulesAndTypes,
        })
        .unwrap();

    scan_project_on_one_thread(&workspace, project_key);
    assert_eq!(fs.open_count("/project/.gitignore"), 2);
    assert_eq!(fs.open_count("/project/packages/app/.gitignore"), 1);
    for path in [
        "/project/packages/app/.ignore",
        "/project/node_modules/pkg/.ignore",
        "/project/target/deep/.gitignore",
        "/project/packages/app/generated/deep/.gitignore",
    ] {
        assert_eq!(fs.open_count(path), 0, "opens of {path}");
    }
    assert!(workspace.is_indexed(Utf8Path::new("/project/packages/app/src/index.ts")));
    for path in [
        "/project/info-excluded.js",
        "/project/target/deep/b.js",
        "/project/packages/app/generated/deep/a.js",
    ] {
        assert!(!workspace.is_indexed(Utf8Path::new(path)), "{path}");
        assert!(
            workspace
                .is_path_ignored(PathIsIgnoredParams {
                    project_key,
                    path: BiomePath::new(path),
                    is_dir: false,
                    features: Default::default(),
                    ignore_kind: IgnoreKind::Ancestors,
                })
                .unwrap(),
            "{path}"
        );
    }
}

/// Scans the project with [`ScanKind::Project`] on a rayon pool with a single
/// thread.
///
/// The thread schedules all the dependencies of a file before it indexes any
/// of them. A dependency that the scanner schedules twice is therefore always
/// opened twice, instead of only when two threads race.
fn scan_project_on_one_thread(workspace: &LocalWorkspace, project_key: ProjectKey) {
    rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap()
        .install(|| {
            workspace.scan_project(ScanProjectParams {
                project_key,
                watch: false,
                force: false,
                scan_kind: ScanKind::Project,
                verbose: false,
            })
        })
        .unwrap();
}
