#![deny(clippy::use_self)]

mod bench_case;

pub use bench_case::BenchCase;
#[cfg(feature = "html_embeds")]
use biome_analyze::RuleCategories;
use biome_analyze::options::{JsxRuntime, PreferredQuote};
use biome_analyze::{AnalyzerAction, AnalyzerConfiguration, AnalyzerOptions};
#[cfg(feature = "html_embeds")]
use biome_configuration::HtmlConfiguration;
#[cfg(feature = "html_embeds")]
use biome_configuration::analyzer::AnalyzerSelector;
use biome_configuration::{Configuration, ConfigurationPathHint};
use biome_console::fmt::{Formatter, Termcolor};
use biome_console::markup;
#[cfg(feature = "lang_css")]
use biome_css_parser::CssParserOptions;
#[cfg(feature = "lang_css")]
use biome_css_syntax::AnyCssRoot;
#[cfg(feature = "module_graph")]
use biome_db::Source;
use biome_diagnostics::termcolor::Buffer;
use biome_diagnostics::{DiagnosticExt, Error, PrintDiagnostic};
#[cfg(feature = "html_embeds")]
use biome_fs::MemoryFileSystem;
use biome_fs::{BiomePath, FileSystem, OsFileSystem};
#[cfg(all(feature = "module_graph", feature = "lang_html"))]
use biome_html_parser::{HtmlParse, HtmlParserOptions};
#[cfg(feature = "lang_js")]
use biome_js_parser::{AnyJsRoot, JsParserOptions};
#[cfg(feature = "type_inference")]
use biome_js_type_info::TypeData;
use biome_languages::DocumentFileSource;
#[cfg(feature = "module_graph")]
use biome_languages::JsonFileSource;
#[cfg(feature = "module_graph")]
use biome_module_graph::ModuleInfoKind;
#[cfg(all(feature = "module_graph", feature = "lang_css"))]
use biome_module_graph::resolve_css_module;
#[cfg(all(feature = "module_graph", feature = "lang_js"))]
use biome_module_graph::resolve_js_module;
use biome_package::{Catalogs, Manifest, PackageJson, TsConfigJson, TurboJson};
use biome_parser::diagnostic::ParseDiagnostic;
use biome_project_layout::ProjectLayout;
use biome_rowan::{Direction, Language, SyntaxKind, SyntaxNode, SyntaxSlot, TextRange, TextSize};
#[cfg(feature = "html_embeds")]
use biome_service::Workspace;
use biome_service::WorkspaceError;
use biome_service::configuration::{LoadedConfiguration, load_configuration};
#[cfg(feature = "module_graph")]
use biome_service::db::WorkspaceDb;
#[cfg(feature = "html_embeds")]
use biome_service::settings::ModuleGraphResolutionKind;
use biome_service::settings::{ServiceLanguage, Settings};
#[cfg(feature = "html_embeds")]
use biome_service::test_utils::setup_workspace_and_open_project;
#[cfg(feature = "html_embeds")]
use biome_service::workspace::{
    PullDiagnosticsParams, ScanKind, ScanProjectParams, UpdateSettingsParams,
};
use biome_string_case::StrLikeExtension;
use camino::{Utf8Path, Utf8PathBuf};
use json_comments::StripComments;
use similar::{DiffableStr, TextDiff};
use std::ffi::c_int;
use std::fmt::Write;
use std::sync::{Arc, Once};

pub fn scripts_from_json(extension: &str, input_code: &str) -> Option<Vec<String>> {
    if extension == "json" || extension == "jsonc" {
        let input_code = StripComments::new(input_code.as_bytes());
        let scripts: Vec<String> = serde_json::from_reader(input_code).ok()?;
        Some(scripts)
    } else {
        None
    }
}

pub fn create_analyzer_options<L: ServiceLanguage>(
    input_file: &Utf8Path,
    working_directory: &Utf8Path,
    diagnostics: &mut Vec<String>,
) -> AnalyzerOptions {
    let options = AnalyzerOptions::default()
        .with_file_path(input_file.to_path_buf())
        .with_working_directory(working_directory);
    // We allow a test file to configure its rule using a special
    // file with the same name as the test but with extension ".options.json"
    // that configures that specific rule.
    let analyzer_configuration = AnalyzerConfiguration::default()
        .with_preferred_quote(PreferredQuote::Double)
        .with_jsx_runtime(JsxRuntime::Transparent);
    let Ok((source, loaded_configuration)) = load_configuration_for_test_file(input_file) else {
        return options.with_configuration(analyzer_configuration);
    };
    if loaded_configuration.has_errors() {
        let Some(configuration_path) = loaded_configuration.file_path().map(Utf8Path::to_path_buf)
        else {
            return options.with_configuration(analyzer_configuration);
        };
        diagnostics.extend(
            loaded_configuration
                .diagnostics
                .into_iter()
                .map(|diagnostic| {
                    diagnostic_to_string(
                        configuration_path.file_stem().unwrap(),
                        source.as_str(),
                        diagnostic,
                    )
                })
                .collect::<Vec<_>>(),
        );

        options.with_configuration(analyzer_configuration)
    } else {
        let mut settings = Settings::default();
        settings
            .merge_with_configuration_source(loaded_configuration.source)
            .unwrap();

        settings
            .analyzer_options::<L>(
                &settings.matching_override_indices(input_file),
                &DocumentFileSource::from_path(
                    input_file,
                    settings.experimental_full_html_support_enabled(),
                ),
            )
            .with_file_path(input_file)
    }
}

pub fn load_configuration_source(
    input_file: &Utf8Path,
) -> Option<(Configuration, Vec<(Utf8PathBuf, Configuration)>)> {
    let fs = OsFileSystem::new(input_file.parent().unwrap().to_path_buf());
    let source = fs.read_file_from_path(input_file).ok()?;

    let path_hint = ConfigurationPathHint::FromUser(input_file.to_path_buf());
    let (_, loaded_configuration) = load_configuration(&fs, path_hint)
        .map(|configuration| (source, configuration))
        .ok()?;

    Some((
        loaded_configuration.resolved_configuration(),
        loaded_configuration.extended_configurations(),
    ))
}

