mod query;

pub use query::SettingsIdentity;
#[cfg(test)]
pub(crate) use query::SettingsQuerySelection;
pub(crate) use query::{SettingsQuery, SettingsSelectionKey};

use crate::WorkspaceError;
use crate::workspace::{FeatureKind, IgnoreKind, ScanKind};
use biome_analyze::{
    AnalyzerOptions, AnalyzerRules, ExtendedConfigurationProvider, options::TailwindOptions,
};
#[cfg(feature = "lang_css")]
use biome_configuration::CssConfiguration;
#[cfg(feature = "lang_js")]
use biome_configuration::JsConfiguration;
#[cfg(feature = "lang_md")]
use biome_configuration::MarkdownConfiguration;
use biome_configuration::analyzer::assist::{Actions, AssistConfiguration, AssistEnabled};
use biome_configuration::analyzer::{LinterEnabled, RuleDomains};
use biome_configuration::bool::Bool;
use biome_configuration::diagnostics::InvalidIgnorePattern;
use biome_configuration::formatter::{FormatWithErrorsEnabled, FormatterEnabled};
#[cfg(feature = "lang_html")]
use biome_configuration::html::{ExperimentalFullSupportEnabled, HtmlConfiguration};
#[cfg(feature = "lang_js")]
use biome_configuration::javascript::{
    ExperimentalEmbeddedSnippetsEnabled, ExperimentalPnpmCatalogsEnabled, JsxRuntime,
};
use biome_configuration::max_size::MaxSize;
use biome_configuration::vcs::{VcsClientKind, VcsConfiguration, VcsEnabled, VcsUseIgnoreFile};
#[cfg(feature = "lang_yaml")]
use biome_configuration::yaml::YamlConfiguration;
use biome_configuration::{
    BiomeDiagnostic, Configuration, ConfigurationSource, ConfigurationSourceEntry,
    DEFAULT_SCANNER_IGNORE_ENTRIES, ExtendedConfigurations, FilesConfiguration,
    FilesIgnoreUnknownEnabled, FormatterConfiguration, JsonConfiguration, LinterConfiguration,
    OverrideAssistConfiguration, OverrideFormatterConfiguration, OverrideGlobs,
    OverrideLinterConfiguration, Overrides, Rules, push_to_analyzer_assist, push_to_analyzer_rules,
};
#[cfg(feature = "lang_css")]
use biome_css_formatter::context::CssFormatOptions;
#[cfg(feature = "lang_css")]
use biome_css_parser::{CssModulesKind, CssParserOptions};
#[cfg(feature = "lang_css")]
use biome_css_syntax::CssLanguage;
use biome_deserialize::Merge;
use biome_formatter::{
    AttributePosition, BracketSameLine, BracketSpacing, DelimiterSpacing, Expand, IndentStyle,
    IndentWidth, LineEnding, LineWidth, TrailingNewline,
};
use biome_fs::{BiomePath, PathRelation, normalize_path};
#[cfg(feature = "lang_graphql")]
use biome_graphql_syntax::GraphqlLanguage;
#[cfg(feature = "lang_grit")]
use biome_grit_formatter::context::GritFormatOptions;
#[cfg(feature = "lang_grit")]
use biome_grit_syntax::GritLanguage;
#[cfg(feature = "lang_html")]
use biome_html_formatter::HtmlFormatOptions;
#[cfg(feature = "lang_html")]
use biome_html_parser::HtmlParserOptions;
#[cfg(feature = "lang_html")]
use biome_html_syntax::HtmlLanguage;
#[cfg(feature = "lang_js")]
use biome_js_formatter::context::JsFormatOptions;
#[cfg(feature = "lang_js")]
use biome_js_formatter::context::trailing_commas::TrailingCommas;
#[cfg(feature = "lang_js")]
use biome_js_parser::JsParserOptions;
#[cfg(feature = "lang_js")]
use biome_js_syntax::JsLanguage;
use biome_json_formatter::context::JsonFormatOptions;
use biome_json_parser::JsonParserOptions;
use biome_json_syntax::JsonLanguage;
use biome_languages::DocumentFileSource;
#[cfg(feature = "lang_md")]
use biome_markdown_formatter::context::MdFormatOptions;
#[cfg(feature = "lang_md")]
use biome_markdown_syntax::MarkdownLanguage;
#[cfg(feature = "plugins")]
use biome_plugin_loader::Plugins;
#[cfg(feature = "lang_yaml")]
use biome_yaml_formatter::YamlFormatOptions;
#[cfg(feature = "lang_yaml")]
use biome_yaml_syntax::YamlLanguage;
use camino::{Utf8Path, Utf8PathBuf};
use enumflags2::BitFlags;
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use rustc_hash::FxHashSet;
use std::borrow::Cow;
use std::ops::Deref;
use std::sync::{Arc, RwLock};

/// Settings active in a project.
///
/// These can be either root settings, or settings for a section of the project.
#[derive(Clone, Debug, Default)]
pub struct Settings {
    /// The configuration that originated this setting if applicable.
    source: Option<Arc<ConfigurationSource>>,

    configuration_provider: Option<Arc<dyn ExtendedConfigurationProvider>>,

    /// The inline configuration applied on top of [Self::source] when the
    /// settings were loaded. It isn't part of the source, so a request that
    /// passes the same inline configuration doesn't apply it twice.
    inline_configuration: Option<Arc<Configuration>>,

    pub(crate) module_graph_resolution_kind: ModuleGraphResolutionKind,

    /// Formatter settings applied to all files in the project.
    pub formatter: FormatSettings,
    /// Linter settings applied to all files in the project.
    pub linter: LinterSettings,
    /// Language specific settings
    pub languages: LanguageListSettings,
    /// Filesystem settings for the project.
    pub files: FilesSettings,
    /// Assist settings
    pub assist: AssistSettings,
    /// Plugin settings.
    #[cfg(feature = "plugins")]
    pub plugins: Plugins,
    /// overrides
    pub override_settings: OverrideSettings,
    /// The VCS settings of the project
    pub vcs_settings: VcsSettings,

    /// Settings used to recognize Tailwind class strings.
    pub tailwind: TailwindOptions,

    // TODO: remove once HTML full support is stable
    #[cfg(feature = "lang_html")]
    pub experimental_full_html_support: Option<ExperimentalFullSupportEnabled>,

    // TODO: remove once embedded snippets support is stable
    #[cfg(feature = "lang_js")]
    pub experimental_js_embedded_snippets_enabled: Option<ExperimentalEmbeddedSnippetsEnabled>,

    // TODO: remove once pnpm workspace catalogs support is stable
    #[cfg(feature = "lang_js")]
    pub experimental_pnpm_catalogs_enabled: Option<ExperimentalPnpmCatalogsEnabled>,
}

