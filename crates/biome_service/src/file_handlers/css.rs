mod go_to;

use super::{
    AnalyzerVisitorBuilder, AnalyzerVisitorResult, CodeActionsParams, EditorCapabilities,
    EnabledForPath, ExtensionHandler, FixAllParams, FixedFileResult, LintParams, LintResults,
    ParseResult, ProcessFixAll, ProcessLint, SearchCapabilities, format_on_type_noop,
    matches_on_type_char,
};
use crate::WorkspaceError;
use crate::configuration::to_analyzer_rules_by_indices;
use crate::db::WorkspaceDb;
use crate::file_handlers::DebugCapabilities;
use crate::file_handlers::css::go_to::resolve_definition;
use crate::file_handlers::{
    AnalyzerCapabilities, Capabilities, FormatterCapabilities, ParserCapabilities,
};
use crate::settings::{
    FormatSettings, LanguageListSettings, LanguageSettings, OverrideSettings, ServiceLanguage,
    Settings, SettingsIdentity, SettingsWithEditor, check_feature_activity,
    check_override_feature_activity, finalize_analyzer_options,
};
use crate::workspace::{CodeAction, GetSyntaxTreeResult, PatternId, PullActionsResult};
use crate::workspace::{FixFileMode, SearchQuery};
use biome_analyze::options::PreferredQuote;
use biome_analyze::{
    ActionFilter, AnalysisFilter, AnalyzerConfiguration, AnalyzerOptions, AnalyzerPluginSlice,
    AnalyzerSignal, ControlFlow, EmbeddedSignalInspector, Never,
};
use biome_configuration::css::{
    CssAllowWrongLineCommentsEnabled, CssAssistConfiguration, CssAssistEnabled,
    CssFormatterConfiguration, CssFormatterEnabled, CssLinterConfiguration, CssLinterEnabled,
    CssModulesEnabled, CssParserConfiguration, CssTailwindDirectivesEnabled,
};
use biome_css_analyze::{CssAnalyzerServices, analyze, analyze_snippet};
use biome_css_formatter::context::CssFormatOptions;
use biome_css_formatter::format_node;
use biome_css_parser::{CssModulesKind, CssParserOptions};
use biome_css_semantic::semantic_model;
use biome_css_syntax::{AnyCssRoot, CssLanguage, CssRoot, CssSyntaxNode};
use biome_formatter::rowan::Printed;
use biome_formatter::{
    DelimiterSpacing, FormatError, IndentStyle, IndentWidth, LineEnding, LineWidth, QuoteStyle,
    TrailingNewline,
};
use biome_fs::BiomePath;
use biome_languages::DocumentFileSource;
use biome_parser::db::AnalyzedSource;
use biome_rowan::{AstNode, NodeCache, SyntaxKind};
use biome_rowan::{TextRange, TextSize, TokenAtOffset};
use camino::Utf8Path;
use std::borrow::Cow;
use tracing::{error, info};

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CssFormatterSettings {
    pub line_ending: Option<LineEnding>,
    pub line_width: Option<LineWidth>,
    pub indent_width: Option<IndentWidth>,
    pub indent_style: Option<IndentStyle>,
    pub quote_style: Option<QuoteStyle>,
    pub delimiter_spacing: Option<DelimiterSpacing>,
    pub enabled: Option<CssFormatterEnabled>,
    pub trailing_newline: Option<TrailingNewline>,
}

