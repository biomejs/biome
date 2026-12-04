use super::{
    AnalyzerVisitorBuilder, AnalyzerVisitorResult, CodeActionsParams, DocumentFileSource,
    EditorCapabilities, EnabledForPath, ExtensionHandler, ParseResult, ProcessFixAll, ProcessLint,
    SearchCapabilities, format_on_type_noop, matches_on_type_char,
};
use crate::configuration::to_analyzer_rules_by_indices;
use crate::db::WorkspaceDb;
use crate::file_handlers::DebugCapabilities;
use crate::file_handlers::{
    AnalyzerCapabilities, Capabilities, FixAllParams, FixedFileResult, FormatterCapabilities,
    LintParams, LintResults, ParserCapabilities,
};
use crate::settings::{
    FormatSettings, LanguageListSettings, LanguageSettings, OverrideSettings, ServiceLanguage,
    Settings, SettingsIdentity, SettingsWithEditor, check_feature_activity,
    check_override_feature_activity, finalize_analyzer_options,
};
use crate::workspace::{CodeAction, GetSyntaxTreeResult, PatternId, PullActionsResult};
use crate::workspace::{FixFileMode, SearchQuery};
use crate::{WorkspaceError, extension_error};
use biome_analyze::options::PreferredQuote;
use biome_analyze::{
    ActionFilter, AnalysisFilter, AnalyzerConfiguration, AnalyzerOptions, AnalyzerPluginSlice,
    AnalyzerSignal, ControlFlow, EmbeddedSignalInspector, Never,
};
use biome_configuration::Configuration;
use biome_configuration::json::{
    JsonAllowCommentsEnabled, JsonAllowTrailingCommasEnabled, JsonAssistConfiguration,
    JsonAssistEnabled, JsonFormatterConfiguration, JsonFormatterEnabled, JsonLinterConfiguration,
    JsonLinterEnabled, JsonParserConfiguration,
};
use biome_deserialize::json::deserialize_from_json_ast;
use biome_formatter::rowan::Printed;
use biome_formatter::{
    BracketSpacing, DelimiterSpacing, Expand, FormatError, IndentStyle, IndentWidth, LineEnding,
    LineWidth, TrailingNewline,
};
use biome_fs::ManifestName;
use biome_fs::{BiomePath, ConfigName};
use biome_json_analyze::{JsonAnalyzeServices, analyze, analyze_snippet};
use biome_json_formatter::context::{JsonFormatOptions, TrailingCommas};
use biome_json_formatter::format_node;
use biome_json_parser::JsonParserOptions;
use biome_json_syntax::{JsonLanguage, JsonRoot, JsonSyntaxNode};
use biome_languages::JsonFileSource;
use biome_manifest::BiomeManifest;
use biome_parser::db::AnalyzedSource;
use biome_rowan::{AstNode, NodeCache, SyntaxKind};
use biome_rowan::{TextRange, TextSize, TokenAtOffset};
use camino::Utf8Path;
use std::borrow::Cow;
use tracing::{debug_span, error, instrument};

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct JsonFormatterSettings {
    pub line_ending: Option<LineEnding>,
    pub line_width: Option<LineWidth>,
    pub indent_width: Option<IndentWidth>,
    pub indent_style: Option<IndentStyle>,
    pub trailing_commas: Option<TrailingCommas>,
    pub expand: Option<Expand>,
    pub bracket_spacing: Option<BracketSpacing>,
    pub delimiter_spacing: Option<DelimiterSpacing>,
    pub enabled: Option<JsonFormatterEnabled>,
    pub trailing_newline: Option<TrailingNewline>,
}

