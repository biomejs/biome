#![deny(clippy::use_self)]

mod assist;
mod baseline_data;
mod fonts;
mod lint;
mod order;
mod registry;
mod services;
mod suppression;
mod suppression_action;
mod syntax;
mod utils;

pub use crate::registry::visit_registry;
use crate::services::semantic::SemanticModelBuilderVisitor;
pub use crate::suppression::CssSuppression;
use crate::suppression_action::CssSuppressionAction;
use biome_analyze::{
    AddVisitor, AnalysisFilter, AnalyzerOptions, AnalyzerPluginSlice, AnalyzerSignal,
    BatchPluginVisitor, ControlFlow, EmbeddedSignalInspector, LanguageRoot, MatchQueryParams,
    MetadataRegistry, Phases, PluginTargetLanguage, RequiredTextIndex, RuleAction, RuleRegistry,
    SourceFacts,
};
use biome_css_syntax::CssLanguage;
use biome_diagnostics::Error;
use biome_languages::{CssFileSource, LanguageDb};
use biome_module_graph::ModuleDb;
use biome_parser::db::AnalyzedSource;
use biome_project_layout::ProjectLayout;
use biome_rowan::AstNode;
use std::ops::Deref;
use std::rc::Rc;
use std::sync::{Arc, LazyLock};

pub(crate) type CssRuleAction = RuleAction<CssLanguage>;

pub static METADATA: LazyLock<MetadataRegistry> = LazyLock::new(|| {
    let mut metadata = MetadataRegistry::default();
    visit_registry(&mut metadata);
    metadata
});

/// The texts that the rules of [visit_registry] require.
static REQUIRED_TEXT: LazyLock<RequiredTextIndex> = LazyLock::new(|| {
    let mut index = RequiredTextIndex::default();
    visit_registry(&mut index);
    index.finish()
});

#[derive(Clone, Default)]
pub struct CssAnalyzerServices {
    pub language_db: Option<Rc<dyn LanguageDb>>,
    /// The source of the analyzed root in the supplied database, absent for transient roots.
    pub parsed_source: Option<AnalyzedSource>,
    pub file_source: CssFileSource,
    pub module_db: Option<Rc<dyn ModuleDb>>,
    pub project_layout: Option<Arc<ProjectLayout>>,
}

struct AnalyzerParams<'a, 'guest, 'registry> {
    root: &'a LanguageRoot<CssLanguage>,
    filter: AnalysisFilter<'a>,
    options: &'a AnalyzerOptions,
    services: CssAnalyzerServices,
    plugins: AnalyzerPluginSlice<'a>,
    snippet_inspector: Option<EmbeddedSignalInspector<'guest, 'registry>>,
}

impl std::fmt::Debug for CssAnalyzerServices {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CssAnalyzerServices")
            .field("file_source", &self.file_source)
            .field("module_db", &self.module_db.as_ref().map(|_| "..."))
            .finish_non_exhaustive()
    }
}

impl CssAnalyzerServices {
    pub fn with_file_source(mut self, file_source: CssFileSource) -> Self {
        self.file_source = file_source;
        self
    }

    pub fn with_language_db(mut self, db: Rc<dyn LanguageDb>) -> Self {
        self.language_db = Some(db);
        self
    }

    /// Associates the analyzed root with its source in the supplied database.
    /// Omit this for transient roots, including roots changed by a fix pass.
    pub fn with_parsed_source(mut self, source: AnalyzedSource) -> Self {
        self.parsed_source = Some(source);
        self
    }

    pub fn with_module_db(mut self, module_db: Rc<dyn ModuleDb>) -> Self {
        self.module_db = Some(module_db);
        self
    }

    pub fn with_project_layout(mut self, project_layout: Arc<ProjectLayout>) -> Self {
        self.project_layout = Some(project_layout);
        self
    }
}