impl From<CssFormatterConfiguration> for CssFormatterSettings {
    fn from(configuration: CssFormatterConfiguration) -> Self {
        Self {
            enabled: configuration.enabled,
            line_width: configuration.line_width,
            indent_width: configuration.indent_width,
            indent_style: configuration.indent_style,
            quote_style: configuration.quote_style,
            delimiter_spacing: configuration.delimiter_spacing,
            line_ending: configuration.line_ending,
            trailing_newline: configuration.trailing_newline,
        }
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CssLinterSettings {
    pub enabled: Option<CssLinterEnabled>,
    pub suppression_reason: Option<String>,
}

impl From<CssLinterConfiguration> for CssLinterSettings {
    fn from(value: CssLinterConfiguration) -> Self {
        Self {
            enabled: value.enabled,
            suppression_reason: None,
        }
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CssAssistSettings {
    pub enabled: Option<CssAssistEnabled>,
}

impl From<CssAssistConfiguration> for CssAssistSettings {
    fn from(configuration: CssAssistConfiguration) -> Self {
        Self {
            enabled: configuration.enabled,
        }
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CssParserSettings {
    pub allow_wrong_line_comments: Option<CssAllowWrongLineCommentsEnabled>,
    pub css_modules_enabled: Option<CssModulesEnabled>,
    pub tailwind_directives: Option<CssTailwindDirectivesEnabled>,
}

impl From<CssParserConfiguration> for CssParserSettings {
    fn from(configuration: CssParserConfiguration) -> Self {
        Self {
            allow_wrong_line_comments: configuration.allow_wrong_line_comments,
            css_modules_enabled: configuration.css_modules,
            tailwind_directives: configuration.tailwind_directives,
        }
    }
}

impl CssFormatterSettings {
    pub fn is_enabled(&self) -> bool {
        self.enabled.unwrap_or_default().into()
    }
}

impl CssParserSettings {
    pub fn css_modules_enabled(&self) -> bool {
        self.css_modules_enabled.unwrap_or_default().into()
    }

    pub fn allow_wrong_line_comments(&self) -> bool {
        self.allow_wrong_line_comments.unwrap_or_default().into()
    }

    pub fn tailwind_directives_enabled(&self) -> bool {
        self.tailwind_directives.unwrap_or_default().into()
    }
}

impl ServiceLanguage for CssLanguage {
    type FormatterSettings = CssFormatterSettings;
    type LinterSettings = CssLinterSettings;
    type AssistSettings = CssAssistSettings;
    type FormatOptions = CssFormatOptions;
    type ParserSettings = CssParserSettings;
    type ParserOptions = CssParserOptions;

    type EnvironmentSettings = ();

    fn lookup_settings(language: &LanguageListSettings) -> &LanguageSettings<Self> {
        &language.css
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
        let mut options = base_parse_options(language, file_source);
        overrides.apply_override_css_parser_options(path.as_path(), &mut options);
        options
    }

    fn resolve_parse_options_by_indices(
        overrides: &OverrideSettings,
        language: &Self::ParserSettings,
        override_indices: &[usize],
        file_source: &DocumentFileSource,
    ) -> Self::ParserOptions {
        let mut options = base_parse_options(language, file_source);
        overrides.apply_override_css_parser_options_by_indices(override_indices, &mut options);
        options
    }

    fn resolve_format_options(
        global: &FormatSettings,
        overrides: &OverrideSettings,
        language: &Self::FormatterSettings,
        override_indices: &[usize],
        file_source: &DocumentFileSource,
    ) -> Self::FormatOptions {
        let source = file_source.to_css_file_source().unwrap_or_default();
        let mut options = CssFormatOptions::new(source)
            .with_indent_style(
                language
                    .indent_style
                    .or(global.indent_style)
                    .unwrap_or_default(),
            )
            .with_indent_width(
                language
                    .indent_width
                    .or(global.indent_width)
                    .unwrap_or_default(),
            )
            .with_line_width(
                language
                    .line_width
                    .or(global.line_width)
                    .unwrap_or_default(),
            )
            .with_line_ending(
                language
                    .line_ending
                    .or(global.line_ending)
                    .unwrap_or_default(),
            )
            .with_quote_style(language.quote_style.unwrap_or_default())
            .with_delimiter_spacing(
                language
                    .delimiter_spacing
                    .or(global.delimiter_spacing)
                    .unwrap_or_default(),
            )
            .with_trailing_newline(
                language
                    .trailing_newline
                    .or(global.trailing_newline)
                    .unwrap_or_default(),
            );

        overrides.apply_override_css_format_options_by_indices(override_indices, &mut options);

        options
    }

    fn resolve_analyzer_options(
        global: &Settings,
        _language: &Self::LinterSettings,
        _environment: Option<&Self::EnvironmentSettings>,
        override_indices: &[usize],
        _file_source: &DocumentFileSource,
    ) -> AnalyzerOptions {
        let preferred_quote =
            global
                .languages
                .css
                .formatter
                .quote_style
                .map_or_default(|quote_style: QuoteStyle| {
                    if quote_style == QuoteStyle::Single {
                        PreferredQuote::Single
                    } else {
                        PreferredQuote::Double
                    }
                });

        let configuration = AnalyzerConfiguration::default()
            .with_rules(to_analyzer_rules_by_indices(global, override_indices))
            .with_preferred_quote(preferred_quote);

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
                        pattern.languages.css.linter.enabled,
                        pattern.linter.enabled,
                    )
                    .filter(|_| {
                        // Then check whether the path satisfies
                        pattern.is_file_included(path)
                    })
                });

        overrides_activity
            .or(check_feature_activity(
                settings.languages.css.linter.enabled,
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
                        pattern.languages.css.formatter.enabled,
                        pattern.formatter.enabled,
                    )
                    .filter(|_| {
                        // Then check whether the path satisfies
                        pattern.is_file_included(path)
                    })
                });

        overrides_activity
            .or(check_feature_activity(
                settings.languages.css.formatter.enabled,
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
                    pattern.languages.css.formatter.enabled,
                    pattern.formatter.enabled,
                )
            });

        overrides_activity
            .or(check_feature_activity(
                settings.languages.css.formatter.enabled,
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
                        pattern.languages.css.assist.enabled,
                        pattern.assist.enabled,
                    )
                    .filter(|_| {
                        // Then check whether the path satisfies
                        pattern.is_file_included(path)
                    })
                });

        overrides_activity
            .or(check_feature_activity(
                settings.languages.css.assist.enabled,
                settings.assist.enabled,
            ))
            .unwrap_or_default()
            .into()
    }
}

