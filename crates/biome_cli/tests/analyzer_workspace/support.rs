use biome_analyze::RuleCategories;
use biome_configuration::{Configuration, HtmlConfiguration, analyzer::AnalyzerSelector};
use biome_diagnostics::Error;
use biome_fs::{BiomePath, MemoryFileSystem};
use biome_languages::DocumentFileSource;
use biome_service::test_utils::setup_workspace_and_open_project;
use biome_service::workspace::{
    ProjectConfiguration, PullDiagnosticsParams, ScanKind, ScanProjectParams, Workspace,
};
use biome_test_utils::{
    assert_diagnostics_expectation_from_content, diagnostic_to_string, write_analyzer_snapshot,
};
use camino::{Utf8Path, Utf8PathBuf};

/// Runs lint analysis on a test file using the Workspace API.
///
/// This uses `WorkspaceServer` internally, which properly handles embedded
/// languages (e.g., JS inside Vue/Svelte/Astro/HTML files) through the full
/// HTML parser pipeline with correct offset mapping.
///
/// Returns a snapshot string in the standard analyzer snapshot format
/// (`# Input` / `# Diagnostics`).
pub(super) fn analyze_with_workspace(
    input_file: &Utf8Path,
    input_code: String,
    group: &str,
    rule: &str,
) -> String {
    let document_file_source = DocumentFileSource::from_well_known(input_file, true);

    if document_file_source == DocumentFileSource::Unknown {
        panic!(
            "Invalid document file source: {:?}. Make sure the document is supported by Biome.",
            input_file
        );
    };
    let file_name = input_file.file_name().unwrap();
    let project_root = Utf8PathBuf::from("/test-project");
    let virtual_file_path = project_root.join(file_name);

    // Set up in-memory filesystem
    let fs = MemoryFileSystem::default();
    fs.insert(virtual_file_path.clone(), input_code.as_bytes());
    let mut files_to_index = vec![virtual_file_path.clone()];

    // Insert sidecar files if they exist on disk.
    // Returns virtual paths of the inserted source files (CSS, JS, etc.)
    // so we can index them for the module graph.
    let sidecar_paths = insert_sidecar_files(&fs, input_file, &project_root);
    files_to_index.extend(sidecar_paths.clone());

    // Create workspace — use WorkspaceServer directly so we can call
    // index_files_for_test, which opens files with OpenFileReason::Index
    // and populates the module graph (needed by project-domain rules).
    let (workspace, project_key) = setup_workspace_and_open_project(fs, project_root.as_str());

    // Build configuration: enable full HTML support + merge .options.json if present
    let config = build_test_configuration(input_file);

    // Push the configuration into the workspace, and scan the project so
    // package.json/tsconfig.json are discovered
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(config))),
            inline_configuration: None,
        })
        .expect("failed to scan project");

    workspace.index_files_for_test(
        project_key,
        files_to_index.into_iter().map(|path| {
            let document_file_source = DocumentFileSource::from_well_known(path.as_path(), true);
            (BiomePath::new(path), document_file_source)
        }),
    );

    // Index all files through the internal indexing path so that:
    // - Embedded CSS/JS blocks are parsed and stored
    // - The module graph is populated with CSS classes and import edges
    // This is required for project-domain rules like noUndeclaredClasses.
    let mut all_virtual_files = sidecar_paths;
    all_virtual_files.push(virtual_file_path.clone());
    let files_with_sources = all_virtual_files.iter().map(|path| {
        let biome_path = BiomePath::new(path);
        let doc_source = DocumentFileSource::from_well_known(path.as_path(), true);
        (biome_path, doc_source)
    });
    workspace.index_files_for_test(project_key, files_with_sources);

    // Build rule selector
    let rule_selector = format!("{group}/{rule}")
        .parse::<AnalyzerSelector>()
        .unwrap_or_else(|err| panic!("failed to parse rule selector {group}/{rule}: {err}"));

    // Pull diagnostics with code actions embedded
    let result = workspace
        .pull_diagnostics(PullDiagnosticsParams {
            project_key,
            path: BiomePath::new(&virtual_file_path),
            categories: RuleCategories::default(),
            only: vec![rule_selector],
            skip: vec![],
            enabled_rules: vec![],
            include_code_fix: true,
            inline_config: None,
            max_diagnostics: None,
            diagnostic_level: biome_diagnostics::Severity::Hint,
            enforce_assist: false,
        })
        .expect("failed to pull diagnostics");

    // Convert serde::Diagnostics to rendered strings
    let diagnostics: Vec<String> = result
        .diagnostics
        .into_iter()
        .map(|diag| {
            let error = Error::from(diag);
            diagnostic_to_string(file_name, &input_code, error)
        })
        .collect();

    let extension = input_file.extension().unwrap_or_default();

    let mut snapshot = String::new();
    write_analyzer_snapshot(
        &mut snapshot,
        &input_code,
        diagnostics.as_slice(),
        &[],
        extension,
        0,
    );

    assert_diagnostics_expectation_from_content(input_file, &input_code, diagnostics);

    snapshot
}

