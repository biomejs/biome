//! Components from the test suite of the Svelte compiler, run through a
//! workspace with full Svelte support, so embedded snippets are parsed too.
//!
//! The modern suite holds `parser-modern` and `runtime-runes` inputs to
//! Biome's parsers: any syntax error in the host or in a snippet fails the
//! case. The legacy suite holds `parser-legacy` and `runtime-legacy` inputs,
//! whose syntax Biome doesn't fully support, and the `loose-*` samples, which
//! are malformed on purpose because Svelte parses them in its loose mode for
//! editor tooling. A legacy case fails only if formatting it errors for a
//! reason other than syntax errors in the input, or produces output with
//! syntax errors.

use crate::runner::{TestCase, TestCaseFiles, TestRunOutcome, TestSuite};
use crate::util::checkout_repository;
use biome_analyze::RuleCategoriesBuilder;
use biome_configuration::html::HtmlFormatterConfiguration;
use biome_configuration::{Configuration, HtmlConfiguration};
use biome_diagnostics::{Diagnostic, PrintDescription, Severity};
use biome_fs::{BiomePath, MemoryFileSystem};
use biome_parser::diagnostic::ParseDiagnostic;
use biome_rowan::{TextRange, TextSize};
use biome_service::WorkspaceError;
use biome_service::settings::ModuleGraphResolutionKind;
use biome_service::workspace::{
    FileContent, FormatFileParams, OpenFileParams, OpenProjectParams, ProjectKey,
    PullDiagnosticsParams, UpdateSettingsParams, Workspace, server,
};
use std::io;
use std::path::Path;
use std::sync::Arc;
use xtask_glue::project_root;

const CHECKOUT_PATH: &str = "xtask/coverage/svelte";
const BASE_PATH: &str = "xtask/coverage/svelte/packages/svelte/tests";
/// The commit of the `svelte@5.59.1` tag.
const REVISION: &str = "b688e31c1650642f4adad89f894ffae42239300d";

const PROJECT_ROOT: &str = "/project";
const INPUT_PATH: &str = "/project/input.svelte";
const FORMATTED_PATH: &str = "/project/formatted.svelte";

const MODERN_DIRECTORIES: &[&str] = &["parser-modern", "runtime-runes"];
const LEGACY_DIRECTORIES: &[&str] = &["parser-legacy", "runtime-legacy"];

#[derive(Clone, Copy)]
enum Check {
    ParseAcceptance,
    FormatRoundTrip,
}

struct SvelteTestCase {
    name: String,
    source: String,
    check: Check,
}

impl TestCase for SvelteTestCase {
    fn name(&self) -> &str {
        &self.name
    }

    fn run(&self) -> TestRunOutcome {
        let workspace = SvelteWorkspace::new();
        workspace.open(INPUT_PATH, &self.source);

        let errors = match self.check {
            Check::ParseAcceptance => workspace.syntax_errors(INPUT_PATH),
            Check::FormatRoundTrip => match workspace.format(INPUT_PATH) {
                Ok(formatted) => {
                    workspace.open(FORMATTED_PATH, &formatted);
                    workspace
                        .syntax_errors(FORMATTED_PATH)
                        .into_iter()
                        .map(|error| {
                            ParseDiagnostic::new(
                                format!(
                                    "The formatted output has a syntax error: {}",
                                    PrintDescription(&error)
                                ),
                                error.location().span.unwrap_or_default(),
                            )
                        })
                        .collect()
                }
                Err(WorkspaceError::FormatWithErrorsDisabled(_)) => Vec::new(),
                Err(error) => vec![ParseDiagnostic::new(
                    format!("Formatting failed: {}", PrintDescription(&error)),
                    TextRange::empty(TextSize::from(0)),
                )],
            },
        };

        if errors.is_empty() {
            TestRunOutcome::Passed(TestCaseFiles::new())
        } else {
            TestRunOutcome::IncorrectlyErrored {
                errors,
                files: TestCaseFiles::new(),
            }
        }
    }
}