impl Settings {
    /// Returns `file_source` with the variants that the parser settings
    /// select: JSX in JavaScript files, CSS modules or Tailwind CSS directives
    /// in CSS files, and CJK-friendly emphasis in Markdown files.
    #[cfg_attr(
        not(any(feature = "lang_js", feature = "lang_css", feature = "lang_md")),
        expect(unused_mut)
    )]
    pub(crate) fn file_source_with_parser_variants(
        &self,
        mut file_source: DocumentFileSource,
    ) -> DocumentFileSource {
        #[cfg(feature = "lang_js")]
        if let DocumentFileSource::Js(js) = &mut file_source
            && !js.is_typescript()
            && !js.is_jsx()
            && self
                .languages
                .javascript
                .parser
                .jsx_everywhere
                .unwrap_or_default()
                .into()
        {
            js.set_variant(biome_languages::javascript::LanguageVariant::Jsx);
        }

        #[cfg(feature = "lang_css")]
        if let DocumentFileSource::Css(css) = &mut file_source {
            let parser = &self.languages.css.parser;
            if parser.css_modules_enabled.unwrap_or_default().into() {
                css.set_variant(biome_languages::css::CssVariant::CssModules)
            } else if parser.tailwind_directives.unwrap_or_default().into() {
                css.set_variant(biome_languages::css::CssVariant::TailwindCss)
            }
        }

        #[cfg(feature = "lang_md")]
        if let DocumentFileSource::Markdown(markdown) = &mut file_source {
            markdown.set_cjk_friendly_emphasis(
                self.languages
                    .markdown
                    .parser
                    .cjk_friendly_emphasis
                    .unwrap_or_default()
                    .into(),
            );
        }

        file_source
    }

    pub fn format_options<L>(
        &self,
        override_indices: &[usize],
        file_source: &DocumentFileSource,
    ) -> L::FormatOptions
    where
        L: ServiceLanguage,
    {
        let language_settings = &L::lookup_settings(&self.languages).formatter;
        L::resolve_format_options(
            &self.formatter,
            &self.override_settings,
            language_settings,
            override_indices,
            file_source,
        )
    }

    pub fn analyzer_options<L>(
        &self,
        override_indices: &[usize],
        file_source: &DocumentFileSource,
    ) -> AnalyzerOptions
    where
        L: ServiceLanguage,
    {
        let language_settings = &L::lookup_settings(&self.languages).linter;
        L::resolve_analyzer_options(
            self,
            language_settings,
            L::resolve_environment(self),
            override_indices,
            file_source,
        )
    }

    /// Returns a copy of these settings with `configuration` applied on top,
    /// like [Self::apply_inline_configuration].
    ///
    /// A relative Tailwind stylesheet path of `configuration` resolves from
    /// `inline_directory`, the directory of the root settings. The settings
    /// loaded with an inline configuration resolve it from there too, so
    /// nested settings get the same stylesheet with and without the request
    /// passing the inline configuration again.
    pub(crate) fn with_inline_configuration(
        &self,
        mut configuration: Configuration,
        inline_directory: Option<&Utf8Path>,
    ) -> Self {
        if let Some(inline_directory) = inline_directory
            && let Some(stylesheet) = configuration
                .tailwind
                .as_mut()
                .and_then(|tailwind| tailwind.stylesheet.as_mut())
        {
            *stylesheet = normalize_path(&inline_directory.join(stylesheet.as_str())).into_string();
        }
        let mut settings = self.clone();
        // TODO handle error
        let _ = settings.apply_inline_configuration(&configuration);
        settings
    }

    /// Applies `inline_configuration` on top of the configuration that these
    /// settings were created from.
    ///
    /// The sections that `inline_configuration` sets are computed again from
    /// the source configuration, with the options of `inline_configuration`
    /// taking precedence. The overrides are computed again too. The other
    /// sections keep their current values, which include the inline
    /// configuration that the settings were loaded with. Settings without a
    /// source configuration apply it on top of the defaults.
    fn apply_inline_configuration(
        &mut self,
        inline_configuration: &Configuration,
    ) -> Result<(), WorkspaceError> {
        let mut configuration = self.source().unwrap_or_default();
        configuration.merge_with(inline_configuration.clone());
        let configuration = retain_inline_sections(configuration, inline_configuration);
        self.apply_configuration(configuration, self.source_path())
    }

    /// Applies `inline_configuration` like [Self::with_inline_configuration],
    /// and keeps it so that nested settings that extend these settings can
    /// inherit it.
    pub(crate) fn merge_with_inline_configuration(
        &mut self,
        inline_configuration: Configuration,
    ) -> Result<(), WorkspaceError> {
        self.apply_inline_configuration(&inline_configuration)?;
        self.inline_configuration = Some(Arc::new(inline_configuration));
        Ok(())
    }

    /// Returns the inline configuration applied when the settings were loaded.
    pub(crate) fn inline_configuration(&self) -> Option<Configuration> {
        self.inline_configuration.as_deref().cloned()
    }

    pub fn experimental_full_html_support_enabled(&self) -> bool {
        #[cfg(feature = "lang_html")]
        {
            self.experimental_full_html_support
                .unwrap_or_default()
                .value()
        }
        #[cfg(not(feature = "lang_html"))]
        {
            false
        }
    }

    pub fn experimental_js_embedded_snippets_enabled(&self) -> bool {
        #[cfg(feature = "lang_js")]
        {
            self.experimental_js_embedded_snippets_enabled
                .unwrap_or_default()
                .value()
        }
        #[cfg(not(feature = "lang_js"))]
        {
            false
        }
    }

    pub fn source(&self) -> Option<Configuration> {
        self.source.as_ref().map(|source| source.resolve())
    }

    /// Returns the files that these settings reference by path, and that Biome
    /// reads to analyze other files.
    pub(crate) fn referenced_files(&self) -> impl Iterator<Item = &Utf8Path> {
        self.tailwind.stylesheet().into_iter()
    }

    pub fn source_path(&self) -> Option<Utf8PathBuf> {
        self.source.as_ref()?.source_path()
    }

    /// Merges the [Configuration] into the settings.
    #[tracing::instrument(level = "debug", skip_all)]
    pub fn merge_with_configuration(
        &mut self,
        configuration: Configuration,
        working_directory: Option<Utf8PathBuf>,
        extended_configurations: Vec<(Utf8PathBuf, Configuration)>,
    ) -> Result<(), WorkspaceError> {
        let extended_configurations = ExtendedConfigurations::from(extended_configurations);
        self.configuration_provider = Some(Arc::new(extended_configurations));
        self.inline_configuration = None;
        self.source = Some(Arc::new(ConfigurationSource {
            directory_path: working_directory.clone(),
            root: Some(ConfigurationSourceEntry {
                configuration: Some(configuration.clone()),
                file_path: None,
                file_source: None,
            }),
            extended_configurations: ExtendedConfigurations::default(),
        }));
        self.apply_configuration(configuration, working_directory)
    }

    /// Merges a configuration and retains the files used to resolve it.
    #[tracing::instrument(level = "debug", skip_all)]
    pub fn merge_with_configuration_source(
        &mut self,
        source: impl Into<Arc<ConfigurationSource>>,
    ) -> Result<(), WorkspaceError> {
        let source = source.into();
        let configuration = source.resolve();
        let working_directory = source.directory_path.clone();
        self.configuration_provider = Some(source.clone());
        self.inline_configuration = None;
        self.source = Some(source);
        self.apply_configuration(configuration, working_directory)
    }

    fn apply_configuration(
        &mut self,
        configuration: Configuration,
        working_directory: Option<Utf8PathBuf>,
    ) -> Result<(), WorkspaceError> {
        // formatter part
        if let Some(formatter) = configuration.formatter {
            self.formatter = to_format_settings(
                working_directory
                    .as_ref()
                    .map(|p| p.as_path().to_path_buf()),
                formatter,
            )?;
        }

        // linter part
        if let Some(linter) = configuration.linter {
            self.linter = to_linter_settings(
                working_directory
                    .as_ref()
                    .map(|p| p.as_path().to_path_buf()),
                linter,
            )?;
        }

        if let Some(tailwind) = configuration.tailwind {
            let stylesheet = tailwind.stylesheet.as_deref().map(|stylesheet| {
                working_directory
                    .as_deref()
                    .map_or_else(|| stylesheet.into(), |directory| directory.join(stylesheet))
            });
            self.tailwind = TailwindOptions::from(tailwind).with_stylesheet(stylesheet);
        }

        // assist part
        if let Some(assist) = configuration.assist {
            self.assist = to_assist_settings(
                working_directory
                    .as_ref()
                    .map(|p| p.as_path().to_path_buf()),
                assist,
            )?;
        }

        // Filesystem settings
        if let Some(files) = configuration.files {
            self.files = to_file_settings(
                working_directory
                    .as_ref()
                    .map(|p| p.as_path().to_path_buf()),
                files,
            )?;
        }

        // VCS settings
        if let Some(vcs) = configuration.vcs {
            self.vcs_settings = to_vcs_settings(vcs)?;
        }

        // javascript settings
        #[cfg(feature = "lang_js")]
        if let Some(javascript) = configuration.javascript {
            self.experimental_js_embedded_snippets_enabled =
                javascript.experimental_embedded_snippets_enabled;
            self.experimental_pnpm_catalogs_enabled = javascript
                .resolver
                .as_ref()
                .and_then(|resolver| resolver.experimental_pnpm_catalogs);
            self.languages.javascript = javascript.into()
        }
        // json settings
        if let Some(json) = configuration.json {
            self.languages.json = json.into()
        }
        // css settings
        #[cfg(feature = "lang_css")]
        if let Some(css) = configuration.css {
            self.languages.css = css.into()
        }
        // graphql settings
        #[cfg(feature = "lang_graphql")]
        if let Some(graphql) = configuration.graphql {
            self.languages.graphql = graphql.into()
        }
        // html settings
        #[cfg(feature = "lang_html")]
        if let Some(html) = configuration.html {
            self.experimental_full_html_support = html.experimental_full_support_enabled;
            self.languages.html = html.into();
        }

        #[cfg(feature = "lang_md")]
        {
            if let Some(markdown) = configuration.markdown {
                self.languages.markdown = markdown.into();
            }
        }

        #[cfg(feature = "lang_yaml")]
        {
            if let Some(yaml) = configuration.yaml {
                self.languages.yaml = yaml.into();
            }
        }

        #[cfg(feature = "lang_grit")]
        {
            if let Some(grit) = configuration.grit {
                self.languages.grit = grit.into();
            }
        }

        // plugin settings
        #[cfg(feature = "plugins")]
        {
            if let Some(plugins) = configuration.plugins {
                self.plugins = plugins;
            }
        }

        // A Tailwind CSS stylesheet uses Tailwind directives, so CSS files parse
        // them unless the user decides otherwise.
        #[cfg(feature = "lang_css")]
        if self.tailwind.stylesheet().is_some()
            && self.languages.css.parser.tailwind_directives.is_none()
        {
            self.languages.css.parser.tailwind_directives = Some(true.into());
        }

        // NOTE: keep this last. Computing the overrides require reading the settings computed by the parent settings.
        if let Some(overrides) = configuration.overrides {
            self.override_settings = to_override_settings(
                working_directory
                    .as_ref()
                    .map(|p| p.as_path().to_path_buf()),
                overrides,
                self,
            )?;
        }

        Ok(())
    }

    /// Retrieves the settings of the formatter
    pub fn formatter(&self) -> &FormatSettings {
        &self.formatter
    }

    /// Whether the files ignore_unknown is enabled
    #[inline]
    pub fn ignore_unknown_enabled(&self) -> bool {
        self.files.ignore_unknown.unwrap_or_default().into()
    }

    /// Whether `pnpm-workspace.yaml` catalogs should be used to resolve
    /// `catalog:` dependency versions.
    #[inline]
    pub fn use_pnpm_workspace_catalogs(&self) -> bool {
        #[cfg(feature = "lang_js")]
        {
            self.experimental_pnpm_catalogs_enabled
                .unwrap_or_default()
                .value()
        }
        #[cfg(not(feature = "lang_js"))]
        {
            false
        }
    }

    /// Retrieves the settings of the linter
    pub fn linter(&self) -> &LinterSettings {
        &self.linter
    }

    /// Retrieves the settings of the organize imports
    pub fn assist(&self) -> &AssistSettings {
        &self.assist
    }

    /// Returns linter rules taking overrides into account.
    pub fn as_linter_rules(&self, path: &Utf8Path) -> Option<Cow<'_, Rules>> {
        let indices = self
            .override_settings
            .patterns
            .iter()
            .enumerate()
            .filter_map(|(index, pattern)| pattern.is_file_included(path).then_some(index))
            .collect::<Vec<_>>();
        self.as_linter_rules_by_indices(&indices)
    }

    pub(crate) fn as_linter_rules_by_indices(&self, indices: &[usize]) -> Option<Cow<'_, Rules>> {
        let mut result = self.linter.rules.as_ref().map(Cow::Borrowed);
        for &index in indices {
            let Some(pattern) = self.override_settings.patterns.get(index) else {
                continue;
            };
            let pattern_rules = pattern.linter.rules.as_ref();
            if let Some(pattern_rules) = pattern_rules {
                result = if let Some(mut result) = result.take() {
                    // Override rules
                    result.to_mut().merge_with(pattern_rules.clone());
                    Some(result)
                } else {
                    Some(Cow::Borrowed(pattern_rules))
                };
            }
        }
        result
    }

    /// Returns the rules explicitly enabled by the base configuration and selected overrides.
    ///
    /// Each configuration layer is inspected separately because merging a group-wide severity with
    /// per-rule overrides expands the severity into individual rule settings.
    pub(crate) fn as_linter_explicitly_enabled_rules_by_indices(
        &self,
        indices: &[usize],
    ) -> FxHashSet<biome_analyze::RuleFilter<'static>> {
        let mut result = self
            .linter
            .rules
            .as_ref()
            .map_or_default(Rules::as_explicitly_enabled_rules);
        for &index in indices {
            let Some(pattern_rules) = self
                .override_settings
                .patterns
                .get(index)
                .and_then(|pattern| pattern.linter.rules.as_ref())
            else {
                continue;
            };
            result.extend(pattern_rules.as_explicitly_enabled_rules());
        }
        result
    }

    /// Extract the domains applied to the given `path`, by looking that the base `domains`, and the once applied by `overrides`
    pub fn as_linter_domains(&self, path: &Utf8Path) -> Option<Cow<'_, RuleDomains>> {
        let indices = self
            .override_settings
            .patterns
            .iter()
            .enumerate()
            .filter_map(|(index, pattern)| pattern.is_file_included(path).then_some(index))
            .collect::<Vec<_>>();
        self.as_linter_domains_by_indices(&indices)
    }

    pub(crate) fn as_linter_domains_by_indices(
        &self,
        indices: &[usize],
    ) -> Option<Cow<'_, RuleDomains>> {
        let mut result = self.linter.domains.as_ref().map(Cow::Borrowed);
        for &index in indices {
            let Some(pattern) = self.override_settings.patterns.get(index) else {
                continue;
            };
            let pattern_rules = pattern.linter.domains.as_ref();
            if let Some(pattern_rules) = pattern_rules {
                result = if let Some(mut result) = result.take() {
                    // Override rules
                    result.to_mut().merge_with(pattern_rules.clone());
                    Some(result)
                } else {
                    Some(Cow::Borrowed(pattern_rules))
                };
            }
        }

        result
    }

    /// Returns assists rules taking overrides into account.
    pub fn as_assist_actions(&self, path: &Utf8Path) -> Option<Cow<'_, Actions>> {
        let indices = self
            .override_settings
            .patterns
            .iter()
            .enumerate()
            .filter_map(|(index, pattern)| pattern.is_file_included(path).then_some(index))
            .collect::<Vec<_>>();
        self.as_assist_actions_by_indices(&indices)
    }

    pub(crate) fn as_assist_actions_by_indices(
        &self,
        indices: &[usize],
    ) -> Option<Cow<'_, Actions>> {
        let mut result = self.assist.actions.as_ref().map(Cow::Borrowed);
        for &index in indices {
            let Some(pattern) = self.override_settings.patterns.get(index) else {
                continue;
            };
            let pattern_rules = pattern.assist.actions.as_ref();
            if let Some(pattern_rules) = pattern_rules {
                result = if let Some(mut result) = result.take() {
                    // Override rules
                    result.to_mut().merge_with(pattern_rules.clone());
                    Some(result)
                } else {
                    Some(Cow::Borrowed(pattern_rules))
                };
            }
        }
        result
    }

    /// Returns the plugins that should be enabled for the given `path`, taking overrides into account.
    #[cfg(feature = "plugins")]
    pub fn get_plugins_for_path(&self, path: &Utf8Path) -> Cow<'_, biome_plugin_loader::Plugins> {
        let mut result = Cow::Borrowed(&self.plugins);

        for pattern in &self.override_settings.patterns {
            if pattern.is_file_included(path) {
                result.to_mut().extend_from_slice(&pattern.plugins);
            }
        }

        result
    }

    /// Return all plugins configured in setting
    #[cfg(feature = "plugins")]
    pub fn as_all_plugins(&self) -> Cow<'_, biome_plugin_loader::Plugins> {
        let mut result = Cow::Borrowed(&self.plugins);

        let all_override_plugins = self
            .override_settings
            .patterns
            .iter()
            .flat_map(|pattern| pattern.plugins.iter().cloned())
            .collect::<Vec<_>>();

        if !all_override_plugins.is_empty() {
            result.to_mut().0.extend(all_override_plugins);
        }

        result
    }

    pub fn is_formatter_enabled(&self) -> bool {
        self.formatter.is_enabled()
    }

    pub fn is_linter_enabled(&self) -> bool {
        self.linter.is_enabled()
    }

    pub fn is_vcs_enabled(&self) -> bool {
        self.vcs_settings.is_enabled()
    }

    pub fn linter_recommended_enabled(&self) -> bool {
        self.linter.recommended_enabled()
    }

    pub fn linter_all_enabled(&self) -> bool {
        self.linter.all_enabled()
    }

    pub fn is_assist_enabled(&self) -> bool {
        self.assist.is_enabled()
    }

    /// Returns whether the given `path` is ignored for the given `feature`,
    /// based on the current settings.
    ///
    /// `is_dir` selects whether `path` is matched as a directory or as a file.
    #[inline]
    pub fn is_path_ignored_for_feature(
        &self,
        path: &Utf8Path,
        is_dir: bool,
        feature: FeatureKind,
    ) -> bool {
        let feature_includes_files = match feature {
            FeatureKind::Format => &self.formatter.includes,
            FeatureKind::Lint => &self.linter.includes,
            FeatureKind::Assist => &self.assist.includes,
            FeatureKind::HtmlFullSupport => return false,
            FeatureKind::Search => return false, // There is no search-specific config.
            FeatureKind::Debug => return false,
        };

        if is_dir {
            !feature_includes_files.is_dir_included(path)
        } else {
            !feature_includes_files.is_file_included(path)
        }
    }

    /// Returns whether `feature` ignores the file at `path`, matching the file
    /// itself and each of its directories below `project_path`.
    pub fn is_file_ignored_for_feature(
        &self,
        path: &Utf8Path,
        project_path: &Utf8Path,
        feature: FeatureKind,
    ) -> bool {
        self.is_path_ignored_for_feature(path, false, feature)
            || path
                .ancestors()
                .skip(1)
                .take_while(|ancestor| {
                    *ancestor != project_path && ancestor.starts_with(project_path)
                })
                .any(|ancestor| self.is_path_ignored_for_feature(ancestor, true, feature))
    }
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum ModuleGraphResolutionKind {
    #[default]
    None,
    Modules,
    ModulesAndTypes,
}