/// It loads `<input_file>.options.json`
pub fn load_configuration_for_test_file(
    input_file: &Utf8Path,
) -> Result<(String, LoadedConfiguration), WorkspaceError> {
    let fs = OsFileSystem::new(input_file.parent().unwrap().to_path_buf());
    let options_file = input_file.with_extension("options.json");
    let source = fs.read_file_from_path(&options_file);
    match source {
        Ok(source) => {
            let path_hint = ConfigurationPathHint::FromUser(options_file);
            load_configuration(&fs, path_hint).map(|configuration| (source, configuration))
        }
        Err(err) => Err(err.into()),
    }
}

pub fn create_parser_options<L: ServiceLanguage>(
    input_file: &Utf8Path,
    diagnostics: &mut Vec<String>,
) -> Option<L::ParserOptions> {
    let Ok((source, loaded_configuration)) = load_configuration_for_test_file(input_file) else {
        return None;
    };

    if loaded_configuration.has_errors() {
        let configuration_path = loaded_configuration.file_path()?.to_path_buf();
        diagnostics.extend(
            loaded_configuration
                .diagnostics
                .into_iter()
                .map(|diagnostic| {
                    diagnostic_to_string(
                        configuration_path.file_stem().unwrap(),
                        &source,
                        diagnostic,
                    )
                })
                .collect::<Vec<_>>(),
        );

        Default::default()
    } else {
        let mut settings = Settings::default();
        settings
            .merge_with_configuration_source(loaded_configuration.source)
            .unwrap();

        let document_file_source = DocumentFileSource::from_path(
            input_file,
            settings.experimental_full_html_support_enabled(),
        );
        let language_settings = &L::lookup_settings(&settings.languages).parser;
        Some(L::resolve_parse_options(
            &settings.override_settings,
            language_settings,
            &input_file.into(),
            &document_file_source,
        ))
    }
}

pub fn create_formatting_options<L>(
    input_file: &Utf8Path,
    diagnostics: &mut Vec<String>,
) -> L::FormatOptions
where
    L: ServiceLanguage,
{
    let Ok((source, loaded_configuration)) = load_configuration_for_test_file(input_file) else {
        return Default::default();
    };
    if loaded_configuration.has_errors() {
        let Some(configuration_path) = loaded_configuration.file_path().map(Utf8Path::to_path_buf)
        else {
            return Default::default();
        };
        diagnostics.extend(
            loaded_configuration
                .diagnostics
                .into_iter()
                .map(|diagnostic| {
                    diagnostic_to_string(
                        configuration_path.file_stem().unwrap(),
                        &source,
                        diagnostic,
                    )
                })
                .collect::<Vec<_>>(),
        );

        Default::default()
    } else {
        let mut settings = Settings::default();
        settings
            .merge_with_configuration_source(loaded_configuration.source)
            .unwrap();

        let document_file_source = DocumentFileSource::from_path(
            input_file,
            settings.experimental_full_html_support_enabled(),
        );
        let override_indices = settings.matching_override_indices(input_file);
        settings.format_options::<L>(&override_indices, &document_file_source)
    }
}

/// Indexes the manifests of `input_file` as parsed sources in its directory.
///
/// A test declares its manifests next to the test file, such as
/// `test.package.json` for `test.ts`. The resolver reads them as the
/// `package.json` and `tsconfig.json` of the test directory.
#[cfg(feature = "module_graph")]
fn insert_test_manifests(db: &mut WorkspaceDb, input_file: &Utf8Path) {
    let Some(directory) = input_file.parent() else {
        return;
    };
    for manifest_name in ["package.json", "tsconfig.json"] {
        let Ok(content) = std::fs::read_to_string(input_file.with_extension(manifest_name)) else {
            continue;
        };
        let path = directory.join(manifest_name);
        let file_source = JsonFileSource::json()
            .with_allow_comments()
            .with_allow_trailing_commas();
        let source_index = db.insert_source(DocumentFileSource::Json(file_source));
        let parsed = Source::new(db, path.clone(), content.into(), source_index);
        db.insert_file(&path, parsed);
    }
}

/// Creates a module graph that is initialized for the given `input_file`.
///
/// It uses an [OsFileSystem] initialized for the directory in which the test
/// file resides and inserts all files from that directory, so that files
/// importing each other within that directory will be picked up correctly.
///
/// The manifests of the test are indexed as the manifests of its directory.
/// See [insert_test_manifests].
#[cfg(all(feature = "module_graph", feature = "lang_js"))]
pub fn module_graph_for_test_file(
    input_file: &Utf8Path,
    _project_layout: &ProjectLayout,
) -> WorkspaceDb {
    let dir = input_file.parent().unwrap().to_path_buf();
    let fs = OsFileSystem::new(dir.clone());
    let mut db = WorkspaceDb::new(Arc::new(OsFileSystem::new(dir.clone())));
    insert_test_manifests(&mut db, input_file);

    // Vue, Svelte and Astro files can't be parsed as plain JS. HTML-ish test
    // files get their module graph from the workspace instead.
    let js_paths = get_js_like_paths_in_dir(&dir)
        .into_iter()
        .filter(|path| !matches!(path.extension(), Some("vue" | "svelte" | "astro")))
        .collect::<Vec<_>>();
    let js_roots = get_added_js_paths(&fs, &js_paths);
    for (path, root, semantic_model) in js_roots {
        let (module_info, _, _) = resolve_js_module(&db, root, path, semantic_model, true);
        let md = biome_module_graph::ModuleInfo::new(
            &db,
            path.as_path().to_path_buf(),
            ModuleInfoKind::Js(module_info),
        );
        db.insert_module(path.as_path().to_path_buf(), md);
    }

    #[cfg(feature = "lang_css")]
    {
        let css_paths = get_css_like_paths_in_dir(&dir);
        let css_roots = get_css_added_paths(&fs, &css_paths);
        for (path, root) in css_roots {
            let DocumentFileSource::Css(file_source) =
                DocumentFileSource::from_path(path.as_path(), false)
            else {
                continue;
            };
            let content = fs
                .read_file_from_path(path.as_path())
                .expect("CSS test file exists");
            let source_index = db.insert_source(file_source.into());
            let parsed_source = Source::new(
                &db,
                path.as_path().to_path_buf(),
                content.into(),
                source_index,
            );
            db.insert_file(path.as_path(), parsed_source);
            let (module_info, _, _) = resolve_css_module(&db, root, path);
            let md = biome_module_graph::ModuleInfo::new(
                &db,
                path.as_path().to_path_buf(),
                ModuleInfoKind::Css(module_info),
            );
            db.insert_module(path.as_path().to_path_buf(), md);
        }
    }

    db
}

