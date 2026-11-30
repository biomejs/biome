use super::{
    AnalyzerCapabilities, Capabilities, DebugCapabilities, DocumentFileSource, EditorCapabilities,
    EnabledForPath, ExtensionHandler, FixAllParams, FixedFileResult, FormatterCapabilities,
    LintParams, LintResults, ParseResult, ParserCapabilities, SearchCapabilities,
    format_on_type_noop, matches_on_type_char,
};
use crate::db::WorkspaceDb;
use crate::settings::{
    FormatSettings, OverrideSettings, SettingsIdentity, SettingsWithEditor, check_feature_activity,
    check_override_feature_activity,
};
use crate::workspace::GetSyntaxTreeResult;
use crate::{
    WorkspaceError,
    settings::{ServiceLanguage, Settings},
};
use biome_analyze::{AnalyzerOptions, EmbeddedSignalInspector, QueryMatch};
use biome_configuration::grit::{
    GritAssistConfiguration, GritAssistEnabled, GritFormatterConfiguration, GritFormatterEnabled,
    GritLinterConfiguration, GritLinterEnabled,
};
use biome_diagnostics::{Diagnostic, Severity};
use biome_formatter::rowan::Printed;
use biome_formatter::{
    FormatError, IndentStyle, IndentWidth, LineEnding, LineWidth, TrailingNewline,
};
use biome_fs::BiomePath;
use biome_grit_formatter::{context::GritFormatOptions, format_node};
use biome_grit_parser::parse_grit_with_cache;
use biome_grit_syntax::{GritLanguage, GritRoot, GritSyntaxKind, GritSyntaxNode};
use biome_parser::db::AnalyzedSource;
use biome_rowan::{AstNode, NodeCache, SyntaxKind, TextRange, TextSize, TokenAtOffset};
use camino::Utf8Path;
use tracing::debug_span;

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct GritFormatterSettings {
    pub line_ending: Option<LineEnding>,
    pub line_width: Option<LineWidth>,
    pub indent_width: Option<IndentWidth>,
    pub indent_style: Option<IndentStyle>,
    pub enabled: Option<GritFormatterEnabled>,
    pub trailing_newline: Option<TrailingNewline>,
}

impl From<GritFormatterConfiguration> for GritFormatterSettings {
    fn from(config: GritFormatterConfiguration) -> Self {
        Self {
            line_ending: config.line_ending,
            line_width: config.line_width,
            indent_width: config.indent_width,
            indent_style: config.indent_style,
            enabled: config.enabled,
            trailing_newline: config.trailing_newline,
        }
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct GritLinterSettings {
    pub enabled: Option<GritLinterEnabled>,
}

impl From<GritLinterConfiguration> for GritLinterSettings {
    fn from(config: GritLinterConfiguration) -> Self {
        Self {
            enabled: config.enabled,
        }
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct GritAssistSettings {
    pub enabled: Option<GritAssistEnabled>,
}

impl From<GritAssistConfiguration> for GritAssistSettings {
    fn from(config: GritAssistConfiguration) -> Self {
        Self {
            enabled: config.enabled,
        }
    }
}

impl ServiceLanguage for GritLanguage {
    type FormatterSettings = GritFormatterSettings;
    type LinterSettings = GritLinterSettings;
    type AssistSettings = GritAssistSettings;
    type FormatOptions = GritFormatOptions;
    type ParserSettings = ();
    type ParserOptions = ();
    type EnvironmentSettings = ();

    fn lookup_settings(
        languages: &crate::settings::LanguageListSettings,
    ) -> &crate::settings::LanguageSettings<Self> {
        &languages.grit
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
        file_source: &DocumentFileSource,
    ) -> Self::FormatOptions {
        let source = file_source.to_grit_file_source().unwrap_or_default();
        let mut options = GritFormatOptions::new(source)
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
            .with_trailing_newline(
                language
                    .trailing_newline
                    .or(global.trailing_newline)
                    .unwrap_or_default(),
            );

        overrides.apply_override_grit_format_options_by_indices(override_indices, &mut options);

        options
    }

    fn resolve_analyzer_options(
        _global: &Settings,
        _language: &Self::LinterSettings,
        _environment: Option<&Self::EnvironmentSettings>,
        _override_indices: &[usize],
        _file_source: &DocumentFileSource,
    ) -> AnalyzerOptions {
        AnalyzerOptions::default()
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
                        pattern.languages.grit.linter.enabled,
                        pattern.linter.enabled,
                    )
                    .filter(|_| {
                        // Then check whether the path satisfies
                        pattern.is_file_included(path)
                    })
                });

        overrides_activity
            .or(check_feature_activity(
                settings.languages.grit.linter.enabled,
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
                        pattern.languages.grit.formatter.enabled,
                        pattern.formatter.enabled,
                    )
                    .filter(|_| {
                        // Then check whether the path satisfies
                        pattern.is_file_included(path)
                    })
                });

        overrides_activity
            .or(check_feature_activity(
                settings.languages.grit.formatter.enabled,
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
                    pattern.languages.grit.formatter.enabled,
                    pattern.formatter.enabled,
                )
            });

        overrides_activity
            .or(check_feature_activity(
                settings.languages.grit.formatter.enabled,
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
                        pattern.languages.grit.assist.enabled,
                        pattern.assist.enabled,
                    )
                    .filter(|_| {
                        // Then check whether the path satisfies
                        pattern.is_file_included(path)
                    })
                });

        overrides_activity
            .or(check_feature_activity(
                settings.languages.grit.assist.enabled,
                settings.assist.enabled,
            ))
            .unwrap_or_default()
            .into()
    }
}

