use super::*;
use crate::scanner::WorkspaceScannerBridge;
use crate::settings::ModuleGraphResolutionKind;
use crate::test_utils::{
    ScannedProjectDocument, open_in_scanned_project, open_in_scanned_project_with_configuration,
};
use biome_configuration::HtmlConfiguration;
use biome_fs::MemoryFileSystem;
use std::str::FromStr;
use std::sync::atomic::Ordering;
use std::time::Duration;

/// Asserts the definitions at the cursor of `marked_source` with
/// [assert_definitions_with_configuration], in a project with the default
/// configuration.
fn assert_definitions_in_project(files: &[(&str, &str)], file_name: &str, marked_source: &str) {
    assert_definitions_with_configuration(
        Configuration::default(),
        files,
        file_name,
        marked_source,
    );
}

/// Opens `marked_source` with [open_in_scanned_project_with_configuration]
/// and asserts that go-to-definition at its cursor selects the ranges marked
/// in the project, or nothing when no range is marked.
fn assert_definitions_with_configuration(
    configuration: Configuration,
    files: &[(&str, &str)],
    file_name: &str,
    marked_source: &str,
) {
    let ScannedProjectDocument {
        workspace,
        project_key,
        path,
        cursor,
        marked_ranges,
    } = open_in_scanned_project_with_configuration(configuration, files, file_name, marked_source);

    let result = workspace
        .go_to_definition(GoToDefinitionParams {
            project_key,
            path,
            cursor_range: TextRange::empty(cursor),
            enabled: true,
        })
        .unwrap();

    let definitions = result.map_or_default(|result| result.matches);
    assert_eq!(definitions, marked_ranges, "{marked_source:?}");
}

#[test]
fn stops_at_the_alias_of_a_renamed_import() {
    assert_definitions_in_project(
        &[("ui.ts", "export function paint() {}")],
        "index.ts",
        "import { paint as «draw» } from './ui';\ndr<|>aw();",
    );
}

#[test]
fn follows_either_name_of_a_renamed_import_to_the_export() {
    for marked_source in [
        "import { paint as dr<|>aw } from './ui';\ndraw();",
        "import { pa<|>int as draw } from './ui';\ndraw();",
    ] {
        assert_definitions_in_project(
            &[("ui.ts", "export function «paint»() {}")],
            "index.ts",
            marked_source,
        );
    }
}

#[test]
fn opens_the_file_of_a_module_path() {
    for marked_source in [
        "import { paint } from './u<|>i';\npaint();",
        "import '<|>./ui';",
        "export * from './ui<|>';",
        "const ui = await import('./<|>ui');",
        "const ui = require('./<|>ui');",
    ] {
        assert_definitions_in_project(
            &[("ui.ts", "«»export function paint() {}")],
            "index.ts",
            marked_source,
        );
    }
}

#[test]
fn opens_a_file_that_the_module_graph_does_not_index() {
    assert_definitions_in_project(
        &[("logo.png", "«»")],
        "index.ts",
        "import logo from './lo<|>go.png';",
    );
}

#[test]
fn has_no_destination_for_a_path_that_does_not_resolve() {
    assert_definitions_in_project(&[], "index.ts", "import { paint } from './u<|>i';");
}

#[test]
fn stops_at_the_alias_of_a_renamed_dynamic_import() {
    assert_definitions_in_project(
        &[("ui.ts", "export function paint() {}")],
        "index.ts",
        "const { paint: «draw» } = await import('./ui');\ndr<|>aw();",
    );
}

#[test]
fn follows_either_name_of_a_renamed_dynamic_import_to_the_export() {
    for marked_source in [
        "const { paint: dr<|>aw } = await import('./ui');\ndraw();",
        "const { pa<|>int: draw } = await import('./ui');\ndraw();",
    ] {
        assert_definitions_in_project(
            &[("ui.ts", "export function «paint»() {}")],
            "index.ts",
            marked_source,
        );
    }
}

