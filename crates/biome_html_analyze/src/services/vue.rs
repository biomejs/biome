//! Query types that give HTML lint rules the Vue semantic model of the
//! analyzed `.vue` file.
//!
//! The model covers the template, the script blocks, and how names in the
//! template resolve to declarations, so a rule that needs more than the HTML
//! syntax of the template asks the model instead of parsing attribute values.
//!
//! When a rule needs the syntax of an element or attribute the model
//! describes, [`biome_vue_semantic::AnalyzedVueModel::node`] returns its node
//! in constant time. When a rule matched the node of an element or attribute,
//! [`biome_vue_semantic::AnalyzedVueModel::element_of`] and
//! [`biome_vue_semantic::AnalyzedVueModel::attr_of`] return
//! what the model knows about it, also in constant time.
//!
//! [`EmbeddedService`] supplies the model before query visitors run. The
//! visitor only resolves its rows to nodes of the analyzed tree; if the
//! service has no current model, queries see an empty model.

use crate::services::embedded::EmbeddedService;
use biome_analyze::{
    AddVisitor, Phases, QueryKey, Queryable, ServiceBag, SyntaxVisitor, Visitor, VisitorContext,
    VisitorStartContext,
};
use biome_html_syntax::{HtmlLanguage, HtmlRoot, HtmlSyntaxNode};
use biome_rowan::{AstNode, SyntaxKindSet, WalkEvent};

/// Query type for HTML lint rules that match AST nodes and read the Vue
/// semantic model through `ctx.model()`.
#[derive(Clone)]
pub struct VueSemantic<N>(pub N);

impl<N> Queryable for VueSemantic<N>
where
    N: AstNode<Language = HtmlLanguage> + 'static,
{
    type Input = HtmlSyntaxNode;
    type Output = N;
    type Language = HtmlLanguage;
    type Services = EmbeddedService;

    fn build_visitor(analyzer: &mut impl AddVisitor<HtmlLanguage>, _: &HtmlRoot) {
        analyzer.add_visitor(Phases::Syntax, || VueSemanticModelBuilderVisitor);
        analyzer.add_visitor(Phases::Semantic, SyntaxVisitor::default);
    }

    fn key() -> QueryKey<Self::Language> {
        QueryKey::Syntax(N::KIND_SET)
    }

    fn unwrap_match(_: &ServiceBag, node: &Self::Input) -> Self::Output {
        N::unwrap_cast(node.clone())
    }
}

/// Resolves the nodes of the Vue model supplied before analysis.
struct VueSemanticModelBuilderVisitor;

impl Visitor for VueSemanticModelBuilderVisitor {
    type Language = HtmlLanguage;

    fn start(&mut self, ctx: VisitorStartContext<HtmlLanguage>) {
        let mut service = ctx
            .services
            .get_service::<EmbeddedService>()
            .cloned()
            .unwrap_or_else(EmbeddedService::empty);
        if service.has_analyzed_vue_model() {
            return;
        }
        service.prepare_analyzed_vue_model(ctx.tree());
        ctx.services.insert_service(service);
    }

    fn visit(&mut self, _: &WalkEvent<HtmlSyntaxNode>, _: VisitorContext<HtmlLanguage>) {}

    fn visited_kinds(
        &self,
        _: Option<SyntaxKindSet<HtmlLanguage>>,
    ) -> Option<SyntaxKindSet<HtmlLanguage>> {
        Some(SyntaxKindSet::EMPTY)
    }
}

#[cfg(test)]
mod tests {
    use super::{EmbeddedService, VueSemanticModelBuilderVisitor};
    use biome_analyze::{
        AnalyzerContext, AnalyzerOptions, AnalyzerSignal, MatchQueryParams, Phases, QueryMatcher,
        ServiceBag, Visitor, VisitorContext, VisitorStartContext,
    };
    use biome_embeds::collect_embedded_data;
    use biome_html_parser::{HtmlParserOptions, parse_html};
    use biome_html_syntax::{HtmlLanguage, HtmlRoot, HtmlSyntaxNode};
    use biome_languages::{DocumentFileSource, HtmlFileSource};
    use biome_parser::AnyParse;
    use biome_rowan::{AstNode, WalkEvent};
    use biome_vue_semantic::AnyVueElementNode;
    use std::cell::RefCell;
    use std::ops::{ControlFlow, Deref};
    use std::sync::Arc;

