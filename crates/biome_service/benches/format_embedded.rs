use biome_configuration::{Configuration, JsConfiguration};
use biome_formatter::rowan::Printed;
use biome_fs::{BiomePath, MemoryFileSystem};
use biome_service::{
    Workspace,
    workspace::{
        FileContent, FormatFileParams, OpenFileParams, OpenProjectParams, ProjectConfiguration,
        ProjectKey, ScanKind, ScanProjectParams, server,
    },
};
use divan::{Bencher, black_box};
use std::{fmt, sync::Arc};

#[cfg(target_os = "windows")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[cfg(all(
    any(target_os = "macos", target_os = "linux"),
    not(all(target_env = "musl", target_arch = "aarch64")),
))]
#[global_allocator]
static GLOBAL: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;

#[cfg(all(target_env = "musl", target_os = "linux", target_arch = "aarch64"))]
#[global_allocator]
static GLOBAL: std::alloc::System = std::alloc::System;

const PROJECT_ROOT: &str = "/project";
const TARGET_PATH: &str = "/project/index.js";
/// How many times a CSS-in-JS fixture is repeated in the benchmarked file.
const FIXTURE_REPETITIONS: usize = 32;
#[cfg(feature = "html_embeds")]
const SVELTE_COMPONENT_PATH: &str = "/project/Inventory.svelte";
#[cfg(feature = "html_embeds")]
const SVELTE_COMPONENT: &str = include_str!("fixtures/svelte/component.svelte");

struct EmbeddedBenchmarkCase {
    name: &'static str,
    source: &'static str,
}

impl fmt::Display for EmbeddedBenchmarkCase {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name)
    }
}

/// The styled templates of both cases have similar rules, but the ones of
/// `interpolations` replace values, selectors, and rules with interpolations,
/// including a nested template.
const CSS_IN_JS_CASES: &[EmbeddedBenchmarkCase] = &[
    EmbeddedBenchmarkCase {
        name: "plain",
        source: include_str!("fixtures/css_in_js/plain.js"),
    },
    EmbeddedBenchmarkCase {
        name: "interpolations",
        source: include_str!("fixtures/css_in_js/interpolations.js"),
    },
];

fn main() {
    // Without the setting or with broken detection, the templates are kept as
    // is and the benchmarks would silently measure only the JavaScript work.
    for case in CSS_IN_JS_CASES {
        let (workspace, project_key) =
            setup_workspace(TARGET_PATH, &case.source.repeat(FIXTURE_REPETITIONS));
        open_file(workspace.as_ref(), project_key, TARGET_PATH);
        let formatted = format_file(workspace.as_ref(), project_key, TARGET_PATH);
        assert!(
            formatted.as_code().contains("display: inline-flex;"),
            "the templates of {case} should be formatted as CSS"
        );
    }

    // Without full Svelte support, only the first `<script>` is formatted and
    // the template, which holds most of the embedded snippets, is skipped.
    #[cfg(feature = "html_embeds")]
    {
        let (workspace, project_key) = setup_workspace(SVELTE_COMPONENT_PATH, SVELTE_COMPONENT);
        open_file(workspace.as_ref(), project_key, SVELTE_COMPONENT_PATH);
        let formatted = format_file(workspace.as_ref(), project_key, SVELTE_COMPONENT_PATH);
        assert!(
            formatted.as_code().contains("{query.trim()}"),
            "the template expressions of the Svelte component should be formatted"
        );
    }

    divan::main();
}

/// Measures parsing a JavaScript file and the CSS-in-JS templates inside it.
#[divan::bench(args = CSS_IN_JS_CASES)]
fn e2e_open_css_in_js(bencher: Bencher, case: &EmbeddedBenchmarkCase) {
    bencher
        .with_inputs(|| setup_workspace(TARGET_PATH, &case.source.repeat(FIXTURE_REPETITIONS)))
        .bench_local_values(|(workspace, project_key)| {
            open_file(workspace.as_ref(), project_key, TARGET_PATH);
            black_box(workspace)
        });
}