/// Builds a module graph for a CSS test file by scanning the directory for all
/// CSS and JS-like files, parsing them, and populating the module graph.
///
/// This enables project-domain CSS rules (e.g. `noUnusedClasses`) to work in
/// spec tests by having both sides of the cross-file reference available:
/// - CSS files provide class definitions.
/// - JS/JSX files provide `className` references.
#[cfg(all(feature = "module_graph", feature = "lang_css"))]
pub fn module_graph_for_css_test_file(
    input_file: &Utf8Path,
    _project_layout: &ProjectLayout,
) -> WorkspaceDb {
    let dir = input_file.parent().unwrap().to_path_buf();
    let fs = OsFileSystem::new(dir.clone());
    let mut db = WorkspaceDb::new(Arc::new(OsFileSystem::new(dir.clone())));
    insert_test_manifests(&mut db, input_file);

    let css_paths = get_css_like_paths_in_dir(Utf8Path::new(&dir));
    let css_roots = get_css_added_paths(&fs, &css_paths);
    for (path, root) in css_roots {
        let DocumentFileSource::Css(file_source) =
            DocumentFileSource::from_path(path.as_path(), false)
        else {
            continue;
        };
        let content = fs
            .read_file_from_path(path.as_path())
            .expect("CSS test file exists");
        let source_index = db.insert_source(file_source.into());
        let parsed_source = Source::new(
            &db,
            path.as_path().to_path_buf(),
            content.into(),
            source_index,
        );
        db.insert_file(path.as_path(), parsed_source);
        let (module_info, _, _) = resolve_css_module(&db, root, path);
        let md = biome_module_graph::ModuleInfo::new(
            &db,
            path.as_path().to_path_buf(),
            ModuleInfoKind::Css(module_info),
        );
        db.insert_module(path.as_path().to_path_buf(), md);
    }

    #[cfg(feature = "lang_js")]
    {
        let js_paths = get_js_like_paths_in_dir(Utf8Path::new(&dir))
            .into_iter()
            .filter(|path| {
                matches!(
                    path.as_path().extension(),
                    Some("cjs" | "cts" | "js" | "jsx" | "mjs" | "mts" | "ts" | "tsx")
                )
            })
            .collect::<Vec<_>>();
        let js_roots = get_added_js_paths(&fs, &js_paths);
        for (path, root, semantic_model) in js_roots {
            let (module_info, _, _) = resolve_js_module(&db, root, path, semantic_model, false);
            let md = biome_module_graph::ModuleInfo::new(
                &db,
                path.as_path().to_path_buf(),
                ModuleInfoKind::Js(module_info),
            );
            db.insert_module(path.as_path().to_path_buf(), md);
        }
    }

    db
}

