#[cfg(feature = "md_embeds")]
mod fix_embedded_nodes;
#[cfg(feature = "md_embeds")]
mod format_embedded_nodes;
#[cfg(feature = "md_embeds")]
mod lint_embedded_nodes;
#[cfg(feature = "md_embeds")]
mod parse_embedded_nodes;
mod update_snippets;

#[cfg(feature = "md_embeds")]
use self::format_embedded_nodes::format_embedded;
#[cfg(feature = "md_embeds")]
use self::parse_embedded_nodes::parse_embedded_nodes;
use self::update_snippets::update_snippets;
use super::{
    AnalyzerCapabilities, AnalyzerVisitorBuilder, AnalyzerVisitorResult, Capabilities,
    CodeActionsParams, DebugCapabilities, DocumentFileSource, EditorCapabilities, EnabledForPath,
    ExtensionHandler, FixAllParams, FixedFileResult, FormatterCapabilities, LintParams,
    LintResults, ParseResult, ParserCapabilities, ProcessFixAll, ProcessLint, SearchCapabilities,
    format_on_type_noop, matches_on_type_char,
};
#[cfg(not(feature = "md_embeds"))]
use super::{ParseEmbedResult, ParseEmbeddedParams};
#[cfg(feature = "md_embeds")]
use super::{SnippetFixAllParams, fix_snippets_in_host};
use crate::WorkspaceError;
use crate::configuration::to_analyzer_rules_by_indices;
use crate::db::WorkspaceDb;
use crate::settings::{
    FormatSettings, LanguageListSettings, LanguageSettings, OverrideSettings, ServiceLanguage,
    Settings, SettingsIdentity, SettingsWithEditor, check_feature_activity,
    check_override_feature_activity, finalize_analyzer_options,
};
use crate::workspace::{CodeAction, FixFileMode, GetSyntaxTreeResult, PullActionsResult};
use biome_analyze::{
    ActionFilter, AnalysisFilter, AnalyzerConfiguration, AnalyzerOptions, ControlFlow,
    EmbeddedSignalInspector, Never,
};
use biome_configuration::analyzer::assist::AssistEnabled;
use biome_configuration::markdown::{
    MarkdownAnalyzeEmbeds, MarkdownFormatEmbeds, MarkdownFormatterConfiguration,
    MarkdownFormatterEnabled, MarkdownLinterEnabled, MarkdownParseCjkFriendlyEmphasis,
    MarkdownParseFrontmatter, MarkdownParseGfm, MarkdownParserConfiguration,
};
use biome_formatter::rowan::Printed;
use biome_formatter::{
    FormatError, IndentStyle, IndentWidth, LineEnding, LineWidth, TrailingNewline,
};
use biome_fs::BiomePath;
#[cfg(feature = "md_embeds")]
use biome_markdown_analyze::analyze_with_snippets;
use biome_markdown_analyze::{analyze, analyze_snippet};
use biome_markdown_formatter::context::{MdFormatOptions, ProseWrap};
use biome_markdown_formatter::format_node;
use biome_markdown_parser::{MarkdownParserOptions, parse_markdown_with_cache};
use biome_markdown_syntax::{MarkdownLanguage, MarkdownSyntaxNode, MdRoot};
use biome_parser::NodeParse;
use biome_parser::db::AnalyzedSource;
use biome_rowan::{AstNode, NodeCache, SyntaxKind, TextRange, TextSize, TokenAtOffset};
use camino::Utf8Path;
use std::borrow::Cow;
use tracing::{debug, debug_span, error};

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct MarkdownFormatterSettings {
    pub line_ending: Option<LineEnding>,
    pub line_width: Option<LineWidth>,
    pub indent_width: Option<IndentWidth>,
    pub indent_style: Option<IndentStyle>,
    pub trailing_newline: Option<TrailingNewline>,
    pub enabled: Option<MarkdownFormatterEnabled>,
    pub prose_wrap: Option<ProseWrap>,
    pub format_embeds: Option<MarkdownFormatEmbeds>,
}