impl ModuleGraphResolutionKind {
    pub const fn is_modules_and_types(&self) -> bool {
        matches!(self, Self::ModulesAndTypes)
    }
}

impl From<&ScanKind> for ModuleGraphResolutionKind {
    fn from(value: &ScanKind) -> Self {
        match value {
            ScanKind::NoScanner
            | ScanKind::KnownFiles
            | ScanKind::TargetedKnownFiles { .. }
            | ScanKind::ReferencedFiles
            | ScanKind::TargetedReferencedFiles { .. } => Self::None,
            ScanKind::Project => Self::Modules,
            ScanKind::TypeAware => Self::ModulesAndTypes,
        }
    }
}

#[derive(Debug)]
pub struct SettingsEditorState {
    features: EditorFeatures,
    query: SettingsQuery,
}

impl SettingsEditorState {
    pub(crate) fn new(query: SettingsQuery) -> Self {
        Self {
            features: EditorFeatures::default(),
            query,
        }
    }

    pub(crate) fn with_editor_features(mut self, features: EditorFeatures) -> Self {
        self.features = features;
        self
    }
}

pub type SettingsWithEditor<'a> = SettingsHandle<'a, SettingsEditorState>;

#[derive(
    Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
#[enumflags2::bitflags]
#[repr(u8)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum EditorFeature {
    GotoDefinition = 1 << 0,
}

#[derive(
    Default,
    Clone,
    Copy,
    Debug,
    Eq,
    Hash,
    Ord,
    PartialEq,
    PartialOrd,
    serde::Serialize,
    serde::Deserialize,
)]
#[serde(rename_all = "camelCase")]
pub struct EditorFeatures(BitFlags<EditorFeature>);

impl EditorFeatures {
    pub fn contains(&self, feature: EditorFeature) -> bool {
        self.0.contains(feature)
    }

    pub fn with(mut self, feature: EditorFeature) -> Self {
        self.0.insert(feature);
        self
    }

    pub fn insert(&mut self, feature: EditorFeature) {
        self.0.insert(feature);
    }
}

#[cfg(feature = "schema")]
impl schemars::JsonSchema for EditorFeatures {
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("EditorFeatures")
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        <Vec<EditorFeature>>::json_schema(generator)
    }
}

/// Handle object holding a temporary lock on the workspace settings until
/// the deferred language-specific options resolution is called
#[derive(Debug)]
pub struct SettingsHandle<'a, E> {
    inner: RwLock<&'a Settings>,

    /// Additional per-request state injected by the editor
    editor: E,
}

impl<'a, E> SettingsHandle<'a, E> {
    pub fn new(settings: &'a Settings, editor: E) -> Self {
        let inner = RwLock::new(settings);
        Self { inner, editor }
    }
}

impl<'a, E> AsRef<Settings> for SettingsHandle<'a, E> {
    fn as_ref(&self) -> &Settings {
        &self.inner.read().unwrap()
    }
}

impl<'a> SettingsHandle<'a, SettingsEditorState> {
    fn features(&self) -> &EditorFeatures {
        &self.editor.features
    }

    pub(crate) fn query(&self) -> &SettingsQuery {
        &self.editor.query
    }

    /// Whether the editor needs document services. Current features that need it:
    /// - [EditorFeatures::GotoDefinition]
    pub(crate) fn needs_document_services(&self) -> bool {
        self.features().contains(EditorFeature::GotoDefinition)
    }

    pub(crate) fn configuration_provider(&self) -> Option<Arc<dyn ExtendedConfigurationProvider>> {
        self.as_ref().configuration_provider.clone()
    }

    /// Returns the settings that the query's override indices refer to: the
    /// inline settings when the query has them, the project settings otherwise.
    pub(crate) fn effective_settings(&self) -> &Settings {
        self.query().effective_settings(self.as_ref())
    }

    /// Resolve the formatting options for the given language
    pub fn format_options<L>(&self, file_source: &DocumentFileSource) -> L::FormatOptions
    where
        L: ServiceLanguage,
    {
        let settings = self.effective_settings();
        settings.format_options::<L>(self.query().override_indices(), file_source)
    }

    pub fn parse_options<L>(
        &self,
        path: &BiomePath,
        file_source: &DocumentFileSource,
    ) -> L::ParserOptions
    where
        L: ServiceLanguage,
    {
        let settings = self.effective_settings();
        let overrides = &settings.override_settings;
        let language_settings = &L::lookup_settings(&settings.languages).parser;

        L::resolve_parse_options(overrides, language_settings, path, file_source)
    }

    /// Resolves the parser options of `L` with the overrides that match the
    /// file this handle was queried for.
    pub fn parse_options_by_query<L>(&self, file_source: &DocumentFileSource) -> L::ParserOptions
    where
        L: ServiceLanguage,
    {
        let settings = self.effective_settings();
        L::resolve_parse_options_by_indices(
            &settings.override_settings,
            &L::lookup_settings(&settings.languages).parser,
            self.query().override_indices(),
            file_source,
        )
    }

    pub fn analyzer_options<L>(&self, file_source: &DocumentFileSource) -> AnalyzerOptions
    where
        L: ServiceLanguage,
    {
        self.effective_settings()
            .analyzer_options::<L>(self.query().override_indices(), file_source)
    }

    pub(crate) fn linter_rules(&self) -> Option<Cow<'_, Rules>> {
        self.effective_settings()
            .as_linter_rules_by_indices(self.query().override_indices())
    }

    /// Whether the linter is enabled for this file path
    pub fn linter_enabled_for_file_path<L>(&self, path: &Utf8Path) -> bool
    where
        L: ServiceLanguage,
    {
        L::linter_enabled_for_file_path(self.effective_settings(), path)
    }

    /// Whether the formatter is enabled for this file path
    pub fn formatter_enabled_for_file_path<L>(&self, path: &Utf8Path) -> bool
    where
        L: ServiceLanguage,
    {
        L::formatter_enabled_for_file_path(self.effective_settings(), path)
    }

    /// Whether the formatter of `L` is enabled for the file this handle was
    /// queried for.
    pub fn formatter_enabled<L>(&self) -> bool
    where
        L: ServiceLanguage,
    {
        L::formatter_enabled_by_indices(self.effective_settings(), self.query().override_indices())
    }

    /// Whether the assist is enabled for this file path
    pub fn assist_enabled_for_file_path<L>(&self, path: &Utf8Path) -> bool
    where
        L: ServiceLanguage,
    {
        L::assist_enabled_for_file_path(self.effective_settings(), path)
    }
}

pub(crate) fn finalize_analyzer_options(
    mut options: AnalyzerOptions,
    path: &BiomePath,
    working_directory: Option<&Utf8Path>,
    suppression_reason: Option<&str>,
) -> AnalyzerOptions {
    options = options
        .with_file_path(path.as_path())
        .with_suppression_reason(suppression_reason);
    if let Some(working_directory) = working_directory {
        options = options.with_working_directory(working_directory);
    }
    options
}

/// Formatter settings for the entire workspace
#[derive(Clone, Debug, Default)]
pub struct FormatSettings {
    /// Enabled by default
    pub enabled: Option<FormatterEnabled>,
    /// Stores whether formatting should be allowed to proceed if a given file
    /// has syntax errors
    pub format_with_errors: Option<FormatWithErrorsEnabled>,
    pub indent_style: Option<IndentStyle>,
    pub indent_width: Option<IndentWidth>,
    pub line_ending: Option<LineEnding>,
    pub line_width: Option<LineWidth>,
    pub attribute_position: Option<AttributePosition>,
    pub bracket_same_line: Option<BracketSameLine>,
    pub bracket_spacing: Option<BracketSpacing>,
    pub delimiter_spacing: Option<DelimiterSpacing>,
    pub trailing_newline: Option<TrailingNewline>,
    pub expand: Option<Expand>,
    /// List of included paths/files
    pub includes: Includes,
}

impl FormatSettings {
    pub fn is_enabled(&self) -> bool {
        self.enabled.unwrap_or_default().into()
    }
}

/// Formatter settings for the entire workspace
#[derive(Clone, Debug, Default)]
pub struct OverrideFormatSettings {
    /// Enabled by default
    pub enabled: Option<FormatterEnabled>,
    /// Stores whether formatting should be allowed to proceed if a given file
    /// has syntax errors
    pub format_with_errors: Option<FormatWithErrorsEnabled>,
    pub indent_style: Option<IndentStyle>,
    pub indent_width: Option<IndentWidth>,
    pub line_ending: Option<LineEnding>,
    pub line_width: Option<LineWidth>,
    pub bracket_spacing: Option<BracketSpacing>,
    pub delimiter_spacing: Option<DelimiterSpacing>,
    pub bracket_same_line: Option<BracketSameLine>,
    pub attribute_position: Option<AttributePosition>,
    pub expand: Option<Expand>,
    #[cfg(feature = "lang_js")]
    pub trailing_commas: Option<TrailingCommas>,
    pub trailing_newline: Option<TrailingNewline>,
}

impl From<OverrideFormatterConfiguration> for OverrideFormatSettings {
    fn from(conf: OverrideFormatterConfiguration) -> Self {
        Self {
            enabled: conf.enabled,
            format_with_errors: conf.format_with_errors,
            indent_style: conf.indent_style,
            indent_width: conf.indent_width,
            line_ending: conf.line_ending,
            line_width: conf.line_width,
            bracket_spacing: conf.bracket_spacing,
            delimiter_spacing: conf.delimiter_spacing,
            bracket_same_line: conf.bracket_same_line,
            attribute_position: conf.attribute_position,
            expand: conf.expand,
            #[cfg(feature = "lang_js")]
            trailing_commas: conf.trailing_commas,
            trailing_newline: conf.trailing_newline,
        }
    }
}

/// Linter settings for the entire workspace
#[derive(Clone, Debug, Default)]
pub struct LinterSettings {
    /// Enabled by default
    pub enabled: Option<LinterEnabled>,

    /// List of rules
    pub rules: Option<Rules>,

    /// List of included paths/files
    pub includes: Includes,

    /// Rule domains
    pub domains: Option<RuleDomains>,
}

impl LinterSettings {
    pub fn is_enabled(&self) -> bool {
        self.enabled.unwrap_or_default().into()
    }

    pub fn recommended_enabled(&self) -> bool {
        self.rules
            .as_ref()
            .and_then(|rules| {
                rules.recommended.or(Some(
                    rules
                        .preset
                        .as_ref()
                        .is_some_and(|preset| preset.is_recommended()),
                ))
            })
            // If there isn't a clear value, we default to true
            .unwrap_or(true)
    }

    pub fn all_enabled(&self) -> bool {
        self.rules
            .as_ref()
            .and_then(|rules| rules.preset.as_ref())
            .is_some_and(|preset| preset.is_all())
    }
}

/// Linter settings for the entire workspace
#[derive(Clone, Debug, Default)]
pub struct OverrideLinterSettings {
    /// Enabled by default
    pub enabled: Option<LinterEnabled>,

    /// List of rules
    pub rules: Option<Rules>,

    /// List of domains
    pub domains: Option<RuleDomains>,
}

/// Linter settings for the entire workspace
#[derive(Clone, Debug, Default)]
pub struct AssistSettings {
    /// Enabled by default
    pub enabled: Option<AssistEnabled>,

    /// List of rules
    pub actions: Option<Actions>,

    /// List of included paths/files
    pub includes: Includes,
}

impl AssistSettings {
    pub fn is_enabled(&self) -> bool {
        self.enabled.unwrap_or_default().into()
    }
}

/// Assist settings for the entire workspace
#[derive(Clone, Debug, Default)]
pub struct OverrideAssistSettings {
    /// Enabled by default
    pub enabled: Option<AssistEnabled>,

    /// List of rules
    pub actions: Option<Actions>,
}

/// Files settings for the entire workspace
#[derive(Clone, Debug, Default)]
pub struct OverrideFilesSettings {
    pub max_size: Option<MaxSize>,
}

/// Static map of language names to language-specific settings
#[derive(Clone, Debug, Default)]
pub struct LanguageListSettings {
    #[cfg(feature = "lang_js")]
    pub javascript: LanguageSettings<JsLanguage>,
    pub json: LanguageSettings<JsonLanguage>,
    #[cfg(feature = "lang_css")]
    pub css: LanguageSettings<CssLanguage>,
    #[cfg(feature = "lang_graphql")]
    pub graphql: LanguageSettings<GraphqlLanguage>,
    #[cfg(feature = "lang_html")]
    pub html: LanguageSettings<HtmlLanguage>,
    #[cfg(feature = "lang_grit")]
    pub grit: LanguageSettings<GritLanguage>,
    #[cfg(feature = "lang_md")]
    pub markdown: LanguageSettings<biome_markdown_syntax::MarkdownLanguage>,
    #[cfg(feature = "lang_yaml")]
    pub yaml: LanguageSettings<biome_yaml_syntax::YamlLanguage>,
}

