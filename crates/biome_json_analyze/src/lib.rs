#![deny(clippy::use_self)]

mod assist;
mod lint;

mod registry;
mod services;
mod suppression;
mod suppression_action;
pub mod utils;

pub use crate::registry::visit_registry;
use crate::services::config_source::ConfigSource;
pub use crate::suppression::JsonSuppression;
use crate::suppression_action::JsonSuppressionAction;
pub use biome_analyze::ExtendedConfigurationProvider;
use biome_analyze::{
    AnalysisFilter, AnalyzerOptions, AnalyzerPluginSlice, AnalyzerSignal, BatchPluginVisitor,
    ControlFlow, EmbeddedSignalInspector, LanguageRoot, MatchQueryParams, MetadataRegistry, Phases,
    PluginTargetLanguage, RuleAction, RuleCategory, RuleRegistry,
};
use biome_diagnostics::Error;
use biome_json_syntax::JsonLanguage;
use biome_languages::JsonFileSource;
use biome_project_layout::ProjectLayout;
use std::ops::Deref;
use std::sync::{Arc, LazyLock};

pub(crate) type JsonRuleAction = RuleAction<JsonLanguage>;

pub static METADATA: LazyLock<MetadataRegistry> = LazyLock::new(|| {
    let mut metadata = MetadataRegistry::default();
    visit_registry(&mut metadata);
    metadata
});

pub struct JsonAnalyzeServices {
    /// Provider for extended configuration information.
    pub configuration_provider: Option<Arc<dyn ExtendedConfigurationProvider>>,

    /// The source file
    pub file_source: JsonFileSource,

    /// The project layout, providing access to package manifests.
    pub project_layout: Option<Arc<ProjectLayout>>,
}

struct AnalyzerParams<'a, 'guest, 'registry> {
    root: &'a LanguageRoot<JsonLanguage>,
    filter: AnalysisFilter<'a>,
    options: &'a AnalyzerOptions,
    services: JsonAnalyzeServices,
    plugins: AnalyzerPluginSlice<'a>,
    snippet_inspector: Option<EmbeddedSignalInspector<'guest, 'registry>>,
}

/// Run the analyzer on the provided `root`: this process will use the given `filter`
/// to selectively restrict analysis to specific rules / a specific source range,
/// then call `emit_signal` when an analysis rule emits a diagnostic or action
pub fn analyze<'a, F, B>(
    root: &LanguageRoot<JsonLanguage>,
    filter: AnalysisFilter,
    options: &'a AnalyzerOptions,
    json_services: JsonAnalyzeServices,
    plugins: AnalyzerPluginSlice<'a>,
    emit_signal: F,
) -> (Option<B>, Vec<Error>)
where
    F: FnMut(&dyn AnalyzerSignal<JsonLanguage>) -> ControlFlow<B> + 'a,
    B: 'a,
{
    analyze_with_inspect_matcher(
        root,
        filter,
        |_| {},
        options,
        json_services,
        plugins,
        emit_signal,
    )
}

/// Analyzes JSON embedded in another file, honoring ignore comments in both.
pub fn analyze_snippet<'a, F, B>(
    root: &LanguageRoot<JsonLanguage>,
    filter: AnalysisFilter,
    options: &'a AnalyzerOptions,
    json_services: JsonAnalyzeServices,
    plugins: AnalyzerPluginSlice<'a>,
    inspector: EmbeddedSignalInspector<'_, '_>,
    emit_signal: F,
) -> (Option<B>, Vec<Error>)
where
    F: FnMut(&dyn AnalyzerSignal<JsonLanguage>) -> ControlFlow<B> + 'a,
    B: 'a,
{
    analyze_with_inspect_matcher_and_inspector(
        AnalyzerParams {
            root,
            filter,
            options,
            services: json_services,
            plugins,
            snippet_inspector: Some(inspector),
        },
        |_| {},
        emit_signal,
    )
}

/// Run the analyzer on the provided `root`: this process will use the given `filter`
/// to selectively restrict analysis to specific rules / a specific source range,
/// then call `emit_signal` when an analysis rule emits a diagnostic or action.
/// Additionally, this function takes a `inspect_matcher` function that can be
/// used to inspect the "query matches" emitted by the analyzer before they are
/// processed by the lint rules registry
pub fn analyze_with_inspect_matcher<'a, V, F, B>(
    root: &LanguageRoot<JsonLanguage>,
    filter: AnalysisFilter,
    inspect_matcher: V,
    options: &'a AnalyzerOptions,
    json_services: JsonAnalyzeServices,
    plugins: AnalyzerPluginSlice<'a>,
    emit_signal: F,
) -> (Option<B>, Vec<Error>)
where
    V: FnMut(&MatchQueryParams<JsonLanguage>) + 'a,
    F: FnMut(&dyn AnalyzerSignal<JsonLanguage>) -> ControlFlow<B> + 'a,
    B: 'a,
{
    analyze_with_inspect_matcher_and_inspector(
        AnalyzerParams {
            root,
            filter,
            options,
            services: json_services,
            plugins,
            snippet_inspector: None,
        },
        inspect_matcher,
        emit_signal,
    )
}

