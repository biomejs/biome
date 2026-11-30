mod go_to;
#[cfg(feature = "html_embeds")]
mod parse_embedded_nodes;

use super::{
    AnalyzerCapabilities, AnalyzerVisitorBuilder, AnalyzerVisitorResult, Capabilities,
    CodeActionsParams, DebugCapabilities, DocumentFileSource, EditorCapabilities, EnabledForPath,
    ExtensionHandler, FixAllParams, FixedFileResult, FormatterCapabilities, LintParams,
    LintResults, ParseResult, ParsedOrigin, ParserCapabilities, ProcessFixAll, ProcessLint,
    SearchCapabilities, UpdateSnippetsNodes, UpdatedSnippets,
};
#[cfg(feature = "html_embeds")]
use super::{LintSnippetAnalyzer, SnippetFixAllParams, SnippetFixer, fix_snippets_in_host};
#[cfg(not(feature = "html_embeds"))]
use super::{ParseEmbedResult, ParseEmbeddedParams};
use crate::configuration::to_analyzer_rules_by_indices;
use crate::db::WorkspaceDb;
#[cfg(feature = "html_embeds")]
use crate::embed::EmbedContent;
use crate::file_handlers::html::go_to::{resolve_binding_html, resolve_definition};
#[cfg(feature = "html_embeds")]
use crate::file_handlers::html::parse_embedded_nodes::parse_embedded_nodes;
#[cfg(feature = "html_embeds")]
use crate::file_handlers::{css, javascript, json};
use crate::settings::{
    OverrideSettings, SettingsIdentity, SettingsWithEditor, check_feature_activity,
    check_override_feature_activity, finalize_analyzer_options,
};
use crate::workspace::CodeAction;
use crate::workspace::FixFileMode;
use crate::workspace::PullActionsResult;
use crate::{
    WorkspaceError,
    settings::{ServiceLanguage, Settings},
    workspace::GetSyntaxTreeResult,
};
#[cfg(feature = "html_embeds")]
use biome_analyze::SnippetAnalyzer;
use biome_analyze::SuppressionComment;
use biome_analyze::{
    ActionFilter, AnalysisFilter, AnalyzerConfiguration, AnalyzerOptions, AnalyzerSignal,
    AnalyzerSuppression, ControlFlow, EmbeddedSignalInspector, Never, Suppression,
};
use biome_configuration::html::{
    HtmlAssistConfiguration, HtmlAssistEnabled, HtmlFormatterConfiguration, HtmlFormatterEnabled,
    HtmlLinterConfiguration, HtmlLinterEnabled, HtmlParseInterpolation, HtmlParseVue,
    HtmlParserConfiguration,
};
#[cfg(feature = "html_embeds")]
use biome_css_parser::{CssParserOptions, parse_css};
#[cfg(feature = "html_embeds")]
use biome_css_syntax::CssLanguage;
use biome_formatter::rowan::Printed;
#[cfg(feature = "html_embeds")]
use biome_formatter::rowan::prelude::{
    Document, Interned, RowanSource, SimpleFormatContext, format_args, format_with, group, indent,
    line_suffix_boundary, soft_line_break, text, token,
};
#[cfg(feature = "html_embeds")]
use biome_formatter::rowan::{FormatElement, LineMode};
use biome_formatter::{
    AttributePosition, BracketSameLine, IndentStyle, IndentWidth, LineEnding, LineWidth,
    TrailingNewline,
};
#[cfg(feature = "html_embeds")]
use biome_formatter::{Buffer, QuoteStyle, SimpleFormatOptions};
use biome_fs::BiomePath;
#[cfg(feature = "html_embeds")]
use biome_html_analyze::analyze_with_snippets;
use biome_html_analyze::{HtmlAnalyzerServices, HtmlSuppression, analyze, analyze_snippet};
use biome_html_factory::make::{html_string_literal, html_string_literal_single_quotes, ident};
use biome_html_formatter::context::SelfCloseVoidElements;
use biome_html_formatter::{
    HtmlFormatOptions,
    context::{IndentScriptAndStyle, WhitespaceSensitivity},
    format_node, format_node_with_verbatim_ranges,
};
use biome_html_parser::{HtmlParserOptions, parse_html_with_cache};
use biome_html_syntax::element_ext::{AnyEmbeddedContent, AnyHtmlTagElement};
use biome_html_syntax::{
    HtmlAttribute, HtmlAttributeInitializerClause, HtmlLanguage, HtmlRoot, HtmlSyntaxNode,
    HtmlSyntaxToken, VueVForValue,
};
#[cfg(feature = "html_embeds")]
use biome_html_syntax::{HtmlSingleTextExpression, HtmlSyntaxKind, HtmlTextExpression};
#[cfg(feature = "html_embeds")]
use biome_js_analyze::JsSuppression;
#[cfg(feature = "html_embeds")]
use biome_js_formatter::context::Semicolons;
#[cfg(feature = "html_embeds")]
use biome_js_parser::{JsParserOptions, parse as parse_js};
#[cfg(feature = "html_embeds")]
use biome_js_syntax::{
    AnyJsExpression, AnyJsRoot, AnyJsStatement, JsLanguage, JsScript, JsSyntaxToken,
    JsTemplateChunkElement,
};
#[cfg(feature = "html_embeds")]
use biome_json_syntax::JsonLanguage;
use biome_languages::HtmlFileSource;
#[cfg(feature = "html_embeds")]
use biome_languages::html::HtmlVariant;
#[cfg(feature = "html_embeds")]
use biome_parser::AnyParse;
use biome_parser::db::AnalyzedSource;
use biome_rowan::{AstNode, BatchMutation, NodeCache, TextRange, TextSize};
#[cfg(feature = "html_embeds")]
use biome_rowan::{AstNodeList, TokenAtOffset};
use camino::Utf8Path;
use rustc_hash::FxHashMap;
use std::borrow::Cow;
use std::fmt::Debug;
use tracing::{debug_span, error, instrument, trace_span};

struct HtmlSuppressionService {
    html: HtmlSuppression,
    #[cfg(feature = "html_embeds")]
    snippets: FxHashMap<TextRange, (JsSyntaxToken, TextSize)>,
}

impl HtmlSuppressionService {
    #[cfg(not(feature = "html_embeds"))]
    fn new(
        _root: &HtmlRoot,
        _source: HtmlFileSource,
        _parsed: &ParsedOrigin,
        _db: &WorkspaceDb,
    ) -> Self {
        Self {
            html: HtmlSuppression,
        }
    }

    #[cfg(feature = "html_embeds")]
    fn new(
        root: &HtmlRoot,
        source: HtmlFileSource,
        parsed: &ParsedOrigin,
        db: &WorkspaceDb,
    ) -> Self {
        let mut snippets = FxHashMap::default();
        if source.is_astro() {
            let existing: FxHashMap<_, _> = parsed
                .snippets(db)
                .filter(|snippet| {
                    snippet
                        .file_source(db)
                        .and_then(|source| source.to_js_file_source())
                        .is_some_and(|source| source.as_embedding_kind().is_astro_template())
                })
                .filter_map(|snippet| Self::comment_only_token(&snippet.parsed_origin().parse(db)))
                .map(|token| (token.token_text(), token))
                .collect();
            for expression in root
                .syntax()
                .descendants()
                .filter_map(HtmlSingleTextExpression::cast)
            {
                if !expression.syntax().parent().is_some_and(|parent| {
                    matches!(
                        parent.kind(),
                        HtmlSyntaxKind::HTML_ELEMENT_LIST | HtmlSyntaxKind::HTML_ROOT_ITEM_LIST
                    )
                }) {
                    continue;
                }
                let Some(token) = expression
                    .expression()
                    .and_then(|body| body.html_literal_token().ok())
                else {
                    continue;
                };
                let range = token.text_range();
                // Host fixes may shift a comment without changing its guest text.
                let Some(guest_token) = existing.get(&token.token_text()) else {
                    continue;
                };
                if let Some(guest_token) =
                    Self::host_comment_token(root, range, guest_token.clone())
                {
                    snippets.insert(token.text_trimmed_range(), (guest_token, range.start()));
                }
            }
        }
        Self {
            html: HtmlSuppression,
            snippets,
        }
    }

    #[cfg(feature = "html_embeds")]
    fn comment_only_token(parsed: &AnyParse) -> Option<JsSyntaxToken> {
        if parsed.has_errors() {
            return None;
        }
        let AnyJsRoot::JsExpressionTemplateRoot(guest) = parsed.tree::<AnyJsRoot>() else {
            return None;
        };
        if guest.expression().is_some() {
            return None;
        }
        let eof = guest.eof_token().ok()?;
        if !(eof.has_leading_comments() || eof.has_trailing_comments())
            || eof.leading_trivia().has_skipped()
            || eof.trailing_trivia().has_skipped()
        {
            return None;
        }
        Some(eof)
    }