#[cfg(feature = "lang_js")]
impl From<JsConfiguration> for LanguageSettings<JsLanguage> {
    fn from(javascript: JsConfiguration) -> Self {
        let mut language_setting: Self = Self::default();

        if let Some(formatter) = javascript.formatter {
            language_setting.formatter = formatter.into();
        }

        if let Some(parser) = javascript.parser {
            language_setting.parser = parser.into();
        }

        if let Some(linter) = javascript.linter {
            language_setting.linter = linter.into();
        }

        if let Some(assist) = javascript.assist {
            language_setting.assist = assist.into();
        }

        if let Some(jsx_runtime) = javascript.jsx_runtime {
            language_setting.environment.jsx_runtime = Some(jsx_runtime);
        }

        if let Some(globals) = javascript.globals {
            language_setting.globals = Some(globals);
        }

        language_setting
    }
}

impl From<JsonConfiguration> for LanguageSettings<JsonLanguage> {
    fn from(json: JsonConfiguration) -> Self {
        let mut language_setting: Self = Self::default();

        if let Some(parser) = json.parser {
            language_setting.parser = parser.into();
        }
        if let Some(formatter) = json.formatter {
            language_setting.formatter = formatter.into();
        }
        if let Some(linter) = json.linter {
            language_setting.linter = linter.into();
        }
        if let Some(assist) = json.assist {
            language_setting.assist = assist.into()
        }

        language_setting
    }
}

#[cfg(feature = "lang_css")]
impl From<CssConfiguration> for LanguageSettings<CssLanguage> {
    fn from(css: CssConfiguration) -> Self {
        let mut language_setting: Self = Self::default();

        if let Some(parser) = css.parser {
            language_setting.parser = parser.into();
        }
        if let Some(formatter) = css.formatter {
            language_setting.formatter = formatter.into();
        }
        if let Some(linter) = css.linter {
            language_setting.linter = linter.into();
        }

        if let Some(assist) = css.assist {
            language_setting.assist = assist.into();
        }

        if let Some(globals) = css.globals {
            language_setting.globals = Some(globals);
        }

        language_setting
    }
}

#[cfg(feature = "lang_graphql")]
impl From<biome_configuration::graphql::GraphqlConfiguration>
    for LanguageSettings<GraphqlLanguage>
{
    fn from(graphql: biome_configuration::graphql::GraphqlConfiguration) -> Self {
        let mut language_setting: Self = Self::default();

        if let Some(formatter) = graphql.formatter {
            language_setting.formatter = formatter.into();
        }

        if let Some(linter) = graphql.linter {
            language_setting.linter = linter.into();
        }

        if let Some(assist) = graphql.assist {
            language_setting.assist = assist.into();
        }

        language_setting
    }
}

#[cfg(feature = "lang_grit")]
impl From<biome_configuration::GritConfiguration> for LanguageSettings<GritLanguage> {
    fn from(grit: biome_configuration::GritConfiguration) -> Self {
        let mut language_setting: Self = Self::default();
        if let Some(formatter) = grit.formatter {
            language_setting.formatter = formatter.into();
        }

        if let Some(linter) = grit.linter {
            language_setting.linter = linter.into();
        }

        if let Some(assist) = grit.assist {
            language_setting.assist = assist.into();
        }

        language_setting
    }
}

#[cfg(feature = "lang_html")]
impl From<HtmlConfiguration> for LanguageSettings<HtmlLanguage> {
    fn from(html: HtmlConfiguration) -> Self {
        let mut language_setting: Self = Self::default();
        if let Some(formatter) = html.formatter {
            language_setting.formatter = formatter.into();
        }

        if let Some(parser) = html.parser {
            language_setting.parser = parser.into();
        }

        if let Some(linter) = html.linter {
            language_setting.linter = linter.into();
        }

        if let Some(assist) = html.assist {
            language_setting.assist = assist.into();
        }

        language_setting
    }
}

#[cfg(feature = "lang_md")]
impl From<biome_configuration::MarkdownConfiguration>
    for LanguageSettings<biome_markdown_syntax::MarkdownLanguage>
{
    fn from(markdown: biome_configuration::MarkdownConfiguration) -> Self {
        let mut language_setting: Self = Self::default();
        if let Some(parser) = markdown.parser {
            language_setting.parser = parser.into();
        }
        if let Some(formatter) = markdown.formatter {
            language_setting.formatter = formatter.into();
        }
        if let Some(linter) = markdown.linter {
            language_setting.linter.enabled = linter.enabled;
        }
        language_setting.linter.analyze_embeds = markdown.analyze_embeds;

        language_setting
    }
}

#[cfg(feature = "lang_yaml")]
impl From<biome_configuration::yaml::YamlConfiguration>
    for LanguageSettings<biome_yaml_syntax::YamlLanguage>
{
    fn from(yaml: biome_configuration::yaml::YamlConfiguration) -> Self {
        let mut language_setting: Self = Self::default();
        if let Some(formatter) = yaml.formatter {
            language_setting.formatter = formatter.into();
        }

        language_setting
    }
}

pub trait ServiceLanguage: biome_rowan::Language {
    /// Formatter settings type for this language
    type FormatterSettings: Default;

    type LinterSettings: Default;

    type AssistSettings: Default;

    /// Fully resolved formatter options type for this language
    type FormatOptions: biome_formatter::FormatOptions + Clone + std::fmt::Display + Default;

    /// Settings that belong to the parser
    type ParserSettings: Default;

    type ParserOptions: Default;

    /// Settings related to the environment/runtime in which the language is used.
    type EnvironmentSettings: Default;

    /// Read the settings type for this language from the [LanguageListSettings] map
    fn lookup_settings(languages: &LanguageListSettings) -> &LanguageSettings<Self>;

    /// Retrieve the environment settings of the current language
    fn resolve_environment(settings: &Settings) -> Option<&Self::EnvironmentSettings>;

    /// Retrieve the parser options that belong to this language
    fn resolve_parse_options(
        overrides: &OverrideSettings,
        language: &Self::ParserSettings,
        path: &BiomePath,
        file_source: &DocumentFileSource,
    ) -> Self::ParserOptions;

    /// Returns the parser options of this language, with the overrides at
    /// `override_indices` applied.
    fn resolve_parse_options_by_indices(
        overrides: &OverrideSettings,
        language: &Self::ParserSettings,
        override_indices: &[usize],
        file_source: &DocumentFileSource,
    ) -> Self::ParserOptions;

    /// Resolve the formatter options from the global (workspace level),
    /// per-language and editor provided formatter settings
    fn resolve_format_options(
        global: &FormatSettings,
        overrides: &OverrideSettings,
        language: &Self::FormatterSettings,
        override_indices: &[usize],
        file_source: &DocumentFileSource,
    ) -> Self::FormatOptions;

    /// Resolve the linter options from the global (workspace level),
    /// per-language and editor provided formatter settings
    fn resolve_analyzer_options(
        global: &Settings,
        language: &Self::LinterSettings,
        environment: Option<&Self::EnvironmentSettings>,
        override_indices: &[usize],
        file_source: &DocumentFileSource,
    ) -> AnalyzerOptions;

    /// Checks whether this file has the linter enabled.
    ///
    /// The language is responsible for checking this.
    fn linter_enabled_for_file_path(settings: &Settings, path: &Utf8Path) -> bool;

    /// Responsible to check whether this file has formatter enabled. The language is responsible to check this
    fn formatter_enabled_for_file_path(settings: &Settings, path: &Utf8Path) -> bool;

    /// Whether the formatter of this language is enabled, given the overrides
    /// at `override_indices`.
    fn formatter_enabled_by_indices(settings: &Settings, override_indices: &[usize]) -> bool;

    /// Responsible to check whether this file has assist enabled. The language is responsible to check this
    fn assist_enabled_for_file_path(settings: &Settings, path: &Utf8Path) -> bool;
}

#[derive(Clone, Debug, Default)]
pub struct LanguageSettings<L: ServiceLanguage> {
    /// Formatter settings for this language
    pub formatter: L::FormatterSettings,

    /// Linter settings for this language
    pub linter: L::LinterSettings,

    /// Linter settings for this language
    pub assist: L::AssistSettings,

    /// Globals variables/bindings that can be found in a file
    pub globals: Option<rustc_hash::FxHashSet<Box<str>>>,

    /// Parser settings for this language
    pub parser: L::ParserSettings,

    /// Environment settings for this language
    pub environment: L::EnvironmentSettings,
}

/// Filesystem settings for the entire workspace
#[derive(Clone, Default, Debug)]
pub struct FilesSettings {
    /// File size limit in bytes
    pub max_size: Option<MaxSize>,

    /// List of included paths/files
    pub includes: Includes,

    /// Files not recognized by Biome should not emit a diagnostic
    pub ignore_unknown: Option<FilesIgnoreUnknownEnabled>,

    /// List of file and folder names that should be unconditionally ignored by
    /// the scanner.
    pub scanner_ignore_entries: Vec<Vec<u8>>,
}

#[derive(Clone, Default, Debug)]
pub struct VcsSettings {
    pub client_kind: Option<VcsClientKind>,
    pub root: Option<Utf8PathBuf>,
    pub use_ignore_file: Option<VcsUseIgnoreFile>,
    pub enabled: Option<VcsEnabled>,

    pub ignore_matches: Option<VcsIgnoredPatterns>,
}

impl VcsSettings {
    pub fn is_enabled(&self) -> bool {
        self.enabled.unwrap_or_default().into()
    }

    /// Returns whether the given `path` should be ignored per the VCS settings.
    ///
    /// `ignore_kind` selects whether the parent directories of `path` are checked too.
    #[inline]
    pub fn is_ignored(&self, path: &BiomePath, is_dir: bool, ignore_kind: IgnoreKind) -> bool {
        self.should_use_ignore_file()
            && self.ignore_matches.as_ref().is_some_and(|ignored_matches| {
                ignored_matches.is_ignored(path, is_dir, ignore_kind)
            })
    }

    #[inline]
    pub fn should_use_ignore_file(&self) -> bool {
        self.use_ignore_file.unwrap_or_default().into()
    }

    pub fn to_base_path(&self, base_path: Option<&Utf8Path>) -> Option<Utf8PathBuf> {
        Some(match (base_path, &self.root) {
            (Some(vcs_base_path), Some(root)) => vcs_base_path.join(root),
            (None, Some(root)) => Utf8PathBuf::from(root),
            (Some(vcs_base_path), None) => Utf8PathBuf::from(vcs_base_path),
            (None, None) => return None,
        })
    }

    /// Checks where if the current file is a recognised file for the current VCS client
    pub fn is_ignore_file(&self, path: &Utf8Path) -> bool {
        path.file_name().is_some_and(|file_name| {
            self.client_kind
                .is_some_and(|client_kind| client_kind.ignore_files().contains(&file_name))
        })
    }

    /// Stores the patterns of the root ignore file
    pub fn store_root_ignore_patterns(
        &mut self,
        path: &BiomePath,
        patterns: &[&str],
    ) -> Result<(), WorkspaceError> {
        match self.client_kind {
            Some(VcsClientKind::Git) => {
                let git_ignore = VcsIgnoredPatterns::git_ignore(path, patterns)?;
                self.ignore_matches = Some(VcsIgnoredPatterns::Git {
                    root: git_ignore,
                    nested: vec![],
                });
            }
            None => {}
        };

        Ok(())
    }
}

#[derive(Clone, Debug)]
pub enum VcsIgnoredPatterns {
    Git {
        /// Matches the ignore file at the configured VCS root.
        root: GitIgnoreMatcher,
        /// Matches ignore files discovered below the configured VCS root.
        nested: Vec<GitIgnoreMatcher>,
    },
}

/// Associates compiled Git ignore patterns with the logical root they apply to.
#[derive(Clone, Debug)]
pub struct GitIgnoreMatcher {
    /// The normalized logical directory containing the ignore file.
    root: BiomePath,
    /// The compiled patterns evaluated with paths relative to `root`.
    matcher: Gitignore,
}

impl GitIgnoreMatcher {
    /// Returns the directory of the ignore file of this matcher.
    pub(crate) fn root(&self) -> &BiomePath {
        &self.root
    }

    /// Returns whether the ignore file of this matcher is located in `scope`.
    pub(crate) fn is_in(&self, scope: &BiomePath) -> bool {
        !matches!(scope.relation_to(&self.root), PathRelation::Outside)
    }

    /// Returns whether the last pattern matching `path` itself ignores or whitelists it.
    ///
    /// Parent directories aren't considered, and paths outside the matcher root never match.
    fn matched(&self, path: &BiomePath, is_dir: bool) -> Option<bool> {
        let PathRelation::Descendant(relative) = self.root.relation_to(path) else {
            return None;
        };
        let matched = self.matcher.matched(relative, is_dir);
        if matched.is_ignore() {
            Some(true)
        } else if matched.is_whitelist() {
            Some(false)
        } else {
            None
        }
    }
}