impl From<JsonFormatterConfiguration> for JsonFormatterSettings {
    fn from(configuration: JsonFormatterConfiguration) -> Self {
        Self {
            line_ending: configuration.line_ending,
            line_width: configuration.line_width,
            indent_width: configuration.indent_width,
            indent_style: configuration.indent_style,
            trailing_commas: configuration.trailing_commas,
            expand: configuration.expand,
            bracket_spacing: configuration.bracket_spacing,
            delimiter_spacing: configuration.delimiter_spacing,
            enabled: configuration.enabled,
            trailing_newline: configuration.trailing_newline,
        }
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct JsonParserSettings {
    pub allow_comments: Option<JsonAllowCommentsEnabled>,
    pub allow_trailing_commas: Option<JsonAllowTrailingCommasEnabled>,
}

impl From<JsonParserConfiguration> for JsonParserSettings {
    fn from(configuration: JsonParserConfiguration) -> Self {
        Self {
            allow_comments: configuration.allow_comments,
            allow_trailing_commas: configuration.allow_trailing_commas,
        }
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct JsonLinterSettings {
    pub enabled: Option<JsonLinterEnabled>,
}

impl From<JsonLinterConfiguration> for JsonLinterSettings {
    fn from(configuration: JsonLinterConfiguration) -> Self {
        Self {
            enabled: configuration.enabled,
        }
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct JsonAssistSettings {
    pub enabled: Option<JsonAssistEnabled>,
}

impl From<JsonAssistConfiguration> for JsonAssistSettings {
    fn from(configuration: JsonAssistConfiguration) -> Self {
        Self {
            enabled: configuration.enabled,
        }
    }
}

#[salsa::interned]
struct JsonFormatOptionsInput {
    settings: SettingsIdentity,
    override_indices: Box<[usize]>,
    file_source: DocumentFileSource,
}

#[salsa::tracked(returns(clone))]
fn resolved_json_format_options<'db>(
    db: &'db dyn salsa::Database,
    input: JsonFormatOptionsInput<'db>,
) -> JsonFormatOptions {
    input
        .settings(db)
        .as_ref()
        .format_options::<JsonLanguage>(input.override_indices(db), input.file_source(db))
}

#[salsa::interned]
struct JsonAnalyzerOptionsInput {
    settings: SettingsIdentity,
    override_indices: Box<[usize]>,
    file_source: DocumentFileSource,
}

#[salsa::tracked(returns(clone))]
fn resolved_json_analyzer_options<'db>(
    db: &'db dyn salsa::Database,
    input: JsonAnalyzerOptionsInput<'db>,
) -> AnalyzerOptions {
    input
        .settings(db)
        .as_ref()
        .analyzer_options::<JsonLanguage>(input.override_indices(db), input.file_source(db))
}

impl ServiceLanguage for JsonLanguage {
    type FormatterSettings = JsonFormatterSettings;
    type LinterSettings = JsonLinterSettings;
    type AssistSettings = JsonAssistSettings;
    type FormatOptions = JsonFormatOptions;
    type ParserSettings = JsonParserSettings;
    type ParserOptions = JsonParserOptions;
    type EnvironmentSettings = ();

    fn lookup_settings(language: &LanguageListSettings) -> &LanguageSettings<Self> {
        &language.json
    }

    fn resolve_environment(_settings: &Settings) -> Option<&Self::EnvironmentSettings> {
        None
    }

    fn resolve_parse_options(
        overrides: &OverrideSettings,
        language: &Self::ParserSettings,
        path: &BiomePath,
        file_source: &DocumentFileSource,
    ) -> Self::ParserOptions {
        if path.ends_with(ConfigName::biome_jsonc()) {
            JsonParserOptions::default()
                .with_allow_comments()
                .with_allow_trailing_commas()
        } else {
            let optional_json_file_source = file_source.to_json_file_source();
            let mut options = JsonParserOptions {
                allow_comments: language.allow_comments.map_or_else(
                    || optional_json_file_source.is_some_and(|x| x.allow_comments()),
                    |value| value.value(),
                ),
                allow_trailing_commas: language.allow_trailing_commas.map_or_else(
                    || optional_json_file_source.is_some_and(|x| x.allow_trailing_commas()),
                    |value| value.value(),
                ),
            };

            overrides.apply_override_json_parser_options(path.as_path(), &mut options);

            options
        }
    }

    fn resolve_parse_options_by_indices(
        overrides: &OverrideSettings,
        language: &Self::ParserSettings,
        override_indices: &[usize],
        file_source: &DocumentFileSource,
    ) -> Self::ParserOptions {
        let optional_json_file_source = file_source.to_json_file_source();
        let mut options = JsonParserOptions {
            allow_comments: language.allow_comments.map_or_else(
                || optional_json_file_source.is_some_and(|x| x.allow_comments()),
                |value| value.value(),
            ),
            allow_trailing_commas: language.allow_trailing_commas.map_or_else(
                || optional_json_file_source.is_some_and(|x| x.allow_trailing_commas()),
                |value| value.value(),
            ),
        };

        overrides.apply_override_json_parser_options_by_indices(override_indices, &mut options);

        options
    }

    fn resolve_format_options(
        global: &FormatSettings,
        overrides: &OverrideSettings,
        language: &JsonFormatterSettings,
        override_indices: &[usize],
        file_source: &DocumentFileSource,
    ) -> Self::FormatOptions {
        let json = file_source
            .to_json_file_source()
            .unwrap_or_else(JsonFileSource::json);
        let indent_style = language
            .indent_style
            .or(global.indent_style)
            .unwrap_or_default();
        let line_width = language
            .line_width
            .or(global.line_width)
            .unwrap_or_default();
        let indent_width = language
            .indent_width
            .or(global.indent_width)
            .unwrap_or_default();
        let trailing_newline = language
            .trailing_newline
            .or(global.trailing_newline)
            .unwrap_or_default();
        let line_ending = language
            .line_ending
            .or(global.line_ending)
            .unwrap_or_default();

        // Biome's strict JSON configuration loader rejects trailing commas.
        let trailing_commas = if json.kind().is_biome_json() && !json.allow_trailing_commas() {
            TrailingCommas::None
        } else {
            language.trailing_commas.unwrap_or_default()
        };
        let expand_lists = language.expand.or(global.expand).unwrap_or_else(|| {
            if json.kind().is_package_json() {
                Expand::Always
            } else {
                Expand::default()
            }
        });
        let bracket_spacing = language
            .bracket_spacing
            .or(global.bracket_spacing)
            .unwrap_or_default();
        let delimiter_spacing = language
            .delimiter_spacing
            .or(global.delimiter_spacing)
            .unwrap_or_default();

        let mut options = JsonFormatOptions::new()
            .with_line_ending(line_ending)
            .with_indent_style(indent_style)
            .with_indent_width(indent_width)
            .with_line_width(line_width)
            .with_trailing_commas(trailing_commas)
            .with_expand(expand_lists)
            .with_bracket_spacing(bracket_spacing)
            .with_delimiter_spacing(delimiter_spacing)
            .with_trailing_newline(trailing_newline);

        overrides.apply_override_json_format_options_by_indices(override_indices, &mut options);

        options
    }

    fn resolve_analyzer_options(
        settings: &Settings,
        _language: &Self::LinterSettings,
        _environment: Option<&Self::EnvironmentSettings>,
        override_indices: &[usize],
        _file_source: &DocumentFileSource,
    ) -> AnalyzerOptions {
        let configuration = AnalyzerConfiguration::default()
            .with_rules(to_analyzer_rules_by_indices(settings, override_indices))
            .with_preferred_quote(PreferredQuote::Double);
        AnalyzerOptions::default().with_configuration(configuration)
    }

    fn linter_enabled_for_file_path(settings: &Settings, path: &Utf8Path) -> bool {
        let overrides_activity =
            settings
                .override_settings
                .patterns
                .iter()
                .rev()
                .find_map(|pattern| {
                    check_override_feature_activity(
                        pattern.languages.json.linter.enabled,
                        pattern.linter.enabled,
                    )
                    .filter(|_| {
                        // Then check whether the path satisfies
                        pattern.is_file_included(path)
                    })
                });

        overrides_activity
            .or(check_feature_activity(
                settings.languages.json.linter.enabled,
                settings.linter.enabled,
            ))
            .unwrap_or_default()
            .into()
    }

    fn formatter_enabled_for_file_path(settings: &Settings, path: &Utf8Path) -> bool {
        let overrides_activity =
            settings
                .override_settings
                .patterns
                .iter()
                .rev()
                .find_map(|pattern| {
                    check_override_feature_activity(
                        pattern.languages.json.formatter.enabled,
                        pattern.formatter.enabled,
                    )
                    .filter(|_| {
                        // Then check whether the path satisfies
                        pattern.is_file_included(path)
                    })
                });

        overrides_activity
            .or(check_feature_activity(
                settings.languages.json.formatter.enabled,
                settings.formatter.enabled,
            ))
            .unwrap_or_default()
            .into()
    }

    fn formatter_enabled_by_indices(settings: &Settings, override_indices: &[usize]) -> bool {
        let overrides_activity = settings
            .override_settings
            .patterns_by_indices(override_indices)
            .rev()
            .find_map(|pattern| {
                check_override_feature_activity(
                    pattern.languages.json.formatter.enabled,
                    pattern.formatter.enabled,
                )
            });

        overrides_activity
            .or(check_feature_activity(
                settings.languages.json.formatter.enabled,
                settings.formatter.enabled,
            ))
            .unwrap_or_default()
            .into()
    }

    fn assist_enabled_for_file_path(settings: &Settings, path: &Utf8Path) -> bool {
        let overrides_activity =
            settings
                .override_settings
                .patterns
                .iter()
                .rev()
                .find_map(|pattern| {
                    check_override_feature_activity(
                        pattern.languages.json.assist.enabled,
                        pattern.assist.enabled,
                    )
                    .filter(|_| {
                        // Then check whether the path satisfies
                        pattern.is_file_included(path)
                    })
                });

        overrides_activity
            .or(check_feature_activity(
                settings.languages.json.assist.enabled,
                settings.assist.enabled,
            ))
            .unwrap_or_default()
            .into()
    }
}

pub(in crate::file_handlers) fn resolve_format_options(
    source: &DocumentFileSource,
    settings: &SettingsWithEditor,
    workspace_db: &WorkspaceDb,
) -> JsonFormatOptions {
    let query = settings.query();
    if query.inline_settings().is_some() {
        return settings.format_options::<JsonLanguage>(source);
    }
    let selected_settings = query
        .selection()
        .selected_settings(workspace_db, query.project());
    let query_db = workspace_db.settings_query_db();
    let input = JsonFormatOptionsInput::new(
        &query_db,
        selected_settings,
        query.override_indices(),
        *source,
    );
    resolved_json_format_options(&query_db, input)
}

fn resolve_analyzer_options(
    path: &BiomePath,
    working_directory: Option<&Utf8Path>,
    source: &DocumentFileSource,
    suppression_reason: Option<&str>,
    settings: &SettingsWithEditor,
    workspace_db: &WorkspaceDb,
) -> AnalyzerOptions {
    let query = settings.query();
    let options = if query.inline_settings().is_some() {
        settings.analyzer_options::<JsonLanguage>(source)
    } else {
        let selected_settings = query
            .selection()
            .selected_settings(workspace_db, query.project());
        let query_db = workspace_db.settings_query_db();
        let input = JsonAnalyzerOptionsInput::new(
            &query_db,
            selected_settings,
            query.override_indices(),
            *source,
        );
        resolved_json_analyzer_options(&query_db, input)
    };
    finalize_analyzer_options(options, path, working_directory, suppression_reason)
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct JsonFileHandler;

impl ExtensionHandler for JsonFileHandler {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            enabled_for_path: EnabledForPath {
                formatter: Some(formatter_enabled),
                search: Some(search_enabled),
                assist: Some(assist_enabled),
                linter: Some(linter_enabled),
                embedded_formatter: None,
                embedded_linter: None,
                embedded_assist: None,
            },
            parser: ParserCapabilities {
                parse: Some(parse),
                parse_embedded_nodes: None,
            },
            debug: DebugCapabilities {
                debug_syntax_tree: Some(debug_syntax_tree),
                debug_control_flow: None,
                debug_formatter_ir: Some(debug_formatter_ir),
                debug_type_info: None,
                debug_registered_types: None,
                debug_semantic_model: None,
            },
            analyzer: AnalyzerCapabilities {
                lint: Some(lint),
                code_actions: Some(code_actions),
                rename: None,
                fix_all: Some(fix_all),
                update_snippets: None,
                fix_all_snippets: None,
                pull_diagnostics_and_actions: None,
            },
            formatter: FormatterCapabilities {
                format: Some(format),
                format_range: Some(format_range),
                format_on_type: Some(format_on_type),
                format_embedded: None,
            },
            search: SearchCapabilities {
                search: Some(search),
            },
            editors: EditorCapabilities {
                resolve_binding: None,
                resolve_definition: None,
            },
        }
    }
}

fn formatter_enabled(path: &Utf8Path, settings: &SettingsWithEditor) -> bool {
    settings.formatter_enabled_for_file_path::<JsonLanguage>(path)
}

fn linter_enabled(path: &Utf8Path, settings: &SettingsWithEditor) -> bool {
    settings.linter_enabled_for_file_path::<JsonLanguage>(path)
}

fn assist_enabled(path: &Utf8Path, settings: &SettingsWithEditor) -> bool {
    settings.assist_enabled_for_file_path::<JsonLanguage>(path)
}

fn search_enabled(_path: &Utf8Path, _settings: &SettingsWithEditor) -> bool {
    true
}

fn parse(
    biome_path: &BiomePath,
    file_source: DocumentFileSource,
    text: &str,
    settings: &SettingsWithEditor,
    cache: &mut NodeCache,
) -> ParseResult {
    let options = settings.parse_options::<JsonLanguage>(biome_path, &file_source);

    let parse = biome_json_parser::parse_json_with_cache(text, cache, options);

    ParseResult {
        any_parse: parse.into(),
        language: Some(file_source),
    }
}

fn debug_syntax_tree(
    _biome_path: &BiomePath,
    parse: AnalyzedSource,
    workspace_db: WorkspaceDb,
) -> GetSyntaxTreeResult {
    let syntax: JsonSyntaxNode = parse.syntax(&workspace_db);
    let tree: JsonRoot = parse.tree(&workspace_db);
    GetSyntaxTreeResult {
        cst: format!("{syntax:#?}"),
        ast: format!("{tree:#?}"),
    }
}

fn debug_formatter_ir(
    document_file_source: &DocumentFileSource,
    parse: AnalyzedSource,
    settings: &SettingsWithEditor,
    workspace_db: WorkspaceDb,
) -> Result<String, WorkspaceError> {
    let options = resolve_format_options(document_file_source, settings, &workspace_db);

    let tree = parse.syntax(&workspace_db);
    let formatted = format_node(options, &tree)?;

    let root_element = formatted.into_document();
    Ok(root_element.to_string())
}

#[tracing::instrument(level = "debug", skip(parse, settings, workspace_db))]
fn format(
    document_file_source: &DocumentFileSource,
    parse: super::ParsedOrigin,
    settings: &SettingsWithEditor,
    workspace_db: WorkspaceDb,
) -> Result<Printed, WorkspaceError> {
    let options = resolve_format_options(document_file_source, settings, &workspace_db);

    let tree = parse.syntax(&workspace_db);
    let formatted = format_node(options, &tree)?;

    match formatted.print() {
        Ok(printed) => Ok(printed),
        Err(error) => Err(WorkspaceError::FormatError(error.into())),
    }
}

fn format_range(
    document_file_source: &DocumentFileSource,
    parse: AnalyzedSource,
    settings: &SettingsWithEditor,
    range: TextRange,
    workspace_db: WorkspaceDb,
) -> Result<Printed, WorkspaceError> {
    let options = resolve_format_options(document_file_source, settings, &workspace_db);

    let tree = parse.syntax(&workspace_db);
    let printed = biome_json_formatter::format_range(options, &tree, range)?;
    Ok(printed)
}

fn format_on_type(
    document_file_source: &DocumentFileSource,
    parse: AnalyzedSource,
    settings: &SettingsWithEditor,
    offset: TextSize,
    workspace_db: WorkspaceDb,
) -> Result<Printed, WorkspaceError> {
    let options = resolve_format_options(document_file_source, settings, &workspace_db);

    let tree = parse.syntax(&workspace_db);

    let range = tree.text_range_with_trivia();
    if offset < range.start() || offset > range.end() {
        return Err(WorkspaceError::FormatError(FormatError::RangeError {
            input: TextRange::at(offset, TextSize::from(0)),
            tree: range,
        }));
    }

    let token = match tree.token_at_offset(offset) {
        // File is empty, do nothing
        TokenAtOffset::None => panic!("empty file"),
        TokenAtOffset::Single(token) => token,
        // The cursor should be right after the closing character that was just typed,
        // select the previous token as the correct one
        TokenAtOffset::Between(token, _) => token,
    };

    if token.text_trimmed_range().end() != offset {
        return Ok(format_on_type_noop(offset));
    }

    if !matches_on_type_char(token.text_trimmed()) {
        return Ok(format_on_type_noop(offset));
    }

    let root_node = match token.parent() {
        Some(node) => node,
        None => panic!("found a token with no parent"),
    };

    if root_node
        .ancestors()
        .any(|node: JsonSyntaxNode| node.kind().is_bogus())
    {
        return Ok(format_on_type_noop(offset));
    }

    let printed =
        biome_json_formatter::format_range(options, &tree, root_node.text_trimmed_range())?;
    Ok(printed)
}

fn lint(params: LintParams) -> LintResults {
    lint_with_inspector(&params, None)
}

pub(super) fn lint_with_inspector(
    params: &LintParams,
    inspector: Option<biome_analyze::EmbeddedSignalInspector<'_, '_>>,
) -> LintResults {
    let _ = debug_span!("Linting JSON file", path =? params.path, language =? params.language)
        .entered();
    let Some(file_source) = params
        .language
        .to_json_file_source()
        .or(JsonFileSource::try_from(params.path.as_path()).ok())
    else {
        return LintResults::default();
    };
    let root: JsonRoot = params.parsed_source.tree(&params.workspace_db);

    let analyzer_options = resolve_analyzer_options(
        params.path,
        params.working_directory,
        &params.language,
        params.suppression_reason.as_deref(),
        params.settings,
        &params.workspace_db,
    );

    let AnalyzerVisitorResult {
        enabled_rules,
        disabled_rules,
        analyzer_options,
        ..
    } = AnalyzerVisitorBuilder::new(params.settings, &params.workspace_db, analyzer_options)
        .with_only(params.only)
        .with_skip(params.skip)
        .with_path(params.path.as_path())
        .with_enabled_selectors(params.enabled_selectors)
        .with_project_layout(params.project_layout.clone())
        .finish();

    let filter = AnalysisFilter {
        categories: params.categories,
        enabled_rules: Some(enabled_rules.as_slice()),
        disabled_rules: &disabled_rules,
        range: None,
    };

    let mut process_lint = ProcessLint::new(params);
    let services = JsonAnalyzeServices {
        file_source,
        configuration_provider: params.settings.configuration_provider(),
        project_layout: Some(params.project_layout.clone()),
    };
    let (_, analyze_diagnostics) = match inspector {
        Some(inspector) => analyze_snippet(
            &root,
            filter,
            &analyzer_options,
            services,
            &params.plugins,
            inspector,
            |signal| process_lint.process_signal(signal),
        ),
        None => analyze(
            &root,
            filter,
            &analyzer_options,
            services,
            &params.plugins,
            |signal| process_lint.process_signal(signal),
        ),
    };

    let mut diagnostics = params.parsed_source.serde_diagnostics(&params.workspace_db);
    // if we're parsing the `biome.json` file, we deserialize it, so we can emit diagnostics for
    // malformed configuration
    if ConfigName::is_manifest_file(params.path.as_path()) {
        let deserialized = deserialize_from_json_ast::<Configuration>(&root, "");
        diagnostics.extend(
            deserialized
                .into_diagnostics()
                .into_iter()
                .map(biome_diagnostics::serde::Diagnostic::new)
                .collect::<Vec<_>>(),
        );
    }

    // if we're parsing the `biome-manifest.json` file, we deserialize it, so we can emit diagnostics for
    // malformed configuration
    if ManifestName::is_manifest_file(params.path.as_path()) {
        let deserialized = deserialize_from_json_ast::<BiomeManifest>(&root, "");
        diagnostics.extend(
            deserialized
                .into_diagnostics()
                .into_iter()
                .map(biome_diagnostics::serde::Diagnostic::new)
                .collect::<Vec<_>>(),
        );
    }

    process_lint.into_result(diagnostics, analyze_diagnostics)
}

fn code_actions(params: CodeActionsParams) -> PullActionsResult {
    let CodeActionsParams {
        parsed_source,
        range,
        settings,
        path,
        workspace_db,
        project_layout,
        language,
        skip,
        only,
        enabled_rules: rules,
        suppression_reason,
        plugins,
        categories,
        working_directory,
        compute_actions,
    } = params;

    let _ = debug_span!("Code actions JSON",  range =? range, path =? path).entered();
    let tree: JsonRoot = parsed_source.tree(&workspace_db);
    let analyzer_options = resolve_analyzer_options(
        path,
        working_directory,
        &language,
        suppression_reason.as_deref(),
        settings,
        &workspace_db,
    );
    let mut actions = Vec::new();
    let project_layout_for_services = project_layout.clone();
    let AnalyzerVisitorResult {
        enabled_rules,
        disabled_rules,
        analyzer_options,
        ..
    } = AnalyzerVisitorBuilder::new(settings, &workspace_db, analyzer_options)
        .with_only(only)
        .with_skip(skip)
        .with_path(path.as_path())
        .with_enabled_selectors(rules)
        .with_project_layout(project_layout)
        .finish();

    let filter = AnalysisFilter {
        categories,
        enabled_rules: Some(enabled_rules.as_slice()),
        disabled_rules: &disabled_rules,
        range,
    };

    let Some(file_source) = language.to_json_file_source() else {
        error!("Could not determine the file source of the file");
        return PullActionsResult { actions: vec![] };
    };
    let action_offset = parsed_source.diagnostic_offset();
    let services = JsonAnalyzeServices {
        file_source,
        configuration_provider: settings.configuration_provider(),
        project_layout: Some(project_layout_for_services),
    };
    analyze(
        &tree,
        filter,
        &analyzer_options,
        services,
        &plugins,
        |signal| {
            if compute_actions {
                actions.extend(
                    signal
                        .actions(ActionFilter::all())
                        .into_code_action_iter()
                        .map(|item| CodeAction {
                            category: item.category.clone(),
                            rule_name: item
                                .rule_name
                                .map(|(group, name)| (Cow::Borrowed(group), Cow::Borrowed(name))),
                            applicability: Some(item.suggestion.applicability),
                            suggestion: Some(item.suggestion),
                            offset: action_offset,
                        }),
                );
            } else {
                actions.extend(signal.actions_metadata().into_iter().map(|meta| {
                    CodeAction {
                        category: meta.category,
                        rule_name: meta
                            .rule_name
                            .map(|(g, r)| (Cow::Borrowed(g), Cow::Borrowed(r))),
                        applicability: Some(meta.applicability),
                        suggestion: None,
                        offset: action_offset,
                    }
                }));
            }

            ControlFlow::<Never>::Continue(())
        },
    );

    PullActionsResult { actions }
}

#[instrument(level = "debug", skip_all)]
fn fix_all(params: FixAllParams) -> Result<Option<FixedFileResult>, WorkspaceError> {
    fix_all_with_inspector(params, None)
}

/// Fixes JSON. When `inspector` is set, the JSON is embedded in another file,
/// whose ignore comments can also apply to the findings.
///
/// With `inspector`, the fixes of at most one rule are applied. The caller
/// writes them back into the file, reads the file again, and calls this
/// function until it applies no fix.
pub(super) fn fix_all_with_inspector(
    params: FixAllParams,
    mut inspector: Option<EmbeddedSignalInspector<'_, '_>>,
) -> Result<Option<FixedFileResult>, WorkspaceError> {
    let mut tree: JsonRoot = params.parsed_source.tree(&params.workspace_db);

    let analyzer_options = resolve_analyzer_options(
        params.biome_path,
        params.working_directory,
        &params.document_file_source,
        params.suppression_reason.as_deref(),
        params.settings,
        &params.workspace_db,
    );
    let AnalyzerVisitorResult {
        enabled_rules,
        disabled_rules,
        analyzer_options,
        fixable_rules,
    } = AnalyzerVisitorBuilder::new(params.settings, &params.workspace_db, analyzer_options)
        .with_only(params.only)
        .with_skip(params.skip)
        .with_path(params.biome_path.as_path())
        .with_enabled_selectors(params.enabled_rules)
        .with_project_layout(params.project_layout.clone())
        .finish();

    let filter = AnalysisFilter {
        categories: params.rule_categories,
        enabled_rules: Some(enabled_rules.as_slice()),
        disabled_rules: &disabled_rules,
        range: None,
    };

    let Some(file_source) = params
        .document_file_source
        .to_json_file_source()
        .or(JsonFileSource::try_from(params.biome_path.as_path()).ok())
    else {
        return Err(extension_error(params.biome_path));
    };

    let mut process_fix_all =
        ProcessFixAll::new(&params, tree.syntax().text_range_with_trivia().len().into());

    if matches!(params.fix_file_mode, FixFileMode::ApplySuppressions) {
        loop {
            // A fix moves the code, so the ignore comments of the containing
            // file no longer line up with it.
            if inspector.is_some() && process_fix_all.has_fixes() {
                return Ok(Some(
                    process_fix_all.finish(tree.syntax().as_send().unwrap()),
                ));
            }
            let services = JsonAnalyzeServices {
                file_source,
                configuration_provider: params.settings.configuration_provider(),
                project_layout: Some(params.project_layout.clone()),
            };
            let mut pending_actions = Vec::new();

            let (_, _) = analyze_for_fix(
                &tree,
                filter,
                &analyzer_options,
                services,
                &params.plugins,
                inspector.as_mut().map(EmbeddedSignalInspector::reborrow),
                |signal| {
                    if params.collect_final_diagnostics {
                        process_fix_all.collect_signal(signal, &mut pending_actions)
                    } else {
                        process_fix_all.collect_signal_fixes_only(signal, &mut pending_actions)
                    }
                },
            );

            let result = process_fix_all.process_batch_actions(pending_actions, |root| {
                tree = match JsonRoot::cast(root) {
                    Some(tree) => tree,
                    None => return None,
                };
                Some(tree.syntax().text_range_with_trivia().len().into())
            })?;

            if result.is_none() {
                return Ok(Some(
                    process_fix_all.finish(tree.syntax().as_send().unwrap()),
                ));
            }
        }
    }

    // Phase 1: fix loop with fixable-only rules
    let fixable_filter = AnalysisFilter {
        categories: params.rule_categories,
        enabled_rules: Some(fixable_rules.as_slice()),
        disabled_rules: &disabled_rules,
        range: None,
    };

    loop {
        // A fix moves the code, so the ignore comments of the containing file
        // no longer line up with it.
        if inspector.is_some() && process_fix_all.has_fixes() {
            return Ok(Some(
                process_fix_all.finish(tree.syntax().as_send().unwrap()),
            ));
        }
        let services = JsonAnalyzeServices {
            file_source,
            configuration_provider: params.settings.configuration_provider(),
            project_layout: Some(params.project_layout.clone()),
        };
        let mut pending_actions = Vec::new();

        let (_, _) = analyze_for_fix(
            &tree,
            fixable_filter,
            &analyzer_options,
            services,
            &params.plugins,
            inspector.as_mut().map(EmbeddedSignalInspector::reborrow),
            |signal| process_fix_all.collect_signal_fixes_only(signal, &mut pending_actions),
        );

        let mut plugin_text_edit = None;
        pending_actions.retain_mut(|action| {
            if let Some(text_edit) = action.text_edit.take() {
                plugin_text_edit.get_or_insert(text_edit);
                false
            } else {
                true
            }
        });
        let result = process_fix_all.process_batch_actions(pending_actions, |root| {
            tree = match JsonRoot::cast(root) {
                Some(tree) => tree,
                None => return None,
            };
            Some(tree.syntax().text_range_with_trivia().len().into())
        })?;

        if result.is_none() {
            if let Some(plugin_text_edit) = plugin_text_edit {
                let new_text = {
                    let current_text = tree.syntax().to_string();
                    process_fix_all.apply_plugin_text_edit(plugin_text_edit, &current_text)?
                };
                if let Some(new_text) = new_text {
                    let options = params.settings.parse_options::<JsonLanguage>(
                        params.biome_path,
                        &params.document_file_source,
                    );
                    let parse = biome_json_parser::parse_json(&new_text, options);
                    tree = parse.tree();
                    continue;
                }
            }

            break;
        }
    }

    // Phase 2: all rules for final diagnostics
    if params.collect_final_diagnostics {
        let services = JsonAnalyzeServices {
            file_source,
            configuration_provider: params.settings.configuration_provider(),
            project_layout: Some(params.project_layout.clone()),
        };

        let (_, _) = analyze_for_fix(
            &tree,
            filter,
            &analyzer_options,
            services,
            &params.plugins,
            inspector,
            |signal| process_fix_all.collect_diagnostic_only(signal),
        );
    }

    Ok(Some(
        process_fix_all.finish(tree.syntax().as_send().unwrap()),
    ))
}

/// Analyzes `root` to fix it. When `inspector` is set, `root` is embedded in
/// another file, whose ignore comments can also apply to the findings.
fn analyze_for_fix<'a, F, B>(
    root: &JsonRoot,
    filter: AnalysisFilter,
    options: &'a AnalyzerOptions,
    services: JsonAnalyzeServices,
    plugins: AnalyzerPluginSlice<'a>,
    inspector: Option<EmbeddedSignalInspector<'_, '_>>,
    emit_signal: F,
) -> (Option<B>, Vec<biome_diagnostics::Error>)
where
    F: FnMut(&dyn AnalyzerSignal<JsonLanguage>) -> ControlFlow<B> + 'a,
    B: 'a,
{
    match inspector {
        Some(inspector) => analyze_snippet(
            root,
            filter,
            options,
            services,
            plugins,
            inspector,
            emit_signal,
        ),
        None => analyze(root, filter, options, services, plugins, emit_signal),
    }
}

fn search(
    path: &BiomePath,
    document: &DocumentFileSource,
    parsed: AnalyzedSource,
    provider: &dyn SearchQuery,
    settings: &SettingsWithEditor,
    pattern_id: PatternId,
    workspace_db: WorkspaceDb,
) -> Result<Vec<TextRange>, WorkspaceError> {
    let any_parse = parsed.any_parse(&workspace_db);
    provider.search(path, document, any_parse.clone(), settings, pattern_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_json_source_uses_default_json_format_options() {
        let global = FormatSettings::default();
        let overrides = OverrideSettings::default();
        let language = JsonFormatterSettings::default();
        let expected = JsonLanguage::resolve_format_options(
            &global,
            &overrides,
            &language,
            &[],
            &JsonFileSource::json().into(),
        );

        let actual = JsonLanguage::resolve_format_options(
            &global,
            &overrides,
            &language,
            &[],
            &DocumentFileSource::Unknown,
        );

        assert_eq!(actual, expected);
    }
}