/// Builds a `Configuration` for workspace-based tests.
///
/// Enables full HTML support and merges in `.options.json` if present.
fn build_test_configuration(input_file: &Utf8Path) -> Configuration {
    let mut config = Configuration {
        html: Some(HtmlConfiguration {
            experimental_full_support_enabled: Some(true.into()),
            ..Default::default()
        }),
        ..Default::default()
    };

    // Load and merge .options.json if present
    let options_path = input_file.with_extension("options.json");
    if let Ok(options_content) = std::fs::read_to_string(&options_path) {
        match serde_json::from_str::<Configuration>(&options_content) {
            Ok(options_config) => {
                config = options_config;
                config
                    .html
                    .get_or_insert_default()
                    .experimental_full_support_enabled
                    .get_or_insert(true.into());
            }
            Err(err) => {
                panic!("failed to parse {options_path}: {err}");
            }
        }
    }

    config
}

/// Inserts sidecar files (package.json, tsconfig.json, etc.) and peer source
/// files into the `MemoryFileSystem` for workspace-based tests.
///
/// Returns the list of virtual paths that were inserted (excluding config sidecars
/// like package.json/tsconfig.json, which don't need indexing).
fn insert_sidecar_files(
    fs: &MemoryFileSystem,
    input_file: &Utf8Path,
    project_root: &Utf8Path,
) -> Vec<Utf8PathBuf> {
    let mut inserted_files = Vec::new();
    // Insert package.json sidecar
    let package_json_sidecar = input_file.with_extension("package.json");
    if let Ok(content) = std::fs::read_to_string(&package_json_sidecar) {
        let target_path = project_root.join("package.json");
        fs.insert(target_path.clone(), content.as_bytes());
        inserted_files.push(target_path);
    }

    // Insert tsconfig.json sidecar
    let tsconfig_sidecar = input_file.with_extension("tsconfig.json");
    if let Ok(content) = std::fs::read_to_string(&tsconfig_sidecar) {
        let target_path = project_root.join("tsconfig.json");
        fs.insert(target_path.clone(), content.as_bytes());
        inserted_files.push(target_path);
    }

    // Insert turbo.json sidecar
    let turbo_json_sidecar = input_file.with_extension("turbo.json");
    let turbo_jsonc_sidecar = input_file.with_extension("turbo.jsonc");
    if let Ok(content) = std::fs::read_to_string(&turbo_json_sidecar) {
        let target_path = project_root.join("turbo.json");
        fs.insert(target_path.clone(), content.as_bytes());
        inserted_files.push(target_path);
    } else if let Ok(content) = std::fs::read_to_string(&turbo_jsonc_sidecar) {
        let target_path = project_root.join("turbo.jsonc");
        fs.insert(target_path.clone(), content.as_bytes());
        inserted_files.push(target_path);
    }

    // Insert additional source files from the same directory for module graph rules
    let Some(parent_dir) = input_file.parent() else {
        return inserted_files;
    };
    let Ok(entries) = std::fs::read_dir(parent_dir) else {
        return inserted_files;
    };
    for entry in entries.flatten() {
        let Ok(path) = Utf8PathBuf::try_from(entry.path()) else {
            continue;
        };
        // Skip the main test file (already inserted), sidecars, and snapshots
        if path == input_file {
            continue;
        }
        let ext = path.extension().unwrap_or_default();
        if matches!(
            ext,
            "js" | "mjs"
                | "cjs"
                | "jsx"
                | "css"
                | "ts"
                | "mts"
                | "cts"
                | "tsx"
                | "vue"
                | "svelte"
                | "astro"
                | "html"
        ) && let Ok(content) = std::fs::read_to_string(&path)
        {
            let target_name = path.file_name().unwrap();
            let target_path = project_root.join(target_name);
            fs.insert(target_path.clone(), content.as_bytes());
            inserted_files.push(target_path);
        }
    }

    inserted_files
}
