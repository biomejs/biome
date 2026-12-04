use super::{
    AnalyzerVisitorBuilder, AnalyzerVisitorResult, CodeActionsParams, DocumentFileSource,
    EditorCapabilities, EnabledForPath, ExtensionHandler, FixAllParams, FixedFileResult,
    LintParams, LintResults, ParseResult, ProcessFixAll, ProcessLint, SearchCapabilities,
    format_on_type_noop, matches_on_type_char,
};
use crate::WorkspaceError;
use crate::configuration::to_analyzer_rules_by_indices;
use crate::db::WorkspaceDb;
use crate::file_handlers::DebugCapabilities;
use crate::file_handlers::{
    AnalyzerCapabilities, Capabilities, FormatterCapabilities, ParserCapabilities,
};
use crate::settings::{
    FormatSettings, LanguageListSettings, LanguageSettings, OverrideSettings, ServiceLanguage,
    Settings, SettingsIdentity, SettingsWithEditor, check_feature_activity,
    check_override_feature_activity, finalize_analyzer_options,
};
use crate::workspace::FixFileMode;
use crate::workspace::{CodeAction, GetSyntaxTreeResult, PullActionsResult};
use biome_analyze::{
    ActionFilter, AnalysisFilter, AnalyzerConfiguration, AnalyzerOptions, AnalyzerSignal,
    ControlFlow, EmbeddedSignalInspector, Never,
};
use biome_configuration::graphql::{
    GraphqlAssistConfiguration, GraphqlAssistEnabled, GraphqlFormatterConfiguration,
    GraphqlFormatterEnabled, GraphqlLinterConfiguration, GraphqlLinterEnabled,
};
use biome_formatter::rowan::Printed;
use biome_formatter::{
    BracketSpacing, FormatError, IndentStyle, IndentWidth, LineEnding, LineWidth, QuoteStyle,
    TrailingNewline,
};
use biome_fs::BiomePath;
use biome_graphql_analyze::{analyze, analyze_snippet};
use biome_graphql_formatter::context::GraphqlFormatOptions;
use biome_graphql_formatter::format_node;
use biome_graphql_parser::parse_graphql_with_cache;
use biome_graphql_syntax::{
    GraphqlLanguage, GraphqlRoot, GraphqlSyntaxKind, GraphqlSyntaxNode, TextRange, TextSize,
};
use biome_parser::db::AnalyzedSource;
use biome_rowan::{AstNode, NodeCache, SyntaxKind, TokenAtOffset};
use camino::Utf8Path;
use std::borrow::Cow;
use tracing::{debug_span, info, trace_span};

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct GraphqlFormatterSettings {
    pub line_ending: Option<LineEnding>,
    pub line_width: Option<LineWidth>,
    pub indent_width: Option<IndentWidth>,
    pub indent_style: Option<IndentStyle>,
    pub quote_style: Option<QuoteStyle>,
    pub bracket_spacing: Option<BracketSpacing>,
    pub enabled: Option<GraphqlFormatterEnabled>,
    pub trailing_newline: Option<TrailingNewline>,
}

