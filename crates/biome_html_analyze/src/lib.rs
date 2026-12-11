#![deny(clippy::use_self)]
#![expect(clippy::too_many_arguments)]

mod a11y;
mod assist;
mod lint;
mod registry;
mod services;
mod suppression;
mod suppression_action;
mod tailwind;
mod vue;

pub use crate::registry::visit_registry;
pub use crate::services::aria::{Aria, AriaServices};
pub use crate::services::embedded::EmbeddedService;
pub use crate::services::module_graph::{HtmlDbService, HtmlModuleGraph};
pub use crate::services::vue::VueSemantic;
pub use crate::suppression::HtmlSuppression;
use crate::suppression_action::HtmlSuppressionAction;
use biome_analyze::{
    AnalysisFilter, AnalyzerOptions, AnalyzerSignal, ControlFlow, EmbeddedSignalInspector,
    LanguageRoot, MatchQueryParams, MetadataRegistry, RuleAction, RuleRegistry, SnippetAnalyzer,
    Suppression,
};
use biome_aria::AriaRoles;
use biome_db::Source;
use biome_diagnostics::Error;
use biome_embeds::EmbeddedData;
use biome_html_syntax::HtmlLanguage;
use biome_languages::{HtmlFileSource, LanguageDb};
use biome_module_graph::ModuleDb;
use biome_project_layout::ProjectLayout;
use biome_suppression::SuppressionDiagnostic;
use biome_tailwind_logic::syntax_service::TwSyntaxService;
use biome_tailwind_logic::tailwind_v4::TailwindDesignSystem;
use std::ops::Deref;
use std::rc::Rc;
use std::sync::{Arc, LazyLock};

/// Services available to HTML lint rules.
#[derive(Default)]
pub struct HtmlAnalyzerServices {
    pub module_db: Option<Rc<dyn ModuleDb>>,
    pub language_db: Option<Rc<dyn LanguageDb>>,
    pub embedded_data: Option<Arc<EmbeddedData>>,
    pub project_layout: Option<Arc<ProjectLayout>>,
    /// The analyzed document, which the embedded queries of `language_db`
    /// read.
    pub document: Option<Source>,
    pub tree_is_edited: bool,
}

impl HtmlAnalyzerServices {
    pub fn with_document(mut self, document: Source) -> Self {
        self.document = Some(document);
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

    pub fn with_language_db(mut self, language_db: Rc<dyn LanguageDb>) -> Self {
        self.language_db = Some(language_db);
        self
    }

    pub fn with_embedded_data(mut self, embedded_data: Option<Arc<EmbeddedData>>) -> Self {
        self.embedded_data = embedded_data;
        self
    }

    /// Marks whether the analyzed tree differs from the stored host document.
    pub fn with_tree_edited(mut self, tree_is_edited: bool) -> Self {
        self.tree_is_edited = tree_is_edited;
        self
    }
}

impl std::fmt::Debug for HtmlAnalyzerServices {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HtmlAnalyzerServices")
            .field("module_db", &self.module_db.as_ref().map(|_| "..."))
            .field("language_db", &self.language_db.as_ref().map(|_| "..."))
            .field("embedded_data", &self.embedded_data.as_ref().map(|_| "..."))
            .field("project_layout", &self.project_layout)
            .field("document", &self.document)
            .field("tree_is_edited", &self.tree_is_edited)
            .finish()
    }
}

pub(crate) type HtmlRuleAction = RuleAction<HtmlLanguage>;

pub static METADATA: LazyLock<MetadataRegistry> = LazyLock::new(|| {
    let mut metadata = MetadataRegistry::default();
    visit_registry(&mut metadata);
    metadata.insert_rule("tailwind", "parse");
    metadata
});

/// Run the analyzer on the provided `root`: this process will use the given `filter`
/// to selectively restrict analysis to specific rules / a specific source range,
/// then call `emit_signal` when an analysis rule emits a diagnostic or action
pub fn analyze<'a, F, B>(
    root: &LanguageRoot<HtmlLanguage>,
    filter: AnalysisFilter,
    options: &'a AnalyzerOptions,
    source_type: HtmlFileSource,
    html_services: HtmlAnalyzerServices,
    suppression: Option<Box<dyn Suppression<Diagnostic = SuppressionDiagnostic> + 'a>>,
    emit_signal: F,
) -> (Option<B>, Vec<Error>)
where
    F: FnMut(&dyn AnalyzerSignal<HtmlLanguage>) -> ControlFlow<B> + 'a,
    B: 'a,
{
    analyze_with_optional_snippets::<F, B, ()>(
        root,
        filter,
        options,
        source_type,
        html_services,
        suppression,
        None,
        None,
        emit_signal,
    )
}