/// Builds a module graph for an HTML test file by opening all files in the
/// test directory through a real [`WorkspaceServer`] instance.
///
/// This mirrors production behavior exactly: the workspace server's `open_file`
/// call drives `parse_embedded_nodes`, which correctly extracts `<style>`,
/// `<script>`, and Astro frontmatter (`---...---`) blocks — including their
/// scoping semantics (Vue `<style scoped>`, Astro `<style is:global>`, etc.).
///
/// This enables project-domain HTML rules (e.g. `noUndeclaredClasses`) to work
/// in spec tests with real module graph data, identical to what the LSP/CLI
/// would compute.
#[cfg(all(feature = "module_graph", feature = "html_embeds"))]
pub fn module_graph_for_html_test_file(
    input_file: &Utf8Path,
    _project_layout: &ProjectLayout,
) -> WorkspaceDb {
    let dir = input_file.parent().unwrap().to_path_buf();

    // Load all files from the test directory into a MemoryFileSystem.
    let mem_fs = MemoryFileSystem::default();
    let all_files: Vec<Utf8PathBuf> = {
        let mut files = Vec::new();
        collect_all_files_in_dir(&dir, &mut files);
        files
    };
    for file_path in &all_files {
        if let Ok(content) = std::fs::read(file_path.as_std_path()) {
            mem_fs.insert(file_path.clone(), content);
        }
    }

    // Create a WorkspaceServer backed by the MemoryFileSystem.
    // The project root is the test file's directory so relative import resolution works.
    let (workspace, project_key) = setup_workspace_and_open_project(mem_fs, dir.as_str());

    // Enable experimental full HTML support so that .vue/.astro/.svelte files
    // are parsed as HTML-like (with embedded script/style extraction).
    // Also enable module graph resolution so imports are tracked.
    workspace
        .update_settings(UpdateSettingsParams {
            tsconfig_path_directory: None,
            project_key,
            configuration: Configuration {
                html: Some(HtmlConfiguration {
                    experimental_full_support_enabled: Some(true.into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            workspace_directory: None,
            extended_configurations: vec![],
            module_graph_resolution_kind: ModuleGraphResolutionKind::Modules,
        })
        .expect("can update settings");

    // Index every file through the workspace's internal indexing path.
    // This triggers parse_embedded_nodes (script/style/frontmatter extraction →
    // module graph update), identical to what the LSP/CLI scanner does.
    // We pass document_file_source explicitly with experimental_full_html_support=true
    // so that .vue/.astro/.svelte files are correctly parsed as HTML-like.
    let files_with_sources = all_files.iter().map(|file_path| {
        let biome_path = BiomePath::new(file_path);
        let document_file_source = DocumentFileSource::from_well_known(file_path.as_path(), true);
        (biome_path, document_file_source)
    });
    workspace.index_files_for_test(project_key, files_with_sources);

    workspace.get_module_db_for_test()
}

/// Recursively collects all file paths under `dir` into `out`.
#[cfg(all(feature = "module_graph", feature = "html_embeds"))]
fn collect_all_files_in_dir(dir: &Utf8Path, out: &mut Vec<Utf8PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir.as_std_path()) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(path) = Utf8PathBuf::try_from(entry.path()) else {
            continue;
        };
        if path.is_dir() {
            collect_all_files_in_dir(&path, out);
        } else {
            out.push(path);
        }
    }
}

#[cfg(all(feature = "module_graph", feature = "lang_css"))]
fn get_css_like_paths_in_dir(dir: &Utf8Path) -> Vec<BiomePath> {
    std::fs::read_dir(dir)
        .unwrap()
        .flat_map(|path| {
            let path = Utf8PathBuf::try_from(path.unwrap().path()).unwrap();
            if path.is_dir() {
                get_css_like_paths_in_dir(&path)
            } else {
                DocumentFileSource::from_well_known(&path, false)
                    .is_css_like()
                    .then(|| BiomePath::new(path))
                    .into_iter()
                    .collect()
            }
        })
        .collect()
}

/// Loads and parses files from the file system to pass them to service methods.
#[cfg(feature = "lang_js")]
pub fn get_added_js_paths<'a>(
    fs: &dyn FileSystem,
    paths: &'a [BiomePath],
) -> Vec<(
    &'a BiomePath,
    AnyJsRoot,
    std::sync::Arc<biome_js_semantic::SemanticModel>,
)> {
    paths
        .iter()
        .filter_map(|path| {
            let DocumentFileSource::Js(file_source) =
                DocumentFileSource::from_path(path.as_path(), false)
            else {
                return None;
            };

            let root = fs
                .read_file_from_path(path.as_path())
                .ok()
                .and_then(|content| {
                    let parsed =
                        biome_js_parser::parse(&content, file_source, JsParserOptions::default());
                    let diagnostics = parsed.diagnostics();
                    assert!(
                        diagnostics.is_empty(),
                        "Unexpected diagnostics: {diagnostics:?}\nWhile parsing:\n{content}"
                    );
                    parsed.try_tree()
                })?;

            // Build semantic model for the parsed root
            let semantic_model = biome_js_semantic::semantic_model(
                &root,
                biome_js_semantic::SemanticModelOptions::default(),
            );

            Some((path, root, std::sync::Arc::new(semantic_model)))
        })
        .collect()
}

/// Loads and parses files from the file system to pass them to service methods.
#[cfg(feature = "lang_css")]
pub fn get_css_added_paths<'a>(
    fs: &dyn FileSystem,
    paths: &'a [BiomePath],
) -> Vec<(&'a BiomePath, AnyCssRoot)> {
    paths
        .iter()
        .filter_map(|path| {
            let DocumentFileSource::Css(file_source) =
                DocumentFileSource::from_path(path.as_path(), false)
            else {
                return None;
            };
            let root = fs.read_file_from_path(path.as_path()).ok().map(|content| {
                let options = if file_source.is_css_modules() {
                    CssParserOptions::default().allow_css_modules()
                } else {
                    CssParserOptions::default()
                };
                let parsed = biome_css_parser::parse_css(&content, file_source, options);
                let diagnostics = parsed.diagnostics();
                assert!(
                    diagnostics.is_empty(),
                    "Unexpected diagnostics: {diagnostics:?}\nWhile parsing:\n{content}"
                );
                parsed.tree()
            })?;
            Some((path, root))
        })
        .collect()
}

/// Loads and parses files from the file system to pass them to service methods.
#[cfg(all(feature = "module_graph", feature = "lang_html"))]
pub fn get_html_added_paths<'a>(
    fs: &dyn FileSystem,
    paths: &'a [BiomePath],
) -> Vec<(&'a BiomePath, HtmlParse, DocumentFileSource)> {
    paths
        .iter()
        .filter_map(|path| {
            let DocumentFileSource::Html(file_source) =
                DocumentFileSource::from_path(path.as_path(), false)
            else {
                return None;
            };
            let parse = fs.read_file_from_path(path.as_path()).ok().map(|content| {
                let parsed =
                    biome_html_parser::parse_html(&content, HtmlParserOptions::from(&file_source));
                let diagnostics = parsed.diagnostics();
                assert!(
                    diagnostics.is_empty(),
                    "Unexpected diagnostics: {diagnostics:?}\nWhile parsing:\n{content}"
                );
                parsed
            })?;
            Some((path, parse, DocumentFileSource::Html(file_source)))
        })
        .collect()
}

#[cfg(all(feature = "module_graph", feature = "lang_js"))]
fn get_js_like_paths_in_dir(dir: &Utf8Path) -> Vec<BiomePath> {
    std::fs::read_dir(dir)
        .unwrap()
        .flat_map(|path| {
            let path = Utf8PathBuf::try_from(path.unwrap().path()).unwrap();
            if path.is_dir() {
                get_js_like_paths_in_dir(&path)
            } else {
                DocumentFileSource::from_well_known(&path, false)
                    .is_javascript_like()
                    .then(|| BiomePath::new(path))
                    .into_iter()
                    .collect()
            }
        })
        .collect()
}

