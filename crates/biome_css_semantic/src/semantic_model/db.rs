use crate::model::SemanticModel;
use crate::semantic_model;
use biome_css_syntax::selector_ext::AnyCssPseudoClassFunctionSelector;
use biome_css_syntax::{
    AnyCssRoot, CssComplexSelector, CssCompoundSelector, CssNestedQualifiedRule,
    CssPseudoClassIdentifier, CssQualifiedRule, CssSyntaxNode, decode_css_identifier,
};
use biome_db::Source;
use biome_parser::db::{AnalyzedSource, ParseDb, SourceExt, TrackedSnippet};
use biome_rowan::{AstNode, AstNodeList, Text, TextRange, TextSize, TokenText};
use std::borrow::Cow;

/// The name and source range of a custom property definition.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CssPropertyDefinition {
    name: CssPropertyDefinitionName,
    range: TextRange,
    range_is_host: bool,
    globally_scoped: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum CssPropertyDefinitionName {
    /// A name written in the stylesheet, including the leading `--`.
    Authored(TokenText),
    /// A name supplied by the embedding host, without the leading `--`.
    Synthetic(Text),
}

impl CssPropertyDefinition {
    pub fn matches(&self, name: &str) -> bool {
        let name = decode_css_identifier(name);
        match &self.name {
            CssPropertyDefinitionName::Authored(authored) => {
                decode_css_identifier(authored.text()) == name
            }
            CssPropertyDefinitionName::Synthetic(synthetic) => name
                .strip_prefix("--")
                .is_some_and(|name| decode_css_identifier(synthetic.text()) == name),
        }
    }

    /// Returns the name that [Self::matches] compares, with escapes decoded and
    /// the leading `--`.
    pub fn decoded_name(&self) -> Cow<'_, str> {
        match &self.name {
            CssPropertyDefinitionName::Authored(authored) => decode_css_identifier(authored.text()),
            CssPropertyDefinitionName::Synthetic(synthetic) => {
                Cow::Owned(format!("--{}", decode_css_identifier(synthetic.text())))
            }
        }
    }

    pub fn range(&self) -> TextRange {
        self.range
    }

    /// Returns this definition's range in host-document coordinates.
    pub fn range_in_host(&self, content_offset: TextSize) -> TextRange {
        if self.range_is_host {
            self.range
        } else {
            self.range + content_offset
        }
    }

    pub fn is_globally_scoped(&self) -> bool {
        self.globally_scoped
    }
}

// The model holds the syntax tree of the file, so it has the same cache limit
// as the parse.
#[salsa::tracked(lru = 200)]
pub(crate) fn css_model_from_parsed_source(db: &dyn ParseDb, file: Source) -> SemanticModel {
    let parsed: AnyCssRoot = file.parsed(db).tree();
    semantic_model(&parsed)
}

// The model holds the syntax tree of the snippet, so it has the same cache
// limit as the parse.
#[salsa::tracked(lru = 200)]
pub(crate) fn css_model_from_parsed_snippet<'db>(
    db: &'db dyn ParseDb,
    file: TrackedSnippet<'db>,
) -> SemanticModel {
    let parsed: AnyCssRoot = file.parsed(db).tree();
    semantic_model(&parsed)
}

/// Returns custom property definitions from a parsed CSS document.
#[salsa::tracked]
pub fn css_property_definitions_from_source(
    db: &dyn ParseDb,
    file: Source,
) -> Vec<CssPropertyDefinition> {
    let parsed: AnyCssRoot = file.parsed(db).tree();
    css_property_definitions_from_model(&semantic_model(&parsed))
}

/// Returns custom property definitions from an embedded CSS document.
#[salsa::tracked]
pub fn css_property_definitions_from_snippet<'db>(
    db: &'db dyn ParseDb,
    file: TrackedSnippet<'db>,
) -> Vec<CssPropertyDefinition> {
    let parsed: AnyCssRoot = file.parsed(db).tree();
    css_property_definitions_from_model(&semantic_model(&parsed))
}