impl VcsIgnoredPatterns {
    pub(crate) fn root_path(&self) -> &BiomePath {
        match self {
            Self::Git { root, .. } => &root.root,
        }
    }

    /// Returns the decision for `path` itself from the deepest ignore file with a matching pattern.
    ///
    /// Patterns from a nested ignore file take precedence over patterns from its parents.
    fn match_git_path(
        root: &GitIgnoreMatcher,
        nested: &[GitIgnoreMatcher],
        path: &BiomePath,
        is_dir: bool,
    ) -> Option<bool> {
        nested
            .iter()
            .rev()
            .find_map(|matcher| matcher.matched(path, is_dir))
            .or_else(|| root.matched(path, is_dir))
    }

    /// Returns whether a configured ignore file excludes `path`.
    ///
    /// A path is excluded when its own decision ignores it or when any of its parent directories is
    /// ignored. Git doesn't descend into ignored directories, so no pattern can re-include their
    /// contents. Whitelisting a directory only allows descending into it: each child is still
    /// matched on its own.
    ///
    /// With [`IgnoreKind::Path`], only the decision for `path` itself is evaluated, so the caller
    /// must have checked the parent directories already.
    pub fn is_ignored(&self, path: &BiomePath, is_dir: bool, ignore_kind: IgnoreKind) -> bool {
        match self {
            Self::Git { root, nested } => {
                if Self::match_git_path(root, nested, path, is_dir) == Some(true) {
                    return true;
                }
                if ignore_kind == IgnoreKind::Path {
                    return false;
                }

                let PathRelation::Descendant(relative) = root.root.relation_to(path) else {
                    return false;
                };
                let Some(parent) = relative.parent() else {
                    return false;
                };
                let mut ancestor = root.root.to_path_buf();
                parent.components().any(|component| {
                    ancestor.push(component.as_str());
                    Self::match_git_path(root, nested, &BiomePath::new(&ancestor), true)
                        == Some(true)
                })
            }
        }
    }

    pub(crate) fn replace_root_git_match(&mut self, git_ignore: GitIgnoreMatcher) {
        match self {
            Self::Git { root, .. } => *root = git_ignore,
        }
    }

    /// Adds a matcher for an ignore file below the configured VCS root.
    pub fn insert_git_match(&mut self, git_ignore: GitIgnoreMatcher) {
        match self {
            Self::Git { nested, .. } => {
                nested.push(git_ignore);
                nested.sort_by_key(|matcher| matcher.root.as_path().components().count());
            }
        }
    }

    pub(crate) fn has_git_matches_in(&self, scope: &BiomePath) -> bool {
        match self {
            Self::Git { nested, .. } => nested.iter().any(|matcher| matcher.is_in(scope)),
        }
    }

    pub(crate) fn replace_git_matches(
        &mut self,
        scope: &BiomePath,
        replacements: &[GitIgnoreMatcher],
    ) {
        match self {
            Self::Git { nested, .. } => {
                nested.retain(|matcher| !matcher.is_in(scope));
                nested.extend_from_slice(replacements);
                nested.sort_by_key(|matcher| matcher.root.as_path().components().count());
            }
        }
    }

    /// Builds a matcher rooted at `path` from the supplied ignore patterns.
    ///
    /// Returns an error when a pattern is invalid.
    pub(crate) fn git_ignore(
        path: &BiomePath,
        patterns: &[&str],
    ) -> Result<GitIgnoreMatcher, WorkspaceError> {
        let root = path.clone();
        // Candidates are already relative to `root`. Rooting the builder at `.` stops the `ignore`
        // crate from stripping a relative root from them a second time.
        let mut gitignore_builder = GitignoreBuilder::new(".");

        for the_match in patterns {
            gitignore_builder
                .add_line(
                    Some(root.as_path().to_path_buf().into_std_path_buf()),
                    the_match,
                )
                .map_err(|err| {
                    BiomeDiagnostic::InvalidIgnorePattern(InvalidIgnorePattern {
                        message: err.to_string(),
                        file_path: Some(path.to_string()),
                    })
                })?;
        }
        let gitignore = gitignore_builder.build().map_err(|err| {
            BiomeDiagnostic::InvalidIgnorePattern(InvalidIgnorePattern {
                message: err.to_string(),
                file_path: Some(path.to_string()),
            })
        })?;
        Ok(GitIgnoreMatcher {
            root,
            matcher: gitignore,
        })
    }
}

/// An optional list of globs with exceptions that first normalizes the tested paths before matching them against the globs.
#[derive(Clone, Default, Debug)]
pub struct Includes {
    /// This path is used to normalize the tested paths against [Self::globs].
    working_directory: Option<Utf8PathBuf>,
    /// If `None`, then all files are included
    /// Otherwise this filtered out all files that doesn't match.
    globs: Option<Vec<biome_glob::NormalizedGlob>>,
}
impl Includes {
    fn new(
        working_directory: Option<Utf8PathBuf>,
        globs: Option<Vec<biome_glob::NormalizedGlob>>,
    ) -> Self {
        Self {
            working_directory,
            globs,
        }
    }

    pub fn store_globs(&mut self, globs: impl Into<Box<[biome_glob::NormalizedGlob]>>) {
        let current_globs = self.globs.get_or_insert_default();
        current_globs.extend(globs.into());
    }

    /// Returns whether the given `file_path` is included.
    ///
    /// `file_path` must point to an ordinary file. If it is a directory, you
    /// should use [Self::is_dir_included()] instead.
    #[inline]
    pub fn is_file_included(&self, file_path: &Utf8Path) -> bool {
        self.is_unset() || self.matches_with_exceptions(file_path)
    }

    /// Returns whether the given `dir_path` is included.
    ///
    /// `file_path` must point to a directory. If it is a file, you should use
    /// [Self::is_file_included()] instead.
    #[inline]
    pub fn is_dir_included(&self, dir_path: &Utf8Path) -> bool {
        self.is_unset() || self.matches_directory_with_exceptions(dir_path)
    }

    /// Returns whether the given `path` is force-ignored.
    #[inline]
    pub fn is_force_ignored(&self, path: &Utf8Path) -> bool {
        let Some(globs) = self.globs.as_ref() else {
            return false;
        };
        let path = if let Some(working_directory) = &self.working_directory {
            path.strip_prefix(working_directory).unwrap_or(path)
        } else {
            path
        };
        let candidate_path = biome_glob::CandidatePath::new(path);
        candidate_path.matches_forced_negation(globs)
    }

    /// Returns `true` is no globs are set.
    #[inline]
    pub fn is_unset(&self) -> bool {
        self.globs.is_none()
    }

    /// Normalize `path` and match it against the list of globs.
    pub fn matches_with_exceptions(&self, path: &Utf8Path) -> bool {
        let Some(globs) = self.globs.as_ref() else {
            return true;
        };
        let path = if let Some(working_directory) = &self.working_directory {
            path.strip_prefix(working_directory).unwrap_or(path)
        } else {
            path
        };
        let candidate_path = biome_glob::CandidatePath::new(path);
        candidate_path.matches_with_exceptions(globs)
    }

    /// Normalize `path` and match it against the list of globs.
    pub fn matches_directory_with_exceptions(&self, path: &Utf8Path) -> bool {
        let Some(globs) = self.globs.as_ref() else {
            return true;
        };
        let path = if let Some(working_directory) = &self.working_directory {
            path.strip_prefix(working_directory).unwrap_or(path)
        } else {
            path
        };
        let candidate_path = biome_glob::CandidatePath::new(path);
        candidate_path.matches_directory_with_exceptions(globs)
    }
}

#[derive(Clone, Default, Debug)]
pub struct OverrideIncludes {
    /// This path is used to normalize the tested paths against [Self::globs].
    working_directory: Option<Utf8PathBuf>,
    /// If `None`, then all files are included
    /// Otherwise this filtered out all files that doesn't match.
    globs: Option<OverrideGlobs>,
}
impl OverrideIncludes {
    pub fn new(working_directory: Option<Utf8PathBuf>, globs: Option<OverrideGlobs>) -> Self {
        Self {
            working_directory,
            globs,
        }
    }

    /// Returns `true` is no globs are set.
    pub fn is_unset(&self) -> bool {
        self.globs.is_none()
    }

    /// Normalize `path` and match it against the list of globs.
    pub fn matches(&self, path: &Utf8Path) -> bool {
        let Some(globs) = self.globs.as_ref() else {
            return true;
        };
        let path = if let Some(working_directory) = &self.working_directory {
            path.strip_prefix(working_directory).unwrap_or(path)
        } else {
            path
        };
        let candidate_path = biome_glob::CandidatePath::new(path);
        globs.is_match_candidate(&candidate_path)
    }
}

fn to_file_settings(
    working_directory: Option<Utf8PathBuf>,
    config: FilesConfiguration,
) -> Result<FilesSettings, WorkspaceError> {
    Ok(FilesSettings {
        max_size: config.max_size,
        includes: Includes::new(working_directory, config.includes),
        ignore_unknown: config.ignore_unknown,
        scanner_ignore_entries: config.experimental_scanner_ignores.map_or_else(
            || {
                DEFAULT_SCANNER_IGNORE_ENTRIES
                    .iter()
                    .map(|entry| entry.to_vec())
                    .collect()
            },
            |entries| entries.into_iter().map(String::into_bytes).collect(),
        ),
    })
}

fn to_vcs_settings(config: VcsConfiguration) -> Result<VcsSettings, WorkspaceError> {
    Ok(VcsSettings {
        client_kind: config.client_kind,
        enabled: config.enabled,
        root: config.root.map(Utf8PathBuf::from),
        use_ignore_file: config.use_ignore_file,
        ignore_matches: None,
    })
}

pub(crate) fn settings_without_overrides(settings: &Settings) -> Settings {
    let mut settings = settings.clone();
    settings.override_settings = OverrideSettings::default();
    settings
}

impl Settings {
    pub fn matching_override_indices(&self, path: &Utf8Path) -> Box<[usize]> {
        self.override_settings.matching_indices(path).collect()
    }

    /// Whether the formatter should format with parsing errors, for this file path
    pub fn format_with_errors_enabled_for_this_file_path(&self, path: &Utf8Path) -> bool {
        self.override_settings
            .patterns
            .iter()
            .rev()
            .find_map(|pattern| {
                if let Some(enabled) = pattern.formatter.format_with_errors
                    && pattern.is_file_included(path)
                {
                    return Some(enabled);
                }
                None
            })
            .or(self.formatter.format_with_errors)
            .unwrap_or_default()
            .into()
    }

    /// Returns the maximum file size setting for the given `file_path`.
    pub fn get_max_file_size(&self, file_path: &Utf8Path) -> usize {
        let limit = self
            .override_settings
            .patterns
            .iter()
            .rev()
            .find_map(|pattern| {
                if pattern.is_file_included(file_path) {
                    pattern.files.max_size
                } else {
                    None
                }
            })
            .or(self.files.max_size)
            .unwrap_or_default();

        usize::from(limit)
    }
}

#[derive(Clone, Debug, Default)]
pub struct OverrideSettings {
    pub patterns: Vec<OverrideSettingPattern>,
}