/// Analyzes HTML embedded in another file, honoring ignore comments in both.
pub fn analyze_snippet<'a, F, B>(
    root: &LanguageRoot<HtmlLanguage>,
    filter: AnalysisFilter,
    options: &'a AnalyzerOptions,
    source_type: HtmlFileSource,
    html_services: HtmlAnalyzerServices,
    suppression: Option<Box<dyn Suppression<Diagnostic = SuppressionDiagnostic> + 'a>>,
    inspector: EmbeddedSignalInspector<'_, '_>,
    emit_signal: F,
) -> (Option<B>, Vec<Error>)
where
    F: FnMut(&dyn AnalyzerSignal<HtmlLanguage>) -> ControlFlow<B> + 'a,
    B: 'a,
{
    analyze_with_optional_snippets::<F, B, ()>(
        root,
        filter,
        options,
        source_type,
        html_services,
        suppression,
        Some(inspector),
        None,
        emit_signal,
    )
}

/// Analyzes HTML and embedded snippets together. Ignore comments in HTML can
/// also apply to findings in the snippets.
pub fn analyze_with_snippets<'a, F, B, Output>(
    root: &LanguageRoot<HtmlLanguage>,
    filter: AnalysisFilter,
    options: &'a AnalyzerOptions,
    source_type: HtmlFileSource,
    html_services: HtmlAnalyzerServices,
    suppression: Option<Box<dyn Suppression<Diagnostic = SuppressionDiagnostic> + 'a>>,
    snippets: &mut [Box<dyn SnippetAnalyzer<B, Output = Output> + '_>],
    emit_signal: F,
) -> (Option<B>, Vec<Error>)
where
    F: FnMut(&dyn AnalyzerSignal<HtmlLanguage>) -> ControlFlow<B> + 'a,
    B: 'a,
{
    analyze_with_optional_snippets(
        root,
        filter,
        options,
        source_type,
        html_services,
        suppression,
        None,
        Some(snippets),
        emit_signal,
    )
}