pub fn css_property_definitions_from_model(model: &SemanticModel) -> Vec<CssPropertyDefinition> {
    let mut definitions = model
        .custom_property_declarations()
        .map(|declaration| {
            let property = declaration.property();
            CssPropertyDefinition {
                name: CssPropertyDefinitionName::Authored(declaration.name().clone()),
                range: declaration.range(),
                range_is_host: false,
                globally_scoped: is_globally_scoped(property.syntax()),
            }
        })
        .chain(
            model
                .global_custom_variables()
                .at_property_registration_candidates()
                .map(|property| CssPropertyDefinition {
                    name: CssPropertyDefinitionName::Authored(property.name().clone()),
                    range: property.range(),
                    range_is_host: false,
                    globally_scoped: true,
                }),
        )
        .chain(model.synthetic_custom_properties().iter().map(|property| {
            CssPropertyDefinition {
                name: CssPropertyDefinitionName::Synthetic(property.name().clone()),
                range: property
                    .host_range()
                    .unwrap_or_else(|| TextRange::empty(TextSize::from(0))),
                range_is_host: property.host_range().is_some(),
                globally_scoped: false,
            }
        }))
        .collect::<Vec<_>>();
    definitions.sort_unstable_by_key(|definition| definition.range.start());
    definitions
}

fn is_globally_scoped(property: &CssSyntaxNode) -> bool {
    let mut containing_rules = property.ancestors().filter_map(|ancestor| {
        if let Some(rule) = CssQualifiedRule::cast(ancestor.clone()) {
            Some(has_standalone_global_selector(rule.prelude().syntax()))
        } else {
            CssNestedQualifiedRule::cast(ancestor)
                .map(|rule| has_standalone_global_selector(rule.prelude().syntax()))
        }
    });
    containing_rules
        .next()
        .is_some_and(|first| first && containing_rules.all(|is_global| is_global))
}

fn has_standalone_global_selector(prelude: &CssSyntaxNode) -> bool {
    prelude
        .descendants()
        .filter_map(AnyCssPseudoClassFunctionSelector::cast)
        .any(|selector| selector.is_global_pseudo() && is_standalone_selector(selector.syntax()))
        || prelude
            .descendants()
            .filter_map(CssPseudoClassIdentifier::cast)
            .any(|selector| {
                is_global_pseudo_identifier(&selector) && is_standalone_selector(selector.syntax())
            })
}

fn is_standalone_selector(selector: &CssSyntaxNode) -> bool {
    if selector.ancestors().any(|ancestor| {
        ancestor != *selector && AnyCssPseudoClassFunctionSelector::can_cast(ancestor.kind())
    }) {
        return false;
    }
    let Some(compound) = selector.ancestors().find_map(CssCompoundSelector::cast) else {
        return false;
    };
    compound.nesting_selectors().is_empty()
        && compound.simple_selector().is_none()
        && compound.sub_selectors().len() == 1
        && !compound
            .syntax()
            .ancestors()
            .any(|ancestor| CssComplexSelector::can_cast(ancestor.kind()))
}

fn is_global_pseudo_identifier(selector: &CssPseudoClassIdentifier) -> bool {
    selector
        .name()
        .ok()
        .and_then(|name| name.as_css_identifier().cloned())
        .and_then(|name| name.value_token().ok())
        .is_some_and(|token| {
            decode_css_identifier(token.text_trimmed()).eq_ignore_ascii_case("global")
        })
}