/// Returns the configuration of a project that indexes Vue, Svelte and Astro
/// files as components, with `html.experimentalFullSupportEnabled`.
fn full_html_support() -> Configuration {
    Configuration {
        html: Some(HtmlConfiguration {
            experimental_full_support_enabled: Some(true.into()),
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[test]
fn opens_the_component_file_that_a_default_import_names() {
    for (file_name, component) in [
        ("Home.vue", "«»<template><main></main></template>"),
        (
            "Home.vue",
            "«»<script setup>\nconst title = 'Home';\n</script>\n<template><h1>{{ title }}</h1></template>",
        ),
        (
            "Home.vue",
            "«»<script lang=\"ts\">\nexport default class Home {}\n</script>",
        ),
        (
            "Home.svelte",
            "«»<script>\nlet title = 'Home';\n</script>\n<h1>{title}</h1>",
        ),
        (
            "Home.astro",
            "«»---\nconst title = 'Home';\n---\n<h1>{title}</h1>",
        ),
    ] {
        assert_definitions_with_configuration(
            full_html_support(),
            &[(file_name, component)],
            "index.ts",
            &format!("import Home from './{file_name}';\nHo<|>me;"),
        );
    }
}

#[test]
fn has_no_destination_for_a_named_import_of_a_component_file() {
    assert_definitions_with_configuration(
        full_html_support(),
        &[(
            "Home.vue",
            "<script lang=\"ts\">\nexport function helper() {}\n</script>",
        )],
        "index.ts",
        "import { helper } from './Home.vue';\nhel<|>per;",
    );
}

#[test]
fn has_no_destination_in_a_component_file_without_full_html_support() {
    for (component, marked_source) in [
        (
            "<template><main></main></template>",
            "import Home from './Home.vue';\nHo<|>me;",
        ),
        (
            "<script lang=\"ts\">\nexport default class Home {}\n</script>",
            "import Home from './Home.vue';\nHo<|>me;",
        ),
        (
            "<script lang=\"ts\">\nexport function helper() {}\n</script>",
            "import { helper } from './Home.vue';\nhel<|>per;",
        ),
    ] {
        assert_definitions_in_project(&[("Home.vue", component)], "index.ts", marked_source);
    }
}

#[test]
fn looks_up_an_import_inside_a_component_script_by_its_local_name() {
    assert_definitions_with_configuration(
        full_html_support(),
        &[(
            "ui.ts",
            "export function paint() {}\nexport function «draw»() {}",
        )],
        "App.vue",
        "<script>\nimport { paint as draw } from './ui';\ndr<|>aw();\n</script>",
    );
}

#[test]
fn has_no_destination_from_the_path_or_the_imported_name_inside_a_component_script() {
    for marked_source in [
        "<script>\nimport { pa<|>int as draw } from './ui';\ndraw();\n</script>",
        "<script>\nimport { paint as draw } from './u<|>i';\ndraw();\n</script>",
        "<script>\nconst { pa<|>int: draw } = await import('./ui');\ndraw();\n</script>",
    ] {
        assert_definitions_with_configuration(
            full_html_support(),
            &[("ui.ts", "export function paint() {}")],
            "App.vue",
            marked_source,
        );
    }
}

#[test]
fn opens_the_component_file_that_a_default_import_names_by_name() {
    for marked_source in [
        "import { default as Ho<|>me } from './Home.vue';\nHome;",
        "const { default: Ho<|>me } = await import('./Home.vue');\nHome;",
    ] {
        assert_definitions_with_configuration(
            full_html_support(),
            &[("Home.vue", "«»<template><main></main></template>")],
            "index.ts",
            marked_source,
        );
    }
}

#[test]
fn follows_an_import_into_the_type_declarations_of_a_dependency() {
    assert_definitions_in_project(
        &[
            (
                "node_modules/typed-pkg/package.json",
                r#"{ "name": "typed-pkg", "main": "index.js", "types": "index.d.ts" }"#,
            ),
            (
                "node_modules/typed-pkg/index.js",
                "export function helper() {}",
            ),
            (
                "node_modules/typed-pkg/index.d.ts",
                "export declare function «helper»(): void;",
            ),
            ("index.ts", "import { helper } from 'typed-pkg';\nhelper();"),
        ],
        "index.ts",
        "import { helper } from 'typed-pkg';\nhel<|>per();",
    );
}

#[test]
fn follows_an_import_into_the_javascript_of_a_dependency() {
    assert_definitions_in_project(
        &[
            (
                "node_modules/plain-pkg/package.json",
                r#"{ "name": "plain-pkg", "main": "index.js" }"#,
            ),
            (
                "node_modules/plain-pkg/index.js",
                "export function «helper»() {}",
            ),
        ],
        "index.ts",
        "import { helper } from 'plain-pkg';\nhel<|>per();",
    );
}

#[test]
fn follows_the_re_exports_of_a_dependency_to_its_declaration() {
    for (entry, imported) in [
        ("export { helper } from './lib/helper.js';", "helper"),
        (
            "export { helper as assist } from './lib/helper.js';",
            "assist",
        ),
        ("export * from './lib/helper.js';", "helper"),
    ] {
        assert_definitions_in_project(
            &[
                (
                    "node_modules/plain-pkg/package.json",
                    r#"{ "name": "plain-pkg", "main": "index.js" }"#,
                ),
                ("node_modules/plain-pkg/index.js", entry),
                (
                    "node_modules/plain-pkg/lib/helper.js",
                    "export function «helper»() {}",
                ),
            ],
            "index.ts",
            &format!("import {{ {imported} }} from 'plain-pkg';\n<|>{imported}();"),
        );
    }
}

#[test]
fn reads_the_type_declarations_of_a_dependency_that_is_not_indexed_yet() {
    assert_definitions_in_project(
        &[
            (
                "node_modules/typed-pkg/package.json",
                r#"{ "name": "typed-pkg", "main": "index.js", "types": "index.d.ts" }"#,
            ),
            (
                "node_modules/typed-pkg/index.js",
                "export function helper() {}",
            ),
            (
                "node_modules/typed-pkg/index.d.ts",
                "export declare function «helper»(): void;",
            ),
        ],
        "index.ts",
        "import { helper } from 'typed-pkg';\nhel<|>per();",
    );
}

#[test]
fn has_no_destination_for_a_symbol_that_a_dependency_does_not_export() {
    for (entry, marked_source) in [
        (
            "export function helper() {}",
            "import { missing } from 'plain-pkg';\nmis<|>sing();",
        ),
        (
            "export function helper() {}",
            "import helper from 'plain-pkg';\nhel<|>per();",
        ),
        (
            "exports.helper = function helper() {};",
            "import { helper } from 'plain-pkg';\nhel<|>per();",
        ),
    ] {
        assert_definitions_in_project(
            &[
                (
                    "node_modules/plain-pkg/package.json",
                    r#"{ "name": "plain-pkg", "main": "index.js" }"#,
                ),
                ("node_modules/plain-pkg/index.js", entry),
            ],
            "index.ts",
            marked_source,
        );
    }
}

#[test]
fn has_no_destination_in_a_cycle_of_re_exports() {
    assert_definitions_in_project(
        &[
            (
                "node_modules/plain-pkg/package.json",
                r#"{ "name": "plain-pkg", "main": "index.js" }"#,
            ),
            ("node_modules/plain-pkg/index.js", "export * from './a.js';"),
            ("node_modules/plain-pkg/a.js", "export * from './b.js';"),
            ("node_modules/plain-pkg/b.js", "export * from './a.js';"),
        ],
        "index.ts",
        "import { missing } from 'plain-pkg';\nmis<|>sing();",
    );
}

#[test]
#[cfg(feature = "module_graph")]
fn follows_a_deep_dependency_re_export_chain() {
    const REEXPORT_COUNT: usize = 4096;

    let mut dependency: String = (0..REEXPORT_COUNT)
        .map(|index| {
            format!(
                "export {{ helper{} as helper{index} }} from './index.js';\n",
                index + 1
            )
        })
        .collect();
    dependency.push_str(&format!("export function helper{REEXPORT_COUNT}() {{}}"));
    let ScannedProjectDocument {
        workspace,
        project_key,
        ..
    } = open_in_scanned_project(
        &[("node_modules/deep-pkg/index.js", &dependency)],
        "index.ts",
        "<|>",
    );
    let dependency_path = BiomePath::new("/project/node_modules/deep-pkg/index.js");
    workspace
        .as_workspace()
        .store_dependency_view(project_key, &dependency_path)
        .unwrap();

    let result =
        find_exported_declaration(&workspace.get_db(), dependency_path.as_path(), "helper0");
    let ExportedDeclaration::Found(path, _) = result else {
        panic!("expected a declaration, got {result:?}");
    };
    assert_eq!(path, dependency_path.as_path());
}

#[test]
fn has_no_destination_in_a_project_file_that_is_not_indexed() {
    assert_definitions_with_configuration(
        Configuration {
            files: Some(biome_configuration::FilesConfiguration {
                includes: Some(vec![
                    biome_glob::NormalizedGlob::from_str("**").unwrap(),
                    biome_glob::NormalizedGlob::from_str("!!**/vendor").unwrap(),
                ]),
                ..Default::default()
            }),
            ..Default::default()
        },
        &[("vendor/helper.js", "export function helper() {}")],
        "index.ts",
        "import { helper } from './vendor/helper.js';\nhel<|>per();",
    );
}

#[test]
fn keeps_a_dependency_that_navigation_reads_out_of_the_module_graph() {
    let ScannedProjectDocument {
        workspace,
        project_key,
        path,
        cursor,
        marked_ranges,
    } = open_in_scanned_project_with_configuration(
        Configuration::default(),
        &[
            (
                "node_modules/plain-pkg/package.json",
                r#"{ "name": "plain-pkg", "main": "index.js" }"#,
            ),
            (
                "node_modules/plain-pkg/index.js",
                "export function «helper»() {}",
            ),
        ],
        "index.ts",
        "import { helper } from 'plain-pkg';\nhel<|>per();",
    );

    let result = workspace
        .go_to_definition(GoToDefinitionParams {
            project_key,
            path,
            cursor_range: TextRange::empty(cursor),
            enabled: true,
        })
        .unwrap();

    assert_eq!(
        result.map_or_default(|result| result.matches),
        marked_ranges
    );
    // Analysis reads the module graph, so its results don't depend on
    // navigation.
    assert!(!workspace.is_indexed(Utf8Path::new("/project/node_modules/plain-pkg/index.js")));
}

#[test]
#[cfg(feature = "module_graph")]
fn discards_every_inspected_dependency_once_biome_holds_enough() {
    let files = installed_packages(INSPECTED_DEPENDENCY_LIMIT + 1);
    let file_refs: Vec<_> = files
        .iter()
        .map(|(name, content)| (name.as_str(), content.as_str()))
        .collect();
    let ScannedProjectDocument {
        workspace,
        project_key,
        ..
    } = open_in_scanned_project(&file_refs, "index.ts", "<|>");
    let inspect = |index: usize| {
        workspace
            .inspect_dependency(InspectDependencyParams {
                project_key,
                path: installed_package_entry(index),
            })
            .unwrap();
    };
    let content_of = |index: usize| {
        workspace.get_file_content(GetFileContentParams {
            project_key,
            path: installed_package_entry(index),
        })
    };

    for index in 0..INSPECTED_DEPENDENCY_LIMIT {
        inspect(index);
    }
    assert_eq!(content_of(0).unwrap(), "export const value0 = 0;");

    inspect(INSPECTED_DEPENDENCY_LIMIT);
    for index in 0..INSPECTED_DEPENDENCY_LIMIT {
        assert!(
            content_of(index).is_err(),
            "pkg-{index} should be discarded"
        );
    }
    assert!(content_of(INSPECTED_DEPENDENCY_LIMIT).is_ok());
}

#[test]
#[cfg(feature = "module_graph")]
fn follows_one_re_export_of_a_dependency_with_more_files_than_biome_keeps() {
    // Like `lodash-es`, the package re-exports each function from its own
    // file.
    let mut files = vec![
        (
            "node_modules/barrel-pkg/package.json".to_string(),
            r#"{ "name": "barrel-pkg", "main": "index.js" }"#.to_string(),
        ),
        (
            "node_modules/barrel-pkg/index.js".to_string(),
            (0..=INSPECTED_DEPENDENCY_LIMIT)
                .map(|index| format!("export {{ helper{index} }} from './helper{index}.js';\n"))
                .collect(),
        ),
    ];
    files.extend((0..=INSPECTED_DEPENDENCY_LIMIT).map(|index| {
        (
            format!("node_modules/barrel-pkg/helper{index}.js"),
            format!("export function helper{index}() {{}}"),
        )
    }));
    files[2].1 = "export function «helper0»() {}".to_string();
    let file_refs: Vec<_> = files
        .iter()
        .map(|(name, content)| (name.as_str(), content.as_str()))
        .collect();

    assert_definitions_in_project(
        &file_refs,
        "index.ts",
        "import { helper0 } from 'barrel-pkg';\nhel<|>per0();",
    );
}

#[test]
#[cfg(feature = "module_graph")]
fn follows_the_re_exports_of_all_of_a_dependency_through_more_files_than_biome_keeps() {
    let mut files = vec![
        (
            "node_modules/barrel-pkg/package.json".to_string(),
            r#"{ "name": "barrel-pkg", "main": "index.js" }"#.to_string(),
        ),
        (
            "node_modules/barrel-pkg/index.js".to_string(),
            (0..=INSPECTED_DEPENDENCY_LIMIT)
                .map(|index| format!("export * from './helper{index}.js';\n"))
                .collect(),
        ),
    ];
    files.extend((0..=INSPECTED_DEPENDENCY_LIMIT).map(|index| {
        (
            format!("node_modules/barrel-pkg/helper{index}.js"),
            format!("export function helper{index}() {{}}"),
        )
    }));
    files.last_mut().unwrap().1 =
        format!("export function «helper{INSPECTED_DEPENDENCY_LIMIT}»() {{}}");
    let file_refs: Vec<_> = files
        .iter()
        .map(|(name, content)| (name.as_str(), content.as_str()))
        .collect();

    assert_definitions_in_project(
        &file_refs,
        "index.ts",
        &format!(
            "import {{ helper{INSPECTED_DEPENDENCY_LIMIT} }} from 'barrel-pkg';\n<|>helper{INSPECTED_DEPENDENCY_LIMIT}();"
        ),
    );
}

/// Returns `count` installed packages, `pkg-0` to `pkg-{count - 1}`, whose
/// entry `pkg-{index}/index.js` exports `value{index}`.
#[cfg(feature = "module_graph")]
fn installed_packages(count: usize) -> Vec<(String, String)> {
    (0..count)
        .map(|index| {
            (
                format!("node_modules/pkg-{index}/index.js"),
                format!("export const value{index} = {index};"),
            )
        })
        .collect()
}

/// Returns the path of the entry of the package `pkg-{index}` that
/// [installed_packages] creates.
#[cfg(feature = "module_graph")]
fn installed_package_entry(index: usize) -> BiomePath {
    BiomePath::new(format!("/project/node_modules/pkg-{index}/index.js"))
}

#[test]
#[cfg(feature = "module_graph")]
fn keeps_a_dependency_that_the_project_indexed_since_its_inspection() {
    let files = installed_packages(INSPECTED_DEPENDENCY_LIMIT + 1);
    let file_refs: Vec<_> = files
        .iter()
        .map(|(name, content)| (name.as_str(), content.as_str()))
        .collect();
    let ScannedProjectDocument {
        workspace,
        project_key,
        ..
    } = open_in_scanned_project(&file_refs, "index.ts", "<|>");
    let inspect = |index: usize| {
        workspace
            .inspect_dependency(InspectDependencyParams {
                project_key,
                path: installed_package_entry(index),
            })
            .unwrap();
    };

    inspect(0);
    workspace
        .index_file(
            project_key,
            installed_package_entry(0),
            IndexTrigger::Update,
        )
        .unwrap();
    for index in 1..=INSPECTED_DEPENDENCY_LIMIT {
        inspect(index);
    }

    let content = workspace.get_file_content(GetFileContentParams {
        project_key,
        path: installed_package_entry(0),
    });
    assert_eq!(content.unwrap(), "export const value0 = 0;");
}

#[test]
#[cfg(feature = "module_graph")]
fn keeps_a_file_of_a_dependency_that_the_scan_stored() {
    let mut files = installed_packages(INSPECTED_DEPENDENCY_LIMIT + 1);
    files.push((
        "node_modules/pkg-0/package.json".to_string(),
        r#"{ "name": "pkg-0", "main": "index.js" }"#.to_string(),
    ));
    files.push((
        "consumer.ts".to_string(),
        "import { value0 } from 'pkg-0';".to_string(),
    ));
    let file_refs: Vec<_> = files
        .iter()
        .map(|(name, content)| (name.as_str(), content.as_str()))
        .collect();
    let ScannedProjectDocument {
        workspace,
        project_key,
        ..
    } = open_in_scanned_project(&file_refs, "index.ts", "<|>");
    let manifest = BiomePath::new("/project/node_modules/pkg-0/package.json");
    let is_stored = || {
        workspace
            .get_db()
            .get_parsed_source(manifest.as_path())
            .is_some()
    };
    assert!(is_stored(), "the scan should store the manifest");

    workspace
        .inspect_dependency(InspectDependencyParams {
            project_key,
            path: manifest.clone(),
        })
        .unwrap();
    for index in 0..=INSPECTED_DEPENDENCY_LIMIT {
        workspace
            .inspect_dependency(InspectDependencyParams {
                project_key,
                path: installed_package_entry(index),
            })
            .unwrap();
    }

    assert!(is_stored());
}

/// Creates a workspace with the database storage of the LSP over `files`,
/// given by path relative to `/project`, then opens and scans that project.
/// Returns the workspace with the receiver of its notifications.
#[cfg(feature = "module_graph")]
fn scan_with_lsp_storage(
    files: &[(&str, &str)],
) -> (
    LocalWorkspace,
    ProjectKey,
    watch::Receiver<ServiceNotification>,
) {
    let fs = MemoryFileSystem::default();
    for (name, content) in files {
        fs.insert(format!("/project/{name}").into(), *content);
    }
    let (watcher_tx, _) = crossbeam::channel::unbounded();
    let (service_tx, service_rx) = watch::channel(ServiceNotification::IndexUpdated);
    let mut workspace = LocalWorkspace::new(
        Arc::new(fs),
        watcher_tx,
        service_tx,
        Arc::new(NoopQueryProvider {}),
        None,
    );
    workspace.db_state = DbState::lsp(workspace.server.fs.clone());
    let OpenProjectResult { project_key } = workspace
        .open_project(OpenProjectParams {
            path: BiomePath::new("/project"),
            open_uninitialized: true,
        })
        .unwrap();
    workspace
        .update_settings(UpdateSettingsParams {
            project_key,
            workspace_directory: Some(BiomePath::new("/project")),
            configuration: Configuration::default(),
            extended_configurations: vec![],
            module_graph_resolution_kind: ModuleGraphResolutionKind::Modules,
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
    (workspace, project_key, service_rx)
}

/// The files of a project that imports `helper` from an installed package
/// without type declarations, which [PLAIN_PACKAGE_HELPER] declares.
#[cfg(feature = "module_graph")]
const PLAIN_PACKAGE_PROJECT: &[(&str, &str)] = &[
    (
        "node_modules/plain-pkg/package.json",
        r#"{ "name": "plain-pkg", "main": "index.js" }"#,
    ),
    (
        "node_modules/plain-pkg/index.js",
        "export function helper() {}",
    ),
    ("index.ts", "import { helper } from 'plain-pkg';\nhelper();"),
];

/// The declaration of `helper` in [PLAIN_PACKAGE_PROJECT].
#[cfg(feature = "module_graph")]
fn plain_package_helper() -> (BiomePath, TextRange) {
    (
        BiomePath::new("/project/node_modules/plain-pkg/index.js"),
        TextRange::new(TextSize::from(16), TextSize::from(22)),
    )
}

#[test]
#[cfg(feature = "module_graph")]
fn inspecting_a_dependency_leaves_the_index_unchanged() {
    let (workspace, project_key, mut notifications) = scan_with_lsp_storage(PLAIN_PACKAGE_PROJECT);
    notifications.mark_unchanged();

    workspace
        .inspect_dependency(InspectDependencyParams {
            project_key,
            path: plain_package_helper().0,
        })
        .unwrap();

    let content = workspace.get_file_content(GetFileContentParams {
        project_key,
        path: plain_package_helper().0,
    });
    assert_eq!(content.unwrap(), "export function helper() {}");
    assert!(!notifications.has_changed().unwrap());
}

#[test]
#[cfg(feature = "module_graph")]
fn answers_with_the_index_while_a_scan_runs() {
    const TIMEOUT: Duration = Duration::from_secs(5);
    let (workspace, project_key, _) = scan_with_lsp_storage(PLAIN_PACKAGE_PROJECT);
    let go_to_helper = || {
        workspace
            .go_to_definition(GoToDefinitionParams {
                project_key,
                path: BiomePath::new("/project/index.ts"),
                cursor_range: TextRange::empty(TextSize::from(36)),
                enabled: true,
            })
            .map(|result| result.map_or_default(|result| result.matches))
    };

    let test_state = &workspace.server.scanner_test_state;
    test_state
        .pause_file_settings_read
        .store(true, Ordering::Release);
    let (scan_paused, answered_during_scan, answer_during_scan, scan_result) =
        std::thread::scope(|scope| {
            let scan = scope.spawn(|| {
                workspace.scan_project(ScanProjectParams {
                    project_key,
                    watch: false,
                    force: true,
                    scan_kind: ScanKind::Project,
                    verbose: false,
                })
            });
            let scan_paused = super::tests::wait_until(TIMEOUT, || {
                test_state
                    .file_settings_read_attempts
                    .load(Ordering::Acquire)
                    >= 1
            });
            let go_to = scope.spawn(go_to_helper);
            let answered_during_scan = super::tests::wait_until(TIMEOUT, || go_to.is_finished());
            test_state
                .pause_file_settings_read
                .store(false, Ordering::Release);
            (
                scan_paused,
                answered_during_scan,
                go_to.join().unwrap(),
                scan.join().unwrap(),
            )
        });

    assert!(scan_paused, "the scan did not reach the settings read");
    assert!(answered_during_scan, "go-to-definition waited for the scan");
    assert_eq!(answer_during_scan.unwrap(), vec![]);
    scan_result.unwrap();
    assert_eq!(go_to_helper().unwrap(), vec![plain_package_helper()]);
}

#[test]
fn follows_an_import_into_the_main_file_of_a_dependency_without_type_declarations() {
    for (marked_destination, marked_source) in [
        (
            "export function «helper»() {}",
            "import { helper } from 'plain-pkg';\nhel<|>per();",
        ),
        (
            "«»export function helper() {}",
            "import { helper } from 'plain-<|>pkg';\nhelper();",
        ),
    ] {
        assert_definitions_in_project(
            &[
                (
                    "node_modules/plain-pkg/package.json",
                    r#"{ "name": "plain-pkg", "main": "./dist/index.js" }"#,
                ),
                ("node_modules/plain-pkg/dist/index.js", marked_destination),
            ],
            "index.ts",
            marked_source,
        );
    }
}

#[test]
#[cfg(feature = "module_graph")]
fn reads_no_file_of_a_dependency_that_declares_no_exports() {
    let ScannedProjectDocument {
        workspace,
        project_key,
        path,
        cursor,
        ..
    } = open_in_scanned_project(
        &[
            (
                "node_modules/plain-pkg/package.json",
                r#"{ "name": "plain-pkg", "main": "index.js" }"#,
            ),
            ("node_modules/plain-pkg/data.json", r#"{ "helper": true }"#),
        ],
        "index.ts",
        "import data from 'plain-pkg/data.json';\nda<|>ta;",
    );

    workspace
        .go_to_definition(GoToDefinitionParams {
            project_key,
            path,
            cursor_range: TextRange::empty(cursor),
            enabled: true,
        })
        .unwrap();

    let data = Utf8Path::new("/project/node_modules/plain-pkg/data.json");
    assert!(workspace.get_db().get_parsed_source(data).is_none());
}