#[salsa::interned]
struct GritFormatOptionsInput {
    settings: SettingsIdentity,
    override_indices: Box<[usize]>,
    file_source: DocumentFileSource,
}

#[salsa::tracked(returns(clone))]
fn resolved_grit_format_options<'db>(
    db: &'db dyn salsa::Database,
    input: GritFormatOptionsInput<'db>,
) -> GritFormatOptions {
    input
        .settings(db)
        .as_ref()
        .format_options::<GritLanguage>(input.override_indices(db), input.file_source(db))
}

pub(in crate::file_handlers) fn resolve_format_options(
    source: &DocumentFileSource,
    settings: &SettingsWithEditor,
    workspace_db: &WorkspaceDb,
) -> GritFormatOptions {
    let query = settings.query();
    if query.inline_settings().is_some() {
        return settings.format_options::<GritLanguage>(source);
    }
    let selected_settings = query
        .selection()
        .selected_settings(workspace_db, query.project());
    let query_db = workspace_db.settings_query_db();
    let input = GritFormatOptionsInput::new(
        &query_db,
        selected_settings,
        query.override_indices(),
        *source,
    );
    resolved_grit_format_options(&query_db, input)
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct GritFileHandler;

impl ExtensionHandler for GritFileHandler {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            enabled_for_path: EnabledForPath {
                formatter: Some(formatter_enabled),
                linter: Some(linter_enabled),
                assist: Some(assist_enabled),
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
                code_actions: None,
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
                complete: None,
                hover: None,
                resolve_type_binding: None,
                resolve_import: None,
            },
        }
    }
}

fn formatter_enabled(path: &Utf8Path, settings: &SettingsWithEditor) -> bool {
    settings.formatter_enabled_for_file_path::<GritLanguage>(path)
}

fn linter_enabled(path: &Utf8Path, settings: &SettingsWithEditor) -> bool {
    settings.linter_enabled_for_file_path::<GritLanguage>(path)
}

fn assist_enabled(path: &Utf8Path, settings: &SettingsWithEditor) -> bool {
    settings.assist_enabled_for_file_path::<GritLanguage>(path)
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
    let parse = parse_grit_with_cache(text, cache);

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
    let syntax: GritSyntaxNode = parse.syntax(&workspace_db);
    let tree: GritRoot = parse.tree(&workspace_db);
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

#[tracing::instrument(level = "debug", skip_all)]
fn format_range(
    document_file_source: &DocumentFileSource,
    parse: AnalyzedSource,
    settings: &SettingsWithEditor,
    range: TextRange,
    workspace_db: WorkspaceDb,
) -> Result<Printed, WorkspaceError> {
    let options = resolve_format_options(document_file_source, settings, &workspace_db);

    let tree = parse.syntax(&workspace_db);
    let printed = biome_grit_formatter::format_range(options, &tree, range)?;
    Ok(printed)
}

#[tracing::instrument(level = "debug", skip_all)]
fn format_on_type(
    document_file_source: &DocumentFileSource,
    parse: AnalyzedSource,
    settings: &SettingsWithEditor,
    offset: TextSize,
    workspace_db: WorkspaceDb,
) -> Result<Printed, WorkspaceError> {
    let options = resolve_format_options(document_file_source, settings, &workspace_db);

    let tree = parse.syntax(&workspace_db);

    let range = tree.text_range();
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
        .any(|node: GritSyntaxNode| node.kind().is_bogus())
    {
        return Ok(format_on_type_noop(offset));
    }

    let formatting_root = root_node
        .ancestors()
        .find(|node: &GritSyntaxNode| {
            node.parent()
                .is_some_and(|parent| parent.kind() == GritSyntaxKind::GRIT_ROOT)
        })
        .unwrap_or(root_node);

    let printed =
        biome_grit_formatter::format_range(options, &tree, formatting_root.text_trimmed_range())?;
    Ok(printed)
}

#[tracing::instrument(level = "debug", skip(params))]
fn lint(params: LintParams) -> LintResults {
    let _ = debug_span!("Linting Grit file", path =? params.path, language =? params.language)
        .entered();
    let diagnostics = params.parsed_source.serde_diagnostics(&params.workspace_db);

    let diagnostic_count = diagnostics.len() as u32;
    let skipped_diagnostics = diagnostic_count.saturating_sub(diagnostics.len() as u32);
    let errors = diagnostics
        .iter()
        .filter(|diag| diag.severity() >= Severity::Error)
        .count();

    LintResults {
        diagnostics,
        errors,
        skipped_diagnostics,
        // safe to hardcode them to zero because we don't have a linting step, and all parse
        // diagnostics are errors
        infos: 0,
        warnings: 0,
    }
}

#[tracing::instrument(level = "debug", skip_all)]
pub(crate) fn fix_all(
    params: FixAllParams,
    _inspector: Option<EmbeddedSignalInspector<'_, '_>>,
) -> Result<Option<FixedFileResult>, WorkspaceError> {
    let tree: GritRoot = params.parsed_source.tree(&params.workspace_db);
    Ok(Some(FixedFileResult {
        root: tree.syntax().as_send().unwrap(),
        skipped_suggested_fixes: 0,
        actions: vec![],
        errors: 0,
    }))
}
