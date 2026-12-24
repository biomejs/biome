use super::*;
use crate::test_utils::{ScannedProjectDocument, open_in_scanned_project_with_configuration};
use biome_configuration::HtmlConfiguration;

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