fn analyze_with_inspect_matcher_and_inspector<'a, V, F, B>(
    params: AnalyzerParams<'a, '_, '_>,
    inspect_matcher: V,
    mut emit_signal: F,
) -> (Option<B>, Vec<Error>)
where
    V: FnMut(&MatchQueryParams<JsonLanguage>) + 'a,
    F: FnMut(&dyn AnalyzerSignal<JsonLanguage>) -> ControlFlow<B> + 'a,
    B: 'a,
{
    let AnalyzerParams {
        root,
        filter,
        options,
        services: json_services,
        plugins,
        snippet_inspector,
    } = params;
    let mut registry = RuleRegistry::builder(&filter, root);
    visit_registry(&mut registry);

    let (mut registry, mut services, diagnostics, visitors) = registry.build();

    let json_plugins: Vec<_> = plugins
        .iter()
        .filter(|p| p.language() == PluginTargetLanguage::Json)
        .cloned()
        .collect();
    let has_plugin_visitor = filter.match_plugins()
        && json_plugins
            .iter()
            .any(|plugin| plugin.applies_to_file(&options.file_path));
    if has_plugin_visitor {
        registry.enable_category(RuleCategory::Lint);
    }

    // Bail if we can't parse a rule option
    if !diagnostics.is_empty() {
        return (None, diagnostics);
    }

    let mut analyzer = biome_analyze::Analyzer::new(
        METADATA.deref(),
        biome_analyze::InspectMatcher::new(registry, inspect_matcher),
        Box::new(JsonSuppression),
        Box::new(JsonSuppressionAction),
        &mut emit_signal,
    );

    for ((phase, _), visitor) in visitors {
        analyzer.add_visitor(phase, visitor);
    }

    if has_plugin_visitor {
        // SAFETY: All plugins have been verified to target JSON above.
        unsafe {
            analyzer.add_visitor(
                Phases::Syntax,
                Box::new(BatchPluginVisitor::new_unchecked(&json_plugins)),
            );
        }
    }

    services.insert_service(json_services.configuration_provider);
    services.insert_service(json_services.file_source);
    services.insert_service(json_services.project_layout);

    let ctx = biome_analyze::AnalyzerContext {
        root: root.clone(),
        range: filter.range,
        services,
        options,
    };
    let result = match snippet_inspector {
        Some(inspector) => analyzer.run_snippet(ctx, inspector),
        None => analyzer.run(ctx),
    };

    (result, diagnostics)
}

#[cfg(test)]
mod tests {
    use biome_analyze::{ActionFilter, AnalyzerOptions, Never, RuleFilter};
    use biome_console::fmt::{Formatter, Termcolor};
    use biome_console::{Markup, markup};
    use biome_diagnostics::termcolor::NoColor;
    use biome_diagnostics::{Diagnostic, DiagnosticExt, PrintDiagnostic, Severity};
    use biome_json_parser::{JsonParserOptions, parse_json};
    use biome_json_syntax::TextRange;
    use biome_languages::JsonFileSource;
    use std::slice;

    use crate::{AnalysisFilter, ControlFlow, JsonAnalyzeServices, analyze};

    #[ignore]
    #[test]
    fn quick_test() {
        fn markup_to_string(markup: Markup) -> String {
            let mut buffer = Vec::new();
            let mut write = Termcolor(NoColor::new(&mut buffer));
            let mut fmt = Formatter::new(&mut write);
            fmt.write_markup(markup).unwrap();

            String::from_utf8(buffer).unwrap()
        }

        const SOURCE: &str = r#"	{
		"loreum": "",
		"loreum": "",
		"loreum": ""
	}
"#;

        let parsed = parse_json(SOURCE, JsonParserOptions::default());

        let mut error_ranges: Vec<TextRange> = Vec::new();
        let rule_filter = RuleFilter::Rule("nursery", "noDuplicateJsonKeys");
        let options = AnalyzerOptions::default();
        let services = JsonAnalyzeServices {
            file_source: JsonFileSource::json(),
            configuration_provider: None,
            project_layout: None,
        };
        analyze(
            &parsed.tree(),
            AnalysisFilter {
                enabled_rules: Some(slice::from_ref(&rule_filter)),
                ..AnalysisFilter::default()
            },
            &options,
            services,
            &[],
            |signal| {
                if let Some(diag) = signal.diagnostic() {
                    error_ranges.push(diag.location().span.unwrap());
                    let error = diag
                        .with_severity(Severity::Warning)
                        .with_file_path("ahahah")
                        .with_file_source_code(SOURCE);
                    let text = markup_to_string(markup! {
                        {PrintDiagnostic::verbose(&error)}
                    });
                    eprintln!("{text}");
                }

                for action in signal.actions(ActionFilter::all()) {
                    let new_code = action.mutation.commit();
                    eprintln!("{new_code}");
                }

                ControlFlow::<Never>::Continue(())
            },
        );

        assert_eq!(error_ranges.as_slice(), &[]);
    }
}