/// Run the analyzer on the provided `root`: this process will use the given `filter`
/// to selectively restrict analysis to specific rules / a specific source range,
/// then call `emit_signal` when an analysis rule emits a diagnostic or action
pub fn analyze<'a, F, B>(
    root: &LanguageRoot<CssLanguage>,
    filter: AnalysisFilter,
    options: &'a AnalyzerOptions,
    services: CssAnalyzerServices,
    plugins: AnalyzerPluginSlice<'a>,
    emit_signal: F,
) -> (Option<B>, Vec<Error>)
where
    F: FnMut(&dyn AnalyzerSignal<CssLanguage>) -> ControlFlow<B> + 'a,
    B: 'a,
{
    let module_db = services.module_db.clone();
    let language_db = services.language_db.clone();
    analyze_with_inspect_matcher(
        root,
        filter,
        move |_| {
            if let Some(db) = module_db.as_ref() {
                db.unwind_if_revision_cancelled();
            }
            if let Some(db) = language_db.as_ref() {
                db.unwind_if_revision_cancelled();
            }
        },
        options,
        services,
        plugins,
        emit_signal,
    )
}

/// Analyzes CSS embedded in another file, honoring ignore comments in both.
pub fn analyze_snippet<'a, F, B>(
    root: &LanguageRoot<CssLanguage>,
    filter: AnalysisFilter,
    options: &'a AnalyzerOptions,
    services: CssAnalyzerServices,
    plugins: AnalyzerPluginSlice<'a>,
    inspector: EmbeddedSignalInspector<'_, '_>,
    emit_signal: F,
) -> (Option<B>, Vec<Error>)
where
    F: FnMut(&dyn AnalyzerSignal<CssLanguage>) -> ControlFlow<B> + 'a,
    B: 'a,
{
    let module_db = services.module_db.clone();
    let language_db = services.language_db.clone();
    analyze_with_inspect_matcher_and_inspector(
        AnalyzerParams {
            root,
            filter,
            options,
            services,
            plugins,
            snippet_inspector: Some(inspector),
        },
        move |_| {
            if let Some(db) = module_db.as_ref() {
                db.unwind_if_revision_cancelled();
            }
            if let Some(db) = language_db.as_ref() {
                db.unwind_if_revision_cancelled();
            }
        },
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
    root: &LanguageRoot<CssLanguage>,
    filter: AnalysisFilter,
    inspect_matcher: V,
    options: &'a AnalyzerOptions,
    css_services: CssAnalyzerServices,
    plugins: AnalyzerPluginSlice<'a>,
    emit_signal: F,
) -> (Option<B>, Vec<Error>)
where
    V: FnMut(&MatchQueryParams<CssLanguage>) + 'a,
    F: FnMut(&dyn AnalyzerSignal<CssLanguage>) -> ControlFlow<B> + 'a,
    B: 'a,
{
    analyze_with_inspect_matcher_and_inspector(
        AnalyzerParams {
            root,
            filter,
            options,
            services: css_services,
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
    V: FnMut(&MatchQueryParams<CssLanguage>) + 'a,
    F: FnMut(&dyn AnalyzerSignal<CssLanguage>) -> ControlFlow<B> + 'a,
    B: 'a,
{
    let AnalyzerParams {
        root,
        filter,
        options,
        services: css_services,
        plugins,
        snippet_inspector,
    } = params;
    let source_facts = css_services
        .parsed_source
        .as_ref()
        .zip(css_services.language_db.as_deref())
        .and_then(|(source, db)| source.node_kinds_and_text(db, root.syntax()))
        .map(|(node_kinds, text)| SourceFacts::new(node_kinds, text, &REQUIRED_TEXT));
    let mut registry = RuleRegistry::builder(&filter, root).with_source_facts(source_facts);
    visit_registry(&mut registry);

    let (registry, mut services, diagnostics, mut visitors) = registry.build();

    let css_plugins: Vec<_> = plugins
        .iter()
        .filter(|p| p.language() == PluginTargetLanguage::Css)
        .cloned()
        .collect();
    if filter.match_plugins()
        && css_plugins.iter().any(|plugin| {
            plugin.requires_semantic_model() && plugin.applies_to_file(&options.file_path)
        })
    {
        visitors.add_visitor(Phases::Syntax, || SemanticModelBuilderVisitor);
    }

    // Bail if we can't parse a rule option
    if !diagnostics.is_empty() {
        return (None, diagnostics);
    }

    let mut analyzer = biome_analyze::Analyzer::new(
        METADATA.deref(),
        biome_analyze::InspectMatcher::new(registry, inspect_matcher),
        Box::new(CssSuppression),
        Box::new(CssSuppressionAction),
        &mut emit_signal,
    );

    services.insert_service(css_services.file_source);
    if let Some(db) = css_services.language_db {
        services.insert_service(db);
    }
    if let Some(source) = css_services.parsed_source {
        services.insert_service(source);
    }
    if let Some(module_db) = css_services.module_db {
        services.insert_service(module_db);
    }
    if let Some(project_layout) = css_services.project_layout {
        services.insert_service(project_layout);
    }

    for ((phase, _), visitor) in visitors {
        analyzer.add_visitor(phase, visitor);
    }

    if filter.match_plugins() && !css_plugins.is_empty() {
        // SAFETY: All plugins have been verified to target CSS above.
        unsafe {
            analyzer.add_visitor(
                Phases::Syntax,
                Box::new(BatchPluginVisitor::new_unchecked(&css_plugins)),
            );
        }
    }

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
    use crate::{AnalysisFilter, ControlFlow, CssAnalyzerServices, analyze};
    use biome_analyze::{ActionFilter, AnalyzerOptions, Never, RuleCategoriesBuilder, RuleFilter};
    use biome_console::fmt::{Formatter, Termcolor};
    use biome_console::{Markup, markup};
    use biome_css_parser::{CssParserOptions, parse_css};
    use biome_css_syntax::TextRange;
    use biome_diagnostics::termcolor::NoColor;
    use biome_diagnostics::{
        Diagnostic, DiagnosticExt, PrintDiagnostic, Severity, category, print_diagnostic_to_string,
    };
    use biome_languages::CssFileSource;
    use std::slice;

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

        const SOURCE: &str = r#"
        /* valid */
        a:hover {}
        :not(p) {}
        a:before { }
        input:not([type='submit'])
        :root { }
        :--heading { }
        :popover-open {}
        .test::-webkit-scrollbar-button:horizontal:decrement {}
        @page :first { }

        /* invalid */
        a:unknown { }
        a:pseudo-class { }
        body:not(div):noot(span) {}
        :first { }
        @page :blank:unknown { }
        "#;

        let parsed = parse_css(SOURCE, CssFileSource::css(), CssParserOptions::default());

        let mut error_ranges: Vec<TextRange> = Vec::new();
        let rule_filter = RuleFilter::Rule("nursery", "noUnknownPseudoClass");
        let options = AnalyzerOptions::default();
        let css_services = CssAnalyzerServices {
            file_source: CssFileSource::css(),
            ..CssAnalyzerServices::default()
        };
        analyze(
            &parsed.tree(),
            AnalysisFilter {
                enabled_rules: Some(slice::from_ref(&rule_filter)),
                ..AnalysisFilter::default()
            },
            &options,
            css_services,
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

    #[test]
    fn top_level_suppression_simple() {
        const SOURCE: &str = "
/**
 * biome-ignore-all lint/suspicious/noEmptyBlock: reason
*/

#foo {}
#bar {}
        ";

        let parsed = parse_css(SOURCE, CssFileSource::css(), CssParserOptions::default());

        let filter = AnalysisFilter {
            categories: RuleCategoriesBuilder::default().with_lint().build(),
            enabled_rules: Some(&[RuleFilter::Rule("suspicious", "noEmptyBlock")]),
            ..AnalysisFilter::default()
        };

        let options = AnalyzerOptions::default();
        let css_services = CssAnalyzerServices {
            file_source: CssFileSource::css(),
            ..CssAnalyzerServices::default()
        };
        analyze(
            &parsed.tree(),
            filter,
            &options,
            css_services,
            &[],
            |signal| {
                if let Some(diag) = signal.diagnostic() {
                    let error = diag
                        .with_file_path("dummyFile")
                        .with_file_source_code(SOURCE);
                    let text = print_diagnostic_to_string(&error);
                    eprintln!("{text}");
                    panic!("Unexpected diagnostic");
                }

                ControlFlow::<Never>::Continue(())
            },
        );
    }

    #[test]
    fn top_level_suppression_multiple() {
        const SOURCE: &str = "
/**
 * biome-ignore-all lint/suspicious/noEmptyBlock: reason
*/

/**
 * biome-ignore-all lint/correctness/noUnknownProperty: reason2
*/


#foo {}
a {
    colr: blue;
}
        ";

        let parsed = parse_css(SOURCE, CssFileSource::css(), CssParserOptions::default());

        let filter = AnalysisFilter {
            categories: RuleCategoriesBuilder::default().with_lint().build(),
            enabled_rules: Some(&[
                RuleFilter::Rule("suspicious", "noEmptyBlock"),
                RuleFilter::Rule("correctness", "noUnknownProperty"),
            ]),
            ..AnalysisFilter::default()
        };

        let options = AnalyzerOptions::default();
        let css_services = CssAnalyzerServices {
            file_source: CssFileSource::css(),
            ..CssAnalyzerServices::default()
        };
        analyze(
            &parsed.tree(),
            filter,
            &options,
            css_services,
            &[],
            |signal| {
                if let Some(diag) = signal.diagnostic() {
                    let error = diag
                        .with_file_path("dummyFile")
                        .with_file_source_code(SOURCE);
                    let text = print_diagnostic_to_string(&error);
                    eprintln!("{text}");
                    panic!("Unexpected diagnostic");
                }

                ControlFlow::<Never>::Continue(())
            },
        );
    }

    #[test]
    fn top_level_suppression_multiple2() {
        const SOURCE: &str = "
/**
 * biome-ignore-all lint/suspicious/noEmptyBlock: reason
 * biome-ignore-all lint/correctness/noUnknownProperty: reason2
*/

#foo {}
a {
    colr: blue;
}
        ";

        let parsed = parse_css(SOURCE, CssFileSource::css(), CssParserOptions::default());

        let filter = AnalysisFilter {
            categories: RuleCategoriesBuilder::default().with_lint().build(),
            enabled_rules: Some(&[
                RuleFilter::Rule("suspicious", "noEmptyBlock"),
                RuleFilter::Rule("correctness", "noUnknownProperty"),
            ]),
            ..AnalysisFilter::default()
        };

        let options = AnalyzerOptions::default();
        let css_services = CssAnalyzerServices {
            file_source: CssFileSource::css(),
            ..CssAnalyzerServices::default()
        };
        analyze(
            &parsed.tree(),
            filter,
            &options,
            css_services,
            &[],
            |signal| {
                if let Some(diag) = signal.diagnostic() {
                    let error = diag
                        .with_file_path("dummyFile")
                        .with_file_source_code(SOURCE);
                    let text = print_diagnostic_to_string(&error);
                    eprintln!("{text}");
                    panic!("Unexpected diagnostic");
                }

                ControlFlow::<Never>::Continue(())
            },
        );
    }

    #[test]
    fn top_level_suppression_with_unused() {
        const SOURCE: &str = "
#foo { color: red; }
// biome-ignore lint/suspicious/noEmptyBlock: reason
#bar { color: blue; }
        ";

        let parsed = parse_css(SOURCE, CssFileSource::css(), CssParserOptions::default());

        let filter = AnalysisFilter {
            categories: RuleCategoriesBuilder::default().with_lint().build(),
            enabled_rules: Some(&[RuleFilter::Rule("suspicious", "noEmptyBlock")]),
            ..AnalysisFilter::default()
        };

        let options = AnalyzerOptions::default();
        let css_services = CssAnalyzerServices {
            file_source: CssFileSource::css(),
            ..CssAnalyzerServices::default()
        };
        analyze(
            &parsed.tree(),
            filter,
            &options,
            css_services,
            &[],
            |signal| {
                if let Some(diag) = signal.diagnostic() {
                    let code = diag.category().unwrap();
                    if code != category!("suppressions/unused") {
                        panic!("unexpected diagnostic {code:?}");
                    }
                }

                ControlFlow::<Never>::Continue(())
            },
        );
    }
}