/// Searches for a `pnpm-workspace.yaml` file adjacent to the input file
/// and parses its catalog section if present.
///
/// Returns `None` if the workspace file is not found or parsing fails.
fn find_pnpm_workspace_catalog(fs: &dyn FileSystem, input_file: &Utf8Path) -> Option<Catalogs> {
    let workspace_file = input_file.with_file_name("pnpm-workspace.yaml");
    if !fs.path_is_file(&workspace_file) {
        return None;
    }

    if let Ok(content) = fs.read_file_from_path(&workspace_file) {
        return PackageJson::parse_pnpm_workspace_catalog(&content);
    }

    None
}

pub fn project_layout_for_test_file(
    input_file: &Utf8Path,
    diagnostics: &mut Vec<String>,
) -> Arc<ProjectLayout> {
    let project_layout = ProjectLayout::default();
    let fs = OsFileSystem::new(input_file.parent().unwrap().to_path_buf());
    let pnpm_catalog = find_pnpm_workspace_catalog(&fs, input_file);

    // A `<test>.package.json` file is the manifest of the test's directory.
    // Without one, a test inside a `specs` directory uses the nearest
    // `package.json` between its directory and `specs`, so it can sit in a
    // subdirectory of its package.
    let sidecar_file = input_file.with_extension("package.json");
    let is_in_specs = input_file
        .ancestors()
        .any(|directory| directory.file_name() == Some("specs"));
    let package_json_file = if sidecar_file.is_file() {
        Some((sidecar_file, input_file.parent()))
    } else if !is_in_specs {
        None
    } else {
        input_file
            .ancestors()
            .skip(1)
            .take_while(|directory| directory.file_name() != Some("specs"))
            .map(|directory| (directory.join("package.json"), Some(directory)))
            .find(|(file, _)| file.is_file())
    };
    if let Some((package_json_file, package_path)) = package_json_file
        && let Ok(json) = std::fs::read_to_string(&package_json_file)
    {
        let deserialized = PackageJson::read_manifest(&fs, &package_json_file);
        if deserialized.has_errors() {
            diagnostics.extend(
                deserialized
                    .into_diagnostics()
                    .into_iter()
                    .map(|diagnostic| {
                        diagnostic_to_string(
                            package_json_file.file_stem().unwrap(),
                            &json,
                            diagnostic,
                        )
                    }),
            );
        } else {
            let mut manifest = deserialized.into_deserialized().unwrap_or_default();
            if manifest.catalog.is_none() {
                manifest.catalog.clone_from(&pnpm_catalog);
            }

            project_layout.insert_node_manifest(
                package_path.map_or_default(|dir_path| dir_path.to_path_buf()),
                manifest,
            );
        }
    }

    let tsconfig_file = input_file.with_extension("tsconfig.json");
    if let Ok(json) = std::fs::read_to_string(&tsconfig_file) {
        let deserialized = TsConfigJson::read_manifest(&fs, &tsconfig_file);
        if deserialized.has_errors() {
            diagnostics.extend(
                deserialized
                    .into_diagnostics()
                    .into_iter()
                    .map(|diagnostic| {
                        diagnostic_to_string(tsconfig_file.file_stem().unwrap(), &json, diagnostic)
                    }),
            );
        } else {
            project_layout.insert_tsconfig(
                input_file
                    .parent()
                    .map_or_default(|dir_path| dir_path.to_path_buf()),
                deserialized.into_deserialized().unwrap_or_default(),
            );
        }
    }

    // Try turbo.json first, then turbo.jsonc
    let turbo_json_file = input_file.with_extension("turbo.json");
    let turbo_jsonc_file = input_file.with_extension("turbo.jsonc");
    let turbo_file = if turbo_json_file.exists() {
        Some(turbo_json_file)
    } else if turbo_jsonc_file.exists() {
        Some(turbo_jsonc_file)
    } else {
        None
    };

    if let Some(turbo_file) = turbo_file
        && let Ok(json) = std::fs::read_to_string(&turbo_file)
    {
        let deserialized = TurboJson::read_manifest(&fs, &turbo_file);
        if deserialized.has_errors() {
            diagnostics.extend(
                deserialized
                    .into_diagnostics()
                    .into_iter()
                    .map(|diagnostic| {
                        diagnostic_to_string(turbo_file.file_stem().unwrap(), &json, diagnostic)
                    }),
            );
        } else {
            project_layout.insert_turbo_json(
                input_file
                    .parent()
                    .map_or_default(|dir_path| dir_path.to_path_buf()),
                deserialized.into_deserialized().unwrap_or_default(),
            );
        }
    }

    Arc::new(project_layout)
}

pub fn diagnostic_to_string(name: &str, source: &str, diag: Error) -> String {
    let error = diag.with_file_path(name).with_file_source_code(source);
    markup_to_string(biome_console::markup! {
        {PrintDiagnostic::verbose(&error)}
    })
}

fn markup_to_string(markup: biome_console::Markup) -> String {
    let mut buffer = Vec::new();
    let mut write =
        biome_console::fmt::Termcolor(biome_diagnostics::termcolor::NoColor::new(&mut buffer));
    let mut fmt = Formatter::new(&mut write);
    fmt.write_markup(markup).unwrap();

    String::from_utf8(buffer).unwrap()
}

#[cfg(feature = "type_inference")]
pub fn dump_registered_module_types(content: &mut String, types: &[TypeData]) {
    if types.is_empty() {
        return;
    }

    content.push_str("## Registered types\n\n");
    content.push_str("```");

    for (i, ty) in types.iter().enumerate() {
        content.push_str(&format!("\nModule TypeId({i}) => {ty}\n"));
    }

    content.push_str("```\n");
}

// Check that all red / green nodes have correctly been released on exit
unsafe extern "C" fn check_leaks() {
    if let Some(report) = biome_rowan::check_live() {
        panic!("\n{report}")
    }
}
pub fn register_leak_checker() {
    // Import the atexit function from libc
    unsafe extern "C" {
        fn atexit(f: unsafe extern "C" fn()) -> c_int;
    }

    // Use an atomic Once to register the check_leaks function to be called
    // when the process exits
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        countme::enable(true);
        atexit(check_leaks);
    });
}

