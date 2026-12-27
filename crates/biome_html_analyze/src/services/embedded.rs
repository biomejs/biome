use biome_analyze::{
    AnalyzedTree, FromServices, Phase, Phases, RuleKey, RuleMetadata, ServiceBag,
    ServicesDiagnostic,
};
use biome_db::Source;
use biome_embeds::{EmbeddedData, FrameworkKind, FrameworkModel, FrameworkSemanticModel};
use biome_html_syntax::HtmlLanguage;
use biome_languages::{DocumentFileSource, LanguageDb};
use biome_parser::db::SourceExt;
#[cfg(test)]
use biome_vue_semantic::VueSemanticModel;
use biome_vue_semantic::{AnalyzedVueModel, vue_model_from_source};
use std::rc::Rc;
use std::sync::Arc;

/// Framework semantics available to HTML analyzer queries.
#[derive(Clone)]
pub struct EmbeddedService {
    framework_model: FrameworkModel<AnalyzedVueModel<HtmlLanguage>>,
}

impl EmbeddedService {
    pub(crate) fn empty() -> Self {
        Self {
            framework_model: FrameworkModel::default(),
        }
    }

    pub(crate) fn new(
        db: Rc<dyn LanguageDb>,
        document: Option<Source>,
        tree_is_edited: bool,
    ) -> Self {
        let document = document.filter(|document| {
            matches!(
                db.source_from_index(document.document_source_index(db.as_ref())),
                Some(DocumentFileSource::Html(html)) if html.is_vue()
            )
        });
        let framework_model = match document {
            Some(_) if tree_is_edited => FrameworkModel::outdated(FrameworkKind::Vue),
            Some(document) => FrameworkModel::current_document(FrameworkSemanticModel::Vue(
                vue_model_from_source(db.as_ref(), document).clone(),
            )),
            None => FrameworkModel::default(),
        };
        Self { framework_model }
    }

    pub(crate) fn from_data(data: Arc<EmbeddedData>, tree_is_edited: bool) -> Self {
        let framework_model = match data.framework_model() {
            Some(FrameworkSemanticModel::Vue(_)) if tree_is_edited => {
                FrameworkModel::outdated(FrameworkKind::Vue)
            }
            Some(model @ FrameworkSemanticModel::Vue(_)) => {
                FrameworkModel::current_document(model.clone())
            }
            Some(FrameworkSemanticModel::Astro(_) | FrameworkSemanticModel::Svelte(_)) | None => {
                FrameworkModel::default()
            }
        };
        Self { framework_model }
    }

    #[cfg(test)]
    pub(crate) fn vue_model(&self) -> Option<&VueSemanticModel> {
        self.framework_model.current_vue_model()
    }

    pub(crate) fn has_analyzed_vue_model(&self) -> bool {
        self.framework_model.has_analyzed_view()
    }

    pub(crate) fn prepare_analyzed_vue_model(&mut self, tree: AnalyzedTree<'_, HtmlLanguage>) {
        if self.framework_model.has_analyzed_view() {
            return;
        }
        let model = self
            .framework_model
            .current_vue_model()
            .cloned()
            .unwrap_or_default();
        let prepared = self.framework_model.prepare_analyzed_view(&model, tree);
        debug_assert!(
            prepared,
            "the selected Vue model describes the analyzed tree"
        );
    }

    /// Returns the Vue model resolved to nodes of the analyzed document.
    pub(crate) fn model(&self) -> &AnalyzedVueModel<HtmlLanguage> {
        self.framework_model
            .analyzed_view()
            .expect("the Vue model is resolved before semantic rules run")
    }
}

impl FromServices for EmbeddedService {
    fn from_services(
        rule_key: &RuleKey,
        _rule_metadata: &RuleMetadata,
        services: &ServiceBag,
    ) -> Result<Self, ServicesDiagnostic> {
        services
            .get_service::<Self>()
            .filter(|service| service.has_analyzed_vue_model())
            .cloned()
            .ok_or_else(|| ServicesDiagnostic::new(rule_key.rule_name(), &["EmbeddedService"]))
    }
}

impl Phase for EmbeddedService {
    fn phase() -> Phases {
        Phases::Semantic
    }
}

#[cfg(test)]
mod tests {
    use super::EmbeddedService;
    use biome_db::Source;
    use biome_embeds::collect_embedded_data;
    use biome_html_parser::{HtmlParserOptions, parse_html};
    use biome_languages::{DocumentFileSource, HtmlFileSource, LanguageDb};
    use biome_parser::AnyParse;
    use biome_parser::db::{ParseDb, SourceOutput};
    use camino::{Utf8Path, Utf8PathBuf};
    use std::rc::Rc;
    use std::sync::{Arc, OnceLock};

    const SOURCE: &str = "<template><div><span /></div></template>\n";

    #[salsa::db]
    #[derive(Default)]
    struct TestDb {
        file: OnceLock<Source>,
        storage: salsa::Storage<Self>,
    }

    #[salsa::db]
    impl salsa::Database for TestDb {}

    #[salsa::db]
    impl biome_db::Db for TestDb {
        fn parsed_source_for_path(&self, path: &Utf8Path) -> Option<Source> {
            self.file
                .get()
                .copied()
                .filter(|file| file.path(self) == path)
        }
    }

    #[salsa::db]
    impl ParseDb for TestDb {
        fn parse_source(&self, source: Source) -> SourceOutput {
            let parsed = parse_html(source.text(self), HtmlParserOptions::default().with_vue());
            SourceOutput::new(parsed.into(), 0)
        }
    }

    #[salsa::db]
    impl LanguageDb for TestDb {
        fn source_from_index(&self, _: usize) -> Option<DocumentFileSource> {
            Some(DocumentFileSource::Html(HtmlFileSource::vue()))
        }
    }

    #[test]
    fn builds_the_model_from_the_workspace_document() {
        let db = Rc::new(TestDb::default());
        let file = Source::new(db.as_ref(), Utf8PathBuf::from("App.vue"), SOURCE.into(), 0);
        db.file.set(file).unwrap();
        let service = EmbeddedService::new(db, Some(file), false);
        let tags: Vec<_> = service
            .vue_model()
            .expect("a model")
            .elements()
            .map(|element| element.tag().to_string())
            .collect();
        assert_eq!(tags, ["template", "div", "span"]);
    }

    #[test]
    fn builds_the_model_from_interned_embedded_data() {
        let parse: AnyParse = parse_html(SOURCE, HtmlParserOptions::default().with_vue()).into();
        let data = collect_embedded_data(
            DocumentFileSource::Html(HtmlFileSource::vue()),
            &parse,
            Vec::new(),
        );
        let service = EmbeddedService::from_data(Arc::new(data), false);
        assert_eq!(service.vue_model().expect("a model").elements().count(), 3);
    }

    #[test]
    fn rejects_the_model_for_an_edited_tree() {
        let parse: AnyParse = parse_html(SOURCE, HtmlParserOptions::default().with_vue()).into();
        let data = collect_embedded_data(
            DocumentFileSource::Html(HtmlFileSource::vue()),
            &parse,
            Vec::new(),
        );
        let service = EmbeddedService::from_data(Arc::new(data), true);
        assert!(service.vue_model().is_none());
    }
}