impl From<GraphqlFormatterConfiguration> for GraphqlFormatterSettings {
    fn from(configuration: GraphqlFormatterConfiguration) -> Self {
        Self {
            line_ending: configuration.line_ending,
            line_width: configuration.line_width,
            indent_width: configuration.indent_width,
            indent_style: configuration.indent_style,
            quote_style: configuration.quote_style,
            bracket_spacing: configuration.bracket_spacing,
            enabled: configuration.enabled,
            trailing_newline: configuration.trailing_newline,
        }
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct GraphqlLinterSettings {
    pub enabled: Option<GraphqlLinterEnabled>,
}

impl From<GraphqlLinterConfiguration> for GraphqlLinterSettings {
    fn from(configuration: GraphqlLinterConfiguration) -> Self {
        Self {
            enabled: configuration.enabled,
        }
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct GraphqlAssistSettings {
    pub enabled: Option<GraphqlAssistEnabled>,
}

impl From<GraphqlAssistConfiguration> for GraphqlAssistSettings {
    fn from(configuration: GraphqlAssistConfiguration) -> Self {
        Self {
            enabled: configuration.enabled,
        }
    }
}

#[salsa::interned]
struct GraphqlFormatOptionsInput {
    settings: SettingsIdentity,
    override_indices: Box<[usize]>,
    file_source: DocumentFileSource,
}

#[salsa::tracked(returns(clone))]
fn resolved_graphql_format_options<'db>(
    db: &'db dyn salsa::Database,
    input: GraphqlFormatOptionsInput<'db>,
) -> GraphqlFormatOptions {
    input
        .settings(db)
        .as_ref()
        .format_options::<GraphqlLanguage>(input.override_indices(db), input.file_source(db))
}

#[salsa::interned]
struct GraphqlAnalyzerOptionsInput {
    settings: SettingsIdentity,
    override_indices: Box<[usize]>,
    file_source: DocumentFileSource,
}

#[salsa::tracked(returns(clone))]
fn resolved_graphql_analyzer_options<'db>(
    db: &'db dyn salsa::Database,
    input: GraphqlAnalyzerOptionsInput<'db>,
) -> AnalyzerOptions {
    input
        .settings(db)
        .as_ref()
        .analyzer_options::<GraphqlLanguage>(input.override_indices(db), input.file_source(db))
}

pub(in crate::file_handlers) fn resolve_format_options(
    source: &DocumentFileSource,
    settings: &SettingsWithEditor,
    workspace_db: &WorkspaceDb,
) -> GraphqlFormatOptions {
    let query = settings.query();
    if query.inline_settings().is_some() {
        return settings.format_options::<GraphqlLanguage>(source);
    }
    let selected_settings = query
        .selection()
        .selected_settings(workspace_db, query.project());
    let query_db = workspace_db.settings_query_db();
    let input = GraphqlFormatOptionsInput::new(
        &query_db,
        selected_settings,
        query.override_indices(),
        *source,
    );
    resolved_graphql_format_options(&query_db, input)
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
        settings.analyzer_options::<GraphqlLanguage>(source)
    } else {
        let selected_settings = query
            .selection()
            .selected_settings(workspace_db, query.project());
        let query_db = workspace_db.settings_query_db();
        let input = GraphqlAnalyzerOptionsInput::new(
            &query_db,
            selected_settings,
            query.override_indices(),
            *source,
        );
        resolved_graphql_analyzer_options(&query_db, input)
    };
    finalize_analyzer_options(options, path, working_directory, suppression_reason)
}

impl ServiceLanguage for GraphqlLanguage {
    type FormatterSettings = GraphqlFormatterSettings;
    type LinterSettings = GraphqlLinterSettings;
    type AssistSettings = GraphqlAssistSettings;
    type FormatOptions = GraphqlFormatOptions;
    type ParserSettings = ();
    type ParserOptions = ();

    type EnvironmentSettings = ();

    fn lookup_settings(language: &LanguageListSettings) -> &LanguageSettings<Self> {
        &language.graphql
    }

    fn resolve_environment(_settings: &Settings) -> Option<&Self::EnvironmentSettings> {
        None
    }

    fn resolve_parse_options(
        _overrides: &OverrideSettings,
        _language: &Self::ParserSettings,
        _path: &BiomePath,
        _file_source: &DocumentFileSource,
    ) -> Self::ParserOptions {
    }

    fn resolve_parse_options_by_indices(
        _overrides: &OverrideSettings,
        _language: &Self::ParserSettings,
        _override_indices: &[usize],
        _file_source: &DocumentFileSource,
    ) -> Self::ParserOptions {
    }