pub fn unified_diff(before: &str, after: &str) -> String {
    let diff = TextDiff::from_lines(before, after);

    let mut diff = diff.unified_diff();
    diff.context_radius(3);

    diff.to_string()
}

pub fn code_fix_to_string<L: ServiceLanguage>(source: &str, action: AnalyzerAction<L>) -> String {
    let (_, text_edit) = action.mutation.to_text_range_and_edit().unwrap_or_default();

    unified_diff(source, &text_edit.new_string(source))
}

/// The test runner for the analyzer is currently designed to have a
/// one-to-one mapping between test case and analyzer rules.
/// So each testing file will be run through the analyzer with only the rule
/// corresponding to the directory name. E.g., `complexity/useWhile/test.js`
/// will be analyzed with just the `complexity/useWhile` rule.
pub fn parse_test_path(file: &Utf8Path) -> (&str, &str) {
    let mut group_name = "";
    let mut rule_name = "";

    for component in file.iter().rev() {
        if component == "specs" || component == "suppression" || component == "plugin" {
            break;
        }

        rule_name = group_name;
        group_name = DiffableStr::as_str(component).unwrap_or_default();
    }

    (group_name, rule_name)
}

/// Returns the ranges of the Grit metavariables in a test fixture, such as
/// `$name` and `$...`.
pub fn grit_metavariable_ranges(source: &str) -> Vec<TextRange> {
    let mut ranges = Vec::new();
    for (start, _) in source.match_indices('$') {
        let name_len = match &source.as_bytes()[start + 1..] {
            [b'a'..=b'z' | b'A'..=b'Z' | b'_', rest @ ..] => {
                1 + rest
                    .iter()
                    .take_while(|byte| byte.is_ascii_alphanumeric() || **byte == b'_')
                    .count()
            }
            [b'.', b'.', b'.', ..] => 3,
            _ => continue,
        };

        ranges.push(TextRange::at(
            TextSize::from(start as u32),
            TextSize::from(1 + name_len as u32),
        ));
    }

    ranges
}

/// This check is used in the parser test to ensure it doesn't emit
/// bogus nodes without diagnostics, and in the analyzer tests to
/// check the syntax trees resulting from code actions are correct
pub fn has_bogus_nodes_or_empty_slots<L: biome_rowan::Language>(node: &SyntaxNode<L>) -> bool {
    node.descendants().any(|descendant| {
        let kind = descendant.kind();
        if kind.is_bogus() {
            return true;
        }

        if kind.is_list() {
            return descendant
                .slots()
                .any(|slot| matches!(slot, SyntaxSlot::Empty { .. }));
        }

        false
    })
}

/// This function analyzes the parsing result of a file and panic with a
/// detailed message if it contains any error-level diagnostic, bogus nodes,
/// empty list slots or missing required children
pub fn assert_errors_are_absent<L: biome_rowan::Language>(
    program: &SyntaxNode<L>,
    diagnostics: &[ParseDiagnostic],
    path: &Utf8Path,
) {
    let debug_tree = format!("{program:?}");
    let has_missing_children = debug_tree.contains("missing (required)");

    if diagnostics.is_empty() && !has_bogus_nodes_or_empty_slots(program) && !has_missing_children {
        return;
    }

    let mut buffer = Buffer::no_color();
    for diagnostic in diagnostics {
        let error = diagnostic
            .clone()
            .with_file_path(path.as_str())
            .with_file_source_code(program.to_string());
        Formatter::new(&mut Termcolor(&mut buffer))
            .write_markup(markup! {
                {PrintDiagnostic::verbose(&error)}
            })
            .unwrap();
    }

    panic!(
        "There should be no errors in the file {:?} but the following errors where present:\n{}\n\nParsed tree:\n{:#?}\nPrinted tree:\n{}",
        path,
        std::str::from_utf8(buffer.as_slice()).unwrap(),
        program,
        program
    );
}

pub fn write_analyzer_snapshot(
    snapshot: &mut String,
    input_code: &str,
    diagnostics: &[String],
    code_fixes: &[String],
    markdown_language: &str,
    parser_diagnostics: usize,
) {
    writeln!(snapshot, "# Input").unwrap();
    writeln!(snapshot, "```{markdown_language}").unwrap();
    writeln!(snapshot, "{input_code}").unwrap();
    writeln!(snapshot, "```").unwrap();
    writeln!(snapshot).unwrap();

    if parser_diagnostics > 0 {
        writeln!(
            snapshot,
            "_Note: The parser emitted {parser_diagnostics} diagnostics which are not shown here._"
        )
        .unwrap();
        writeln!(snapshot).unwrap();
    }

    if !diagnostics.is_empty() {
        writeln!(snapshot, "# Diagnostics").unwrap();
        for diagnostic in diagnostics {
            writeln!(snapshot, "```").unwrap();
            writeln!(snapshot, "{diagnostic}").unwrap();
            writeln!(snapshot, "```").unwrap();
            writeln!(snapshot).unwrap();
        }
    }

    if !code_fixes.is_empty() {
        writeln!(snapshot, "# Actions").unwrap();
        for action in code_fixes {
            writeln!(snapshot, "```diff").unwrap();
            writeln!(snapshot, "{action}").unwrap();
            writeln!(snapshot, "```").unwrap();
            writeln!(snapshot).unwrap();
        }
    }
}

