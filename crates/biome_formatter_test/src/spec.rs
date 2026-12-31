use crate::check_reformat::check_reformat;
use crate::snapshot_builder::SnapshotBuilder;
use crate::utils::strip_rome_placeholders;
#[cfg(feature = "configuration")]
use biome_configuration::Configuration;
#[cfg(feature = "workspace")]
use biome_deserialize::Merge;
#[cfg(feature = "configuration")]
use biome_deserialize::json::deserialize_from_str;
#[cfg(feature = "configuration")]
use biome_diagnostics::print_diagnostic_to_string;
#[cfg(feature = "workspace")]
use biome_formatter::LineWidth;
use biome_formatter::rowan::Printed;
use biome_formatter::{FormatLanguage, FormatOptions, format_node, format_range};
use biome_fs::BiomePath;
#[cfg(feature = "workspace")]
use biome_fs::MemoryFileSystem;
#[cfg(feature = "workspace")]
use biome_languages::DocumentFileSource;
use biome_parser::AnyParse;
use biome_rowan::{TextRange, TextSize};
#[cfg(feature = "workspace")]
use biome_service::workspace::{
    ChangeFileParams, FileContent, FormatFileParams, FormatRangeParams, GetFormatterIRParams,
    OpenFileParams, OpenProjectParams, OpenProjectResult, ProjectConfiguration, ProjectKey,
    ScanKind, ScanProjectParams, Workspace, server,
};
use camino::Utf8Path;
#[cfg(feature = "workspace")]
use camino::Utf8PathBuf;
use std::ops::Range;
#[cfg(feature = "workspace")]
use std::sync::Arc;

#[derive(Debug)]
pub struct SpecTestFile<'a> {
    input_file: BiomePath,
    root_path: &'a Utf8Path,
    input_code: String,
    range_start_index: Option<usize>,
    range_end_index: Option<usize>,
}

impl<'a> SpecTestFile<'a> {
    pub fn try_from_file(input_file: &'a str, root_path: &'a Utf8Path) -> Option<Self> {
        if input_file.ends_with("options.json") {
            return None;
        }

        let spec_input_file = Utf8Path::new(input_file);
        assert!(
            spec_input_file.is_file(),
            "The input '{spec_input_file}' must exist and be a file.",
        );

        let mut input_file = BiomePath::new(input_file);
        let mut input_code = input_file.get_buffer_from_file();
        let (_, range_start_index, range_end_index) = strip_rome_placeholders(&mut input_code);

        Some(SpecTestFile {
            input_file,
            root_path,
            input_code,
            range_start_index,
            range_end_index,
        })
    }

    pub fn input_code(&self) -> &str {
        &self.input_code
    }

    pub fn file_name(&self) -> &str {
        self.input_file.file_name().unwrap()
    }

    pub fn input_file(&self) -> &BiomePath {
        &self.input_file
    }

    pub fn relative_file_name(&self) -> String {
        self.input_file
            .as_path()
            .strip_prefix(self.root_path)
            .unwrap_or_else(|_| {
                panic!(
                    "failed to strip prefix {:?} from {:?}",
                    self.root_path, self.input_file
                )
            })
            .as_str()
            .replace('\\', "/")
    }

    fn range(&self) -> Option<TextRange> {
        match (self.range_start_index, self.range_end_index) {
            (Some(start), Some(end)) => Some(TextRange::new(
                TextSize::try_from(start).unwrap(),
                TextSize::try_from(end).unwrap(),
            )),
            _ => None,
        }
    }

    /// Snapshots standalone formatting with the supplied parser and resolved formatter options.
    pub fn test_formatter<L: FormatLanguage + Clone>(
        &self,
        language: L,
        parse: impl Fn(&str) -> AnyParse,
    ) where
        L::SyntaxLanguage: 'static,
    {
        let options = language.options();
        let line_width = options.line_width().value() as usize;
        let normalize_line_endings = !options.line_ending().is_auto();
        self.test_standalone(language, parse, None, line_width, normalize_line_endings);
    }

    /// Loads fixture options before constructing the standalone parser and formatter.
    #[cfg(feature = "configuration")]
    pub fn test_formatter_with_config<L, P>(&self, configure: impl FnOnce(Configuration) -> (L, P))
    where
        L: FormatLanguage + Clone,
        L::SyntaxLanguage: 'static,
        P: Fn(&str) -> AnyParse,
    {
        let options_path = self.input_file().as_path().with_file_name("options.json");
        let fixture_options = read_fixture_options(options_path.as_path());
        let (configuration, raw) = match fixture_options {
            Some((configuration, raw)) => (configuration, Some(raw)),
            None => (Configuration::default(), None),
        };
        assert!(
            configuration.overrides.is_none(),
            "{options_path}: overrides require a workspace formatter test"
        );

        let (line_width, normalize_line_endings) = snapshot_options(&configuration);
        let (language, parse) = configure(configuration);
        self.test_standalone(
            language,
            parse,
            raw.as_deref(),
            line_width,
            normalize_line_endings,
        );
    }