    fn resolve_format_options(
        global: &FormatSettings,
        overrides: &OverrideSettings,
        language: &Self::FormatterSettings,
        override_indices: &[usize],
        _file_source: &DocumentFileSource,
    ) -> Self::FormatOptions {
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
        let line_ending = language
            .line_ending
            .or(global.line_ending)
            .unwrap_or_default();
        let bracket_spacing = language
            .bracket_spacing
            .or(global.bracket_spacing)
            .unwrap_or_default();
        let trailing_newline = language
            .trailing_newline
            .or(global.trailing_newline)
            .unwrap_or_default();

        let mut options = GraphqlFormatOptions::new()
            .with_indent_style(indent_style)
            .with_indent_width(indent_width)
            .with_line_width(line_width)
            .with_line_ending(line_ending)
            .with_bracket_spacing(bracket_spacing)
            .with_quote_style(language.quote_style.unwrap_or_default())
            .with_trailing_newline(trailing_newline);

        overrides.apply_override_graphql_format_options_by_indices(override_indices, &mut options);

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
            .with_rules(to_analyzer_rules_by_indices(settings, override_indices));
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
                        pattern.languages.graphql.linter.enabled,
                        pattern.linter.enabled,
                    )
                    .filter(|_| {
                        // Then check whether the path satisfies
                        pattern.is_file_included(path)
                    })
                });

        overrides_activity
            .or(check_feature_activity(
                settings.languages.graphql.linter.enabled,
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
                        pattern.languages.graphql.formatter.enabled,
                        pattern.formatter.enabled,
                    )
                    .filter(|_| {
                        // Then check whether the path satisfies
                        pattern.is_file_included(path)
                    })
                });

        overrides_activity
            .or(check_feature_activity(
                settings.languages.graphql.formatter.enabled,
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
                    pattern.languages.graphql.formatter.enabled,
                    pattern.formatter.enabled,
                )
            });

        overrides_activity
            .or(check_feature_activity(
                settings.languages.graphql.formatter.enabled,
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
                        pattern.languages.graphql.assist.enabled,
                        pattern.assist.enabled,
                    )
                    .filter(|_| {
                        // Then check whether the path satisfies
                        pattern.is_file_included(path)
                    })
                });

        overrides_activity
            .or(check_feature_activity(
                settings.languages.graphql.assist.enabled,
                settings.assist.enabled,
            ))
            .unwrap_or_default()
            .into()
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct GraphqlFileHandler;

impl ExtensionHandler for GraphqlFileHandler {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            enabled_for_path: EnabledForPath {
                formatter: Some(formatter_enabled),
                assist: Some(assist_enabled),
                linter: Some(linter_enabled),
                search: Some(search_enabled),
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
            search: SearchCapabilities { search: None },
            editors: EditorCapabilities {
                resolve_binding: None,
                resolve_definition: None,
            },
        }
    }
}

fn formatter_enabled(path: &Utf8Path, settings: &SettingsWithEditor) -> bool {
    settings.formatter_enabled_for_file_path::<GraphqlLanguage>(path)
}

fn linter_enabled(path: &Utf8Path, settings: &SettingsWithEditor) -> bool {
    settings.linter_enabled_for_file_path::<GraphqlLanguage>(path)
}

fn assist_enabled(path: &Utf8Path, settings: &SettingsWithEditor) -> bool {
    settings.assist_enabled_for_file_path::<GraphqlLanguage>(path)
}

fn search_enabled(_path: &Utf8Path, _settings: &SettingsWithEditor) -> bool {
    true
}

fn parse(
    _biome_path: &BiomePath,
    file_source: DocumentFileSource,
    text: &str,
    _settings: &SettingsWithEditor,
    cache: &mut NodeCache,
) -> ParseResult {
    let parse = parse_graphql_with_cache(text, cache);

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
    let syntax: GraphqlSyntaxNode = parse.syntax(&workspace_db);
    let tree: GraphqlRoot = parse.tree(&workspace_db);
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
    let printed = biome_graphql_formatter::format_range(options, &tree, range)?;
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
        .any(|node: GraphqlSyntaxNode| node.kind().is_bogus())
    {
        return Ok(format_on_type_noop(offset));
    }

    let formatting_root = root_node
        .ancestors()
        .find(|node: &GraphqlSyntaxNode| {
            node.parent()
                .is_some_and(|parent| parent.kind() == GraphqlSyntaxKind::GRAPHQL_ROOT)
        })
        .unwrap_or(root_node);

    let printed = biome_graphql_formatter::format_range(
        options,
        &tree,
        formatting_root.text_trimmed_range(),
    )?;
    Ok(printed)
}

fn lint(params: LintParams) -> LintResults {
    lint_with_inspector(&params, None)
}

pub(super) fn lint_with_inspector(
    params: &LintParams,
    inspector: Option<biome_analyze::EmbeddedSignalInspector<'_, '_>>,
) -> LintResults {
    let _ = debug_span!("Linting GraphQL file", path =? params.path, language =? params.language)
        .entered();
    let analyzer_options = resolve_analyzer_options(
        params.path,
        params.working_directory,
        &params.language,
        params.suppression_reason.as_deref(),
        params.settings,
        &params.workspace_db,
    );
    let tree = params.parsed_source.tree(&params.workspace_db);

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

    let (_, analyze_diagnostics) = match inspector {
        Some(inspector) => analyze_snippet(&tree, filter, &analyzer_options, inspector, |signal| {
            process_lint.process_signal(signal)
        }),
        None => analyze(&tree, filter, &analyzer_options, |signal| {
            process_lint.process_signal(signal)
        }),
    };

    process_lint.into_result(
        params.parsed_source.serde_diagnostics(&params.workspace_db),
        analyze_diagnostics,
    )
}