pub fn write_transformation_snapshot(
    snapshot: &mut String,
    input_code: &str,
    transformations: &[String],
    final_output: Option<&str>,
    diagnostics: &[String],
    extension: &str,
) {
    writeln!(snapshot, "# Input").unwrap();
    writeln!(snapshot, "```{extension}").unwrap();
    writeln!(snapshot, "{input_code}").unwrap();
    writeln!(snapshot, "```").unwrap();
    writeln!(snapshot).unwrap();

    if !transformations.is_empty() {
        writeln!(snapshot, "# Transformations").unwrap();
        for transformation in transformations {
            writeln!(snapshot, "```diff").unwrap();
            writeln!(snapshot, "{transformation}").unwrap();
            writeln!(snapshot, "```").unwrap();
            writeln!(snapshot).unwrap();
        }
    }

    if let Some(final_output) = final_output {
        writeln!(snapshot, "# Final output").unwrap();
        writeln!(snapshot, "```{extension}").unwrap();
        writeln!(snapshot, "{final_output}").unwrap();
        writeln!(snapshot, "```").unwrap();
        writeln!(snapshot).unwrap();
    }

    if !diagnostics.is_empty() {
        writeln!(snapshot, "# Diagnostics").unwrap();
        for diagnostic in diagnostics {
            writeln!(snapshot, "```").unwrap();
            writeln!(snapshot, "{diagnostic}").unwrap();
            writeln!(snapshot, "```").unwrap();
            writeln!(snapshot).unwrap();
        }
    }
}

pub enum CheckActionType {
    Suppression,
    Lint,
}

impl CheckActionType {
    pub const fn is_suppression(&self) -> bool {
        matches!(self, Self::Suppression)
    }
}

/// Validator to run in our parser's spec tests to make sure no excess data
/// is collected in the EOF token.
pub fn validate_eof_token<L: Language>(syntax: SyntaxNode<L>) {
    let last_token = syntax.last_token().expect("no tokens parsed");
    assert_eq!(
        last_token.kind(),
        L::Kind::EOF,
        "the syntax tree's last token must be an EOF token"
    );
    assert!(
        last_token.token_text_trimmed().is_empty(),
        "the EOF token may not contain any data except trailing whitespace, but found \"{}\"",
        last_token.token_text_trimmed()
    );
}

/// Validator to run in our parser's spec tests to make sure that
/// [SyntaxNode::borrowed_tokens_with_comments] returns, for every node of the
/// tree, the tokens of the node with a comment in their trivia, as found by
/// reading every token's trivia through the cursor API.
pub fn validate_borrowed_tokens_with_comments<L: Language>(syntax: &SyntaxNode<L>) {
    for node in syntax.descendants() {
        let actual: Vec<_> = node
            .borrowed_tokens_with_comments()
            .map(|token| token.text_range())
            .collect();
        let expected: Vec<_> = node
            .descendants_tokens(Direction::Next)
            .filter(|token| {
                token
                    .leading_trivia()
                    .pieces()
                    .chain(token.trailing_trivia().pieces())
                    .any(|piece| piece.is_comments())
            })
            .map(|token| token.text_range())
            .collect();
        assert_eq!(actual, expected, "wrong tokens with comments for {node:#?}");
    }
}

/// Validator to run in our parser's spec tests to make sure that
/// [SyntaxNode::text_trimmed_range] agrees, for every node of the tree, with
/// a reference that walks the tokens: it skips tokens with empty text from
/// the node's first token forward and from its last token backward, leaving
/// the node's bounds if it has to.
pub fn validate_text_trimmed_ranges<L: Language>(syntax: &SyntaxNode<L>) {
    for node in syntax.descendants() {
        assert_eq!(
            node.text_trimmed_range(),
            text_trimmed_range_from_tokens(&node),
            "wrong trimmed range for {node:#?}"
        );
    }
}

fn text_trimmed_range_from_tokens<L: Language>(node: &SyntaxNode<L>) -> TextRange {
    let range = node.text_range_with_trivia();

    let mut start = range.start();
    let mut token = node.first_token();
    while let Some(current) = token {
        let trimmed = current.text_trimmed_range();
        if trimmed.is_empty() {
            start = current.text_range().end();
            token = current.next_token();
        } else {
            start = trimmed.start();
            break;
        }
    }

    let mut end = range.end();
    let mut token = node.last_token();
    while let Some(current) = token {
        let trimmed = current.text_trimmed_range();
        if trimmed.is_empty() {
            end = current.text_range().start();
            token = current.prev_token();
        } else {
            end = trimmed.end();
            break;
        }
    }

    TextRange::new(start, end.max(start))
}

/// Asserts whether test files containing comments:
/// - `should not generate diagnostics` emit no diagnostics
/// - `should generate diagnostics` emit diagnostics
///
/// Additionally it checks that valid test files contain
/// comment enforcing no diagnostics.
///
/// ## Examples
///
/// `valid.js` file
/// ```js
/// /** should not generate diagnostics */
/// ```
/// `valid.yml` file
/// ```yaml
/// # should not generate diagnostics
/// ```
///
/// `in+valid.js` file
/// ```js
/// /** should generate diagnostics */
/// ```
///
pub fn assert_diagnostics_expectation_comment<L: Language>(
    file_path: &Utf8Path,
    syntax: &SyntaxNode<L>,
    diagnostics: Vec<String>,
) {
    let no_diagnostics_comment_text = "should not generate diagnostics";
    let diagnostics_comment_text = "should generate diagnostics";

    let is_valid_test_file = match file_path.extension().unwrap_or_default() {
        // Excluded files types which cannot contain comment in the source code
        "snap" | "json" | "jsonc" | "svelte" | "vue" | "astro" | "html" | "md" | "mdx" => false,
        _ => {
            let name = file_path.file_name().unwrap().to_ascii_lowercase_cow();
            // We can't know all the valid file names, but this should catch most common cases.
            name.contains("valid") && !name.contains("invalid")
        }
    };

    enum Diagnostics {
        ShouldGenerateDiagnostics,
        ShouldNotGenerateDiagnostics,
    }

    let diagnostic_comment = syntax.preorder_tokens(Direction::Next).find_map(|token| {
        for piece in token.leading_trivia().pieces() {
            if let Some(comment) = piece.as_comments() {
                let text = comment.text();

                if text.contains(no_diagnostics_comment_text) {
                    return Some(Diagnostics::ShouldNotGenerateDiagnostics);
                }

                if text.contains(diagnostics_comment_text) {
                    return Some(Diagnostics::ShouldGenerateDiagnostics);
                }
            }
        }

        None
    });

    let has_diagnostics = !diagnostics.is_empty();
    match diagnostic_comment {
        Some(Diagnostics::ShouldNotGenerateDiagnostics) => {
            if has_diagnostics {
                panic!(
                    "This test should not generate diagnostics\nFile: {file_path}\n\nDiagnostics: {}",
                    diagnostics.join("\n")
                );
            }
        }
        Some(Diagnostics::ShouldGenerateDiagnostics) => {
            if !has_diagnostics {
                panic!("This test should generate diagnostics\nFile: {file_path}",);
            }
        }
        None => {
            if is_valid_test_file {
                panic!(
                    "Valid test files should contain comment `{no_diagnostics_comment_text}`\nFile: {file_path}",
                );
            }
        }
    }
}