#[salsa::interned]
struct CssFormatOptionsInput {
    settings: SettingsIdentity,
    override_indices: Box<[usize]>,
    file_source: DocumentFileSource,
}

#[salsa::tracked(returns(clone))]
fn resolved_css_format_options<'db>(
    db: &'db dyn salsa::Database,
    input: CssFormatOptionsInput<'db>,
) -> CssFormatOptions {
    input
        .settings(db)
        .as_ref()
        .format_options::<CssLanguage>(input.override_indices(db), input.file_source(db))
}

#[salsa::interned]
struct CssAnalyzerOptionsInput {
    settings: SettingsIdentity,
    override_indices: Box<[usize]>,
    file_source: DocumentFileSource,
}

#[salsa::tracked(returns(clone))]
fn resolved_css_analyzer_options<'db>(
    db: &'db dyn salsa::Database,
    input: CssAnalyzerOptionsInput<'db>,
) -> AnalyzerOptions {
    input
        .settings(db)
        .as_ref()
        .analyzer_options::<CssLanguage>(input.override_indices(db), input.file_source(db))
}

/// Returns the CSS parser options from the language settings, before overrides.
fn base_parse_options(
    language: &CssParserSettings,
    file_source: &DocumentFileSource,
) -> CssParserOptions {
    CssParserOptions {
        allow_wrong_line_comments: language
            .allow_wrong_line_comments
            .unwrap_or_default()
            .into(),
        css_modules: language
            .css_modules_enabled
            .map(|bool| {
                if bool.value() {
                    CssModulesKind::Classic
                } else {
                    CssModulesKind::None
                }
            })
            .or_else(|| {
                file_source.to_css_file_source().map(|files_source| {
                    if files_source.is_vue_embedded() {
                        CssModulesKind::Vue
                    } else {
                        CssModulesKind::Classic
                    }
                })
            })
            .unwrap_or_default(),
        tailwind_directives: language.tailwind_directives.unwrap_or_default().into(),
    }
}