#[tracing::instrument(level = "debug", skip(params))]
pub(crate) fn code_actions(params: CodeActionsParams) -> PullActionsResult {
    let CodeActionsParams {
        parsed_source,
        range,
        settings,
        path,
        workspace_db,
        project_layout,
        language,
        only,
        skip,
        suppression_reason,
        enabled_rules: rules,
        plugins: _,
        categories,
        working_directory,
        compute_actions,
    } = params;
    let _ = debug_span!("Code actions GraphQL", range =? range, path =? path).entered();
    let tree = parsed_source.tree(&workspace_db);
    let _ = trace_span!("Parsed file", tree =? tree).entered();

    let analyzer_options = resolve_analyzer_options(
        path,
        working_directory,
        &language,
        suppression_reason.as_deref(),
        settings,
        &workspace_db,
    );
    let mut actions = Vec::new();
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

    let action_offset = parsed_source.diagnostic_offset();
    let filter = AnalysisFilter {
        categories,
        enabled_rules: Some(enabled_rules.as_slice()),
        disabled_rules: &disabled_rules,
        range,
    };

    info!("GraphQL runs the analyzer");

    analyze(&tree, filter, &analyzer_options, |signal| {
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
    });

    PullActionsResult { actions }
}

/// If applies all the safe fixes to the given syntax tree.
pub(crate) fn fix_all(params: FixAllParams) -> Result<Option<FixedFileResult>, WorkspaceError> {
    fix_all_with_inspector(params, None)
}

/// Fixes GraphQL. When `inspector` is set, the GraphQL is embedded in another
/// file, whose ignore comments can also apply to the findings.
///
/// With `inspector`, the fixes of at most one rule are applied. The caller
/// writes them back into the file, reads the file again, and calls this
/// function until it applies no fix.
pub(super) fn fix_all_with_inspector(
    params: FixAllParams,
    mut inspector: Option<EmbeddedSignalInspector<'_, '_>>,
) -> Result<Option<FixedFileResult>, WorkspaceError> {
    let mut tree: GraphqlRoot = params.parsed_source.tree(&params.workspace_db);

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
            let mut pending_actions = Vec::new();

            let (_, _) = analyze_for_fix(
                &tree,
                filter,
                &analyzer_options,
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
                tree = match GraphqlRoot::cast(root) {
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
        let mut pending_actions = Vec::new();

        let (_, _) = analyze_for_fix(
            &tree,
            fixable_filter,
            &analyzer_options,
            inspector.as_mut().map(EmbeddedSignalInspector::reborrow),
            |signal| process_fix_all.collect_signal_fixes_only(signal, &mut pending_actions),
        );

        let result = process_fix_all.process_batch_actions(pending_actions, |root| {
            tree = match GraphqlRoot::cast(root) {
                Some(tree) => tree,
                None => return None,
            };
            Some(tree.syntax().text_range_with_trivia().len().into())
        })?;

        if result.is_none() {
            break;
        }
    }

    // Phase 2: all rules for final diagnostics
    if params.collect_final_diagnostics {
        let (_, _) = analyze_for_fix(&tree, filter, &analyzer_options, inspector, |signal| {
            process_fix_all.collect_diagnostic_only(signal)
        });
    }

    Ok(Some(
        process_fix_all.finish(tree.syntax().as_send().unwrap()),
    ))
}

/// Analyzes `root` to fix it. When `inspector` is set, `root` is embedded in
/// another file, whose ignore comments can also apply to the findings.
fn analyze_for_fix<'a, F, B>(
    root: &GraphqlRoot,
    filter: AnalysisFilter,
    options: &'a AnalyzerOptions,
    inspector: Option<EmbeddedSignalInspector<'_, '_>>,
    emit_signal: F,
) -> (Option<B>, Vec<biome_diagnostics::Error>)
where
    F: FnMut(&dyn AnalyzerSignal<GraphqlLanguage>) -> ControlFlow<B> + 'a,
    B: 'a,
{
    match inspector {
        Some(inspector) => analyze_snippet(root, filter, options, inspector, emit_signal),
        None => analyze(root, filter, options, emit_signal),
    }
}