    const SOURCE: &str = "<template><div v-if=\"ok\"><span /></div></template>\n";

    fn services(with_model: bool) -> (ServiceBag, HtmlRoot) {
        let parse: AnyParse = parse_html(SOURCE, HtmlParserOptions::default().with_vue()).into();
        let root: HtmlRoot = parse.tree();
        let mut services = ServiceBag::default();
        if with_model {
            let data = collect_embedded_data(
                DocumentFileSource::Html(HtmlFileSource::vue()),
                &parse,
                Vec::new(),
            );
            services.insert_service(EmbeddedService::from_data(Arc::new(data), false));
        }
        (services, root)
    }

    /// Reads the node of each element and attribute of the model through
    /// [`AnalyzedVueModel`], and the row of each node, as a rule does.
    struct NodeProbe<'a> {
        nodes: &'a RefCell<Vec<String>>,
    }

    impl Visitor for NodeProbe<'_> {
        type Language = HtmlLanguage;

        fn start(&mut self, ctx: VisitorStartContext<HtmlLanguage>) {
            let service: &EmbeddedService = ctx.services.get_service().expect("a service");
            let model = service.model();
            for element in model.elements() {
                let node = model.node(&element).expect("an element node");
                assert_eq!(node.range(), element.range());
                assert_eq!(model.element_of(&node), Some(element.clone()));
                assert_eq!(model.attr_of(&node), None);
                // The opening tag of an element is not the element.
                if let AnyVueElementNode::HtmlElement(node) = &node {
                    let opening = node.opening_element().expect("an opening tag");
                    assert_eq!(model.element_of(&opening), None);
                }
                self.nodes
                    .borrow_mut()
                    .push(node.syntax().text_trimmed().to_string());
                for attr in element.attrs() {
                    let node = model.node(&attr).expect("an attribute node");
                    assert_eq!(model.attr_of(&node), Some(attr.clone()));
                    assert_eq!(model.element_of(&node), None);
                    self.nodes
                        .borrow_mut()
                        .push(node.syntax().text_trimmed().to_string());
                }
            }
        }

        fn visit(&mut self, _: &WalkEvent<HtmlSyntaxNode>, _: VisitorContext<HtmlLanguage>) {}
    }

    struct NoMatcher;

    impl QueryMatcher<HtmlLanguage> for NoMatcher {
        fn match_query(&mut self, _: MatchQueryParams<HtmlLanguage>) {}
    }

    fn resolved_nodes(with_model: bool) -> Vec<String> {
        let (services, root) = services(with_model);
        let found = RefCell::new(Vec::new());
        let mut emit = |_: &dyn AnalyzerSignal<HtmlLanguage>| ControlFlow::<()>::Continue(());
        let mut analyzer = biome_analyze::Analyzer::new(
            crate::METADATA.deref(),
            NoMatcher,
            Box::new(crate::HtmlSuppression),
            Box::new(crate::suppression_action::HtmlSuppressionAction),
            &mut emit,
        );
        analyzer.add_visitor(Phases::Syntax, Box::new(VueSemanticModelBuilderVisitor));
        analyzer.add_visitor(Phases::Semantic, Box::new(NodeProbe { nodes: &found }));
        analyzer.run(AnalyzerContext {
            root,
            services,
            range: None,
            options: &AnalyzerOptions::default(),
        });
        found.into_inner()
    }

    #[test]
    fn rows_and_nodes_of_the_analyzed_document_resolve_to_each_other() {
        assert_eq!(
            resolved_nodes(true),
            [
                SOURCE.trim_end(),
                r#"<div v-if="ok"><span /></div>"#,
                r#"v-if="ok""#,
                "<span />",
            ]
            .map(String::from)
        );
    }

    #[test]
    fn missing_framework_model_resolves_to_an_empty_model() {
        assert!(resolved_nodes(false).is_empty());
    }
}