pub(in crate::file_handlers) fn resolve_format_options(
    source: &DocumentFileSource,
    settings: &SettingsWithEditor,
    workspace_db: &WorkspaceDb,
) -> CssFormatOptions {
    let query = settings.query();
    if query.inline_settings().is_some() {
        return settings.format_options::<CssLanguage>(source);
    }
    let selected_settings = query
        .selection()
        .selected_settings(workspace_db, query.project());
    let query_db = workspace_db.settings_query_db();
    let input = CssFormatOptionsInput::new(
        &query_db,
        selected_settings,
        query.override_indices(),
        *source,
    );
    resolved_css_format_options(&query_db, input)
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
        settings.analyzer_options::<CssLanguage>(source)
    } else {
        let selected_settings = query
            .selection()
            .selected_settings(workspace_db, query.project());
        let query_db = workspace_db.settings_query_db();
        let input = CssAnalyzerOptionsInput::new(
            &query_db,
            selected_settings,
            query.override_indices(),
            *source,
        );
        resolved_css_analyzer_options(&query_db, input)
    };
    finalize_analyzer_options(options, path, working_directory, suppression_reason)
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct CssFileHandler;

impl ExtensionHandler for CssFileHandler {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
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
                debug_semantic_model: Some(debug_semantic_model),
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
            enabled_for_path: EnabledForPath {
                formatter: Some(formatter_enabled),
                linter: Some(linter_enabled),
                assist: Some(assist_enabled),
                search: Some(search_enabled),
                embedded_formatter: None,
                embedded_linter: None,
                embedded_assist: None,
            },
            editors: EditorCapabilities {
                resolve_binding: None,
                resolve_definition: Some(resolve_definition),
            },
        }
    }
}

fn formatter_enabled(path: &Utf8Path, settings: &SettingsWithEditor) -> bool {
    settings.formatter_enabled_for_file_path::<CssLanguage>(path)
}

fn linter_enabled(path: &Utf8Path, settings: &SettingsWithEditor) -> bool {
    settings.linter_enabled_for_file_path::<CssLanguage>(path)
}

