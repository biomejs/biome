#![deny(clippy::use_self)]

pub mod analyzer;
#[cfg(all(
    feature = "module_graph",
    any(feature = "lang_css", feature = "lang_js")
))]
mod module_graph;

#[cfg(all(
    feature = "module_graph",
    any(feature = "lang_css", feature = "lang_js")
))]
use crate::module_graph::FixtureModuleDb;
use biome_analyze::AnalyzerAction;
pub use biome_bench_utils::BenchCase;
use biome_console::fmt::{Formatter, Termcolor};
use biome_console::markup;
#[cfg(feature = "lang_css")]
use biome_css_parser::CssParserOptions;
#[cfg(feature = "lang_css")]
use biome_css_syntax::AnyCssRoot;
use biome_diagnostics::termcolor::Buffer;
use biome_diagnostics::{DiagnosticExt, Error, PrintDiagnostic};
#[cfg(any(
    feature = "lang_css",
    feature = "lang_js",
    all(feature = "module_graph", feature = "lang_html")
))]
use biome_fs::BiomePath;
use biome_fs::{FileSystem, OsFileSystem};
#[cfg(all(feature = "module_graph", feature = "lang_html"))]
use biome_html_parser::{HtmlParse, HtmlParserOptions};
#[cfg(feature = "lang_js")]
use biome_js_parser::{AnyJsRoot, JsParserOptions};
#[cfg(feature = "type_inference")]
use biome_js_type_info::TypeData;
#[cfg(any(
    feature = "lang_css",
    feature = "lang_js",
    all(feature = "module_graph", feature = "lang_html")
))]
use biome_languages::DocumentFileSource;
#[cfg(all(
    feature = "module_graph",
    any(feature = "lang_css", feature = "lang_js")
))]
use biome_languages::JsonFileSource;
#[cfg(all(feature = "module_graph", feature = "lang_css"))]
use biome_module_graph::resolve_css_module;
#[cfg(all(feature = "module_graph", feature = "lang_js"))]
use biome_module_graph::resolve_js_module;
#[cfg(all(
    feature = "module_graph",
    any(feature = "lang_css", feature = "lang_js")
))]
use biome_module_graph::{ModuleDb, ModuleInfoKind};
use biome_package::{Catalogs, Manifest, PackageJson, TsConfigJson, TurboJson};
use biome_parser::diagnostic::ParseDiagnostic;
use biome_project_layout::ProjectLayout;
use biome_rowan::{Direction, Language, SyntaxKind, SyntaxNode, SyntaxSlot, TextRange, TextSize};
use biome_string_case::StrLikeExtension;
use camino::Utf8Path;
#[cfg(all(
    feature = "module_graph",
    any(feature = "lang_css", feature = "lang_js")
))]
use camino::Utf8PathBuf;
use json_comments::StripComments;
use similar::{DiffableStr, TextDiff};
use std::ffi::c_int;
use std::fmt::Write;
#[cfg(all(
    feature = "module_graph",
    any(feature = "lang_css", feature = "lang_js")
))]
use std::rc::Rc;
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

/// Indexes the manifests of `input_file` as parsed sources in its directory.
///
/// A test declares its manifests next to the test file, such as
/// `test.package.json` for `test.ts`. The resolver reads them as the
/// `package.json` and `tsconfig.json` of the test directory.
#[cfg(all(
    feature = "module_graph",
    any(feature = "lang_css", feature = "lang_js")
))]
fn insert_test_manifests(db: &mut FixtureModuleDb, input_file: &Utf8Path) {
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
        db.insert_file(path, content, file_source.into());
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
pub fn module_graph_for_test_file(input_file: &Utf8Path) -> Rc<dyn ModuleDb> {
    let dir = input_file.parent().unwrap().to_path_buf();
    let fs = OsFileSystem::new(dir.clone());
    let mut db = FixtureModuleDb::new(dir.clone());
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
        db.insert_module(md);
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
            db.insert_file(path.as_path().to_path_buf(), content, file_source.into());
            let (module_info, _, _) = resolve_css_module(&db, root, path);
            let md = biome_module_graph::ModuleInfo::new(
                &db,
                path.as_path().to_path_buf(),
                ModuleInfoKind::Css(module_info),
            );
            db.insert_module(md);
        }
    }

    Rc::new(db)
}

/// Builds a module graph for a CSS test file by scanning the directory for all
/// CSS and JS-like files, parsing them, and populating the module graph.
///
/// This enables project-domain CSS rules (e.g. `noUnusedClasses`) to work in
/// spec tests by having both sides of the cross-file reference available:
/// - CSS files provide class definitions.
/// - JS/JSX files provide `className` references.
#[cfg(all(feature = "module_graph", feature = "lang_css"))]
pub fn module_graph_for_css_test_file(input_file: &Utf8Path) -> Rc<dyn ModuleDb> {
    let dir = input_file.parent().unwrap().to_path_buf();
    let fs = OsFileSystem::new(dir.clone());
    let mut db = FixtureModuleDb::new(dir.clone());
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
        db.insert_file(path.as_path().to_path_buf(), content, file_source.into());
        let (module_info, _, _) = resolve_css_module(&db, root, path);
        let md = biome_module_graph::ModuleInfo::new(
            &db,
            path.as_path().to_path_buf(),
            ModuleInfoKind::Css(module_info),
        );
        db.insert_module(md);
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
            db.insert_module(md);
        }
    }

    Rc::new(db)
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

pub fn code_fix_to_string<L: Language>(source: &str, action: AnalyzerAction<L>) -> String {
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