impl OverrideSettings {
    /// Returns the override patterns at `indices`, in the order of `indices`.
    pub(crate) fn patterns_by_indices<'a>(
        &'a self,
        indices: &'a [usize],
    ) -> impl DoubleEndedIterator<Item = &'a OverrideSettingPattern> + 'a {
        indices.iter().filter_map(|&index| self.patterns.get(index))
    }

    /// Returns the declaration indices of overrides matching `path`.
    pub fn matching_indices<'a>(&'a self, path: &'a Utf8Path) -> impl Iterator<Item = usize> + 'a {
        self.patterns
            .iter()
            .enumerate()
            .filter_map(|(index, pattern)| pattern.is_file_included(path).then_some(index))
    }

    /// It scans the current override rules and return the formatting options that of the first override is matched
    #[cfg(feature = "lang_js")]
    pub(crate) fn override_js_format_options_by_indices(
        &self,
        indices: &[usize],
        mut options: JsFormatOptions,
    ) -> JsFormatOptions {
        for &index in indices {
            if let Some(pattern) = self.patterns.get(index) {
                pattern.apply_overrides_to_js_format_options(&mut options);
            }
        }
        options
    }

    #[cfg(feature = "lang_js")]
    pub(crate) fn override_js_globals_by_indices(
        &self,
        indices: &[usize],
        base_set: &Option<rustc_hash::FxHashSet<Box<str>>>,
    ) -> rustc_hash::FxHashSet<Box<str>> {
        indices
            .iter()
            .rev()
            .filter_map(|&index| self.patterns.get(index))
            .find_map(|pattern| pattern.languages.javascript.globals.clone())
            .or_else(|| base_set.clone())
            .unwrap_or_default()
    }

    #[cfg(feature = "lang_js")]
    pub(crate) fn override_jsx_runtime_by_indices(
        &self,
        indices: &[usize],
        base_setting: JsxRuntime,
    ) -> JsxRuntime {
        indices
            .iter()
            .rev()
            .filter_map(|&index| self.patterns.get(index))
            .find_map(|pattern| pattern.languages.javascript.environment.jsx_runtime)
            .unwrap_or(base_setting)
    }

    #[cfg(feature = "lang_grit")]
    pub(crate) fn apply_override_grit_format_options_by_indices(
        &self,
        indices: &[usize],
        options: &mut GritFormatOptions,
    ) {
        for &index in indices {
            if let Some(pattern) = self.patterns.get(index) {
                pattern.apply_overrides_to_grit_format_options(options);
            }
        }
    }

    #[cfg(feature = "lang_html")]
    pub(crate) fn apply_override_html_format_options_by_indices(
        &self,
        indices: &[usize],
        options: &mut HtmlFormatOptions,
    ) {
        for &index in indices {
            if let Some(pattern) = self.patterns.get(index) {
                pattern.apply_overrides_to_html_format_options(options);
            }
        }
    }

    #[cfg(feature = "lang_js")]
    pub fn apply_override_js_parser_options(&self, path: &Utf8Path, options: &mut JsParserOptions) {
        for pattern in self.patterns.iter() {
            if pattern.is_file_included(path) {
                pattern.apply_overrides_to_js_parser_options(options);
            }
        }
    }

    pub fn apply_override_json_parser_options(
        &self,
        path: &Utf8Path,
        options: &mut JsonParserOptions,
    ) {
        for pattern in self.patterns.iter() {
            if pattern.is_file_included(path) {
                pattern.apply_overrides_to_json_parser_options(options);
            }
        }
    }

    #[cfg(feature = "lang_html")]
    pub(crate) fn apply_override_html_parser_options(
        &self,
        path: &Utf8Path,
        options: &mut HtmlParserOptions,
    ) {
        for pattern in self.patterns.iter() {
            if pattern.is_file_included(path) {
                pattern.apply_overrides_to_html_parser_options(options);
            }
        }
    }

    /// Scans the override rules and returns the parser options of the first matching override.
    #[cfg(feature = "lang_css")]
    pub fn apply_override_css_parser_options(
        &self,
        path: &Utf8Path,
        options: &mut CssParserOptions,
    ) {
        for pattern in self.patterns.iter() {
            if pattern.is_file_included(path) {
                pattern.apply_overrides_to_css_parser_options(options);
            }
        }
    }

    #[cfg(feature = "lang_js")]
    pub(crate) fn apply_override_js_parser_options_by_indices(
        &self,
        indices: &[usize],
        options: &mut JsParserOptions,
    ) {
        for pattern in self.patterns_by_indices(indices) {
            pattern.apply_overrides_to_js_parser_options(options);
        }
    }

    pub(crate) fn apply_override_json_parser_options_by_indices(
        &self,
        indices: &[usize],
        options: &mut JsonParserOptions,
    ) {
        for pattern in self.patterns_by_indices(indices) {
            pattern.apply_overrides_to_json_parser_options(options);
        }
    }

    #[cfg(feature = "lang_html")]
    pub(crate) fn apply_override_html_parser_options_by_indices(
        &self,
        indices: &[usize],
        options: &mut HtmlParserOptions,
    ) {
        for pattern in self.patterns_by_indices(indices) {
            pattern.apply_overrides_to_html_parser_options(options);
        }
    }

    #[cfg(feature = "lang_css")]
    pub(crate) fn apply_override_css_parser_options_by_indices(
        &self,
        indices: &[usize],
        options: &mut CssParserOptions,
    ) {
        for pattern in self.patterns_by_indices(indices) {
            pattern.apply_overrides_to_css_parser_options(options);
        }
    }

    #[cfg(feature = "lang_css")]
    pub(crate) fn apply_override_css_format_options_by_indices(
        &self,
        indices: &[usize],
        options: &mut CssFormatOptions,
    ) {
        for &index in indices {
            if let Some(pattern) = self.patterns.get(index) {
                pattern.apply_overrides_to_css_format_options(options);
            }
        }
    }

    /// Scans and aggregates all the overrides into a single [JsonParserOptions]
    pub fn apply_override_json_parse_options(
        &self,
        path: &Utf8Path,
        options: &mut JsonParserOptions,
    ) {
        for pattern in self.patterns.iter() {
            if pattern.is_file_included(path) {
                pattern.apply_overrides_to_json_parser_options(options);
            }
        }
    }

    pub(crate) fn apply_override_json_format_options_by_indices(
        &self,
        indices: &[usize],
        options: &mut JsonFormatOptions,
    ) {
        for &index in indices {
            if let Some(pattern) = self.patterns.get(index) {
                pattern.apply_overrides_to_json_format_options(options);
            }
        }
    }

    #[cfg(feature = "lang_graphql")]
    pub(crate) fn apply_override_graphql_format_options_by_indices(
        &self,
        indices: &[usize],
        options: &mut biome_graphql_formatter::context::GraphqlFormatOptions,
    ) {
        for &index in indices {
            if let Some(pattern) = self.patterns.get(index) {
                pattern.apply_overrides_to_graphql_format_options(options);
            }
        }
    }

    #[cfg(feature = "lang_md")]
    pub fn apply_override_markdown_format_options_by_indices(
        &self,
        indices: &[usize],
        options: &mut MdFormatOptions,
    ) {
        for &index in indices {
            if let Some(pattern) = self.patterns.get(index) {
                pattern.apply_overrides_to_markdown_format_options(options);
            }
        }
    }

    #[cfg(feature = "lang_yaml")]
    pub fn apply_override_yaml_format_options_by_indices(
        &self,
        indices: &[usize],
        options: &mut YamlFormatOptions,
    ) {
        for &index in indices {
            if let Some(pattern) = self.patterns.get(index) {
                pattern.apply_overrides_to_yaml_format_options(options);
            }
        }
    }

    pub(crate) fn override_analyzer_rules_by_indices(
        &self,
        indices: &[usize],
        mut analyzer_rules: AnalyzerRules,
    ) -> AnalyzerRules {
        for &index in indices {
            if let Some(pattern) = self.patterns.get(index) {
                if let Some(rules) = pattern.linter.rules.as_ref() {
                    #[cfg(feature = "lang_js")]
                    push_to_analyzer_rules(
                        rules,
                        biome_js_analyze::METADATA.deref(),
                        &mut analyzer_rules,
                    );
                    push_to_analyzer_rules(
                        rules,
                        biome_json_analyze::METADATA.deref(),
                        &mut analyzer_rules,
                    );
                    #[cfg(feature = "lang_css")]
                    push_to_analyzer_rules(
                        rules,
                        biome_css_analyze::METADATA.deref(),
                        &mut analyzer_rules,
                    );
                    #[cfg(feature = "lang_graphql")]
                    push_to_analyzer_rules(
                        rules,
                        biome_graphql_analyze::METADATA.deref(),
                        &mut analyzer_rules,
                    );
                    #[cfg(feature = "lang_html")]
                    push_to_analyzer_rules(
                        rules,
                        biome_html_analyze::METADATA.deref(),
                        &mut analyzer_rules,
                    );
                }

                if let Some(actions) = pattern.assist.actions.as_ref() {
                    #[cfg(feature = "lang_js")]
                    push_to_analyzer_assist(
                        actions,
                        biome_js_analyze::METADATA.deref(),
                        &mut analyzer_rules,
                    );
                    push_to_analyzer_assist(
                        actions,
                        biome_json_analyze::METADATA.deref(),
                        &mut analyzer_rules,
                    );
                    #[cfg(feature = "lang_css")]
                    push_to_analyzer_assist(
                        actions,
                        biome_css_analyze::METADATA.deref(),
                        &mut analyzer_rules,
                    );
                    #[cfg(feature = "lang_graphql")]
                    push_to_analyzer_assist(
                        actions,
                        biome_graphql_analyze::METADATA.deref(),
                        &mut analyzer_rules,
                    );
                    #[cfg(feature = "lang_html")]
                    push_to_analyzer_assist(
                        actions,
                        biome_html_analyze::METADATA.deref(),
                        &mut analyzer_rules,
                    );
                }
            }
        }
        analyzer_rules
    }
}

#[derive(Clone, Debug, Default)]
pub struct OverrideSettingPattern {
    includes: OverrideIncludes,
    /// Formatter settings applied to all files in the workspaces
    pub formatter: OverrideFormatSettings,
    /// Linter settings applied to all files in the workspace
    pub linter: OverrideLinterSettings,
    /// Assist settings applied to all files in the workspace
    pub assist: OverrideAssistSettings,
    /// Language specific settings
    pub languages: LanguageListSettings,
    /// Files specific settings
    pub files: OverrideFilesSettings,
    /// Additional plugins to be applied
    #[cfg(feature = "plugins")]
    pub plugins: Plugins,
}

impl OverrideSettingPattern {
    /// Returns `true` if this override settings concerns `file_path`.
    ///
    /// Note that only path to regular files should be passed.
    /// This function doesn't take directories into account.
    pub fn is_file_included(&self, file_path: &Utf8Path) -> bool {
        !self.includes.is_unset() && self.includes.matches(file_path)
    }

    #[cfg(feature = "lang_js")]
    fn apply_overrides_to_js_format_options(&self, options: &mut JsFormatOptions) {
        let js_formatter = &self.languages.javascript.formatter;
        let formatter = &self.formatter;
        if let Some(indent_style) = js_formatter.indent_style.or(formatter.indent_style) {
            options.set_indent_style(indent_style);
        }
        if let Some(indent_width) = js_formatter.indent_width.or(formatter.indent_width) {
            options.set_indent_width(indent_width);
        }
        if let Some(line_ending) = js_formatter.line_ending.or(formatter.line_ending) {
            options.set_line_ending(line_ending);
        }
        if let Some(line_width) = js_formatter.line_width.or(formatter.line_width) {
            options.set_line_width(line_width);
        }
        if let Some(quote_style) = js_formatter.quote_style {
            options.set_quote_style(quote_style);
        }
        if let Some(jsx_quote_style) = js_formatter.jsx_quote_style {
            options.set_jsx_quote_style(jsx_quote_style);
        }
        if let Some(quote_properties) = js_formatter.quote_properties {
            options.set_quote_properties(quote_properties);
        }
        if let Some(trailing_commas) = js_formatter.trailing_commas.or(formatter.trailing_commas) {
            options.set_trailing_commas(trailing_commas);
        }
        if let Some(semicolons) = js_formatter.semicolons {
            options.set_semicolons(semicolons);
        }
        if let Some(arrow_parentheses) = js_formatter.arrow_parentheses {
            options.set_arrow_parentheses(arrow_parentheses);
        }
        if let Some(bracket_spacing) = js_formatter.bracket_spacing.or(formatter.bracket_spacing) {
            options.set_bracket_spacing(bracket_spacing);
        }
        if let Some(delimiter_spacing) = js_formatter
            .delimiter_spacing
            .or(formatter.delimiter_spacing)
        {
            options.set_delimiter_spacing(delimiter_spacing);
        }
        if let Some(bracket_same_line) = js_formatter.bracket_same_line {
            options.set_bracket_same_line(bracket_same_line);
        }
        if let Some(expand) = js_formatter.expand.or(formatter.expand) {
            options.set_expand(expand);
        }
        if let Some(attribute_position) = js_formatter
            .attribute_position
            .or(formatter.attribute_position)
        {
            options.set_attribute_position(attribute_position);
        }
        if let Some(operator_line_break) = js_formatter.operator_linebreak {
            options.set_operator_linebreak(operator_line_break);
        }
        if let Some(trailing_newline) = js_formatter.trailing_newline.or(formatter.trailing_newline)
        {
            options.set_trailing_newline(trailing_newline);
        }
    }

    fn apply_overrides_to_json_format_options(&self, options: &mut JsonFormatOptions) {
        let json_formatter = &self.languages.json.formatter;
        let formatter = &self.formatter;

        if let Some(indent_style) = json_formatter.indent_style.or(formatter.indent_style) {
            options.set_indent_style(indent_style);
        }
        if let Some(indent_width) = json_formatter.indent_width.or(formatter.indent_width) {
            options.set_indent_width(indent_width)
        }
        if let Some(line_ending) = json_formatter.line_ending.or(formatter.line_ending) {
            options.set_line_ending(line_ending);
        }
        if let Some(line_width) = json_formatter.line_width.or(formatter.line_width) {
            options.set_line_width(line_width);
        }
        if let Some(trailing_commas) = json_formatter.trailing_commas {
            options.set_trailing_commas(trailing_commas);
        }
        if let Some(expand_lists) = json_formatter.expand.or(formatter.expand) {
            options.set_expand(expand_lists);
        }
        if let Some(bracket_spacing) = json_formatter.bracket_spacing.or(formatter.bracket_spacing)
        {
            options.set_bracket_spacing(bracket_spacing);
        }
        if let Some(delimiter_spacing) = json_formatter
            .delimiter_spacing
            .or(formatter.delimiter_spacing)
        {
            options.set_delimiter_spacing(delimiter_spacing);
        }
        if let Some(trailing_newline) = json_formatter
            .trailing_newline
            .or(formatter.trailing_newline)
        {
            options.set_trailing_newline(trailing_newline);
        }
    }