/// Returns the cached semantic model of a parsed CSS source or snippet.
///
/// Returns `None` for a snippet that the current parse of its document doesn't
/// contain anymore.
pub fn css_semantic_model<'db>(
    db: &'db dyn ParseDb,
    file: &AnalyzedSource,
) -> Option<&'db SemanticModel> {
    match file {
        AnalyzedSource::Source(s) => Some(css_model_from_parsed_source(db, *s)),
        AnalyzedSource::Snippet(s) => s
            .resolve(db)
            .map(|snippet| css_model_from_parsed_snippet(db, snippet)),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        css_model_from_parsed_source, css_property_definitions_from_model,
        css_property_definitions_from_snippet, css_property_definitions_from_source,
    };
    use crate::{SemanticModelOptions, SyntheticCustomProperty, semantic_model_with_options};
    use biome_css_parser::{CssParserOptions, parse_css};
    use biome_css_syntax::property_syntax::{
        PropertySyntax, PropertySyntaxComponentName, PropertySyntaxResult, PropertySyntaxType,
    };
    use biome_db::Source;
    use biome_db::testing::{
        Events, assert_function_query_was_not_run, assert_function_query_was_run,
    };
    use biome_languages::css::CssFileSource;
    use biome_languages::{DocumentFileSource, LanguageDb};
    use biome_parser::db::{ParseDb, SnippetOutput, SourceExt, SourceOutput};
    use biome_rowan::{TextRange, TextSize};
    use camino::{Utf8Path, Utf8PathBuf};
    use salsa::{Setter, Storage};

    #[salsa::db]
    #[derive(Default)]
    struct TestDb {
        /// Whether a document embeds a copy of itself as a snippet.
        embeds_itself: bool,
        events: Events,
        storage: Storage<Self>,
    }

    impl TestDb {
        fn new() -> Self {
            let events = Events::default();
            Self {
                embeds_itself: false,
                storage: salsa::Storage::new(Some(Box::new({
                    let events = events.clone();
                    move |event| {
                        events.0.lock().unwrap().push(event);
                    }
                }))),
                events,
            }
        }

        fn take_salsa_events(&mut self) -> Vec<salsa::Event> {
            std::mem::take(&mut *self.events.0.lock().unwrap())
        }

        fn clear_salsa_events(&mut self) {
            self.take_salsa_events();
        }
    }

    #[salsa::db]
    impl salsa::Database for TestDb {}

    #[salsa::db]
    impl biome_db::Db for TestDb {
        fn parsed_source_for_path(&self, _path: &Utf8Path) -> Option<Source> {
            unreachable!("Not used in this test")
        }
    }

    #[salsa::db]
    impl ParseDb for TestDb {
        fn parse_source(&self, source: Source) -> SourceOutput {
            let parse = || {
                parse_css(
                    source.text(self),
                    CssFileSource::css(),
                    CssParserOptions::default(),
                )
            };
            let snippets = if self.embeds_itself {
                vec![SnippetOutput::new(
                    parse().into(),
                    Default::default(),
                    Default::default(),
                    0.into(),
                    0,
                )]
            } else {
                Vec::new()
            };
            SourceOutput::new(parse().into(), 0).with_snippets(snippets)
        }
    }

    #[salsa::db]
    impl LanguageDb for TestDb {
        fn source_from_index(&self, _index: usize) -> Option<DocumentFileSource> {
            unreachable!("Not used in this test")
        }
    }

    fn make_file(db: &TestDb, source: &str) -> Source {
        Source::new(db, Utf8PathBuf::from("test.css"), source.into(), 0)
    }

    #[test]
    fn semantic_model_is_memoized() {
        let mut db = TestDb::new();
        let file = make_file(&db, "p { color: red; }");

        let _model = css_model_from_parsed_source(&db, file);

        db.clear_salsa_events();
        let _model = css_model_from_parsed_source(&db, file);
        let events = db.take_salsa_events();

        assert_function_query_was_not_run(&db, css_model_from_parsed_source, file, &events);
    }

    #[test]
    fn host_custom_property_definitions_are_collected() {
        let parsed = parse_css(
            "a { color: var(--host); }",
            CssFileSource::css(),
            CssParserOptions::default(),
        );
        let root = parsed.tree();
        let model = semantic_model_with_options(
            &root,
            SemanticModelOptions {
                synthetic_custom_properties: vec![
                    SyntheticCustomProperty::new("host".into())
                        .with_host_range(TextRange::new(TextSize::from(20), TextSize::from(26))),
                ],
                ..SemanticModelOptions::default()
            },
        );
        let definitions = css_property_definitions_from_model(&model);
        let definition = definitions
            .iter()
            .find(|definition| definition.matches("--host"))
            .expect("host definition");
        assert_eq!(
            definition.range_in_host(TextSize::from(100)),
            TextRange::new(TextSize::from(20), TextSize::from(26))
        );
        assert!(
            !definitions
                .iter()
                .any(|definition| definition.matches("--missing"))
        );
    }

    #[test]
    fn decoded_name_is_the_name_that_matches_compares() {
        let parsed = parse_css(
            r#":root { --\61 ccent: red; } @property --size { syntax: '*'; inherits: true; }"#,
            CssFileSource::css(),
            CssParserOptions::default(),
        );
        let model = semantic_model_with_options(
            &parsed.tree(),
            SemanticModelOptions {
                synthetic_custom_properties: vec![SyntheticCustomProperty::new(r"\68 ost".into())],
                ..SemanticModelOptions::default()
            },
        );
        let definitions = css_property_definitions_from_model(&model);
        let names: Vec<_> = definitions
            .iter()
            .map(|definition| definition.decoded_name().into_owned())
            .collect();
        assert_eq!(names, ["--host", "--accent", "--size"]);
        for definition in &definitions {
            for name in [
                "--accent",
                r"--\61 ccent",
                "--size",
                "--host",
                r"--\68 ost",
                "host",
            ] {
                assert_eq!(
                    definition.matches(name),
                    definition.decoded_name() == biome_css_syntax::decode_css_identifier(name),
                    "{name}"
                );
            }
        }
    }

    #[test]
    fn property_definition_ranges_track_parse_changes() {
        let mut db = TestDb {
            embeds_itself: true,
            ..TestDb::new()
        };
        let source = "@property --value { syntax: '<color>'; inherits: true; initial-value: red; }";
        let file = make_file(&db, source);
        let source_start = css_property_definitions_from_source(&db, file)[0]
            .range()
            .start();
        let snippet_start = css_property_definitions_from_snippet(&db, file.snippets(&db)[0])[0]
            .range()
            .start();
        let updated = format!("\n{source}");

        file.set_text(&mut db).to(updated.into());

        assert_eq!(
            css_property_definitions_from_source(&db, file)[0]
                .range()
                .start(),
            source_start + TextSize::from(1)
        );
        assert_eq!(
            css_property_definitions_from_snippet(&db, file.snippets(&db)[0])[0]
                .range()
                .start(),
            snippet_start + TextSize::from(1)
        );
    }

    #[test]
    fn escaped_global_selectors_are_globally_scoped() {
        let parse = parse_css(
            r#":g\6c obal(:root) { --function: red; }
:g\6c obal { --identifier: blue; }"#,
            CssFileSource::css(),
            CssParserOptions::default().allow_css_modules(),
        );
        let model = crate::semantic_model(&parse.tree());
        let definitions = css_property_definitions_from_model(&model);

        assert_eq!(definitions.len(), 2);
        assert!(
            definitions
                .iter()
                .all(|definition| definition.globally_scoped)
        );
    }

    #[salsa::tracked(returns(copy))]
    fn rule_count(db: &dyn LanguageDb, file: Source) -> usize {
        let model = css_model_from_parsed_source(db, file);
        model.rules().len()
    }

    #[salsa::tracked(returns(copy))]
    fn property_syntax_type(db: &dyn LanguageDb, file: Source) -> Option<PropertySyntaxType> {
        let model = css_model_from_parsed_source(db, file);
        let at_property = model
            .global_custom_variables()
            .get("--value")?
            .at_property()?;
        let PropertySyntaxResult::Value(PropertySyntax::Components(components)) =
            at_property.syntax()
        else {
            return None;
        };
        let PropertySyntaxComponentName::Type(syntax_type) = components.first()?.name else {
            return None;
        };
        Some(syntax_type)
    }

    #[test]
    fn selector_change_does_recompute() {
        let mut db = TestDb::new();
        let file = make_file(&db, "p { color: red; }");
        let _ = css_model_from_parsed_source(&db, file);

        file.set_text(&mut db).to("span { color: red; }".into());

        db.clear_salsa_events();
        let _ = css_model_from_parsed_source(&db, file);
        let events = db.take_salsa_events();

        assert_function_query_was_run(&db, css_model_from_parsed_source, file, &events);
    }

    #[test]
    fn value_change_does_recompute_downstream() {
        let mut db = TestDb::new();
        let file = make_file(&db, "p { color: red; }");
        let count = rule_count(&db, file);
        assert_eq!(count, 1);

        file.set_text(&mut db).to("p { color: blue; }".into());

        db.clear_salsa_events();
        let count = rule_count(&db, file);
        assert_eq!(count, 1);
        let events = db.take_salsa_events();

        assert_function_query_was_run(&db, css_model_from_parsed_source, file, &events);
        assert_function_query_was_run(&db, rule_count, file, &events);
    }

    #[test]
    fn incomplete_property_value_does_not_panic() {
        let mut db = TestDb::new();
        let file = make_file(&db, ".incomplete {\n  height: 1px\n}\n");

        assert_eq!(rule_count(&db, file), 1);

        file.set_text(&mut db)
            .to(".incomplete {\n  height:\n}\n".into());

        assert_eq!(rule_count(&db, file), 1);
    }

    #[test]
    fn declaration_count_change_does_recompute_downstream() {
        let mut db = TestDb::new();
        let file = make_file(&db, "p { color: red; }");
        let count = rule_count(&db, file);
        assert_eq!(count, 1);

        file.set_text(&mut db)
            .to("p { color: red; font-size: 12px; }".into());

        db.clear_salsa_events();
        let _ = rule_count(&db, file);
        let events = db.take_salsa_events();

        assert_function_query_was_run(&db, css_model_from_parsed_source, file, &events);
        assert_function_query_was_run(&db, rule_count, file, &events);
    }

    #[test]
    fn whitespace_change_does_not_recompute_downstream() {
        let mut db = TestDb::new();
        let file = make_file(&db, "p { color: red; }");
        let _ = rule_count(&db, file);

        file.set_text(&mut db).to("p  {  color:  red;  }".into());

        db.clear_salsa_events();
        let _ = rule_count(&db, file);
        let events = db.take_salsa_events();

        assert_function_query_was_run(&db, css_model_from_parsed_source, file, &events);
        assert_function_query_was_not_run(&db, rule_count, file, &events);
    }

    #[test]
    fn at_property_whitespace_change_does_not_recompute_downstream() {
        let mut db = TestDb::new();
        let file = make_file(
            &db,
            r#"@property --value { syntax: "<color>"; inherits: true; initial-value: red; }"#,
        );
        assert_eq!(
            property_syntax_type(&db, file),
            Some(PropertySyntaxType::Color)
        );

        file.set_text(&mut db).to(
            r#"@property  --value  { syntax:  "<color>"; inherits:  true; initial-value:  red; }"#
                .into(),
        );

        db.clear_salsa_events();
        assert_eq!(
            property_syntax_type(&db, file),
            Some(PropertySyntaxType::Color)
        );
        let events = db.take_salsa_events();

        assert_function_query_was_run(&db, css_model_from_parsed_source, file, &events);
        assert_function_query_was_not_run(&db, property_syntax_type, file, &events);
    }

    #[test]
    fn at_property_syntax_change_recomputes_downstream() {
        let mut db = TestDb::new();
        let file = make_file(
            &db,
            r#"@property --value { syntax: "<color>"; inherits: true; initial-value: red; }"#,
        );
        assert_eq!(
            property_syntax_type(&db, file),
            Some(PropertySyntaxType::Color)
        );

        file.set_text(&mut db).to(
            r#"@property --value { syntax: "<length>"; inherits: true; initial-value: 10px; }"#
                .into(),
        );

        db.clear_salsa_events();
        assert_eq!(
            property_syntax_type(&db, file),
            Some(PropertySyntaxType::Length)
        );
        let events = db.take_salsa_events();

        assert_function_query_was_run(&db, css_model_from_parsed_source, file, &events);
        assert_function_query_was_run(&db, property_syntax_type, file, &events);
    }

    #[test]
    fn shadowed_at_property_change_recomputes_downstream() {
        let mut db = TestDb::new();
        let file = make_file(
            &db,
            r#"@property --value { syntax: "<color>"; inherits: true; initial-value: red; }
@property --value { syntax: "<length>"; inherits: true; initial-value: 1px; }"#,
        );
        assert_eq!(
            property_syntax_type(&db, file),
            Some(PropertySyntaxType::Length)
        );

        file.set_text(&mut db).to(
            r#"@property --value { syntax: "<number>"; inherits: true; initial-value: 1; }
@property --value { syntax: "<length>"; inherits: true; initial-value: 1px; }"#
                .into(),
        );

        db.clear_salsa_events();
        assert_eq!(
            property_syntax_type(&db, file),
            Some(PropertySyntaxType::Length)
        );
        let events = db.take_salsa_events();

        assert_function_query_was_run(&db, css_model_from_parsed_source, file, &events);
        assert_function_query_was_run(&db, property_syntax_type, file, &events);
    }

    #[test]
    fn new_rule_does_recompute_downstream() {
        let mut db = TestDb::new();
        let file = make_file(&db, "p { color: red; }");
        let count = rule_count(&db, file);
        assert_eq!(count, 1);

        file.set_text(&mut db)
            .to("p { color: red; } span { color: blue; }".into());

        db.clear_salsa_events();
        let count = rule_count(&db, file);
        assert_eq!(count, 2);
        let events = db.take_salsa_events();

        assert_function_query_was_run(&db, css_model_from_parsed_source, file, &events);
        assert_function_query_was_run(&db, rule_count, file, &events);
    }
}