/// Asserts diagnostic expectations by scanning the raw file content for comments.
///
/// This is the content-based equivalent of [`assert_diagnostics_expectation_comment`],
/// used for HTML-ish files (Vue, Svelte, Astro, HTML) where we don't have access
/// to the parsed syntax tree from the workspace.
///
/// Looks for both HTML comments (`<!-- should not generate diagnostics -->`) and
/// JS comments (`// should not generate diagnostics`) in the raw text.
pub fn assert_diagnostics_expectation_from_content(
    file_path: &Utf8Path,
    content: &str,
    diagnostics: Vec<String>,
) {
    let no_diagnostics_comment_text = "should not generate diagnostics";
    let diagnostics_comment_text = "should generate diagnostics";

    let is_valid_test_file = {
        let name = file_path.file_name().unwrap().to_ascii_lowercase_cow();
        name.contains("valid") && !name.contains("invalid")
    };

    enum Diagnostics {
        ShouldGenerateDiagnostics,
        ShouldNotGenerateDiagnostics,
    }

    // Search the raw content for the expectation comment
    let diagnostic_comment = if content.contains(no_diagnostics_comment_text) {
        Some(Diagnostics::ShouldNotGenerateDiagnostics)
    } else if content.contains(diagnostics_comment_text) {
        Some(Diagnostics::ShouldGenerateDiagnostics)
    } else {
        None
    };

    let has_diagnostics = !diagnostics.is_empty();
    match diagnostic_comment {
        Some(Diagnostics::ShouldNotGenerateDiagnostics) => {
            if has_diagnostics {
                panic!(
                    "This test should not generate diagnostics\nFile: {file_path}\n\nDiagnostics: {}",
                    diagnostics.join("\n")
                );
            }
        }
        Some(Diagnostics::ShouldGenerateDiagnostics) => {
            if !has_diagnostics {
                panic!("This test should generate diagnostics\nFile: {file_path}");
            }
        }
        None => {
            if is_valid_test_file {
                panic!(
                    "Valid test files should contain comment `{no_diagnostics_comment_text}`\nFile: {file_path}",
                );
            }
        }
    }
}

/// Runs lint analysis on a test file using the Workspace API.
///
/// This uses `WorkspaceServer` internally, which properly handles embedded
/// languages (e.g., JS inside Vue/Svelte/Astro/HTML files) through the full
/// HTML parser pipeline with correct offset mapping.
///
/// Returns a snapshot string in the standard analyzer snapshot format
/// (`# Input` / `# Diagnostics`).
#[cfg(feature = "html_embeds")]
pub fn analyze_with_workspace(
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

    // Push configuration into the workspace
    workspace
        .update_settings(UpdateSettingsParams {
            tsconfig_path_directory: None,
            project_key,
            configuration: config,
            workspace_directory: Some(BiomePath::new(&project_root)),
            extended_configurations: vec![],
            module_graph_resolution_kind: ModuleGraphResolutionKind::Modules,
        })
        .expect("failed to update settings");

    // Scan project so package.json/tsconfig.json are discovered
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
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
#[cfg(feature = "html_embeds")]
fn build_test_configuration(input_file: &Utf8Path) -> Configuration {
    let mut config = Configuration::default();

    #[cfg(feature = "lang_html")]
    {
        config.html = Some(HtmlConfiguration {
            experimental_full_support_enabled: Some(biome_configuration::bool::Bool(true)),
            ..Default::default()
        });
    }

    // Load and merge .options.json if present
    let options_path = input_file.with_extension("options.json");
    if let Ok(options_content) = std::fs::read_to_string(&options_path) {
        match serde_json::from_str::<Configuration>(&options_content) {
            Ok(options_config) => {
                #[cfg(not(feature = "lang_html"))]
                {
                    config = options_config;
                }

                #[cfg(feature = "lang_html")]
                {
                    // Preserve our HTML full support setting, merge everything else
                    let html_setting = config.html.clone();
                    config = options_config;
                    if config.html.is_none() {
                        config.html = html_setting;
                    } else if let Some(ref mut html) = config.html
                        && html.experimental_full_support_enabled.is_none()
                    {
                        html.experimental_full_support_enabled =
                            html_setting.and_then(|h| h.experimental_full_support_enabled);
                    }
                }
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
#[cfg(feature = "html_embeds")]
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

#[cfg(test)]
mod tests {
    use super::*;
    use biome_fs::MemoryFileSystem;

    #[test]
    fn finds_catalog_from_workspace_file() {
        let fs = MemoryFileSystem::default();
        fs.insert(
            Utf8Path::new("project/src/pnpm-workspace.yaml").into(),
            b"catalog:\n  react: 19.0.0\n".to_vec(),
        );

        let catalog = find_pnpm_workspace_catalog(&fs, Utf8Path::new("project/src/input.js"))
            .expect("catalog should be parsed");
        let default = catalog.default.expect("default catalog present");
        assert_eq!(default.get("react"), Some("19.0.0"));
    }

    #[test]
    fn no_catalog_when_workspace_missing() {
        let fs = MemoryFileSystem::default();
        assert!(find_pnpm_workspace_catalog(&fs, Utf8Path::new("project/src/input.js")).is_none());
    }
}