impl From<MarkdownFormatterConfiguration> for MarkdownFormatterSettings {
    fn from(configuration: MarkdownFormatterConfiguration) -> Self {
        Self {
            line_ending: configuration.line_ending,
            line_width: configuration.line_width,
            indent_width: configuration.indent_width,
            indent_style: configuration.indent_style,
            enabled: configuration.enabled,
            trailing_newline: configuration.trailing_newline,
            prose_wrap: configuration.prose_wrap,
            format_embeds: configuration.format_embeds,
        }
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct MarkdownParserSettings {
    pub frontmatter: Option<MarkdownParseFrontmatter>,
    pub gfm: Option<MarkdownParseGfm>,
    pub cjk_friendly_emphasis: Option<MarkdownParseCjkFriendlyEmphasis>,
}

impl From<MarkdownParserConfiguration> for MarkdownParserSettings {
    fn from(configuration: MarkdownParserConfiguration) -> Self {
        Self {
            frontmatter: configuration.frontmatter,
            gfm: configuration.gfm,
            cjk_friendly_emphasis: configuration.cjk_friendly_emphasis,
        }
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct MarkdownLinterSettings {
    pub enabled: Option<MarkdownLinterEnabled>,
    /// Whether lint rules and assist actions analyze the snippets of the file.
    /// Both read the analyzer options resolved from these settings.
    pub analyze_embeds: Option<MarkdownAnalyzeEmbeds>,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct MarkdownAssistSettings {
    pub enabled: Option<AssistEnabled>,
}

impl ServiceLanguage for MarkdownLanguage {
    type FormatterSettings = MarkdownFormatterSettings;
    type LinterSettings = MarkdownLinterSettings;
    type AssistSettings = MarkdownAssistSettings;
    type FormatOptions = MdFormatOptions;
    type ParserSettings = MarkdownParserSettings;
    type ParserOptions = MarkdownParserOptions;
    type EnvironmentSettings = ();

    fn lookup_settings(language: &LanguageListSettings) -> &LanguageSettings<Self> {
        &language.markdown
    }

    fn resolve_environment(_settings: &Settings) -> Option<&Self::EnvironmentSettings> {
        None
    }

    fn resolve_parse_options(
        overrides: &OverrideSettings,
        language: &Self::ParserSettings,
        _path: &BiomePath,
        file_source: &DocumentFileSource,
    ) -> Self::ParserOptions {
        Self::resolve_parse_options_by_indices(overrides, language, &[], file_source)
    }

    fn resolve_parse_options_by_indices(
        _overrides: &OverrideSettings,
        language: &Self::ParserSettings,
        _override_indices: &[usize],
        file_source: &DocumentFileSource,
    ) -> Self::ParserOptions {
        let markdown_source = file_source.to_markdown_file_source();
        let options = MarkdownParserOptions::default()
            .with_frontmatter(language.frontmatter.unwrap_or_default().into())
            .with_gfm(language.gfm.unwrap_or_default().into())
            .with_cjk_friendly_emphasis(
                markdown_source.is_some_and(|source| source.cjk_friendly_emphasis()),
            );
        #[cfg(feature = "lang_mdx")]
        let options = options.with_mdx(markdown_source.is_some_and(|source| source.is_mdx()));
        options
    }

    fn resolve_format_options(
        global: &FormatSettings,
        overrides: &OverrideSettings,
        language: &Self::FormatterSettings,
        override_indices: &[usize],
        file_source: &DocumentFileSource,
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
        let trailing_newline = language
            .trailing_newline
            .or(global.trailing_newline)
            .unwrap_or_default();
        let prose_wrap = language.prose_wrap.unwrap_or_default();
        let mut options =
            MdFormatOptions::new(file_source.to_markdown_file_source().unwrap_or_default())
                .with_indent_style(indent_style)
                .with_indent_width(indent_width)
                .with_line_width(line_width)
                .with_line_ending(line_ending)
                .with_trailing_newline(trailing_newline)
                .with_prose_wrap(prose_wrap);

        overrides.apply_override_markdown_format_options_by_indices(override_indices, &mut options);

        options
    }

    fn resolve_analyzer_options(
        global: &Settings,
        _language: &Self::LinterSettings,
        _environment: Option<&Self::EnvironmentSettings>,
        override_indices: &[usize],
        _file_source: &DocumentFileSource,
    ) -> AnalyzerOptions {
        let configuration = AnalyzerConfiguration::default()
            .with_rules(to_analyzer_rules_by_indices(global, override_indices));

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
                        pattern.languages.markdown.linter.enabled,
                        pattern.linter.enabled,
                    )
                    .filter(|_| {
                        // Then check whether the path satisfies
                        pattern.is_file_included(path)
                    })
                });

        overrides_activity
            .or(check_feature_activity(
                settings.languages.markdown.linter.enabled,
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
                        pattern.languages.markdown.formatter.enabled,
                        pattern.formatter.enabled,
                    )
                    .filter(|_| {
                        // Then check whether the path satisfies
                        pattern.is_file_included(path)
                    })
                });

        overrides_activity
            .or(check_feature_activity(
                settings.languages.markdown.formatter.enabled,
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
                    pattern.languages.markdown.formatter.enabled,
                    pattern.formatter.enabled,
                )
            });

        overrides_activity
            .or(check_feature_activity(
                settings.languages.markdown.formatter.enabled,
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
                        pattern.languages.markdown.assist.enabled,
                        pattern.assist.enabled,
                    )
                    .filter(|_| {
                        // Then check whether the path satisfies
                        pattern.is_file_included(path)
                    })
                });

