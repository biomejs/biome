#![deny(clippy::use_self)]

mod analyzers;
mod macros;
mod registry;
mod services;
mod source;

pub use source::migrate_js_suppressions;

use crate::registry::visit_migration_registry;
use crate::services::IsRoot;
pub use biome_analyze::ControlFlow;
use biome_analyze::{
    AnalysisFilter, Analyzer, AnalyzerContext, AnalyzerOptions, AnalyzerSignal,
    AnalyzerSuppression, ApplySuppression, InspectMatcher, LanguageRoot, MatchQueryParams,
    MetadataRegistry, RuleAction, RuleRegistry, RuleRegistryBuilder, ServiceBag, Suppression,
    SuppressionAction,
};
use biome_diagnostics::Error;
use biome_json_syntax::JsonLanguage;
use biome_rowan::{BatchMutation, Language, SyntaxToken, TextRange};
use camino::Utf8Path;
use std::convert::Infallible;
use std::marker::PhantomData;
use std::sync::LazyLock;

/// Return the static [MetadataRegistry] for the JS analyzer rules
static METADATA: LazyLock<MetadataRegistry> = LazyLock::new(|| {
    let mut metadata = MetadataRegistry::default();
    visit_migration_registry(&mut metadata);
    metadata
});

/// Run the analyzer on the provided `root`: this process will use the given `filter`
/// to selectively restrict analysis to specific rules / a specific source range,
/// then call `emit_signal` when an analysis rule emits a diagnostic or action.
/// Additionally, this function takes a `inspect_matcher` function that can be
/// used to inspect the "query matches" emitted by the analyzer before they are
/// processed by the lint rules registry
pub fn analyze_with_inspect_matcher<'a, V, F, B>(
    root: &LanguageRoot<JsonLanguage>,
    filter: AnalysisFilter,
    configuration_file_path: &'a Utf8Path,
    is_root: bool,
    inspect_matcher: V,
    emit_signal: F,
) -> (Option<B>, Vec<Error>)
where
    V: FnMut(&MatchQueryParams<JsonLanguage>) + 'a,
    F: FnMut(&dyn AnalyzerSignal<JsonLanguage>) -> ControlFlow<B> + 'a,
    B: 'a,
{
    let options = AnalyzerOptions::default().with_file_path(configuration_file_path);
    let mut registry = RuleRegistry::builder(&filter, root);
    visit_migration_registry(&mut registry);

    run_migration(
        root,
        filter.range,
        &options,
        &METADATA,
        registry,
        |services| services.insert_service(IsRoot(is_root)),
        inspect_matcher,
        emit_signal,
    )
}

#[expect(clippy::too_many_arguments)]
fn run_migration<'a, L: Language + Default + 'static, V, F, B>(
    root: &LanguageRoot<L>,
    range: Option<TextRange>,
    options: &AnalyzerOptions,
    metadata: &MetadataRegistry,
    registry: RuleRegistryBuilder<L>,
    configure_services: impl FnOnce(&mut ServiceBag),
    inspect_matcher: V,
    mut emit_signal: F,
) -> (Option<B>, Vec<Error>)
where
    V: FnMut(&MatchQueryParams<L>) + 'a,
    F: FnMut(&dyn AnalyzerSignal<L>) -> ControlFlow<B> + 'a,
    B: 'a,
{
    let (registry, mut services, diagnostics, visitors) = registry.build();
    if !diagnostics.is_empty() {
        return (None, diagnostics);
    }
    configure_services(&mut services);

    struct NoSuppression<L>(PhantomData<L>);
    impl<L> Suppression for NoSuppression<L> {
        type Diagnostic = Infallible;

        fn parse_comment<'a>(
            &self,
            _: &'a str,
            _: TextRange,
        ) -> Vec<Result<AnalyzerSuppression<'a>, Infallible>> {
            Vec::new()
        }
    }

    impl<L: Language> SuppressionAction for NoSuppression<L> {
        type Language = L;

        fn find_token_for_inline_suppression(
            &self,
            _: SyntaxToken<Self::Language>,
        ) -> Option<ApplySuppression<Self::Language>> {
            None
        }

        fn apply_top_level_suppression(
            &self,
            _: &mut BatchMutation<Self::Language>,
            _: SyntaxToken<Self::Language>,
            _: &str,
        ) {
            unreachable!()
        }

        fn apply_inline_suppression(
            &self,
            _: &mut BatchMutation<Self::Language>,
            _: ApplySuppression<Self::Language>,
            _: &str,
            _: &str,
            _: &TextRange,
        ) {
            unreachable!()
        }

        fn suppression_top_level_comment(&self, _suppression_text: &str) -> String {
            String::new()
        }
    }
    let mut analyzer = Analyzer::new(
        metadata,
        InspectMatcher::new(registry, inspect_matcher),
        Box::new(NoSuppression::<L>(PhantomData)),
        Box::new(NoSuppression::<L>(PhantomData)),
        &mut emit_signal,
    );

    for ((phase, _), visitor) in visitors {
        analyzer.add_visitor(phase, visitor);
    }

    (
        analyzer.run(AnalyzerContext {
            root: root.clone(),
            range,
            services,
            options,
        }),
        diagnostics,
    )
}

pub fn migrate_configuration<'a, F, B>(
    root: &LanguageRoot<JsonLanguage>,
    filter: AnalysisFilter,
    configuration_file_path: &'a Utf8Path,
    is_root: bool,
    emit_signal: F,
) -> (Option<B>, Vec<Error>)
where
    F: FnMut(&dyn AnalyzerSignal<JsonLanguage>) -> ControlFlow<B> + 'a,
    B: 'a,
{
    analyze_with_inspect_matcher(
        root,
        filter,
        configuration_file_path,
        is_root,
        |_| {},
        emit_signal,
    )
}

pub(crate) type MigrationAction = RuleAction<JsonLanguage>;

#[cfg(test)]
mod test {
    use crate::migrate_configuration;
    use biome_analyze::{ActionFilter, AnalysisFilter, ControlFlow, Never};
    use biome_console::fmt::{Formatter, Termcolor};
    use biome_console::{Markup, markup};
    use biome_diagnostics::termcolor::NoColor;
    use biome_diagnostics::{DiagnosticExt, PrintDiagnostic, Severity};
    use biome_json_parser::{JsonParserOptions, parse_json};
    use camino::Utf8Path;

    fn markup_to_string(markup: Markup) -> String {
        let mut buffer = Vec::new();
        let mut write = Termcolor(NoColor::new(&mut buffer));
        let mut fmt = Formatter::new(&mut write);
        fmt.write_markup(markup).unwrap();

        String::from_utf8(buffer).unwrap()
    }

    #[test]
    #[ignore]
    fn quick_test() {
        let source = r#"{
	"$schema": "https://biomejs.dev/schemas/1.0.0/schema.json",
	"javascript": {
		"formatter": {
			"trailingCommas": "all",
			"indentSize": 2
		}
	},
	"overrides": [
		{
			"include": ["scripts/**"],
			"javascript": {
				"formatter": {
					"trailingCommas": "es5",
					"indentSize": 4
				}
			}
		}
	]
}
"#;

        let parsed = parse_json(source, JsonParserOptions::default());

        migrate_configuration(
            &parsed.tree(),
            AnalysisFilter::default(),
            Utf8Path::new(""),
            true,
            |signal| {
                if let Some(diag) = signal.diagnostic() {
                    let error = diag
                        .with_severity(Severity::Warning)
                        .with_file_path("dummyFile")
                        .with_file_source_code(source);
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
    }
}