    fn test_standalone<L: FormatLanguage + Clone>(
        &self,
        language: L,
        parse: impl Fn(&str) -> AnyParse,
        options_json: Option<&str>,
        line_width: usize,
        normalize_line_endings: bool,
    ) where
        L::SyntaxLanguage: 'static,
    {
        let parsed = parse(self.input_code());
        let syntax = parsed.syntax();
        let range = self.range();
        let printed = if let Some(range) = range {
            format_range(&syntax, range, language.clone()).expect("failed to format range")
        } else {
            let printed = format_node(&syntax, language.clone(), false)
                .expect("failed to format input")
                .print()
                .expect("failed to print formatted input");

            if !parsed.has_errors() {
                check_reformat(
                    &syntax,
                    printed.as_code(),
                    self.file_name(),
                    parse,
                    |node| format_node(node, language.clone(), false),
                )
                .unwrap_or_else(|error| panic!("{}: {error}", self.input_file()));
            }

            printed
        };

        self.assert_snapshot(
            &printed,
            self.output_code(&printed, range.is_some()),
            options_json,
            line_width,
            normalize_line_endings,
        );
    }

    fn output_code(&self, printed: &Printed, is_range_format: bool) -> String {
        if is_range_format {
            let range = printed
                .range()
                .expect("the result of format_range should have a range");
            let mut output_code = self.input_code().to_string();
            output_code.replace_range(Range::<usize>::from(range), printed.as_code());
            output_code
        } else {
            printed.as_code().to_string()
        }
    }

    fn assert_snapshot(
        &self,
        printed: &Printed,
        mut output_code: String,
        options_json: Option<&str>,
        line_width: usize,
        has_non_auto_line_ending: bool,
    ) {
        if has_non_auto_line_ending {
            output_code = output_code
                .replace("\r\n", "<CRLF>\n")
                .replace('\r', "<CR>\n");
        }

        let mut snapshot_builder =
            SnapshotBuilder::new(self.input_file().as_path()).with_input(self.input_code());

        if let Some(raw_json) = options_json {
            snapshot_builder = snapshot_builder.with_options_json(raw_json);
        }

        snapshot_builder
            .with_formatted(&output_code)
            .with_unimplemented(printed)
            .with_lines_exceeding_max_width(&output_code, line_width)
            .finish(&self.relative_file_name());
    }
}

#[cfg(feature = "configuration")]
fn read_fixture_options(path: &Utf8Path) -> Option<(Configuration, String)> {
    if !path.exists() {
        return None;
    }

    let content = BiomePath::new(path).get_buffer_from_file();
    let (options, diagnostics) = deserialize_from_str::<Configuration>(&content).consume();
    if !diagnostics.is_empty() {
        for diagnostic in diagnostics {
            println!("{:?}", print_diagnostic_to_string(&diagnostic));
        }
        panic!("{path}: configuration is invalid");
    }

    Some((options.unwrap_or_default(), content))
}

#[cfg(feature = "configuration")]
fn snapshot_options(configuration: &Configuration) -> (usize, bool) {
    let line_width = configuration
        .formatter
        .as_ref()
        .and_then(|formatter| formatter.line_width)
        .unwrap_or_default();
    let normalize_line_endings = configuration
        .formatter
        .as_ref()
        .and_then(|formatter| formatter.line_ending)
        .is_some_and(|line_ending| !line_ending.is_auto());
    (line_width.value() as usize, normalize_line_endings)
}

#[cfg(feature = "workspace")]
pub struct SpecSnapshot<'a> {
    test_file: SpecTestFile<'a>,
    test_directory: Utf8PathBuf,
    initial_configuration: Configuration,
    document_file_source: Option<DocumentFileSource>,
}

#[cfg(feature = "workspace")]
impl<'a> SpecSnapshot<'a> {
    pub fn new(
        test_file: SpecTestFile<'a>,
        test_directory: &str,
        initial_configuration: Configuration,
    ) -> Self {
        let test_directory = Utf8PathBuf::from(test_directory);
        SpecSnapshot {
            test_file,
            test_directory,
            initial_configuration,
            document_file_source: None,
        }
    }

    pub fn with_document_file_source(mut self, source: DocumentFileSource) -> Self {
        self.document_file_source = Some(source);
        self
    }