fn assist_enabled(path: &Utf8Path, settings: &SettingsWithEditor) -> bool {
    settings.assist_enabled_for_file_path::<CssLanguage>(path)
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
    let options = settings.parse_options::<CssLanguage>(biome_path, &file_source);

    let source_type = file_source.to_css_file_source().unwrap_or_default();
    let parse = biome_css_parser::parse_css_with_cache(text, source_type, cache, options);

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
    let syntax: CssSyntaxNode = parse.syntax(&workspace_db);
    let tree: CssRoot = parse.tree(&workspace_db);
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

fn debug_semantic_model(
    _path: &BiomePath,
    parse: AnalyzedSource,
    workspace_db: WorkspaceDb,
) -> Result<String, WorkspaceError> {
    let tree: AnyCssRoot = parse.tree(&workspace_db);
    let model = semantic_model(&tree);
    Ok(model.to_string())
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
    let printed = biome_css_formatter::format_range(options, &tree, range)?;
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
        .any(|node: CssSyntaxNode| node.kind().is_bogus())
    {
        return Ok(format_on_type_noop(offset));
    }

    let printed =
        biome_css_formatter::format_range(options, &tree, root_node.text_trimmed_range())?;
    Ok(printed)
}

fn lint(params: LintParams) -> LintResults {
    lint_with_inspector(&params, None)
}

pub(super) fn lint_with_inspector(
    params: &LintParams,
    inspector: Option<biome_analyze::EmbeddedSignalInspector<'_, '_>>,
) -> LintResults {
    let Some(file_source) = params.language.to_css_file_source() else {
        return LintResults {
            diagnostics: vec![],
            errors: 0,
            skipped_diagnostics: 0,
            infos: 0,
            warnings: 0,
        };
    };

    let settings = params.settings;
    let analyzer_options = resolve_analyzer_options(
        params.path,
        params.working_directory,
        &params.language,
        params.suppression_reason.as_deref(),
        settings,
        &params.workspace_db,
    );
    let tree = params.parsed_source.tree(&params.workspace_db);

    let AnalyzerVisitorResult {
        enabled_rules,
        disabled_rules,
        analyzer_options,
        ..
    } = AnalyzerVisitorBuilder::new(settings, &params.workspace_db, analyzer_options)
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
    let css_services = CssAnalyzerServices {
        language_db: Some(params.workspace_db.rc_language_db()),
        parsed_source: match &params.parsed_source {
            super::ParsedOrigin::Workspace(source) => Some(source.clone()),
            super::ParsedOrigin::Interned { .. } => None,
        },
        file_source,
        module_db: {
            #[cfg(feature = "module_graph")]
            {
                Some(params.module_db.clone())
            }
            #[cfg(not(feature = "module_graph"))]
            {
                None
            }
        },
        project_layout: Some(params.project_layout.clone()),
    };
    let (_, analyze_diagnostics) = match inspector {
        Some(inspector) => analyze_snippet(
            &tree,
            filter,
            &analyzer_options,
            css_services,
            &params.plugins,
            inspector,
            |signal| process_lint.process_signal(signal),
        ),
        None => analyze(
            &tree,
            filter,
            &analyzer_options,
            css_services,
            &params.plugins,
            |signal| process_lint.process_signal(signal),
        ),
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
        enabled_rules: rules,
        suppression_reason,
        plugins,
        categories,
        working_directory,
        compute_actions,
    } = params;
    let tree = parsed_source.tree(&workspace_db);
    let Some(file_source) = language.to_css_file_source() else {
        error!("Could not determine the file source of the file");
        return PullActionsResult {
            actions: Vec::new(),
        };
    };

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
        .with_project_layout(project_layout.clone())
        .finish();

    let filter = AnalysisFilter {
        categories,
        enabled_rules: Some(enabled_rules.as_slice()),
        disabled_rules: &disabled_rules,
        range,
    };

    let action_offset = parsed_source.diagnostic_offset();

    info!("CSS runs the analyzer");
    let css_services = CssAnalyzerServices {
        language_db: Some(workspace_db.rc_language_db()),
        parsed_source: Some(parsed_source),
        file_source,
        module_db: {
            #[cfg(feature = "module_graph")]
            {
                Some(workspace_db.rc_module_db())
            }
            #[cfg(not(feature = "module_graph"))]
            {
                None
            }
        },
        project_layout: Some(project_layout),
    };

    analyze(
        &tree,
        filter,
        &analyzer_options,
        css_services,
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
                            offset: action_offset,
                            suggestion: Some(item.suggestion),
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

/// Applies all the safe fixes to the given syntax tree.
pub(crate) fn fix_all(params: FixAllParams) -> Result<Option<FixedFileResult>, WorkspaceError> {
    fix_all_with_inspector(params, None)
}

/// Fixes CSS. When `inspector` is set, the CSS is embedded in another file,
/// whose ignore comments can also apply to the findings.
///
/// With `inspector`, the fixes of at most one rule are applied. The caller
/// writes them back into the file, reads the file again, and calls this
/// function until it applies no fix.
pub(super) fn fix_all_with_inspector(
    params: FixAllParams,
    mut inspector: Option<EmbeddedSignalInspector<'_, '_>>,
) -> Result<Option<FixedFileResult>, WorkspaceError> {
    let mut tree: AnyCssRoot = params.parsed_source.tree(&params.workspace_db);
    let mut parsed_source = match &params.parsed_source {
        super::ParsedOrigin::Workspace(source) => Some(source.clone()),
        super::ParsedOrigin::Interned { .. } => None,
    };
    let Some(file_source) = params.document_file_source.to_css_file_source() else {
        error!("Could not determine the file source of the file");
        return Ok(None);
    };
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
            let css_services = CssAnalyzerServices {
                language_db: Some(params.workspace_db.rc_language_db()),
                parsed_source: parsed_source.clone(),
                file_source,
                module_db: {
                    #[cfg(feature = "module_graph")]
                    {
                        Some(params.module_db.clone())
                    }
                    #[cfg(not(feature = "module_graph"))]
                    {
                        None
                    }
                },
                project_layout: Some(params.project_layout.clone()),
            };

            let mut pending_actions = Vec::new();

            let (_, _) = analyze_for_fix(
                &tree,
                filter,
                &analyzer_options,
                css_services,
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
                tree = match AnyCssRoot::cast(root) {
                    Some(tree) => tree,
                    None => return None,
                };
                parsed_source = None;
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
        let css_services = CssAnalyzerServices {
            language_db: Some(params.workspace_db.rc_language_db()),
            parsed_source: parsed_source.clone(),
            file_source,
            module_db: {
                #[cfg(feature = "module_graph")]
                {
                    Some(params.module_db.clone())
                }
                #[cfg(not(feature = "module_graph"))]
                {
                    None
                }
            },
            project_layout: Some(params.project_layout.clone()),
        };

        let mut pending_actions = Vec::new();

        let (_, _) = analyze_for_fix(
            &tree,
            fixable_filter,
            &analyzer_options,
            css_services,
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
            tree = match AnyCssRoot::cast(root) {
                Some(tree) => tree,
                None => return None,
            };
            parsed_source = None;
            Some(tree.syntax().text_range_with_trivia().len().into())
        })?;

        if result.is_none() {
            if let Some(plugin_text_edit) = plugin_text_edit {
                let new_text = {
                    let current_text = tree.syntax().to_string();
                    process_fix_all.apply_plugin_text_edit(plugin_text_edit, &current_text)?
                };
                if let Some(new_text) = new_text {
                    let options = params.settings.parse_options::<CssLanguage>(
                        params.biome_path,
                        &params.document_file_source,
                    );
                    let parse = biome_css_parser::parse_css(&new_text, file_source, options);
                    tree = parse.tree();
                    parsed_source = None;
                    continue;
                }
            }

            break;
        }
    }

    // Phase 2: all rules for final diagnostics
    if params.collect_final_diagnostics {
        let css_services = CssAnalyzerServices {
            language_db: Some(params.workspace_db.rc_language_db()),
            parsed_source,
            file_source,
            module_db: {
                #[cfg(feature = "module_graph")]
                {
                    Some(params.module_db.clone())
                }
                #[cfg(not(feature = "module_graph"))]
                {
                    None
                }
            },
            project_layout: Some(params.project_layout.clone()),
        };

        let (_, _) = analyze_for_fix(
            &tree,
            filter,
            &analyzer_options,
            css_services,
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
    root: &AnyCssRoot,
    filter: AnalysisFilter,
    options: &'a AnalyzerOptions,
    services: CssAnalyzerServices,
    plugins: AnalyzerPluginSlice<'a>,
    inspector: Option<EmbeddedSignalInspector<'_, '_>>,
    emit_signal: F,
) -> (Option<B>, Vec<biome_diagnostics::Error>)
where
    F: FnMut(&dyn AnalyzerSignal<CssLanguage>) -> ControlFlow<B> + 'a,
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
mod test {
    use super::*;
    use biome_languages::CssFileSource;

    #[test]
    fn inherit_global_format_settings() {
        let format_options = CssLanguage::resolve_format_options(
            &FormatSettings::default(),
            &OverrideSettings::default(),
            &CssFormatterSettings::default(),
            &[],
            &DocumentFileSource::Css(CssFileSource::css()),
        );
        assert_eq!(
            format_options,
            CssFormatOptions::default()
                .with_indent_style(IndentStyle::default())
                .with_indent_width(IndentWidth::default())
                .with_line_ending(LineEnding::default())
                .with_line_width(LineWidth::default())
        );
    }
}