fn analyze_with_optional_snippets<'a, F, B, Output>(
    root: &LanguageRoot<HtmlLanguage>,
    filter: AnalysisFilter,
    options: &'a AnalyzerOptions,
    source_type: HtmlFileSource,
    html_services: HtmlAnalyzerServices,
    suppression: Option<Box<dyn Suppression<Diagnostic = SuppressionDiagnostic> + 'a>>,
    snippet_inspector: Option<EmbeddedSignalInspector<'_, '_>>,
    snippets: Option<&mut [Box<dyn SnippetAnalyzer<B, Output = Output> + '_>]>,
    emit_signal: F,
) -> (Option<B>, Vec<Error>)
where
    F: FnMut(&dyn AnalyzerSignal<HtmlLanguage>) -> ControlFlow<B> + 'a,
    B: 'a,
{
    let module_db = html_services.module_db.clone();
    analyze_with_inspect_matcher_and_snippets(
        root,
        filter,
        move |_| {
            if let Some(db) = module_db.as_ref() {
                db.unwind_if_revision_cancelled();
            }
        },
        options,
        source_type,
        html_services,
        suppression,
        snippet_inspector,
        snippets,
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
    root: &LanguageRoot<HtmlLanguage>,
    filter: AnalysisFilter,
    inspect_matcher: V,
    options: &'a AnalyzerOptions,
    source_type: HtmlFileSource,
    html_services: HtmlAnalyzerServices,
    suppression: Option<Box<dyn Suppression<Diagnostic = SuppressionDiagnostic> + 'a>>,
    emit_signal: F,
) -> (Option<B>, Vec<Error>)
where
    V: FnMut(&MatchQueryParams<HtmlLanguage>) + 'a,
    F: FnMut(&dyn AnalyzerSignal<HtmlLanguage>) -> ControlFlow<B> + 'a,
    B: 'a,
{
    analyze_with_inspect_matcher_and_snippets::<V, F, B, ()>(
        root,
        filter,
        inspect_matcher,
        options,
        source_type,
        html_services,
        suppression,
        None,
        None,
        emit_signal,
    )
}

fn analyze_with_inspect_matcher_and_snippets<'a, V, F, B, Output>(
    root: &LanguageRoot<HtmlLanguage>,
    filter: AnalysisFilter,
    inspect_matcher: V,
    options: &'a AnalyzerOptions,
    source_type: HtmlFileSource,
    html_services: HtmlAnalyzerServices,
    suppression: Option<Box<dyn Suppression<Diagnostic = SuppressionDiagnostic> + 'a>>,
    snippet_inspector: Option<EmbeddedSignalInspector<'_, '_>>,
    snippets: Option<&mut [Box<dyn SnippetAnalyzer<B, Output = Output> + '_>]>,
    mut emit_signal: F,
) -> (Option<B>, Vec<Error>)
where
    V: FnMut(&MatchQueryParams<HtmlLanguage>) + 'a,
    F: FnMut(&dyn AnalyzerSignal<HtmlLanguage>) -> ControlFlow<B> + 'a,
    B: 'a,
{
    let mut registry = RuleRegistry::builder(&filter, root);
    visit_registry(&mut registry);

    let (registry, mut services, diagnostics, visitors) = registry.build();

    // Bail if we can't parse a rule option
    if !diagnostics.is_empty() {
        return (None, diagnostics);
    }

    let HtmlAnalyzerServices {
        module_db,
        language_db: embedded_db,
        embedded_data,
        project_layout,
        document,
        tree_is_edited,
    } = html_services;

    services.insert_service(source_type);
    services.insert_service(TwSyntaxService::default());
    services.insert_service(Arc::new(AriaRoles));
    services.insert_service(module_db.as_deref().map_or_else(
        || Arc::new(TailwindDesignSystem::default()),
        |module_db| TailwindDesignSystem::from_module_graph(module_db, options.tailwind()),
    ));
    if let Some(module_db) = module_db {
        services.insert_service(module_db);
    }
    if let Some(project_layout) = project_layout {
        services.insert_service(project_layout);
    }
    if let Some(embedded_data) = embedded_data {
        services.insert_service(EmbeddedService::from_data(embedded_data, tree_is_edited));
    } else if let Some(embedded_db) = embedded_db {
        services.insert_service(EmbeddedService::new(embedded_db, document, tree_is_edited));
    }

    let mut analyzer = biome_analyze::Analyzer::new(
        METADATA.deref(),
        biome_analyze::InspectMatcher::new(registry, inspect_matcher),
        suppression.unwrap_or_else(|| Box::new(HtmlSuppression)),
        Box::new(HtmlSuppressionAction),
        &mut emit_signal,
    );

    for ((phase, _), visitor) in visitors {
        analyzer.add_visitor(phase, visitor);
    }

    let ctx = biome_analyze::AnalyzerContext {
        root: root.clone(),
        range: filter.range,
        services,
        options,
    };
    let result = match (snippet_inspector, snippets) {
        (Some(inspector), _) => analyzer.run_snippet(ctx, inspector),
        (None, Some(snippets)) => analyzer.run_with_snippets(ctx, snippets),
        (None, None) => analyzer.run(ctx),
    };

    (result, diagnostics)
}

#[cfg(test)]
mod tests {
    use crate::analyze;
    use biome_analyze::{
        ActionFilter, AnalysisFilter, AnalyzerOptions, ControlFlow, Never, RuleFilter,
    };
    use biome_console::fmt::{Formatter, Termcolor};
    use biome_console::{Markup, markup};
    use biome_diagnostics::termcolor::NoColor;
    use biome_diagnostics::{Diagnostic, DiagnosticExt, PrintDiagnostic, Severity};
    use biome_html_parser::parse_html;
    use biome_languages::HtmlFileSource;
    use biome_rowan::TextRange;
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

        const SOURCE: &str = r#" "#;

        let parsed = parse_html(SOURCE, Default::default());

        let mut error_ranges: Vec<TextRange> = Vec::new();
        let rule_filter = RuleFilter::Rule("nursery", "noUnknownPseudoClass");
        let options = AnalyzerOptions::default();
        analyze(
            &parsed.tree(),
            AnalysisFilter {
                enabled_rules: Some(slice::from_ref(&rule_filter)),
                ..AnalysisFilter::default()
            },
            &options,
            HtmlFileSource::html(),
            crate::HtmlAnalyzerServices::default(),
            None,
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