/// Measures formatting a JavaScript file and the CSS-in-JS templates inside it.
#[divan::bench(args = CSS_IN_JS_CASES)]
fn e2e_format_css_in_js(bencher: Bencher, case: &EmbeddedBenchmarkCase) {
    bencher
        .with_inputs(|| {
            let (workspace, project_key) =
                setup_workspace(TARGET_PATH, &case.source.repeat(FIXTURE_REPETITIONS));
            open_file(workspace.as_ref(), project_key, TARGET_PATH);
            (workspace, project_key)
        })
        .bench_local_refs(|(workspace, project_key)| {
            black_box(format_file(workspace.as_ref(), *project_key, TARGET_PATH))
        });
}

/// Measures parsing a Svelte component and the scripts, expressions, and
/// styles embedded in it.
#[cfg(feature = "html_embeds")]
#[divan::bench]
fn e2e_open_svelte_component(bencher: Bencher) {
    bencher
        .with_inputs(|| setup_workspace(SVELTE_COMPONENT_PATH, SVELTE_COMPONENT))
        .bench_local_values(|(workspace, project_key)| {
            open_file(workspace.as_ref(), project_key, SVELTE_COMPONENT_PATH);
            black_box(workspace)
        });
}

/// Measures formatting a Svelte component and the languages embedded in it.
#[cfg(feature = "html_embeds")]
#[divan::bench]
fn e2e_format_svelte_component(bencher: Bencher) {
    bencher
        .with_inputs(|| {
            let (workspace, project_key) = setup_workspace(SVELTE_COMPONENT_PATH, SVELTE_COMPONENT);
            open_file(workspace.as_ref(), project_key, SVELTE_COMPONENT_PATH);
            (workspace, project_key)
        })
        .bench_local_refs(|(workspace, project_key)| {
            black_box(format_file(
                workspace.as_ref(),
                *project_key,
                SVELTE_COMPONENT_PATH,
            ))
        });
}

/// Turns on full Svelte support, without which `.svelte` files are handled as
/// their first `<script>` and the template is never analyzed.
#[cfg(feature = "html_embeds")]
fn svelte_html_configuration() -> biome_configuration::HtmlConfiguration {
    use biome_configuration::html::{HtmlFormatterConfiguration, HtmlLinterConfiguration};

    biome_configuration::HtmlConfiguration {
        experimental_full_support_enabled: Some(true.into()),
        formatter: Some(HtmlFormatterConfiguration {
            enabled: Some(true.into()),
            ..Default::default()
        }),
        linter: Some(HtmlLinterConfiguration {
            enabled: Some(true.into()),
        }),
        ..Default::default()
    }
}

fn setup_workspace(path: &str, source: &str) -> (Box<dyn Workspace>, ProjectKey) {
    let fs = MemoryFileSystem::default();
    fs.insert(path.into(), source);

    let workspace = server(Arc::new(fs), None);
    let project_key = workspace
        .open_project(OpenProjectParams {
            path: BiomePath::new(PROJECT_ROOT),
            open_uninitialized: true,
        })
        .expect("project should be opened")
        .project_key;

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                javascript: Some(JsConfiguration {
                    experimental_embedded_snippets_enabled: Some(true.into()),
                    ..Default::default()
                }),
                #[cfg(feature = "html_embeds")]
                html: Some(svelte_html_configuration()),
                ..Default::default()
            }))),
            inline_configuration: None,
        })
        .expect("settings should be updated");

    (workspace, project_key)
}

fn open_file(workspace: &dyn Workspace, project_key: ProjectKey, path: &str) {
    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(path),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .expect("target file should be opened");
}

fn format_file(workspace: &dyn Workspace, project_key: ProjectKey, path: &str) -> Printed {
    workspace
        .format_file(FormatFileParams {
            project_key,
            path: BiomePath::new(path),
            inline_config: None,
        })
        .expect("file should be formatted")
}