    #[cfg(feature = "lang_css")]
    fn apply_overrides_to_css_format_options(&self, options: &mut CssFormatOptions) {
        let css_formatter = &self.languages.css.formatter;
        let formatter = &self.formatter;

        if let Some(indent_style) = css_formatter.indent_style.or(formatter.indent_style) {
            options.set_indent_style(indent_style);
        }
        if let Some(indent_width) = css_formatter.indent_width.or(formatter.indent_width) {
            options.set_indent_width(indent_width)
        }
        if let Some(line_ending) = css_formatter.line_ending.or(formatter.line_ending) {
            options.set_line_ending(line_ending);
        }
        if let Some(line_width) = css_formatter.line_width.or(formatter.line_width) {
            options.set_line_width(line_width);
        }
        if let Some(quote_style) = css_formatter.quote_style {
            options.set_quote_style(quote_style);
        }
        if let Some(delimiter_spacing) = css_formatter
            .delimiter_spacing
            .or(formatter.delimiter_spacing)
        {
            options.set_delimiter_spacing(delimiter_spacing);
        }
        if let Some(trailing_newline) = css_formatter
            .trailing_newline
            .or(formatter.trailing_newline)
        {
            options.set_trailing_newline(trailing_newline);
        }
    }

    #[cfg(feature = "lang_graphql")]
    fn apply_overrides_to_graphql_format_options(
        &self,
        options: &mut biome_graphql_formatter::context::GraphqlFormatOptions,
    ) {
        let graphql_formatter = &self.languages.graphql.formatter;
        let formatter = &self.formatter;

        if let Some(indent_style) = graphql_formatter.indent_style.or(formatter.indent_style) {
            options.set_indent_style(indent_style);
        }
        if let Some(indent_width) = graphql_formatter.indent_width.or(formatter.indent_width) {
            options.set_indent_width(indent_width)
        }
        if let Some(line_ending) = graphql_formatter.line_ending.or(formatter.line_ending) {
            options.set_line_ending(line_ending);
        }
        if let Some(line_width) = graphql_formatter.line_width.or(formatter.line_width) {
            options.set_line_width(line_width);
        }
        if let Some(bracket_spacing) = graphql_formatter
            .bracket_spacing
            .or(formatter.bracket_spacing)
        {
            options.set_bracket_spacing(bracket_spacing);
        }
        if let Some(quote_style) = graphql_formatter.quote_style {
            options.set_quote_style(quote_style);
        }
        if let Some(trailing_newline) = graphql_formatter
            .trailing_newline
            .or(formatter.trailing_newline)
        {
            options.set_trailing_newline(trailing_newline);
        }
    }
    #[cfg(feature = "lang_grit")]
    fn apply_overrides_to_grit_format_options(&self, options: &mut GritFormatOptions) {
        let grit_formatter = &self.languages.grit.formatter;
        let formatter = &self.formatter;

        if let Some(indent_style) = grit_formatter.indent_style.or(formatter.indent_style) {
            options.set_indent_style(indent_style);
        }
        if let Some(indent_width) = grit_formatter.indent_width.or(formatter.indent_width) {
            options.set_indent_width(indent_width)
        }
        if let Some(line_ending) = grit_formatter.line_ending.or(formatter.line_ending) {
            options.set_line_ending(line_ending);
        }
        if let Some(line_width) = grit_formatter.line_width.or(formatter.line_width) {
            options.set_line_width(line_width);
        }
        if let Some(trailing_newline) = grit_formatter
            .trailing_newline
            .or(formatter.trailing_newline)
        {
            options.set_trailing_newline(trailing_newline);
        }
    }

    #[cfg(feature = "lang_html")]
    fn apply_overrides_to_html_format_options(&self, options: &mut HtmlFormatOptions) {
        let html_formatter = &self.languages.html.formatter;
        let formatter = &self.formatter;

        // #region global formatter options
        if let Some(indent_style) = html_formatter.indent_style.or(formatter.indent_style) {
            options.set_indent_style(indent_style);
        }
        if let Some(indent_width) = html_formatter.indent_width.or(formatter.indent_width) {
            options.set_indent_width(indent_width)
        }
        if let Some(line_ending) = html_formatter.line_ending.or(formatter.line_ending) {
            options.set_line_ending(line_ending);
        }
        if let Some(line_width) = html_formatter.line_width.or(formatter.line_width) {
            options.set_line_width(line_width);
        }

        if let Some(bracket_same_line) = html_formatter
            .bracket_same_line
            .or(formatter.bracket_same_line)
        {
            options.set_bracket_same_line(bracket_same_line);
        }

        if let Some(attribute_position) = html_formatter
            .attribute_position
            .or(formatter.attribute_position)
        {
            options.set_attribute_position(attribute_position);
        }

        // #endregion

        // #region HTML formatter options

        if let Some(whitespace_sensitivity) = html_formatter.whitespace_sensitivity {
            options.set_whitespace_sensitivity(whitespace_sensitivity);
        }

        if let Some(self_close_void_elements) = html_formatter.self_close_void_elements {
            options.set_self_close_void_elements(self_close_void_elements);
        }

        if let Some(indent_script_and_style) = html_formatter.indent_script_and_style {
            options.set_indent_script_and_style(indent_script_and_style);
        }

        // #endregion

        if let Some(trailing_newline) = html_formatter
            .trailing_newline
            .or(formatter.trailing_newline)
        {
            options.set_trailing_newline(trailing_newline);
        }
    }

    #[cfg(feature = "lang_md")]
    fn apply_overrides_to_markdown_format_options(&self, options: &mut MdFormatOptions) {
        let md_formatter = &self.languages.markdown.formatter;
        let formatter = &self.formatter;

        if let Some(indent_style) = md_formatter.indent_style.or(formatter.indent_style) {
            options.set_indent_style(indent_style);
        }
        if let Some(indent_width) = md_formatter.indent_width.or(formatter.indent_width) {
            options.set_indent_width(indent_width);
        }
        if let Some(line_ending) = md_formatter.line_ending.or(formatter.line_ending) {
            options.set_line_ending(line_ending);
        }
        if let Some(line_width) = md_formatter.line_width.or(formatter.line_width) {
            options.set_line_width(line_width);
        }
        if let Some(trailing_newline) = md_formatter.trailing_newline.or(formatter.trailing_newline)
        {
            options.set_trailing_newline(trailing_newline);
        }

        if let Some(prose_wrap) = md_formatter.prose_wrap {
            options.set_prose_wrap(prose_wrap);
        }
    }

    #[cfg(feature = "lang_yaml")]
    fn apply_overrides_to_yaml_format_options(&self, options: &mut YamlFormatOptions) {
        let yaml_formatter = &self.languages.yaml.formatter;
        let formatter = &self.formatter;

        if let Some(indent_width) = yaml_formatter.indent_width.or(formatter.indent_width) {
            options.set_indent_width(indent_width);
        }
        if let Some(line_ending) = yaml_formatter.line_ending.or(formatter.line_ending) {
            options.set_line_ending(line_ending);
        }
        if let Some(line_width) = yaml_formatter.line_width.or(formatter.line_width) {
            options.set_line_width(line_width);
        }
        if let Some(trailing_newline) = yaml_formatter
            .trailing_newline
            .or(formatter.trailing_newline)
        {
            options.set_trailing_newline(trailing_newline);
        }
        if let Some(quote_style) = yaml_formatter.quote_style {
            options.set_quote_style(quote_style);
        }
        if let Some(bracket_spacing) = yaml_formatter.bracket_spacing.or(formatter.bracket_spacing)
        {
            options.set_bracket_spacing(bracket_spacing);
        }
    }

    #[cfg(feature = "lang_js")]
    fn apply_overrides_to_js_parser_options(&self, options: &mut JsParserOptions) {
        let js_parser = &self.languages.javascript.parser;

        options.parse_class_parameter_decorators = js_parser
            .parse_class_parameter_decorators
            .unwrap_or_default()
            .into();
    }

    fn apply_overrides_to_json_parser_options(&self, options: &mut JsonParserOptions) {
        // these options are no longer cached because it was causing incorrect override behavior, see #3260
        let json_parser = &self.languages.json.parser;

        if let Some(allow_comments) = json_parser.allow_comments {
            options.allow_comments = allow_comments.value();
        }
        if let Some(allow_trailing_commas) = json_parser.allow_trailing_commas {
            options.allow_trailing_commas = allow_trailing_commas.value();
        }
    }

    #[cfg(feature = "lang_html")]
    fn apply_overrides_to_html_parser_options(&self, options: &mut HtmlParserOptions) {
        let html_parser = &self.languages.html.parser;

        if let Some(interpolation) = html_parser.interpolation {
            options.set_double_text_expression(interpolation.value());
        }
        if options.is_html()
            && let Some(vue) = html_parser.vue
        {
            options.set_vue(vue.value());
        }
    }

    #[cfg(feature = "lang_css")]
    fn apply_overrides_to_css_parser_options(&self, options: &mut CssParserOptions) {
        let css_parser = &self.languages.css.parser;

        if let Some(allow_wrong_line_comments) = css_parser.allow_wrong_line_comments {
            options.allow_wrong_line_comments = allow_wrong_line_comments.value();
        }
        if let Some(css_modules) = css_parser.css_modules_enabled {
            options.css_modules = if css_modules.value() {
                CssModulesKind::Classic
            } else {
                CssModulesKind::None
            };
        }
        if let Some(tailwind_directives) = css_parser.tailwind_directives {
            options.tailwind_directives = tailwind_directives.value();
        }
    }

    #[expect(dead_code)]
    // NOTE: Currently not used because the rule options are typed using TypeId and Any, which isn't thread safe.
    // TODO: Find a way to cache this
    fn analyzer_rules_mut(&self, _analyzer_rules: &mut AnalyzerRules) {}
}

pub fn to_override_settings(
    working_directory: Option<Utf8PathBuf>,
    overrides: Overrides,
    current_settings: &Settings,
) -> Result<OverrideSettings, WorkspaceError> {
    let mut override_settings = OverrideSettings::default();
    for mut pattern in overrides.0 {
        let formatter = pattern
            .formatter
            .map_or_default(|formatter| OverrideFormatSettings {
                enabled: formatter.enabled.or(current_settings.formatter.enabled),
                format_with_errors: formatter
                    .format_with_errors
                    .or(current_settings.formatter.format_with_errors),
                indent_style: formatter.indent_style,
                indent_width: formatter.indent_width,
                line_ending: formatter.line_ending,
                line_width: formatter.line_width,
                bracket_spacing: formatter.bracket_spacing,
                delimiter_spacing: formatter.delimiter_spacing,
                bracket_same_line: formatter.bracket_same_line,
                attribute_position: formatter.attribute_position,
                expand: formatter.expand,
                #[cfg(feature = "lang_js")]
                trailing_commas: formatter.trailing_commas,
                trailing_newline: formatter.trailing_newline,
            });
        let linter = pattern
            .linter
            .map_or_default(|linter| OverrideLinterSettings {
                enabled: linter.enabled.or(current_settings.linter.enabled),
                rules: linter.rules,
                domains: linter.domains,
            });
        let assist = pattern
            .assist
            .map_or_default(|assist| OverrideAssistSettings {
                enabled: assist.enabled.or(current_settings.assist.enabled),
                actions: assist.actions,
            });

        let files = pattern.files.map_or_default(|files| OverrideFilesSettings {
            max_size: files.max_size,
        });

        let mut languages = LanguageListSettings::default();
        #[cfg(feature = "lang_js")]
        let javascript = pattern.javascript.take().unwrap_or_default();
        let json = pattern.json.take().unwrap_or_default();
        #[cfg(feature = "lang_css")]
        let css = pattern.css.take().unwrap_or_default();
        #[cfg(feature = "lang_html")]
        let html = pattern.html.take().unwrap_or_default();
        #[cfg(feature = "lang_md")]
        let markdown = pattern.markdown.take().unwrap_or_default();
        #[cfg(feature = "lang_yaml")]
        let yaml = pattern.yaml.take().unwrap_or_default();

        #[cfg(feature = "lang_js")]
        {
            languages.javascript =
                to_javascript_language_settings(javascript, &current_settings.languages.javascript);
        }

        languages.json = to_json_language_settings(json, &current_settings.languages.json);
        #[cfg(feature = "lang_css")]
        {
            languages.css = to_css_language_settings(css, &current_settings.languages.css);
        }
        #[cfg(feature = "lang_graphql")]
        {
            let graphql = pattern.graphql.take().unwrap_or_default();
            languages.graphql =
                to_graphql_language_settings(graphql, &current_settings.languages.graphql);
        }

        #[cfg(feature = "lang_grit")]
        {
            let grit = pattern.grit.take().unwrap_or_default();
            languages.grit = to_grit_language_settings(grit, &current_settings.languages.grit);
        }
        #[cfg(feature = "lang_html")]
        {
            languages.html = to_html_language_settings(html, &current_settings.languages.html);
        }
        #[cfg(feature = "lang_md")]
        {
            languages.markdown =
                to_markdown_language_settings(markdown, &current_settings.languages.markdown);
        }
        #[cfg(feature = "lang_yaml")]
        {
            languages.yaml = to_yaml_language_settings(yaml, &current_settings.languages.yaml);
        }

        let pattern_setting = OverrideSettingPattern {
            includes: OverrideIncludes::new(working_directory.clone(), pattern.includes),
            formatter,
            linter,
            assist,
            languages,
            files,
            #[cfg(feature = "plugins")]
            plugins: pattern.plugins.unwrap_or_default(),
        };

        override_settings.patterns.push(pattern_setting);
    }

    Ok(override_settings)
}