    #[cfg(feature = "html_embeds")]
    fn host_comment_token(
        root: &HtmlRoot,
        range: TextRange,
        eof: JsSyntaxToken,
    ) -> Option<JsSyntaxToken> {
        let token = match root.syntax().token_at_offset(range.start()) {
            TokenAtOffset::Single(token) | TokenAtOffset::Between(_, token) => token,
            TokenAtOffset::None => return None,
        };
        if token.text_range() != range {
            return None;
        }
        let body = HtmlTextExpression::cast(token.parent()?)?;
        let expression = body.parent::<HtmlSingleTextExpression>()?;
        expression.syntax().parent().filter(|parent| {
            matches!(
                parent.kind(),
                HtmlSyntaxKind::HTML_ELEMENT_LIST | HtmlSyntaxKind::HTML_ROOT_ITEM_LIST
            )
        })?;
        expression.l_curly_token().ok()?;
        expression.r_curly_token().ok()?;
        if eof.text() != token.text() {
            return None;
        }
        Some(eof)
    }
}

/// Identifies template comments owned by HTML analysis while retaining their
/// guest parse for formatting and suppression extraction.
#[cfg(feature = "html_embeds")]
pub(crate) fn is_astro_template_comment(
    host: &ParsedOrigin,
    source: DocumentFileSource,
    snippet: &super::ParsedSnippetOrigin,
    db: &WorkspaceDb,
) -> bool {
    if !source
        .to_html_file_source()
        .is_some_and(|source| source.is_astro())
        || !snippet
            .file_source(db)
            .and_then(|source| source.to_js_file_source())
            .is_some_and(|source| source.as_embedding_kind().is_astro_template())
    {
        return false;
    }
    let Some(token) =
        HtmlSuppressionService::comment_only_token(&snippet.parsed_origin().parse(db))
    else {
        return false;
    };
    HtmlSuppressionService::host_comment_token(&host.tree(db), snippet.content_range(), token)
        .is_some()
}

impl Suppression for HtmlSuppressionService {
    type Diagnostic = <HtmlSuppression as Suppression>::Diagnostic;

    fn parse_comment<'a>(
        &self,
        text: &'a str,
        range: TextRange,
    ) -> Vec<Result<AnalyzerSuppression<'a>, Self::Diagnostic>> {
        self.html.parse_comment(text, range)
    }

    #[cfg(feature = "html_embeds")]
    fn parse_snippet(&self, range: TextRange) -> Vec<SuppressionComment<'_, Self::Diagnostic>> {
        let Some((token, offset)) = self.snippets.get(&range) else {
            return Vec::new();
        };
        token
            .leading_trivia()
            .pieces()
            .chain(token.trailing_trivia().pieces())
            .filter(|piece| piece.is_comments())
            .filter_map(|piece| {
                let relative_range = piece.text_range() - token.text_range().start();
                let text = &token.text()[relative_range];
                let range = relative_range + *offset;
                let suppressions = JsSuppression.parse_comment(text, range);
                (!suppressions.is_empty()).then_some(SuppressionComment {
                    range,
                    suppressions,
                })
            })
            .collect()
    }

    #[cfg(not(feature = "html_embeds"))]
    fn parse_snippet(&self, _range: TextRange) -> Vec<SuppressionComment<'_, Self::Diagnostic>> {
        Vec::new()
    }

    #[cfg(feature = "html_embeds")]
    fn has_snippet_comments(&self) -> bool {
        !self.snippets.is_empty()
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct HtmlParserSettings {
    pub interpolation: Option<HtmlParseInterpolation>,
    pub vue: Option<HtmlParseVue>,
}

impl From<HtmlParserConfiguration> for HtmlParserSettings {
    fn from(configuration: HtmlParserConfiguration) -> Self {
        Self {
            interpolation: configuration.interpolation,
            vue: configuration.vue,
        }
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct HtmlFormatterSettings {
    pub enabled: Option<HtmlFormatterEnabled>,
    pub line_ending: Option<LineEnding>,
    pub line_width: Option<LineWidth>,
    pub indent_width: Option<IndentWidth>,
    pub indent_style: Option<IndentStyle>,
    pub attribute_position: Option<AttributePosition>,
    pub bracket_same_line: Option<BracketSameLine>,
    pub whitespace_sensitivity: Option<WhitespaceSensitivity>,
    pub indent_script_and_style: Option<IndentScriptAndStyle>,
    pub self_close_void_elements: Option<SelfCloseVoidElements>,
    pub trailing_newline: Option<TrailingNewline>,
}

impl From<HtmlFormatterConfiguration> for HtmlFormatterSettings {
    fn from(config: HtmlFormatterConfiguration) -> Self {
        Self {
            enabled: config.enabled,
            line_ending: config.line_ending,
            line_width: config.line_width,
            indent_width: config.indent_width,
            indent_style: config.indent_style,
            attribute_position: config.attribute_position,
            bracket_same_line: config.bracket_same_line,
            whitespace_sensitivity: config.whitespace_sensitivity,
            indent_script_and_style: config.indent_script_and_style,
            self_close_void_elements: config.self_close_void_elements,
            trailing_newline: config.trailing_newline,
        }
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct HtmlLinterSettings {
    pub enabled: Option<HtmlLinterEnabled>,
}

impl From<HtmlLinterConfiguration> for HtmlLinterSettings {
    fn from(configuration: HtmlLinterConfiguration) -> Self {
        Self {
            enabled: configuration.enabled,
        }
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct HtmlAssistSettings {
    pub enabled: Option<HtmlAssistEnabled>,
}

impl From<HtmlAssistConfiguration> for HtmlAssistSettings {
    fn from(configuration: HtmlAssistConfiguration) -> Self {
        Self {
            enabled: configuration.enabled,
        }
    }
}

impl ServiceLanguage for HtmlLanguage {
    type FormatterSettings = HtmlFormatterSettings;
    type LinterSettings = HtmlLinterSettings;
    type FormatOptions = HtmlFormatOptions;
    type ParserSettings = HtmlParserSettings;
    type EnvironmentSettings = ();
    type AssistSettings = HtmlAssistSettings;

    fn lookup_settings(
        languages: &crate::settings::LanguageListSettings,
    ) -> &crate::settings::LanguageSettings<Self> {
        &languages.html
    }

    fn resolve_format_options(
        global: &crate::settings::FormatSettings,
        overrides: &crate::settings::OverrideSettings,
        language: &Self::FormatterSettings,
        override_indices: &[usize],
        file_source: &DocumentFileSource,
    ) -> Self::FormatOptions {
        let file_source = file_source.to_html_file_source().unwrap_or_default();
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
        let attribute_position = language
            .attribute_position
            .or(global.attribute_position)
            .unwrap_or_default();
        let bracket_same_line = language
            .bracket_same_line
            .or(global.bracket_same_line)
            .unwrap_or_default();
        let whitespace_sensitivity = language.whitespace_sensitivity.unwrap_or_default();
        let indent_script_and_style = language.indent_script_and_style.unwrap_or_default();
        let self_close_void_elements = language.self_close_void_elements.unwrap_or_default();
        let trailing_newline = language.trailing_newline.unwrap_or_default();

        let mut options = HtmlFormatOptions::new(file_source)
            .with_indent_style(indent_style)
            .with_indent_width(indent_width)
            .with_line_width(line_width)
            .with_line_ending(line_ending)
            .with_attribute_position(attribute_position)
            .with_bracket_same_line(bracket_same_line)
            .with_whitespace_sensitivity(whitespace_sensitivity)
            .with_indent_script_and_style(indent_script_and_style)
            .with_self_close_void_elements(self_close_void_elements)
            .with_trailing_newline(trailing_newline);

        overrides.apply_override_html_format_options_by_indices(override_indices, &mut options);

        options
    }

    fn resolve_analyzer_options(
        global: &Settings,
        _language: &Self::LinterSettings,
        _environment: Option<&Self::EnvironmentSettings>,
        override_indices: &[usize],
        _file_source: &super::DocumentFileSource,
    ) -> AnalyzerOptions {
        let configuration = AnalyzerConfiguration::default()
            .with_rules(to_analyzer_rules_by_indices(global, override_indices))
            .with_tailwind(global.tailwind.clone());

        AnalyzerOptions::default().with_configuration(configuration)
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
                        pattern.languages.html.formatter.enabled,
                        pattern.formatter.enabled,
                    )
                    .filter(|_| {
                        // Then check whether the path satisfies
                        pattern.is_file_included(path)
                    })
                });

        overrides_activity
            .or(check_feature_activity(
                settings.languages.html.formatter.enabled,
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
                    pattern.languages.html.formatter.enabled,
                    pattern.formatter.enabled,
                )
            });

        overrides_activity
            .or(check_feature_activity(
                settings.languages.html.formatter.enabled,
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
                        pattern.languages.html.assist.enabled,
                        pattern.assist.enabled,
                    )
                    .filter(|_| {
                        // Then check whether the path satisfies
                        pattern.is_file_included(path)
                    })
                });

        overrides_activity
            .or(check_feature_activity(
                settings.languages.html.assist.enabled,
                settings.assist.enabled,
            ))
            .unwrap_or_default()
            .into()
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
                        pattern.languages.html.linter.enabled,
                        pattern.linter.enabled,
                    )
                    .filter(|_| {
                        // Then check whether the path satisfies
                        pattern.is_file_included(path)
                    })
                });
        overrides_activity
            .or(check_feature_activity(
                settings.languages.html.linter.enabled,
                settings.linter.enabled,
            ))
            .unwrap_or_default()
            .into()
    }

    fn resolve_environment(_settings: &Settings) -> Option<&Self::EnvironmentSettings> {
        None
    }

    type ParserOptions = HtmlParserOptions;

    fn resolve_parse_options(
        overrides: &OverrideSettings,
        language: &Self::ParserSettings,
        path: &BiomePath,
        file_source: &DocumentFileSource,
    ) -> Self::ParserOptions {
        let html_file_source = file_source.to_html_file_source().unwrap_or_default();
        let mut options = HtmlParserOptions::from(&html_file_source);
        if language.interpolation.unwrap_or_default().into() && html_file_source.is_html() {
            options = options.with_double_text_expression();
        }
        if language.vue.unwrap_or_default().into() && html_file_source.is_html() {
            options = options.with_vue().with_double_text_expression();
        }

        overrides.apply_override_html_parser_options(path.as_path(), &mut options);

        options
    }

    fn resolve_parse_options_by_indices(
        overrides: &OverrideSettings,
        language: &Self::ParserSettings,
        override_indices: &[usize],
        file_source: &DocumentFileSource,
    ) -> Self::ParserOptions {
        let html_file_source = file_source.to_html_file_source().unwrap_or_default();
        let mut options = HtmlParserOptions::from(&html_file_source);
        if language.interpolation.unwrap_or_default().into() && html_file_source.is_html() {
            options = options.with_double_text_expression();
        }
        if language.vue.unwrap_or_default().into() && html_file_source.is_html() {
            options = options.with_vue().with_double_text_expression();
        }

        overrides.apply_override_html_parser_options_by_indices(override_indices, &mut options);

        options
    }
}