        overrides_activity
            .or(check_feature_activity(
                settings.languages.markdown.assist.enabled,
                settings.assist.enabled,
            ))
            .unwrap_or_default()
            .into()
    }
}

#[salsa::interned]
struct MarkdownFormatOptionsInput {
    settings: SettingsIdentity,
    override_indices: Box<[usize]>,
    file_source: DocumentFileSource,
}

#[salsa::tracked(returns(clone))]
fn resolved_markdown_format_options<'db>(
    db: &'db dyn salsa::Database,
    input: MarkdownFormatOptionsInput<'db>,
) -> MdFormatOptions {
    input
        .settings(db)
        .as_ref()
        .format_options::<MarkdownLanguage>(input.override_indices(db), input.file_source(db))
}

#[salsa::interned]
struct MarkdownAnalyzerOptionsInput {
    settings: SettingsIdentity,
    override_indices: Box<[usize]>,
    file_source: DocumentFileSource,
}

#[salsa::tracked(returns(clone))]
fn resolved_markdown_analyzer_options<'db>(
    db: &'db dyn salsa::Database,
    input: MarkdownAnalyzerOptionsInput<'db>,
) -> AnalyzerOptions {
    input
        .settings(db)
        .as_ref()
        .analyzer_options::<MarkdownLanguage>(input.override_indices(db), input.file_source(db))
}

pub(in crate::file_handlers) fn resolve_format_options(
    source: &DocumentFileSource,
    settings: &SettingsWithEditor,
    workspace_db: &WorkspaceDb,
) -> MdFormatOptions {
    let query = settings.query();
    if query.inline_settings().is_some() {
        return settings.format_options::<MarkdownLanguage>(source);
    }
    let selected_settings = query
        .selection()
        .selected_settings(workspace_db, query.project());
    let query_db = workspace_db.settings_query_db();
    let input = MarkdownFormatOptionsInput::new(
        &query_db,
        selected_settings,
        query.override_indices(),
        *source,
    );
    resolved_markdown_format_options(&query_db, input)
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
        settings.analyzer_options::<MarkdownLanguage>(source)
    } else {
        let selected_settings = query
            .selection()
            .selected_settings(workspace_db, query.project());
        let query_db = workspace_db.settings_query_db();
        let input = MarkdownAnalyzerOptionsInput::new(
            &query_db,
            selected_settings,
            query.override_indices(),
            *source,
        );
        resolved_markdown_analyzer_options(&query_db, input)
    };
    finalize_analyzer_options(options, path, working_directory, suppression_reason)
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct MarkdownFileHandler;