#[cfg(feature = "lang_js")]
fn to_javascript_language_settings(
    mut conf: JsConfiguration,
    parent_settings: &LanguageSettings<JsLanguage>,
) -> LanguageSettings<JsLanguage> {
    let mut language_setting: LanguageSettings<JsLanguage> = LanguageSettings::default();
    let formatter = conf.formatter.take().unwrap_or_default();

    language_setting.formatter = formatter.into();

    let linter = conf.linter.take().unwrap_or_default();
    language_setting.linter.enabled = linter.enabled;

    let assist = conf.assist.take().unwrap_or_default();
    language_setting.assist.enabled = assist.enabled;

    let parser = conf.parser.take().unwrap_or_default();
    let parent_parser = &parent_settings.parser;
    language_setting.parser.parse_class_parameter_decorators = parser
        .unsafe_parameter_decorators_enabled
        .or(parent_parser.parse_class_parameter_decorators);

    language_setting.globals = conf.globals;
    language_setting.environment.jsx_runtime =
        conf.jsx_runtime.or(parent_settings.environment.jsx_runtime);

    language_setting
}

fn to_json_language_settings(
    mut conf: JsonConfiguration,
    parent_settings: &LanguageSettings<JsonLanguage>,
) -> LanguageSettings<JsonLanguage> {
    let mut language_setting: LanguageSettings<JsonLanguage> = LanguageSettings::default();
    let formatter = conf.formatter.take().unwrap_or_default();

    language_setting.formatter = formatter.into();

    let parser = conf.parser.take().unwrap_or_default();
    let parent_parser = &parent_settings.parser;
    language_setting.parser.allow_comments = parser.allow_comments.or(parent_parser.allow_comments);

    language_setting.parser.allow_trailing_commas = parser
        .allow_trailing_commas
        .or(parent_parser.allow_trailing_commas);

    let linter = conf.linter.take().unwrap_or_default();
    language_setting.linter.enabled = linter.enabled;

    let assist = conf.assist.take().unwrap_or_default();
    language_setting.assist.enabled = assist.enabled;

    language_setting
}

#[cfg(feature = "lang_css")]
fn to_css_language_settings(
    mut conf: CssConfiguration,
    parent_settings: &LanguageSettings<CssLanguage>,
) -> LanguageSettings<CssLanguage> {
    let mut language_setting: LanguageSettings<CssLanguage> = LanguageSettings::default();
    let formatter = conf.formatter.take().unwrap_or_default();

    language_setting.formatter = formatter.into();

    let parser = conf.parser.take().unwrap_or_default();
    let parent_parser = &parent_settings.parser;
    language_setting.parser.allow_wrong_line_comments = parser
        .allow_wrong_line_comments
        .or(parent_parser.allow_wrong_line_comments);
    language_setting.parser.css_modules_enabled =
        parser.css_modules.or(parent_parser.css_modules_enabled);
    language_setting.parser.tailwind_directives = parser
        .tailwind_directives
        .or(parent_parser.tailwind_directives);

    let linter = conf.linter.take().unwrap_or_default();
    language_setting.linter.enabled = linter.enabled;

    let assist = conf.assist.take().unwrap_or_default();
    language_setting.assist.enabled = assist.enabled;

    language_setting
}

#[cfg(feature = "lang_graphql")]
fn to_graphql_language_settings(
    mut conf: biome_configuration::graphql::GraphqlConfiguration,
    _parent_settings: &LanguageSettings<GraphqlLanguage>,
) -> LanguageSettings<GraphqlLanguage> {
    let mut language_setting: LanguageSettings<GraphqlLanguage> = LanguageSettings::default();
    let formatter = conf.formatter.take().unwrap_or_default();

    language_setting.formatter = formatter.into();

    let linter = conf.linter.take().unwrap_or_default();
    language_setting.linter.enabled = linter.enabled;

    let assist = conf.assist.take().unwrap_or_default();
    language_setting.assist.enabled = assist.enabled;

    language_setting
}
#[cfg(feature = "lang_grit")]
fn to_grit_language_settings(
    mut conf: biome_configuration::GritConfiguration,
    _parent_settings: &LanguageSettings<GritLanguage>,
) -> LanguageSettings<GritLanguage> {
    let mut language_setting: LanguageSettings<GritLanguage> = LanguageSettings::default();
    let formatter = conf.formatter.take().unwrap_or_default();

    language_setting.formatter = formatter.into();

    let linter = conf.linter.take().unwrap_or_default();
    language_setting.linter = linter.into();

    let assist = conf.assist.take().unwrap_or_default();
    language_setting.assist = assist.into();

    language_setting
}
#[cfg(feature = "lang_html")]
fn to_html_language_settings(
    mut conf: HtmlConfiguration,
    _parent_settings: &LanguageSettings<HtmlLanguage>,
) -> LanguageSettings<HtmlLanguage> {
    let mut language_setting: LanguageSettings<HtmlLanguage> = LanguageSettings::default();
    let formatter = conf.formatter.take().unwrap_or_default();

    language_setting.formatter = formatter.into();

    let parser = conf.parser.take().unwrap_or_default();
    language_setting.parser = parser.into();

    let linter = conf.linter.take().unwrap_or_default();
    language_setting.linter = linter.into();

    let assist = conf.assist.take().unwrap_or_default();
    language_setting.assist = assist.into();

    language_setting
}
#[cfg(feature = "lang_md")]
fn to_markdown_language_settings(
    mut conf: MarkdownConfiguration,
    _parent_settings: &LanguageSettings<MarkdownLanguage>,
) -> LanguageSettings<MarkdownLanguage> {
    let mut language_setting: LanguageSettings<MarkdownLanguage> = LanguageSettings::default();
    let formatter = conf.formatter.take().unwrap_or_default();

    language_setting.formatter = formatter.into();

    let linter = conf.linter.take().unwrap_or_default();
    language_setting.linter.enabled = linter.enabled;
    language_setting.linter.analyze_embeds = conf.analyze_embeds;

    language_setting
}

#[cfg(feature = "lang_yaml")]
fn to_yaml_language_settings(
    mut conf: YamlConfiguration,
    _parent_settings: &LanguageSettings<YamlLanguage>,
) -> LanguageSettings<YamlLanguage> {
    let mut language_setting: LanguageSettings<YamlLanguage> = LanguageSettings::default();
    let formatter = conf.formatter.take().unwrap_or_default();

    language_setting.formatter = formatter.into();

    language_setting
}

pub fn to_format_settings(
    working_directory: Option<Utf8PathBuf>,
    conf: FormatterConfiguration,
) -> Result<FormatSettings, WorkspaceError> {
    Ok(FormatSettings {
        enabled: conf.enabled,
        indent_style: conf.indent_style,
        indent_width: conf.indent_width,
        line_ending: conf.line_ending,
        line_width: conf.line_width,
        format_with_errors: conf.format_with_errors,
        attribute_position: conf.attribute_position,
        bracket_same_line: conf.bracket_same_line,
        bracket_spacing: conf.bracket_spacing,
        delimiter_spacing: conf.delimiter_spacing,
        expand: conf.expand,
        trailing_newline: conf.trailing_newline,
        includes: Includes::new(working_directory, conf.includes),
    })
}

impl TryFrom<OverrideFormatterConfiguration> for FormatSettings {
    type Error = WorkspaceError;

    fn try_from(conf: OverrideFormatterConfiguration) -> Result<Self, Self::Error> {
        let indent_style = match conf.indent_style {
            Some(IndentStyle::Tab) => IndentStyle::Tab,
            Some(IndentStyle::Space) => IndentStyle::Space,
            None => IndentStyle::default(),
        };
        let indent_width = conf.indent_width.unwrap_or_default();

        Ok(Self {
            enabled: conf.enabled,
            indent_style: Some(indent_style),
            indent_width: Some(indent_width),
            line_ending: conf.line_ending,
            line_width: conf.line_width,
            attribute_position: Some(AttributePosition::default()),
            bracket_same_line: conf.bracket_same_line,
            bracket_spacing: Some(BracketSpacing::default()),
            delimiter_spacing: conf.delimiter_spacing,
            expand: conf.expand,
            format_with_errors: conf.format_with_errors,
            trailing_newline: conf.trailing_newline,
            includes: Default::default(),
        })
    }
}

pub fn to_linter_settings(
    working_directory: Option<Utf8PathBuf>,
    conf: LinterConfiguration,
) -> Result<LinterSettings, WorkspaceError> {
    Ok(LinterSettings {
        enabled: conf.enabled,
        rules: conf.rules,
        includes: Includes::new(working_directory, conf.includes),
        domains: conf.domains,
    })
}

impl TryFrom<OverrideLinterConfiguration> for LinterSettings {
    type Error = WorkspaceError;

    fn try_from(conf: OverrideLinterConfiguration) -> Result<Self, Self::Error> {
        Ok(Self {
            enabled: conf.enabled,
            rules: conf.rules,
            includes: Default::default(),
            domains: conf.domains,
        })
    }
}

pub fn to_assist_settings(
    working_directory: Option<Utf8PathBuf>,
    conf: AssistConfiguration,
) -> Result<AssistSettings, WorkspaceError> {
    Ok(AssistSettings {
        enabled: conf.enabled,
        actions: conf.actions,
        includes: Includes::new(working_directory, conf.includes),
    })
}

impl TryFrom<OverrideAssistConfiguration> for AssistSettings {
    type Error = WorkspaceError;

    fn try_from(conf: OverrideAssistConfiguration) -> Result<Self, Self::Error> {
        Ok(Self {
            enabled: conf.enabled,
            actions: conf.actions,
            includes: Default::default(),
        })
    }
}

/// Checks the feature activity according to language-specific
/// and top level feature activities.
///
/// | Top-Level \ Language | Some(true) | Some(false) | None       |
/// |:--------------------:|:----------:|:-----------:|:----------:|
/// | Some(true)           | Some(true) | Some(false) | None       |
/// | Some(false)          | Some(true) | Some(false) | Some(false)|
/// | None                 | Some(true) | Some(false) | None       |
pub(crate) fn check_feature_activity<const LANG: bool, const TOP: bool>(
    language_specific_feature_activity: Option<Bool<LANG>>,
    top_level_feature_activity: Option<Bool<TOP>>,
) -> Option<Bool<LANG>> {
    // Check the language-specific feature first
    language_specific_feature_activity
        // Then check the top level feature
        .or(top_level_feature_activity.and_then(|v| {
            if v.into() {
                None
            } else {
                Some(v.value().into())
            }
        }))
}

/// Checks the feature activity according to language-specific
/// and top level feature activities for the overrides.
///
/// | Top-Level \ Language  | Some(true) | Some(false) | None       |
/// |:---------------------:|:----------:|:-----------:|:----------:|
/// | Some(true)            | Some(true) | Some(false) | Some(true) |
/// | Some(false)           | Some(true) | Some(false) | Some(false)|
/// | None                  | Some(true) | Some(false) | None       |
pub(crate) fn check_override_feature_activity<const LANG: bool, const TOP: bool>(
    language_specific_feature_activity: Option<Bool<LANG>>,
    top_level_feature_activity: Option<Bool<TOP>>,
) -> Option<Bool<LANG>> {
    // Check the language-specific feature first
    language_specific_feature_activity
        // Then check the top level feature
        .or(top_level_feature_activity.map(|v| v.value().into()))
}

/// Removes from `configuration` the sections that `inline_configuration`
/// doesn't set, so that applying the result only computes those sections again.
///
/// The overrides are always kept, because they copy values from the other
/// sections when they are computed.
fn retain_inline_sections(
    mut configuration: Configuration,
    inline_configuration: &Configuration,
) -> Configuration {
    macro_rules! retain {
        ($($field:ident),+) => {
            $(
                if inline_configuration.$field.is_none() {
                    configuration.$field = None;
                }
            )+
        };
    }

    retain!(vcs, files, formatter, linter, tailwind, grit, assist, json);
    #[cfg(feature = "lang_js")]
    retain!(javascript);
    #[cfg(feature = "lang_css")]
    retain!(css);
    #[cfg(feature = "lang_md")]
    retain!(markdown);
    #[cfg(feature = "lang_yaml")]
    retain!(yaml);
    #[cfg(feature = "lang_graphql")]
    retain!(graphql);
    #[cfg(feature = "lang_html")]
    retain!(html);
    #[cfg(feature = "plugins")]
    retain!(plugins);

    configuration
}

#[cfg(test)]
#[path = "settings.tests.rs"]
mod tests;