#[salsa::interned]
struct HtmlFormatOptionsInput {
    settings: SettingsIdentity,
    override_indices: Box<[usize]>,
    file_source: DocumentFileSource,
}

#[salsa::tracked(returns(clone))]
fn resolved_html_format_options<'db>(
    db: &'db dyn salsa::Database,
    input: HtmlFormatOptionsInput<'db>,
) -> HtmlFormatOptions {
    input
        .settings(db)
        .as_ref()
        .format_options::<HtmlLanguage>(input.override_indices(db), input.file_source(db))
}

#[salsa::interned]
struct HtmlAnalyzerOptionsInput {
    settings: SettingsIdentity,
    override_indices: Box<[usize]>,
    file_source: DocumentFileSource,
}

#[salsa::tracked(returns(clone))]
fn resolved_html_analyzer_options<'db>(
    db: &'db dyn salsa::Database,
    input: HtmlAnalyzerOptionsInput<'db>,
) -> AnalyzerOptions {
    input
        .settings(db)
        .as_ref()
        .analyzer_options::<HtmlLanguage>(input.override_indices(db), input.file_source(db))
}

pub(in crate::file_handlers) fn resolve_format_options(
    source: &DocumentFileSource,
    settings: &SettingsWithEditor,
    workspace_db: &WorkspaceDb,
) -> HtmlFormatOptions {
    let query = settings.query();
    if query.inline_settings().is_some() {
        return settings.format_options::<HtmlLanguage>(source);
    }
    let selected_settings = query
        .selection()
        .selected_settings(workspace_db, query.project());
    let query_db = workspace_db.settings_query_db();
    let input = HtmlFormatOptionsInput::new(
        &query_db,
        selected_settings,
        query.override_indices(),
        *source,
    );
    resolved_html_format_options(&query_db, input)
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
        settings.analyzer_options::<HtmlLanguage>(source)
    } else {
        let selected_settings = query
            .selection()
            .selected_settings(workspace_db, query.project());
        let query_db = workspace_db.settings_query_db();
        let input = HtmlAnalyzerOptionsInput::new(
            &query_db,
            selected_settings,
            query.override_indices(),
            *source,
        );
        resolved_html_analyzer_options(&query_db, input)
    };
    finalize_analyzer_options(options, path, working_directory, suppression_reason)
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct HtmlFileHandler;

impl ExtensionHandler for HtmlFileHandler {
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
                rename: None,
                fix_all: Some(fix_all),
                update_snippets: Some(update_snippets),
                #[cfg(feature = "html_embeds")]
                fix_all_snippets: Some(fix_all_snippets),
                #[cfg(not(feature = "html_embeds"))]
                fix_all_snippets: None,
                pull_diagnostics_and_actions: None,
            },
            formatter: FormatterCapabilities {
                format: Some(format),
                format_range: None,
                format_on_type: None,
                format_embedded: Some(format_embedded),
            },
            search: SearchCapabilities { search: None },
            editors: EditorCapabilities {
                resolve_binding: Some(resolve_binding_html),
                resolve_definition: Some(resolve_definition),
                complete: None,
                hover: None,
                resolve_type_binding: None,
                resolve_import: None,
            },
        }
    }
}

fn formatter_enabled(path: &Utf8Path, settings: &SettingsWithEditor) -> bool {
    settings.formatter_enabled_for_file_path::<HtmlLanguage>(path)
}

fn linter_enabled(path: &Utf8Path, settings: &SettingsWithEditor) -> bool {
    settings.linter_enabled_for_file_path::<HtmlLanguage>(path)
}

fn assist_enabled(path: &Utf8Path, settings: &SettingsWithEditor) -> bool {
    settings.assist_enabled_for_file_path::<HtmlLanguage>(path)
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
    let options = settings.parse_options::<HtmlLanguage>(biome_path, &file_source);
    let parse = parse_html_with_cache(text, cache, options);

    ParseResult {
        any_parse: parse.into(),
        language: Some(file_source),
    }
}

#[cfg(not(feature = "html_embeds"))]
fn parse_embedded_nodes(_params: ParseEmbeddedParams) -> ParseEmbedResult {
    ParseEmbedResult::default()
}

/// Result of parsing a matched embed.
#[cfg(feature = "html_embeds")]
struct ParsedEmbed {
    /// The parsed snippet + file source, ready to push to `nodes`.
    node: (AnyParse, EmbedContent, DocumentFileSource),
    /// If JS was parsed, the resolved JsFileSource (for `embedded_file_source` capture).
    js_file_source: Option<biome_languages::JsFileSource>,
}

/// Shared parsing context passed to `parse_matched_embed`.
/// Groups the arguments that stay constant across all embed parses within a
/// single `parse_embedded_nodes` invocation.
#[cfg(feature = "html_embeds")]
struct EmbedParseContext<'a, 'b> {
    cache: &'a mut NodeCache,
    biome_path: &'a BiomePath,
    host_file_source: &'a HtmlFileSource,
    settings: &'a SettingsWithEditor<'b>,
}