impl ExtensionHandler for MarkdownFileHandler {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            enabled_for_path: EnabledForPath {
                formatter: Some(formatter_enabled),
                linter: Some(linter_enabled),
                assist: Some(assist_enabled),
                search: None,
                embedded_formatter: Some(format_embeds_enabled),
                embedded_linter: Some(analyze_embeds_enabled),
                embedded_assist: Some(analyze_embeds_enabled),
            },
            parser: ParserCapabilities {
                parse: Some(parse),
                parse_embedded_nodes: Some(parse_embedded_nodes),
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
                fix_all: Some(fix_all),
                rename: None,
                update_snippets: Some(update_snippets),
                #[cfg(feature = "md_embeds")]
                fix_all_snippets: Some(fix_all_snippets),
                #[cfg(not(feature = "md_embeds"))]
                fix_all_snippets: None,
                pull_diagnostics_and_actions: None,
            },
            formatter: FormatterCapabilities {
                format: Some(format),
                format_range: Some(format_range),
                format_on_type: Some(format_on_type),
                format_embedded: Some(format_embedded),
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

#[cfg(not(feature = "md_embeds"))]
fn parse_embedded_nodes(_params: ParseEmbeddedParams) -> ParseEmbedResult {
    ParseEmbedResult::default()
}

/// Returns whether the formatter formats the snippets of the Markdown file at
/// `path`, applying the last matching override that sets `formatEmbeds`.
fn format_embeds_enabled(path: &Utf8Path, settings: &SettingsWithEditor) -> bool {
    let settings = settings.effective_settings();
    settings
        .override_settings
        .patterns
        .iter()
        .rev()
        .find_map(|pattern| {
            pattern
                .languages
                .markdown
                .formatter
                .format_embeds
                .filter(|_| pattern.is_file_included(path))
        })
        .or(settings.languages.markdown.formatter.format_embeds)
        .unwrap_or_default()
        .into()
}

/// Returns whether lint rules and assist actions analyze the snippets of the
/// Markdown file at `path`, applying the last matching override that sets
/// `analyzeEmbeds`.
fn analyze_embeds_enabled(path: &Utf8Path, settings: &SettingsWithEditor) -> bool {
    let settings = settings.effective_settings();
    settings
        .override_settings
        .patterns
        .iter()
        .rev()
        .find_map(|pattern| {
            pattern
                .languages
                .markdown
                .linter
                .analyze_embeds
                .filter(|_| pattern.is_file_included(path))
        })
        .or(settings.languages.markdown.linter.analyze_embeds)
        .unwrap_or_default()
        .into()
}

fn formatter_enabled(path: &Utf8Path, settings: &SettingsWithEditor) -> bool {
    settings.formatter_enabled_for_file_path::<MarkdownLanguage>(path)
}

fn linter_enabled(path: &Utf8Path, settings: &SettingsWithEditor) -> bool {
    settings.linter_enabled_for_file_path::<MarkdownLanguage>(path)
}

fn assist_enabled(path: &Utf8Path, settings: &SettingsWithEditor) -> bool {
    settings.assist_enabled_for_file_path::<MarkdownLanguage>(path)
}

fn parse(
    _biome_path: &BiomePath,
    file_source: DocumentFileSource,
    text: &str,
    settings: &SettingsWithEditor,
    cache: &mut NodeCache,
) -> ParseResult {
    let options = settings.parse_options::<MarkdownLanguage>(_biome_path, &file_source);
    let parse = parse_markdown_with_cache(text, cache, options);
    let any_parse =
        NodeParse::new(parse.syntax().as_send().unwrap(), parse.into_diagnostics()).into();

    ParseResult {
        any_parse,
        language: Some(file_source),
    }
}

fn debug_syntax_tree(
    _biome_path: &BiomePath,
    parse: AnalyzedSource,
    workspace_db: WorkspaceDb,
) -> GetSyntaxTreeResult {
    let syntax: MarkdownSyntaxNode = parse.syntax(&workspace_db);
    let tree: MdRoot = parse.tree(&workspace_db);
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
    let formatted = format_node(options, &tree, Vec::new())?;

    let root_element = formatted.into_document();
    Ok(root_element.to_string())
}

pub(crate) fn format(
    document_file_source: &DocumentFileSource,
    parse: super::ParsedOrigin,
    settings: &SettingsWithEditor,
    workspace_db: WorkspaceDb,
) -> Result<Printed, WorkspaceError> {
    let options = resolve_format_options(document_file_source, settings, &workspace_db);
    debug!("{:?}", &options);
    let tree = parse.syntax(&workspace_db);
    let formatted = format_node(options, &tree, Vec::new())?;
    match formatted.print() {
        Ok(printed) => Ok(printed),
        Err(error) => {
            error!("The file couldn't be formatted");
            Err(WorkspaceError::FormatError(error.into()))
        }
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
    let printed = biome_markdown_formatter::format_range(options, &tree, range)?;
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
        .any(|node: MarkdownSyntaxNode| node.kind().is_bogus())
    {
        return Ok(format_on_type_noop(offset));
    }

    let printed =
        biome_markdown_formatter::format_range(options, &tree, root_node.text_trimmed_range())?;
    Ok(printed)
}

#[cfg(not(feature = "md_embeds"))]
fn format_embedded(
    document_file_source: &DocumentFileSource,
    parse: super::ParsedOrigin,
    settings: &SettingsWithEditor,
    _embedded_nodes: Vec<super::ParsedSnippetOrigin>,
    workspace_db: WorkspaceDb,
) -> Result<Printed, WorkspaceError> {
    format(document_file_source, parse, settings, workspace_db)
}

fn lint(params: LintParams) -> LintResults {
    lint_with_inspector(&params, None)
}

/// Lints Markdown. When `inspector` is set, the Markdown is embedded in
/// another file, whose ignore comments can also apply to the findings.
pub(crate) fn lint_with_inspector(
    params: &LintParams,
    inspector: Option<EmbeddedSignalInspector<'_, '_>>,
) -> LintResults {
    let _ = debug_span!("Linting Markdown file", path =? params.path, language =? params.language)
        .entered();
    let root: MdRoot = params.parsed_source.tree(&params.workspace_db);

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

    #[cfg(feature = "md_embeds")]
    let mut snippets = lint_embedded_nodes::snippet_analyzers(params);

    let mut process_lint = ProcessLint::new(params);

    let file_source = params
        .language
        .to_markdown_file_source()
        .unwrap_or_default();
    let (_, analyze_diagnostics) = match inspector {
        Some(inspector) => analyze_snippet(
            &root,
            filter,
            &analyzer_options,
            file_source,
            inspector,
            |signal| process_lint.process_signal(signal),
        ),
        #[cfg(feature = "md_embeds")]
        None => analyze_with_snippets(
            &root,
            filter,
            &analyzer_options,
            file_source,
            &mut snippets,
            |signal| process_lint.process_signal(signal),
        ),
        #[cfg(not(feature = "md_embeds"))]
        None => analyze(&root, filter, &analyzer_options, file_source, |signal| {
            process_lint.process_signal(signal)
        }),
    };

    let diagnostics = params.parsed_source.serde_diagnostics(&params.workspace_db);
    #[cfg(feature = "lang_mdx")]
    let mut diagnostics = diagnostics;
    // The syntax errors of MDX JavaScript belong to the document. Snippets
    // that aren't analyzed don't report them, so they're added here.
    #[cfg(feature = "lang_mdx")]
    if params
        .language
        .to_markdown_file_source()
        .is_some_and(|source| source.is_mdx())
    {
        let analyzed: rustc_hash::FxHashSet<_> = params
            .parsed_source
            .snippets(&params.workspace_db)
            .for_analysis(
                &params.parsed_source,
                params.language,
                params.analyze_embeds,
                &params.workspace_db,
            )
            .map(|snippet| snippet.content_range())
            .collect();
        diagnostics.extend(
            params
                .parsed_source
                .snippets(&params.workspace_db)
                .filter(|snippet| {
                    super::is_mdx_snippet(snippet, &params.workspace_db)
                        && !analyzed.contains(&snippet.content_range())
                })
                .flat_map(|snippet| snippet.serde_diagnostics()),
        );
    }

    let results = process_lint.into_result(diagnostics, analyze_diagnostics);
    #[cfg(feature = "md_embeds")]
    let mut results = results;
    #[cfg(feature = "md_embeds")]
    for snippet in snippets {
        results.extend(snippet.into_output());
    }
    results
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
        plugins: _,
        categories,
        working_directory,
        compute_actions,
    } = params;

    let _ = debug_span!("Code actions JSON",  range =? range, path =? path).entered();
    let tree: MdRoot = parsed_source.tree(&workspace_db);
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

    let filter = AnalysisFilter {
        categories,
        enabled_rules: Some(enabled_rules.as_slice()),
        disabled_rules: &disabled_rules,
        range,
    };

    let action_offset = parsed_source.diagnostic_offset();
    let file_source = language.to_markdown_file_source().unwrap_or_default();
    analyze(&tree, filter, &analyzer_options, file_source, |signal| {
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

#[tracing::instrument(level = "debug", skip_all)]
pub(crate) fn fix_all(
    params: FixAllParams,
    _inspector: Option<EmbeddedSignalInspector<'_, '_>>,
) -> Result<Option<FixedFileResult>, WorkspaceError> {
    let mut tree: MdRoot = params.parsed_source.tree(&params.workspace_db);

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
    let file_source = params
        .document_file_source
        .to_markdown_file_source()
        .unwrap_or_default();

    if matches!(params.fix_file_mode, FixFileMode::ApplySuppressions) {
        loop {
            let mut pending_actions = Vec::new();

            let (_, _) = analyze(&tree, filter, &analyzer_options, file_source, |signal| {
                if params.collect_final_diagnostics {
                    process_fix_all.collect_signal(signal, &mut pending_actions)
                } else {
                    process_fix_all.collect_signal_fixes_only(signal, &mut pending_actions)
                }
            });

            let result = process_fix_all.process_batch_actions(pending_actions, |root| {
                tree = match MdRoot::cast(root) {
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
        let mut pending_actions = Vec::new();

        let (_, _) = analyze(
            &tree,
            fixable_filter,
            &analyzer_options,
            file_source,
            |signal| process_fix_all.collect_signal_fixes_only(signal, &mut pending_actions),
        );

        let result = process_fix_all.process_batch_actions(pending_actions, |root| {
            tree = match MdRoot::cast(root) {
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
        let (_, _) = analyze(&tree, filter, &analyzer_options, file_source, |signal| {
            process_fix_all.collect_diagnostic_only(signal)
        });
    }

    Ok(Some(
        process_fix_all.finish(tree.syntax().as_send().unwrap()),
    ))
}

/// Fixes the snippets of a Markdown file. The ignore comments of the file
/// apply to the findings of the snippets.
#[cfg(feature = "md_embeds")]
fn fix_all_snippets(
    params: FixAllParams,
    snippets: Vec<SnippetFixAllParams>,
) -> Vec<Result<Option<FixedFileResult>, WorkspaceError>> {
    fix_snippets_in_host(snippets, fix_embedded_nodes::snippet_fixer, |fixers| {
        let root: MdRoot = params.parsed_source.tree(&params.workspace_db);
        let analyzer_options = resolve_analyzer_options(
            params.biome_path,
            params.working_directory,
            &params.document_file_source,
            params.suppression_reason.as_deref(),
            params.settings,
            &params.workspace_db,
        );
        let file_source = params
            .document_file_source
            .to_markdown_file_source()
            .unwrap_or_default();
        // No rule of the file is enabled: the analyzer reads the ignore
        // comments of the file and runs the fixers.
        let filter = AnalysisFilter {
            categories: params.rule_categories,
            enabled_rules: Some(&[]),
            disabled_rules: &[],
            range: None,
        };
        let (_, _) = analyze_with_snippets(
            &root,
            filter,
            &analyzer_options,
            file_source,
            fixers,
            |_| ControlFlow::<Never>::Continue(()),
        );
    })
}

/// Returns whether `snippet` is the JavaScript of an MDX construct that spans
/// lines inside a block quote. Its code was parsed with the quote's `>`
/// markers blanked, so a fix computed from it would drop those markers from
/// the document. Such a snippet only contributes its syntax errors and its
/// references.
#[cfg(feature = "lang_mdx")]
pub(crate) fn is_quoted_multiline_mdx_snippet(
    host: &super::ParsedOrigin,
    snippet: &super::ParsedSnippetOrigin,
    db: &WorkspaceDb,
) -> bool {
    use biome_markdown_syntax::MarkdownSyntaxKind;

    // Only MDX documents have MDX snippets, so the host is a Markdown tree.
    if !super::is_mdx_snippet(snippet, db) {
        return false;
    }
    let root: MarkdownSyntaxNode = host.syntax(db);
    let Some(token) = root
        .token_at_offset(snippet.content_range().start())
        .right_biased()
    else {
        return false;
    };
    matches!(
        token.kind(),
        MarkdownSyntaxKind::MDX_ESM_LITERAL
            | MarkdownSyntaxKind::MDX_EXPRESSION_LITERAL
            | MarkdownSyntaxKind::MDX_JSX_TAG_LITERAL
    ) && token.text_trimmed().contains(['\n', '\r'])
        && token
            .ancestors()
            .any(|node| node.kind() == MarkdownSyntaxKind::MD_QUOTE)
}

/// Returns whether `snippet` is an MDX expression that holds only comments,
/// such as `{/* biome-ignore lint: reason */}`. Its comments belong to the
/// Markdown document, which reads them as suppression comments, so the
/// snippet isn't analyzed on its own.
#[cfg(feature = "lang_mdx")]
pub(crate) fn is_mdx_comment_snippet(
    snippet: &super::ParsedSnippetOrigin,
    db: &WorkspaceDb,
) -> bool {
    use biome_js_syntax::AnyJsRoot;
    use biome_languages::javascript::{JsEmbeddingKind, MdxEmbeddingKind};

    let is_expression = snippet
        .file_source(db)
        .and_then(|source| source.to_js_file_source())
        .is_some_and(|source| {
            matches!(
                source.as_embedding_kind(),
                JsEmbeddingKind::Mdx {
                    kind: MdxEmbeddingKind::Expression
                }
            )
        });
    is_expression
        && matches!(
            snippet.parsed_origin().parse(db).tree::<AnyJsRoot>(),
            AnyJsRoot::JsExpressionTemplateRoot(root) if root.expression().is_none()
        )
}