    pub fn test(self) {
        let input_file = self.test_file.input_file().as_path();
        let fs = MemoryFileSystem::default();
        let workspace = server(Arc::new(fs), None);

        // 1. Open project
        let OpenProjectResult { project_key } = workspace
            .open_project(OpenProjectParams {
                path: BiomePath::new(""),
                open_uninitialized: true,
            })
            .unwrap();

        // 2. Merge options.json, if present, on top of the initial configuration
        let mut configuration = self.initial_configuration;
        let options_path = self.test_directory.join("options.json");
        let (options_json_content, line_width, has_non_auto_line_ending) =
            if let Some((options, content)) = read_fixture_options(&options_path) {
                let (line_width, has_non_auto_line_ending) = snapshot_options(&options);
                configuration.merge_with(options);
                (Some(content), line_width, has_non_auto_line_ending)
            } else {
                (None, LineWidth::default().value() as usize, false)
            };

        // 3. Apply the configuration
        apply_configuration(workspace.as_ref(), project_key, configuration.clone());

        // 4. Open file with input content
        let file_path = BiomePath::new(input_file);
        workspace
            .open_file(OpenFileParams {
                project_key,
                path: file_path.clone(),
                content: FileContent::FromClient {
                    content: self.test_file.input_code().to_string(),
                    version: 0,
                },
                document_file_source: self.document_file_source,
                persist_node_cache: false,
                inline_config: None,
                editor_features: None,
            })
            .unwrap();
        // 5. Format — try without formatWithErrors first to detect parse errors
        let text_range = self.test_file.range();
        let is_range_format = text_range.is_some();

        let format_result = if let Some(range) = text_range {
            workspace.format_range(FormatRangeParams {
                project_key,
                path: file_path.clone(),
                range,
                inline_config: None,
            })
        } else {
            workspace.format_file(FormatFileParams {
                project_key,
                path: file_path.clone(),
                inline_config: None,
            })
        };

        let (printed, has_errors) = match format_result {
            Ok(printed) => (printed, false),
            Err(_) => {
                // File has parse errors — enable formatWithErrors and retry
                configuration.merge_with(Configuration {
                    formatter: Some(biome_configuration::formatter::FormatterConfiguration {
                        format_with_errors: Some(true.into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                });
                apply_configuration(workspace.as_ref(), project_key, configuration);

                let printed = if let Some(range) = text_range {
                    workspace
                        .format_range(FormatRangeParams {
                            project_key,
                            path: file_path.clone(),
                            range,
                            inline_config: None,
                        })
                        .expect("formatting range failed even with formatWithErrors")
                } else {
                    workspace
                        .format_file(FormatFileParams {
                            project_key,
                            path: file_path.clone(),
                            inline_config: None,
                        })
                        .expect("formatting failed even with formatWithErrors")
                };
                (printed, true)
            }
        };

        let output_code = self.test_file.output_code(&printed, is_range_format);

        // 6. Idempotency check (only for non-range, error-free files)
        if !is_range_format && !has_errors {
            // Get IR of original formatting
            let original_ir = workspace
                .get_formatter_ir(GetFormatterIRParams {
                    project_key,
                    path: file_path.clone(),
                })
                .ok();

            // Change file content to the formatted output
            workspace
                .change_file(ChangeFileParams {
                    project_key,
                    path: file_path.clone(),
                    content: output_code.clone(),
                    version: 1,
                    inline_config: None,
                    editor_features: None,
                })
                .unwrap();

            // Re-format and compare
            let re_printed = match workspace.format_file(FormatFileParams {
                project_key,
                path: file_path.clone(),
                inline_config: None,
            }) {
                Ok(printed) => printed,
                // The input has no syntax errors, so the output must have none.
                Err(error) => {
                    panic!("Formatter output can't be formatted again: {error:?}\n\n{output_code}")
                }
            };

            if re_printed.as_code() != output_code && !re_printed.as_code().is_empty() {
                // Show IR diff if available
                if let Some(original_ir) = &original_ir
                    && let Ok(reformat_ir) = workspace.get_formatter_ir(GetFormatterIRParams {
                        project_key,
                        path: file_path.clone(),
                    })
                {
                    let diff = similar_asserts::SimpleDiff::from_str(
                        original_ir,
                        &reformat_ir,
                        "input",
                        "output",
                    );
                    println!("{diff}");
                }

                similar_asserts::assert_eq!(
                    re_printed.as_code(),
                    output_code.as_str(),
                    "Formatter is not idempotent: re-formatting produced different output"
                );
            }
        }

        self.test_file.assert_snapshot(
            &printed,
            output_code,
            options_json_content.as_deref(),
            line_width,
            has_non_auto_line_ending,
        );
    }
}

/// Replaces the configuration of the project with `configuration`.
///
/// ## Panics
///
/// The workspace reports a diagnostic for the configuration.
#[cfg(feature = "workspace")]
fn apply_configuration(
    workspace: &dyn Workspace,
    project_key: ProjectKey,
    configuration: Configuration,
) {
    let result = workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(configuration))),
            inline_configuration: None,
        })
        .unwrap();
    assert!(
        result.diagnostics.is_empty(),
        "The configuration has diagnostics: {:?}",
        result.diagnostics
    );
}