fn debug_syntax_tree(
    _biome_path: &BiomePath,
    parse: AnalyzedSource,
    workspace_db: WorkspaceDb,
) -> GetSyntaxTreeResult {
    let syntax: HtmlSyntaxNode = parse.syntax(&workspace_db);
    let tree: HtmlRoot = parse.tree(&workspace_db);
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

#[tracing::instrument(level = "debug", skip(parse, settings, workspace_db))]
fn format(
    document_file_source: &DocumentFileSource,
    parse: super::ParsedOrigin,
    settings: &SettingsWithEditor,
    workspace_db: WorkspaceDb,
) -> Result<Printed, WorkspaceError> {
    let options = resolve_format_options(document_file_source, settings, &workspace_db);

    let tree = parse.syntax(&workspace_db);
    let formatted = format_node(options, &tree, Vec::new())?;

    match formatted.print() {
        Ok(printed) => Ok(printed),
        Err(error) => Err(WorkspaceError::FormatError(error.into())),
    }
}

#[cfg(feature = "html_embeds")]
fn format_embedded(
    document_file_source: &DocumentFileSource,
    parse: super::ParsedOrigin,
    settings: &SettingsWithEditor,
    embedded_nodes: Vec<super::ParsedSnippetOrigin>,
    workspace_db: WorkspaceDb,
) -> Result<Printed, WorkspaceError> {
    let options = resolve_format_options(document_file_source, settings, &workspace_db);

    let tree = parse.syntax(&workspace_db);

    // The HTML formatter writes a placeholder for each snippet, and the closure
    // below replaces it with the formatted code. A snippet that can't be
    // formatted keeps the HTML formatter's output.
    let preserve_failed_snippets = document_file_source
        .to_html_file_source()
        .is_some_and(|source| source.is_astro());
    let mut snippets = FxHashMap::default();
    let mut verbatim_snippet_ranges = Vec::new();
    for snippet in embedded_nodes {
        let range = snippet.content_range();
        if preserve_failed_snippets && snippet.parsed_origin().parse(&workspace_db).has_errors() {
            verbatim_snippet_ranges.push(range);
        } else {
            snippets.insert(range, snippet);
        }
    }
    let mut formatted = format_node_with_verbatim_ranges(
        options,
        &tree,
        snippets.keys().copied().collect(),
        verbatim_snippet_ranges,
    )?;
    formatted.format_embedded(move |range| {
        let snippet = snippets.get(&range)?;
        let snippet_file_source = snippet.file_source(&workspace_db)?;
        let parse = snippet.parsed_origin().parse(&workspace_db);
        if parse.has_errors() {
            return None;
        }
        let attribute_snippet = AttributeSnippet::find(&tree, range);

        let document = match snippet_file_source {
            DocumentFileSource::Js(_) => {
                let root = parse.tree::<AnyJsRoot>();
                let is_comment_only = matches!(
                    &root,
                    AnyJsRoot::JsExpressionTemplateRoot(template) if template.expression().is_none()
                );
                match &root {
                    // The JavaScript formatter adds a space after a comment that is
                    // the only content of an expression, such as `{/* note */}`. A
                    // line comment, as in Astro's `{// note⏎}`, still needs the line
                    // break that ends it.
                    _ if is_comment_only && !ends_with_line_comment(root.syntax()) => {
                        return None;
                    }
                    // A script in an attribute value holds the statements of a Vue
                    // event handler, such as `@click="count++"`.
                    AnyJsRoot::JsExpressionTemplateRoot(_)
                    | AnyJsRoot::JsVueSlotPropsRoot(_)
                    | AnyJsRoot::JsVueGenericRoot(_)
                    | AnyJsRoot::JsScript(_) => {}
                    _ if attribute_snippet.is_some() => return None,
                    _ => {}
                }
                let mut js_options = javascript::resolve_format_options(
                    &snippet_file_source,
                    settings,
                    &workspace_db,
                );
                // An attribute value is written between double quotes.
                if attribute_snippet.is_some() {
                    js_options = js_options
                        .with_quote_style(QuoteStyle::Single)
                        .with_jsx_quote_style(QuoteStyle::Single)
                        .with_trailing_newline(TrailingNewline::from(false));
                }
                // Vue compiles an event handler as the body of a function only
                // when it contains a `;`, and as an expression otherwise.
                let handler_needs_semicolon = match &root {
                    AnyJsRoot::JsScript(script) if attribute_snippet.is_some() => {
                        !is_single_expression_statement(script)
                    }
                    _ => false,
                };
                if handler_needs_semicolon {
                    js_options = js_options.with_semicolons(Semicolons::Always);
                }
                let node = parse.embedded_syntax::<JsLanguage>();
                let formatted =
                    biome_js_formatter::format_node_with_offset(js_options, &node).ok()?;
                // The preferred quote gives way to the other one when it needs
                // fewer escapes, and template literals and comments keep their
                // quotes. Either would end the attribute value early.
                if attribute_snippet.is_some() {
                    let printed = formatted.print().ok()?;
                    if printed.as_code().contains('"') {
                        return None;
                    }
                    // Vue splits a `v-for` value at the first `in` or `of`
                    // between whitespace, so a default value can't contain
                    // one that its source didn't have, such as `'k' in obj`
                    // formatted from `'k'in obj`.
                    if matches!(attribute_snippet, Some(AttributeSnippet::VForDefault))
                        && contains_v_for_operator(printed.as_code())
                    {
                        return None;
                    }
                    // Removing an empty statement, such as the `;` of
                    // `if (ok) {};`, can leave a handler without any `;`.
                    if handler_needs_semicolon && !printed.as_code().contains(';') {
                        return None;
                    }
                }
                match attribute_snippet {
                    Some(AttributeSnippet::Value) => {
                        format_attribute_value(&root, formatted.into_document())?
                    }
                    // A line comment that the formatter prints last would comment
                    // out the delimiter that the host writes after the snippet,
                    // such as the `}` of a Svelte or Astro expression. A hard line
                    // ends it first; unlike a line suffix boundary, it doesn't
                    // make the groups before it break. The formatter already ends
                    // a comment that is the only content of an expression with
                    // one.
                    _ if ends_with_line_comment(root.syntax()) && !is_comment_only => {
                        let mut elements = formatted.into_document().into_elements();
                        elements.push(FormatElement::Line(LineMode::Hard));
                        Document::from(elements)
                    }
                    _ => formatted.into_document(),
                }
            }
            DocumentFileSource::Json(_) => {
                let json_options =
                    json::resolve_format_options(&snippet_file_source, settings, &workspace_db);
                let node = parse.embedded_syntax::<JsonLanguage>();
                biome_json_formatter::format_node_with_offset(json_options, &node)
                    .ok()?
                    .into_document()
            }
            DocumentFileSource::Css(_) => {
                let mut css_options =
                    css::resolve_format_options(&snippet_file_source, settings, &workspace_db);
                if attribute_snippet.is_some() {
                    css_options = css_options
                        .with_quote_style(QuoteStyle::Single)
                        .with_trailing_newline(TrailingNewline::from(false));
                }
                let node = parse.embedded_syntax::<CssLanguage>();
                let formatted =
                    biome_css_formatter::format_node_with_offset(css_options, &node).ok()?;
                if attribute_snippet.is_some() {
                    let printed = formatted.print().ok()?;
                    if printed.as_code().contains(['\n', '\r']) {
                        return None;
                    }
                    format_css_attribute_value(printed.as_code())?
                } else {
                    formatted.into_document()
                }
            }
            _ => return None,
        };
        Some(document)
    });

    // Propagate expand flags again after inserting embedded content,
    // so that groups inside the embedded documents properly expand.
    formatted.propagate_expand();

    match formatted.print() {
        Ok(printed) => Ok(printed),
        Err(error) => Err(WorkspaceError::FormatError(error.into())),
    }
}

/// Returns whether a `//` comment follows the last token of the snippet
/// `root`, which the formatter then prints last.
#[cfg(feature = "html_embeds")]
fn ends_with_line_comment(root: &biome_js_syntax::JsSyntaxNode) -> bool {
    let Some(eof) = root.last_token() else {
        return false;
    };
    let is_line_comment = |piece: biome_rowan::SyntaxTriviaPiece<JsLanguage>| {
        piece.kind().is_single_line_comment() && piece.text().starts_with("//")
    };
    eof.leading_trivia().pieces().any(is_line_comment)
        || eof
            .prev_token()
            .is_some_and(|token| token.trailing_trivia().pieces().any(is_line_comment))
}

/// An embedded snippet written inside the quotes of an attribute value. The
/// HTML formatter writes such a value between double quotes.
#[cfg(feature = "html_embeds")]
#[derive(Clone, Copy)]
enum AttributeSnippet {
    /// The snippet is the whole value, such as the expression of a Vue
    /// directive. Its formatted code replaces the value, quotes included.
    Value,
    /// The snippet is the expression of a `v-for`, which follows the binding
    /// and the operator.
    VForExpression,
    /// The snippet is the default value of a binding of a `v-for`, such as
    /// `fallback` in `{ item = fallback } in items`.
    VForDefault,
}

#[cfg(feature = "html_embeds")]
impl AttributeSnippet {
    /// Returns the kind of the attribute snippet whose content spans `range`,
    /// or `None` when the snippet isn't inside an attribute value.
    fn find(root: &HtmlSyntaxNode, range: TextRange) -> Option<Self> {
        let token = root.covering_element(range).into_token()?;
        let parent = token.parent()?;
        match parent.kind() {
            HtmlSyntaxKind::HTML_STRING => Some(Self::Value),
            HtmlSyntaxKind::HTML_TEXT_EXPRESSION => match parent.parent()?.kind() {
                HtmlSyntaxKind::VUE_V_FOR_VALUE => Some(Self::VForExpression),
                HtmlSyntaxKind::VUE_V_FOR_DEFAULT_BINDING => Some(Self::VForDefault),
                _ => None,
            },
            _ => None,
        }
    }
}

/// Returns `true` if `code` contains `in` or `of` between whitespace, where
/// Vue splits the value of a `v-for`.
#[cfg(feature = "html_embeds")]
fn contains_v_for_operator(code: &str) -> bool {
    code.as_bytes().windows(4).any(|window| {
        window[0].is_ascii_whitespace()
            && matches!(&window[1..3], b"in" | b"of")
            && window[3].is_ascii_whitespace()
    })
}

/// Returns `true` if the statements of a Vue event handler are a single
/// expression statement, such as `count++`, which Vue compiles the same way
/// with or without its `;`.
#[cfg(feature = "html_embeds")]
fn is_single_expression_statement(script: &JsScript) -> bool {
    let statements = script.statements();
    script.directives().is_empty()
        && statements.len() == 1
        && statements
            .first()
            .is_some_and(|statement| matches!(statement, AnyJsStatement::JsExpressionStatement(_)))
}

/// Writes the formatted JavaScript `document` of a whole attribute value
/// between double quotes, laid out the way Prettier does.
///
/// An object, array, template literal, or string stays next to the quotes when
/// it breaks. Any other expression, and the statements of a Vue event handler,
/// move between the quotes, on lines of their own:
///
/// ```vue
/// <div
///   v-if="
///     firstCondition &&
///     secondCondition
///   "
/// ></div>
/// ```
#[cfg(feature = "html_embeds")]
fn format_attribute_value(root: &AnyJsRoot, document: Document) -> Option<Document> {
    let hugs_quotes = match root {
        AnyJsRoot::JsExpressionTemplateRoot(root) => match root.expression()? {
            AnyJsExpression::JsObjectExpression(_) | AnyJsExpression::JsArrayExpression(_) => true,
            AnyJsExpression::JsTemplateExpression(template) => template.tag().is_none(),
            AnyJsExpression::AnyJsLiteralExpression(literal) => {
                literal.as_js_string_literal_expression().is_some()
            }
            _ => false,
        },
        AnyJsRoot::JsScript(_) | AnyJsRoot::JsVueGenericRoot(_) => false,
        _ => true,
    };

    let content = Interned::new(document.into_elements());
    let content = format_with(|f| f.write_element(FormatElement::Interned(content.clone())));
    let formatted = if hugs_quotes {
        biome_formatter::format!(
            SimpleFormatContext::<RowanSource>::from_options(SimpleFormatOptions::default()),
            [
                token("\""),
                group(&content),
                // A trailing line comment must end before the closing quote.
                line_suffix_boundary(),
                token("\"")
            ]
        )
    } else {
        biome_formatter::format!(
            SimpleFormatContext::<RowanSource>::from_options(SimpleFormatOptions::default()),
            [
                token("\""),
                group(&format_args![
                    indent(&format_args![soft_line_break(), content]),
                    soft_line_break()
                ]),
                token("\"")
            ]
        )
    };
    Some(formatted.ok()?.into_document())
}

#[cfg(feature = "html_embeds")]
fn format_css_attribute_value(code: &str) -> Option<Document> {
    let code = if code.contains('"') {
        Cow::Owned(code.replace('"', "&quot;"))
    } else {
        Cow::Borrowed(code)
    };
    biome_formatter::format!(
        SimpleFormatContext::<RowanSource>::from_options(SimpleFormatOptions::default()),
        [
            token("\""),
            text(code.as_ref(), None::<TextSize>),
            token("\"")
        ]
    )
    .ok()
    .map(|formatted| formatted.into_document())
}

#[cfg(not(feature = "html_embeds"))]
fn format_embedded(
    document_file_source: &DocumentFileSource,
    parse: super::ParsedOrigin,
    settings: &SettingsWithEditor,
    embedded_nodes: Vec<super::ParsedSnippetOrigin>,
    workspace_db: WorkspaceDb,
) -> Result<Printed, WorkspaceError> {
    let _ = embedded_nodes;
    format(document_file_source, parse, settings, workspace_db)
}

#[tracing::instrument(level = "debug", skip(params))]
fn lint(params: LintParams) -> LintResults {
    lint_with_inspector(&params, None)
}

/// Lints HTML. When `inspector` is set, the HTML is embedded in another file,
/// whose ignore comments can also apply to the findings.
pub(super) fn lint_with_inspector(
    params: &LintParams,
    inspector: Option<EmbeddedSignalInspector<'_, '_>>,
) -> LintResults {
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

    #[cfg(feature = "html_embeds")]
    let mut snippets = {
        let mut snippets: Vec<Box<dyn SnippetAnalyzer<Never, Output = LintResults> + '_>> =
            Vec::new();
        let parsed_snippets: Vec<_> = params
            .parsed_source
            .snippets(&params.workspace_db)
            .for_analysis(
                &params.parsed_source,
                params.language,
                params.analyze_embeds,
                &params.workspace_db,
            )
            .collect();
        let host_document_js_snippet =
            super::js_host_document_snippet_index(&parsed_snippets, &params.workspace_db);
        if host_document_js_snippet.is_none() {
            let host_source = match params
                .language
                .to_html_file_source()
                .unwrap_or_default()
                .variant()
            {
                HtmlVariant::Astro => biome_languages::JsFileSource::astro(),
                HtmlVariant::Vue => biome_languages::JsFileSource::vue(),
                HtmlVariant::Svelte => biome_languages::JsFileSource::svelte(),
                HtmlVariant::Standard(_) | HtmlVariant::Angular => {
                    biome_languages::JsFileSource::js_module()
                }
            };
            snippets.push(Box::new(LintSnippetAnalyzer::new(
                params.for_js_host_document(host_source),
                TextSize::default(),
                &biome_js_analyze::METADATA,
                javascript::lint_with_inspector,
            )));
        }
        for (index, snippet) in parsed_snippets.into_iter().enumerate() {
            let Some(language) = snippet.file_source(&params.workspace_db) else {
                continue;
            };
            let offset = snippet.content_offset();
            let snippet_params = params.for_snippet(&snippet, language);
            let analyzer = if language.to_js_file_source().is_some() {
                LintSnippetAnalyzer::new(
                    snippet_params.with_rule_execution(super::js_rule_execution_context(
                        host_document_js_snippet == Some(index),
                    )),
                    offset,
                    &biome_js_analyze::METADATA,
                    javascript::lint_with_inspector,
                )
            } else if language.to_css_file_source().is_some() {
                LintSnippetAnalyzer::new(
                    snippet_params,
                    offset,
                    &biome_css_analyze::METADATA,
                    css::lint_with_inspector,
                )
            } else if language.to_json_file_source().is_some() {
                LintSnippetAnalyzer::new(
                    snippet_params,
                    offset,
                    &biome_json_analyze::METADATA,
                    json::lint_with_inspector,
                )
            } else {
                continue;
            };
            snippets.push(Box::new(analyzer));
        }
        snippets
    };

    let mut process_lint = ProcessLint::new(params);

    let source_type = params.language.to_html_file_source().unwrap_or_default();
    let html_services = HtmlAnalyzerServices {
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
        document: params.parsed_source.document(),
        ..HtmlAnalyzerServices::default()
    }
    .with_language_db(params.workspace_db.rc_language_db());
    #[cfg(feature = "html_embeds")]
    let html_services = html_services.with_embedded_data(params.embedded_data.clone());
    let suppression = HtmlSuppressionService::new(
        &tree,
        source_type,
        &params.parsed_source,
        &params.workspace_db,
    );
    let (_, analyze_diagnostics) = match inspector {
        Some(inspector) => analyze_snippet(
            &tree,
            filter,
            &analyzer_options,
            source_type,
            html_services,
            Some(Box::new(suppression)),
            inspector,
            |signal| process_lint.process_signal(signal),
        ),
        #[cfg(feature = "html_embeds")]
        None => analyze_with_snippets(
            &tree,
            filter,
            &analyzer_options,
            source_type,
            html_services,
            Some(Box::new(suppression)),
            &mut snippets,
            |signal| process_lint.process_signal(signal),
        ),
        #[cfg(not(feature = "html_embeds"))]
        None => analyze(
            &tree,
            filter,
            &analyzer_options,
            source_type,
            html_services,
            Some(Box::new(suppression)),
            |signal| process_lint.process_signal(signal),
        ),
    };

    let results = process_lint.into_result(
        params.parsed_source.serde_diagnostics(&params.workspace_db),
        analyze_diagnostics,
    );
    #[cfg(feature = "html_embeds")]
    let mut results = results;
    #[cfg(feature = "html_embeds")]
    for snippet in snippets {
        results.extend(snippet.into_output());
    }
    results
}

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
    let _ = debug_span!("Code actions HTML", range =? range, path =? path).entered();
    let tree = parsed_source.tree(&workspace_db);
    let _ = trace_span!("Parsed file", tree =? tree).entered();
    let Some(source_type) = language.to_html_file_source() else {
        error!("Could not determine the HTML file source of the file");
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
    let html_services = HtmlAnalyzerServices {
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
        document: Some(parsed_source.document()),
        ..HtmlAnalyzerServices::default()
    }
    .with_language_db(workspace_db.rc_language_db());

    let suppression =
        HtmlSuppressionService::new(&tree, source_type, &parsed_source.into(), &workspace_db);
    analyze(
        &tree,
        filter,
        &analyzer_options,
        source_type,
        html_services,
        Some(Box::new(suppression)),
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

/// Fixes HTML. When `inspector` is set, the HTML is embedded in another file,
/// whose ignore comments can also apply to the findings.
///
/// With `inspector`, the fixes of at most one rule are applied. The caller
/// writes them back into the file, reads the file again, and calls this
/// function until it applies no fix.
#[tracing::instrument(level = "debug", skip_all)]
pub(crate) fn fix_all(
    params: FixAllParams,
    mut inspector: Option<EmbeddedSignalInspector<'_, '_>>,
) -> Result<Option<FixedFileResult>, WorkspaceError> {
    let mut tree: HtmlRoot = params.parsed_source.tree(&params.workspace_db);
    let mut tree_is_edited = false;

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

    let source_type = params
        .document_file_source
        .to_html_file_source()
        .unwrap_or_default();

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
            let html_services = HtmlAnalyzerServices {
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
                document: params.parsed_source.document(),
                ..HtmlAnalyzerServices::default()
            }
            .with_language_db(params.workspace_db.rc_language_db())
            .with_tree_edited(tree_is_edited);
            #[cfg(feature = "html_embeds")]
            let html_services = html_services.with_embedded_data(params.embedded_data.clone());

            let suppression = HtmlSuppressionService::new(
                &tree,
                source_type,
                &params.parsed_source,
                &params.workspace_db,
            );
            let (_, _) = analyze_for_fix(
                &tree,
                filter,
                &analyzer_options,
                source_type,
                html_services,
                suppression,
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
                tree = match HtmlRoot::cast(root) {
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
            tree_is_edited = true;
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
        let html_services = HtmlAnalyzerServices {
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
            document: params.parsed_source.document(),
            ..HtmlAnalyzerServices::default()
        }
        .with_language_db(params.workspace_db.rc_language_db())
        .with_tree_edited(tree_is_edited);
        #[cfg(feature = "html_embeds")]
        let html_services = html_services.with_embedded_data(params.embedded_data.clone());

        let suppression = HtmlSuppressionService::new(
            &tree,
            source_type,
            &params.parsed_source,
            &params.workspace_db,
        );
        let (_, _) = analyze_for_fix(
            &tree,
            fixable_filter,
            &analyzer_options,
            source_type,
            html_services,
            suppression,
            inspector.as_mut().map(EmbeddedSignalInspector::reborrow),
            |signal| process_fix_all.collect_signal_fixes_only(signal, &mut pending_actions),
        );

        let result = process_fix_all.process_batch_actions(pending_actions, |root| {
            tree = match HtmlRoot::cast(root) {
                Some(tree) => tree,
                None => return None,
            };
            Some(tree.syntax().text_range_with_trivia().len().into())
        })?;

        if result.is_none() {
            break;
        }
        tree_is_edited = true;
    }

    // Phase 2: all rules for final diagnostics
    if params.collect_final_diagnostics {
        let html_services = HtmlAnalyzerServices {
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
            document: params.parsed_source.document(),
            ..HtmlAnalyzerServices::default()
        }
        .with_language_db(params.workspace_db.rc_language_db())
        .with_tree_edited(tree_is_edited);
        #[cfg(feature = "html_embeds")]
        let html_services = html_services.with_embedded_data(params.embedded_data.clone());
        let suppression = HtmlSuppressionService::new(
            &tree,
            source_type,
            &params.parsed_source,
            &params.workspace_db,
        );
        let (_, _) = analyze_for_fix(
            &tree,
            filter,
            &analyzer_options,
            source_type,
            html_services,
            suppression,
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
#[expect(clippy::too_many_arguments)]
fn analyze_for_fix<'a, F, B>(
    root: &HtmlRoot,
    filter: AnalysisFilter,
    options: &'a AnalyzerOptions,
    source_type: HtmlFileSource,
    html_services: HtmlAnalyzerServices,
    suppression: HtmlSuppressionService,
    inspector: Option<EmbeddedSignalInspector<'_, '_>>,
    emit_signal: F,
) -> (Option<B>, Vec<biome_diagnostics::Error>)
where
    F: FnMut(&dyn AnalyzerSignal<HtmlLanguage>) -> ControlFlow<B> + 'a,
    B: 'a,
{
    match inspector {
        Some(inspector) => analyze_snippet(
            root,
            filter,
            options,
            source_type,
            html_services,
            Some(Box::new(suppression)),
            inspector,
            emit_signal,
        ),
        None => analyze(
            root,
            filter,
            options,
            source_type,
            html_services,
            Some(Box::new(suppression)),
            emit_signal,
        ),
    }
}

/// Fixes the snippets of an HTML document. The ignore comments of the
/// document apply to the findings of the snippets.
#[cfg(feature = "html_embeds")]
pub(crate) fn fix_all_snippets(
    params: FixAllParams,
    snippets: Vec<SnippetFixAllParams>,
) -> Vec<Result<Option<FixedFileResult>, WorkspaceError>> {
    fix_snippets_in_host(
        snippets,
        |language| {
            if language.to_js_file_source().is_some() {
                Some(SnippetFixer::new(
                    &biome_js_analyze::METADATA,
                    javascript::fix_all,
                ))
            } else if language.to_css_file_source().is_some() {
                Some(SnippetFixer::new(
                    &biome_css_analyze::METADATA,
                    css::fix_all,
                ))
            } else if language.to_json_file_source().is_some() {
                Some(SnippetFixer::new(
                    &biome_json_analyze::METADATA,
                    json::fix_all,
                ))
            } else {
                None
            }
        },
        |fixers| {
            let tree: HtmlRoot = params.parsed_source.tree(&params.workspace_db);
            let analyzer_options = resolve_analyzer_options(
                params.biome_path,
                params.working_directory,
                &params.document_file_source,
                params.suppression_reason.as_deref(),
                params.settings,
                &params.workspace_db,
            );
            let source_type = params
                .document_file_source
                .to_html_file_source()
                .unwrap_or_default();
            let suppression = HtmlSuppressionService::new(
                &tree,
                source_type,
                &params.parsed_source,
                &params.workspace_db,
            );
            // No rule of the document is enabled: the analyzer reads the
            // ignore comments of the document and runs the fixers.
            let filter = AnalysisFilter {
                categories: params.rule_categories,
                enabled_rules: Some(&[]),
                disabled_rules: &[],
                range: None,
            };
            let (_, _) = analyze_with_snippets(
                &tree,
                filter,
                &analyzer_options,
                source_type,
                HtmlAnalyzerServices::default(),
                Some(Box::new(suppression)),
                fixers,
                |_| ControlFlow::<Never>::Continue(()),
            );
        },
    )
}

/// Writes the fixed code of snippets back into the HTML document.
///
/// A snippet is written back into the token that holds its code: the content
/// of an element, a text expression, or a quoted attribute value. Other
/// snippets, such as the names of a Svelte `{@debug}` tag or a Vue `v-bind()`
/// inside a `<style>`, keep their code.
#[instrument(level = "debug", skip_all)]
pub(crate) fn update_snippets(
    root: super::ParsedOrigin,
    workspace_db: WorkspaceDb,
    new_snippets: Vec<UpdateSnippetsNodes>,
) -> Result<UpdatedSnippets, WorkspaceError> {
    let tree: HtmlRoot = root.tree(&workspace_db);
    let mut mutation = BatchMutation::new(tree.syntax().clone());
    let mut written = vec![false; new_snippets.len()];
    let mut snippet_at: FxHashMap<_, _> = new_snippets
        .iter()
        .enumerate()
        .map(|(index, snippet)| (snippet.range, index))
        .collect();

    for node in tree.syntax().descendants() {
        // Nodes that share a range, such as a list and its only item, are
        // all tried until one of them holds the code.
        let Some(&index) = snippet_at.get(&node.text_trimmed_range()) else {
            continue;
        };
        if let Some((token, new_token)) = snippet_replacement(&node, &new_snippets[index]) {
            mutation.replace_token(token, new_token);
            written[index] = true;
            snippet_at.remove(&node.text_trimmed_range());
        }
    }

    let root = mutation.commit();

    Ok(UpdatedSnippets {
        root: root.as_send().unwrap(),
        written,
    })
}

/// Returns the token of `node` that holds the code of `snippet`, and the token
/// that replaces it, or `None` when `node` holds no code that can be replaced.
fn snippet_replacement(
    node: &HtmlSyntaxNode,
    snippet: &UpdateSnippetsNodes,
) -> Option<(HtmlSyntaxToken, HtmlSyntaxToken)> {
    if let Some(element) = AnyEmbeddedContent::cast_ref(node) {
        let value_token = element.value_token()?;
        // The expressions of a `v-for` sit between the quotes of the
        // directive value, so code that contains the quote would end the
        // value early. The code isn't formatted, because formatting it on
        // its own can turn its quotes into the quote of the value.
        if let Some(quote) = node
            .ancestors()
            .find_map(VueVForValue::cast)
            .and_then(|value| value.l_quote().ok())
        {
            if snippet.fixed_code.contains(quote.text_trimmed())
                || forms_character_reference(value_token.text_trimmed(), &snippet.fixed_code)
            {
                return None;
            }
            return Some((value_token, ident(&snippet.fixed_code)));
        }
        let new_token_text = if snippet.needs_reindent {
            // The formatted code doesn't carry the host's nesting
            // indentation. Re-apply it to every line so the embed
            // lines up with its surroundings.
            let old_text = value_token.text_trimmed();
            let leading_trivia = read_leading_trivia(old_text);
            let trailing_trivia = read_trailing_trivia(old_text);
            let indent_prefix = content_indent_prefix(&leading_trivia);
            let mut reconstructed = String::new();
            reconstructed.push_str(&leading_trivia);
            push_reindented_code(
                &mut reconstructed,
                snippet.new_code.trim(),
                indent_prefix,
                &snippet.verbatim_ranges,
            );
            reconstructed.push_str(&trailing_trivia);
            reconstructed
        } else {
            snippet.new_code.clone()
        };
        return Some((value_token, ident(&new_token_text)));
    }

    let value = if let Some(initializer) = HtmlAttributeInitializerClause::cast_ref(node) {
        initializer.value().ok()?
    } else {
        HtmlAttribute::cast_ref(node)?.initializer()?.value().ok()?
    };
    let value_token = value.as_html_string()?.value_token().ok()?;
    let new_token = quoted_attribute_value(&value_token, &snippet.fixed_code)?;
    Some((value_token, new_token))
}

/// Returns a string token that holds `code` between the quotes of
/// `value_token`, or `None` when the value can't hold `code` unchanged:
///
/// - the value is unquoted, or `code` contains its quote, which would end the
///   value early;
/// - `code` forms a character reference, see [forms_character_reference];
/// - `code` loses the last `;` of the value, see [contains_semicolon]. Vue
///   runs a handler that contains a `;` as statements and wraps any other
///   handler in parentheses, so `if (ok) {}`, fixed from `if (ok);`, wouldn't
///   compile.
///
/// The code isn't formatted: the formatter formats attribute values together
/// with the rest of the document.
fn quoted_attribute_value(value_token: &HtmlSyntaxToken, code: &str) -> Option<HtmlSyntaxToken> {
    let text = value_token.text_trimmed();
    let quote = text.chars().next()?;
    if !matches!(quote, '"' | '\'') || code.contains(quote) {
        return None;
    }
    let source = text.strip_prefix(quote)?.strip_suffix(quote)?;
    if (contains_semicolon(source) && !contains_semicolon(code))
        || forms_character_reference(source, code)
    {
        return None;
    }
    Some(if quote == '"' {
        html_string_literal(code)
    } else {
        html_string_literal_single_quotes(code)
    })
}

/// Returns whether `text`, the code of an attribute value, contains a `;`
/// that isn't the end of a character reference such as `&amp;`. HTML decodes
/// the reference, so its `;` isn't part of the code.
fn contains_semicolon(text: &str) -> bool {
    text.match_indices(';').any(|(index, _)| {
        let before = &text[..index];
        let name_start = before.trim_end_matches(|char: char| char.is_ascii_alphanumeric());
        name_start.len() == before.len()
            || !(name_start.ends_with('&') || name_start.ends_with("&#"))
    })
}

/// Returns whether `code` contains a character reference that `source`, the
/// code an attribute value holds, doesn't, such as the `&quot;` that merging
/// `"&quo" + "t;"` forms.
///
/// HTML decodes character references in attribute values, and so does Vue
/// before it parses a directive, so the value would no longer read as `code`.
/// Any `&` followed by a name or a `#` counts as a reference, whether or not
/// the name is one that HTML defines.
fn forms_character_reference(source: &str, code: &str) -> bool {
    let mut source_references = character_references(source);
    character_references(code).into_iter().any(|reference| {
        match source_references
            .iter()
            .position(|candidate| *candidate == reference)
        {
            Some(index) => {
                source_references.swap_remove(index);
                false
            }
            None => true,
        }
    })
}

/// Returns the text of each character reference in `text`: an `&`, an
/// optional `#`, a run of ASCII letters and digits, and the `;` after it if
/// there is one.
fn character_references(text: &str) -> Vec<&str> {
    text.match_indices('&')
        .filter_map(|(start, _)| {
            let rest = &text[start + 1..];
            let name = rest.strip_prefix('#').unwrap_or(rest);
            let name_len = name
                .find(|char: char| !char.is_ascii_alphanumeric())
                .unwrap_or(name.len());
            if name_len == 0 {
                return None;
            }
            let mut end = start + 1 + (rest.len() - name.len()) + name_len;
            if text[end..].starts_with(';') {
                end += 1;
            }
            Some(&text[start..end])
        })
        .collect()
}

/// Extracts all leading whitespace (spaces, tabs, newlines, carriage returns) from a string.
///
/// This function iterates through the string bytes to find where the actual content starts.
/// For HTML embedded content tokens, whitespace is part of the token text itself, not stored as trivia.
///
/// # Arguments
/// * `value` - The string to extract leading trivia from
///
/// # Returns
/// A `Cow<'_, str>` containing the leading whitespace. If the entire string is whitespace,
/// returns the entire string. If there's no leading whitespace, returns an empty string.
///
/// # Examples
/// ```ignore
/// assert_eq!(read_leading_trivia("\n\tconsole.log('Hi');"), "\n\t");
/// assert_eq!(read_leading_trivia("console.log('Hi');"), "");
/// assert_eq!(read_leading_trivia("   "), "   ");
/// ```
fn read_leading_trivia(value: &str) -> Cow<'_, str> {
    let bytes = value.as_bytes();
    let count = bytes
        .iter()
        .take_while(|&&b| matches!(b, b' ' | b'\t' | b'\n' | b'\r'))
        .count();

    if count > 0 {
        Cow::Borrowed(&value[..count])
    } else {
        Cow::Borrowed("")
    }
}

/// Extracts all trailing whitespace (spaces, tabs, newlines, carriage returns) from a string.
///
/// This function iterates backward through the string bytes to find where the actual content ends.
/// For HTML embedded content tokens, whitespace is part of the token text itself, not stored as trivia.
///
/// # Arguments
/// * `value` - The string to extract trailing trivia from
///
/// # Returns
/// A `Cow<'_, str>` containing the trailing whitespace. If the entire string is whitespace,
/// returns an empty string (because leading trivia would have consumed it all). If there's no
/// trailing whitespace, returns an empty string.
///
/// # Examples
/// ```ignore
/// assert_eq!(read_trailing_trivia("console.log('Hi');\n"), "\n");
/// assert_eq!(read_trailing_trivia("console.log('Hi');"), "");
/// assert_eq!(read_trailing_trivia("   "), "");
/// ```
fn read_trailing_trivia(value: &str) -> Cow<'_, str> {
    let bytes = value.as_bytes();
    let count = bytes
        .iter()
        .rev()
        .take_while(|&&b| matches!(b, b' ' | b'\t' | b'\n' | b'\r'))
        .count();

    if count > 0 {
        Cow::Borrowed(&value[value.len() - count..])
    } else {
        Cow::Borrowed("")
    }
}

/// Returns the indent the host was using for an embed's content, taken
/// from the whitespace after the last newline in its leading trivia.
///
/// For example, `"\n\t\t\t"` yields `"\t\t\t"`. Used to re-indent
/// replacement code coming from an embedded formatter, which always
/// returns code indented from column zero.
fn content_indent_prefix(leading_trivia: &str) -> &str {
    match leading_trivia.rfind('\n') {
        Some(pos) => &leading_trivia[pos + 1..],
        None => leading_trivia,
    }
}

/// Returns byte ranges in `code` whose content must not receive an extra
/// indentation prefix during re-indentation: template literal bodies and
/// multi-line block comments in JS/TS source.
#[cfg(feature = "html_embeds")]
pub(crate) fn js_verbatim_ranges(code: &str) -> Vec<TextRange> {
    let parsed = parse_js(
        code,
        biome_languages::JsFileSource::js_module(),
        JsParserOptions::default(),
    );
    let root = parsed.syntax();
    let mut ranges = Vec::new();

    for descendant in root.descendants() {
        if let Some(chunk) = JsTemplateChunkElement::cast(descendant)
            && let Ok(token) = chunk.template_chunk_token()
            && token.text().contains(['\n', '\r'])
        {
            ranges.push(token.text_range());
        }
    }

    for token in root.descendants_tokens(biome_rowan::Direction::Next) {
        for piece in token
            .leading_trivia()
            .pieces()
            .chain(token.trailing_trivia().pieces())
        {
            if let Some(comment) = piece.as_comments()
                && comment.has_newline()
            {
                ranges.push(piece.text_range());
            }
        }
    }

    ranges
}

/// Returns byte ranges in `code` whose content must not receive an extra
/// indentation prefix during re-indentation: multi-line block comments in
/// CSS source.
#[cfg(feature = "html_embeds")]
pub(crate) fn css_verbatim_ranges(code: &str) -> Vec<TextRange> {
    let parsed = parse_css(
        code,
        biome_languages::CssFileSource::css(),
        CssParserOptions::default(),
    );
    let root = parsed.syntax();
    let mut ranges = Vec::new();

    for token in root.descendants_tokens(biome_rowan::Direction::Next) {
        for piece in token
            .leading_trivia()
            .pieces()
            .chain(token.trailing_trivia().pieces())
        {
            if let Some(comment) = piece.as_comments()
                && comment.has_newline()
            {
                ranges.push(piece.text_range());
            }
        }
    }

    ranges
}

/// Prefixes every line of `code` after the first with `indent` and appends
/// the result to `output`. Lines whose starting byte position falls inside
/// one of the `verbatim_ranges` (template literal bodies, block comments)
/// are left untouched. Empty lines are also left alone so no trailing
/// whitespace sneaks in.
fn push_reindented_code(
    output: &mut String,
    code: &str,
    indent: &str,
    verbatim_ranges: &[TextRange],
) {
    if indent.is_empty() {
        output.push_str(code);
        return;
    }

    let mut byte_offset: u32 = 0;
    for (i, line) in code.split('\n').enumerate() {
        if i > 0 {
            output.push('\n');
            let line_start = TextSize::from(byte_offset);
            let in_verbatim = verbatim_ranges
                .iter()
                .any(|r| r.start() < line_start && line_start < r.end());
            if !line.is_empty() && !in_verbatim {
                output.push_str(indent);
            }
        }
        output.push_str(line);
        byte_offset += line.len() as u32 + 1; // +1 for the '\n' separator
    }
}

/// Checks if the attribute belongs to a component element rather than a
/// regular HTML tag. Components are identified by uppercase-starting tag
/// names, hyphenated names, member expressions, or explicit component nodes.
fn is_component_element(attr: &HtmlAttribute) -> bool {
    let tag_element = attr
        .syntax()
        .ancestors()
        .skip(1)
        .find_map(AnyHtmlTagElement::cast);

    tag_element.is_some_and(|t| t.is_custom_component())
}

#[cfg(test)]
mod tests {
    use super::{
        content_indent_prefix, css_verbatim_ranges, js_verbatim_ranges, push_reindented_code,
    };
    use biome_rowan::TextRange;

    fn reindent_embedded_code(code: &str, indent: &str, verbatim_ranges: &[TextRange]) -> String {
        let mut output = String::new();
        push_reindented_code(&mut output, code, indent, verbatim_ranges);
        output
    }

    #[test]
    fn content_indent_prefix_reads_indent_after_last_newline() {
        assert_eq!(content_indent_prefix("\n\t\t\t"), "\t\t\t");
        assert_eq!(content_indent_prefix("\n  "), "  ");
        assert_eq!(content_indent_prefix("\n\n\t"), "\t");
    }

    #[test]
    fn content_indent_prefix_with_no_newline_returns_whole_trivia() {
        assert_eq!(content_indent_prefix(""), "");
        assert_eq!(content_indent_prefix("   "), "   ");
    }

    #[test]
    fn reindent_embedded_code_prefixes_every_line_after_the_first() {
        assert_eq!(
            reindent_embedded_code("p {\n\tcolor: red;\n}", "\t\t\t", &[]),
            "p {\n\t\t\t\tcolor: red;\n\t\t\t}"
        );
    }

    #[test]
    fn reindent_embedded_code_is_a_noop_when_indent_is_empty() {
        assert_eq!(reindent_embedded_code("a\nb\nc", "", &[]), "a\nb\nc");
    }

    #[test]
    fn reindent_embedded_code_leaves_single_line_input_unchanged() {
        assert_eq!(reindent_embedded_code("oneline", "\t\t", &[]), "oneline");
    }

    #[test]
    fn reindent_embedded_code_does_not_indent_empty_lines() {
        assert_eq!(reindent_embedded_code("a\n\nb", "  ", &[]), "a\n\n  b");
    }

    #[test]
    fn reindent_skips_js_template_literal_continuation_lines() {
        let code = "const x = `line one\n  line two`;\nconst y = 1;";
        let ranges = js_verbatim_ranges(code);
        assert_eq!(
            reindent_embedded_code(code, "  ", &ranges),
            "const x = `line one\n  line two`;\n  const y = 1;"
        );
    }

    #[test]
    fn reindent_skips_js_block_comment_continuation_lines() {
        let code = "/* first line\n   continuation */\n.foo { color: red; }";
        let ranges = js_verbatim_ranges(code);
        assert_eq!(
            reindent_embedded_code(code, "  ", &ranges),
            "/* first line\n   continuation */\n  .foo { color: red; }"
        );
    }

    #[test]
    fn reindent_skips_css_block_comment_continuation_lines() {
        let code = "/* first line\n   continuation */\n.foo { color: red; }";
        let ranges = css_verbatim_ranges(code);
        assert_eq!(
            reindent_embedded_code(code, "  ", &ranges),
            "/* first line\n   continuation */\n  .foo { color: red; }"
        );
    }

    #[test]
    fn reindent_skips_template_literal_continuation_at_exact_range_boundary() {
        // The template chunk starts right after the opening backtick. The
        // reindent check uses strict `<` so that a line whose first byte is
        // the chunk start is still treated as verbatim. The line after the
        // closing backtick falls outside the chunk and should receive the
        // host indent.
        let code = "const x = `\ncontinuation\n`;";
        let ranges = js_verbatim_ranges(code);
        assert_eq!(
            reindent_embedded_code(code, "  ", &ranges),
            "const x = `\ncontinuation\n  `;"
        );
    }

    #[test]
    fn verbatim_ranges_from_untrimmed_code_shift_offsets() {
        // If verbatim ranges are computed from untrimmed code (e.g. with a
        // leading newline), all byte offsets shift by one. The continuation
        // line then lands exactly on range.start() and slips past the strict
        // `<` check, so it wrongly receives the host indent. This test
        // documents that behaviour — the caller must always pass trimmed code.
        let trimmed = "const x = `\ncontinuation\n`;";
        let untrimmed = "\nconst x = `\ncontinuation\n`;"; // leading '\n' shifts ranges +1

        let wrong_ranges = js_verbatim_ranges(untrimmed); // chunk now at [12, 26)
        assert_eq!(
            reindent_embedded_code(trimmed, "  ", &wrong_ranges),
            // "continuation" at byte 12 fails `12 < 12` → wrongly indented;
            // "`;" at byte 25 satisfies `12 < 25 < 26` → false-positive verbatim.
            "const x = `\n  continuation\n`;"
        );
    }
}