/// A workspace over an in-memory file system, configured so `.svelte` files
/// go through the HTML handler and its embedded snippets.
struct SvelteWorkspace {
    workspace: Box<dyn Workspace>,
    project_key: ProjectKey,
}

impl SvelteWorkspace {
    fn new() -> Self {
        let workspace = server(Arc::new(MemoryFileSystem::default()), None);
        let project_key = workspace
            .open_project(OpenProjectParams {
                path: BiomePath::new(PROJECT_ROOT),
                open_uninitialized: true,
                skip_root_search: false,
            })
            .expect("the project should open")
            .project_key;

        workspace
            .update_settings(UpdateSettingsParams {
                project_key,
                configuration: Configuration {
                    html: Some(HtmlConfiguration {
                        experimental_full_support_enabled: Some(true.into()),
                        formatter: Some(HtmlFormatterConfiguration {
                            enabled: Some(true.into()),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                workspace_directory: Some(BiomePath::new(PROJECT_ROOT)),
                extended_configurations: Vec::new(),
                module_graph_resolution_kind: ModuleGraphResolutionKind::None,
            })
            .expect("the settings should apply");

        Self {
            workspace,
            project_key,
        }
    }

    fn open(&self, path: &str, content: &str) {
        self.workspace
            .open_file(OpenFileParams {
                project_key: self.project_key,
                path: BiomePath::new(path),
                content: FileContent::FromClient {
                    content: content.to_string(),
                    version: 0,
                },
                document_file_source: None,
                persist_node_cache: false,
                inline_config: None,
                editor_features: None,
            })
            .expect("the file should open");
    }

    /// Returns the syntax errors of the host document and of its snippets.
    fn syntax_errors(&self, path: &str) -> Vec<ParseDiagnostic> {
        let result = self
            .workspace
            .pull_diagnostics(PullDiagnosticsParams {
                project_key: self.project_key,
                path: BiomePath::new(path),
                categories: RuleCategoriesBuilder::default().with_syntax().build(),
                only: Vec::new(),
                skip: Vec::new(),
                enabled_rules: Vec::new(),
                include_code_fix: false,
                inline_config: None,
                max_diagnostics: None,
                diagnostic_level: Severity::Error,
                enforce_assist: false,
            })
            .expect("the diagnostics should be pulled");

        result
            .diagnostics
            .into_iter()
            .filter(|diagnostic| diagnostic.severity() >= Severity::Error)
            .map(|diagnostic| {
                ParseDiagnostic::new(
                    PrintDescription(&diagnostic).to_string(),
                    diagnostic.location().span.unwrap_or_default(),
                )
            })
            .collect()
    }

    fn format(&self, path: &str) -> Result<String, WorkspaceError> {
        self.workspace
            .format_file(FormatFileParams {
                project_key: self.project_key,
                path: BiomePath::new(path),
                inline_config: None,
            })
            .map(|printed| printed.into_code())
    }
}

/// Returns the name of a case: its path below `packages/svelte/tests`.
fn case_name(path: &Path) -> Option<String> {
    Some(
        path.strip_prefix(BASE_PATH)
            .ok()?
            .to_string_lossy()
            .replace('\\', "/"),
    )
}

fn is_in(path: &Path, directories: &[&str]) -> bool {
    path.strip_prefix(BASE_PATH)
        .ok()
        .and_then(|relative| relative.components().next())
        .is_some_and(|directory| {
            directories
                .iter()
                .any(|name| directory.as_os_str() == *name)
        })
}

/// Returns whether `path` belongs to a sample that Svelte parses in loose
/// mode, whose name starts with `loose-`.
fn is_loose_sample(path: &Path) -> bool {
    path.parent()
        .and_then(Path::file_name)
        .is_some_and(|name| name.to_string_lossy().starts_with("loose-"))
}

fn checkout() -> io::Result<()> {
    checkout_repository(
        "https://github.com/sveltejs/svelte.git",
        REVISION,
        &project_root().join(CHECKOUT_PATH),
    )
}

pub(crate) struct SvelteModernTestSuite;

impl TestSuite for SvelteModernTestSuite {
    fn name(&self) -> &str {
        "svelte/modern"
    }

    fn base_path(&self) -> &str {
        BASE_PATH
    }

    fn is_test(&self, path: &Path) -> bool {
        path.extension()
            .is_some_and(|extension| extension == "svelte")
            && is_in(path, MODERN_DIRECTORIES)
            && !is_loose_sample(path)
    }

    fn load_test(&self, path: &Path) -> Option<Box<dyn TestCase>> {
        Some(Box::new(SvelteTestCase {
            name: case_name(path)?,
            source: std::fs::read_to_string(path).ok()?,
            check: Check::ParseAcceptance,
        }))
    }

    fn checkout(&self) -> io::Result<()> {
        checkout()
    }
}

pub(crate) struct SvelteLegacyTestSuite;

impl TestSuite for SvelteLegacyTestSuite {
    fn name(&self) -> &str {
        "svelte/legacy"
    }

    fn base_path(&self) -> &str {
        BASE_PATH
    }

    fn is_test(&self, path: &Path) -> bool {
        path.extension()
            .is_some_and(|extension| extension == "svelte")
            && (is_in(path, LEGACY_DIRECTORIES) || is_loose_sample(path))
    }

    fn load_test(&self, path: &Path) -> Option<Box<dyn TestCase>> {
        Some(Box::new(SvelteTestCase {
            name: case_name(path)?,
            source: std::fs::read_to_string(path).ok()?,
            check: Check::FormatRoundTrip,
        }))
    }

    fn checkout(&self) -> io::Result<()> {
        checkout()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(source: &str, check: Check) -> TestRunOutcome {
        SvelteTestCase {
            name: "test".to_string(),
            source: source.to_string(),
            check,
        }
        .run()
    }

    #[test]
    fn recognizes_the_inputs_of_each_suite() {
        let modern = Path::new(BASE_PATH).join("runtime-runes/samples/a/main.svelte");
        let legacy = Path::new(BASE_PATH).join("parser-legacy/samples/a/input.svelte");
        let config = Path::new(BASE_PATH).join("runtime-runes/samples/a/_config.js");
        let loose = Path::new(BASE_PATH).join("parser-modern/samples/loose-a/input.svelte");

        assert!(SvelteModernTestSuite.is_test(&modern));
        assert!(!SvelteModernTestSuite.is_test(&legacy));
        assert!(!SvelteModernTestSuite.is_test(&config));
        assert!(SvelteLegacyTestSuite.is_test(&legacy));
        assert!(!SvelteLegacyTestSuite.is_test(&modern));
        assert!(!SvelteModernTestSuite.is_test(&loose));
        assert!(SvelteLegacyTestSuite.is_test(&loose));
        assert_eq!(
            case_name(&modern).as_deref(),
            Some("runtime-runes/samples/a/main.svelte")
        );
    }

    #[test]
    fn a_valid_component_passes() {
        let source = "<script>\n\tlet count = $state(0);\n</script>\n\n<button onclick={() => count++}>{count}</button>\n";
        assert!(matches!(
            run(source, Check::ParseAcceptance),
            TestRunOutcome::Passed(_)
        ));
    }

    #[test]
    fn a_syntax_error_in_a_snippet_fails_the_modern_check() {
        let source = "<p>{count +}</p>\n";
        assert!(matches!(
            run(source, Check::ParseAcceptance),
            TestRunOutcome::IncorrectlyErrored { .. }
        ));
    }

    #[test]
    fn an_unformattable_input_passes_the_legacy_check() {
        let source = "<p>{count +}</p>\n";
        assert!(matches!(
            run(source, Check::FormatRoundTrip),
            TestRunOutcome::Passed(_)
        ));
    }
}
