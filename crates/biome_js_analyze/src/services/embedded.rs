use biome_analyze::{
    AnalyzedTree, FromServices, Phase, Phases, RuleKey, RuleMetadata, ServiceBag,
    ServicesDiagnostic,
};
use biome_astro_semantic::{AstroSemanticModelOptions, astro_model_from_source_with_options};
use biome_db::Source;
use biome_embeds::bindings::{
    InternedBindingText, InternedBindingTokenText, get_binding_by_name, get_binding_by_text,
};
use biome_embeds::components::{ComponentNameSegments, component_at};
#[cfg(test)]
use biome_embeds::references::is_reference_used;
use biome_embeds::references::{
    InternedReference, is_type_reference_used, is_value_reference_used,
    is_vue_directive_reference_used,
};
use biome_embeds::{EmbeddedData, FrameworkKind, FrameworkModel, FrameworkSemanticModel};
use biome_js_semantic::SemanticModel;
use biome_js_syntax::{JsLanguage, JsSyntaxToken};
use biome_languages::{
    DocumentFileSource, JsFileSource, LanguageDb, has_embedded_content,
    javascript::{JsEmbeddingKind, SvelteEmbeddingKind, SvelteFileKind},
};
use biome_parser::db::SourceExt;
use biome_rowan::{TextRange, TextSize, TokenText};
use biome_semantic::{Binding, BindingUsage, BindingUsageKind};
use biome_svelte_semantic::{SvelteSemanticModelOptions, svelte_model_from_source_with_options};
use biome_vue_semantic::{
    AnalyzedVueModel, Snippet as VueSnippet, VueModelForTree, VueSemanticModel, component_model,
    vue_model_from_source,
};
use std::rc::Rc;
use std::sync::Arc;

#[derive(Clone)]
pub struct EmbeddedService {
    source: EmbeddedSource,
    framework_model: FrameworkModel<AnalyzedVueModel<JsLanguage>>,
    /// The offset of the analyzed snippet in its host document.
    snippet_offset: TextSize,
    semantic_model: Option<SemanticModel>,
}

#[derive(Clone)]
enum EmbeddedSource {
    Empty,
    Workspace {
        db: Rc<dyn LanguageDb>,
        /// The host document of the analyzed source.
        document: Source,
    },
    Interned(Arc<EmbeddedData>),
}

impl EmbeddedService {
    pub(crate) fn empty() -> Self {
        Self {
            source: EmbeddedSource::Empty,
            framework_model: FrameworkModel::default(),
            snippet_offset: TextSize::default(),
            semantic_model: None,
        }
    }

    /// Creates the service for a source whose host document in `db` is
    /// `document`. Without a document, the service finds no embedded content.
    ///
    /// Pass `true` for `tree_is_edited` when the analyzed tree was edited
    /// after `document` was parsed. The framework model of `document` then no
    /// longer describes the tree, so the service does not query its stale
    /// ranges.
    pub(crate) fn new_with_globals(
        db: Rc<dyn LanguageDb>,
        document: Option<Source>,
        snippet_offset: TextSize,
        tree_is_edited: bool,
        globals: &[Box<str>],
    ) -> Self {
        let framework_document = document.and_then(|document| {
            let DocumentFileSource::Html(html) =
                db.source_from_index(document.document_source_index(db.as_ref()))?
            else {
                return None;
            };
            if html.is_astro() {
                Some((document, FrameworkKind::Astro))
            } else if html.is_svelte() {
                Some((document, FrameworkKind::Svelte))
            } else if html.is_vue() {
                Some((document, FrameworkKind::Vue))
            } else {
                None
            }
        });
        let framework_model = match framework_document {
            Some((_, kind)) if tree_is_edited => FrameworkModel::outdated(kind),
            Some((document, FrameworkKind::Astro)) => FrameworkModel::current(
                FrameworkSemanticModel::Astro(astro_model_from_source_with_options(
                    db.as_ref(),
                    document,
                    AstroSemanticModelOptions {
                        globals: globals.to_vec(),
                    },
                )),
                snippet_offset,
            ),
            Some((document, FrameworkKind::Svelte)) => FrameworkModel::current(
                FrameworkSemanticModel::Svelte(svelte_model_from_source_with_options(
                    db.as_ref(),
                    document,
                    SvelteSemanticModelOptions {
                        globals: globals.to_vec(),
                    },
                )),
                snippet_offset,
            ),
            Some((document, FrameworkKind::Vue)) => FrameworkModel::current(
                FrameworkSemanticModel::Vue(vue_model_from_source(db.as_ref(), document).clone()),
                snippet_offset,
            ),
            None => FrameworkModel::default(),
        };
        let source = match document {
            Some(document)
                if framework_document.is_some() || has_embedded_content(db.as_ref(), document) =>
            {
                EmbeddedSource::Workspace { db, document }
            }
            _ => EmbeddedSource::Empty,
        };
        Self {
            source,
            framework_model,
            snippet_offset,
            semantic_model: None,
        }
    }

    /// Creates the service from embedded data collected outside the
    /// workspace database.
    ///
    /// Pass `true` for `tree_is_edited` when the analyzed tree was edited
    /// after `data` was collected. The framework model in `data` then no
    /// longer describes the tree, so the service does not query its stale
    /// ranges.
    pub(crate) fn from_data(
        data: Arc<EmbeddedData>,
        snippet_offset: TextSize,
        tree_is_edited: bool,
    ) -> Self {
        let framework_model = match data.framework_model() {
            Some(FrameworkSemanticModel::Astro(_)) if tree_is_edited => {
                FrameworkModel::outdated(FrameworkKind::Astro)
            }
            Some(FrameworkSemanticModel::Svelte(_)) if tree_is_edited => {
                FrameworkModel::outdated(FrameworkKind::Svelte)
            }
            Some(FrameworkSemanticModel::Vue(_)) if tree_is_edited => {
                FrameworkModel::outdated(FrameworkKind::Vue)
            }
            Some(model) => FrameworkModel::current(model.clone(), snippet_offset),
            None => FrameworkModel::default(),
        };
        Self {
            source: EmbeddedSource::Interned(data),
            framework_model,
            snippet_offset,
            semantic_model: None,
        }
    }

    pub(crate) fn prepare_analyzed_vue_model(
        &mut self,
        tree: AnalyzedTree<'_, JsLanguage>,
        semantic_model: Option<&SemanticModel>,
        source_type: JsFileSource,
    ) {
        if self.framework_model.has_analyzed_view() {
            return;
        }
        let model = self
            .framework_model
            .vue_embedded_model()
            .cloned()
            .unwrap_or_else(|| {
                let model = semantic_model
                    .map_or_else(VueSemanticModel::default, |semantic_model| {
                        component_model(tree.root(), semantic_model, source_type)
                    });
                VueModelForTree::standalone(model)
            });
        self.framework_model.prepare_analyzed_view(&model, tree);
    }

    pub(crate) fn model(&self) -> &SemanticModel {
        self.semantic_model
            .as_ref()
            .expect("the JavaScript semantic model should be available to Vue rules")
    }

    pub(crate) fn vue_model(&self) -> &AnalyzedVueModel<JsLanguage> {
        self.analyzed_vue_model()
            .expect("the analyzed Vue model should be available to Vue rules")
    }

    pub(crate) fn snippet(&self) -> Option<VueSnippet> {
        self.vue_model().snippet()
    }

    pub(crate) fn analyzed_vue_model(&self) -> Option<&AnalyzedVueModel<JsLanguage>> {
        self.framework_model.analyzed_view()
    }

    fn has_unmatched_framework_selection(&self) -> bool {
        self.framework_model.embedded_model_describes_tree() == Some(false)
    }

    fn source_contains_binding(&self, binding: TokenText) -> bool {
        match &self.source {
            EmbeddedSource::Empty => false,
            EmbeddedSource::Workspace { db, document } => get_binding_by_name(
                db.as_ref(),
                InternedBindingTokenText::new(db.as_ref(), *document, binding),
            )
            .is_some(),
            EmbeddedSource::Interned(data) => data.contains_binding(binding.text()),
        }
    }

    fn source_contains_binding_text(&self, binding: &str) -> bool {
        match &self.source {
            EmbeddedSource::Empty => false,
            EmbeddedSource::Workspace { db, document } => get_binding_by_text(
                db.as_ref(),
                InternedBindingText::new(db.as_ref(), *document, binding.to_string()),
            )
            .is_some(),
            EmbeddedSource::Interned(data) => data.contains_binding(binding),
        }
    }

    fn source_is_used_as_value(&self, identifier: TokenText) -> bool {
        match &self.source {
            EmbeddedSource::Empty => false,
            EmbeddedSource::Workspace { db, document } => is_value_reference_used(
                db.as_ref(),
                InternedReference::new(db.as_ref(), *document, identifier),
            ),
            EmbeddedSource::Interned(data) => data.is_used_as_value(identifier.text()),
        }
    }

    fn source_is_used_as_type(&self, identifier: TokenText) -> bool {
        match &self.source {
            EmbeddedSource::Empty => false,
            EmbeddedSource::Workspace { db, document } => is_type_reference_used(
                db.as_ref(),
                InternedReference::new(db.as_ref(), *document, identifier),
            ),
            EmbeddedSource::Interned(data) => data.is_used_as_type(identifier.text()),
        }
    }

    #[cfg(test)]
    fn source_is_used(&self, identifier: TokenText) -> bool {
        match &self.source {
            EmbeddedSource::Empty => false,
            EmbeddedSource::Workspace { db, document } => is_reference_used(
                db.as_ref(),
                InternedReference::new(db.as_ref(), *document, identifier),
            ),
            EmbeddedSource::Interned(data) => data.is_used(identifier.text()),
        }
    }

    fn source_binding_usage(&self, binding: &JsSyntaxToken) -> BindingUsage {
        let name = binding.token_text_trimmed();
        let value = self.source_is_used_as_value(name.clone());
        let ty = self.source_is_used_as_type(name);
        BindingUsage::from_name_uses(value, ty)
    }

    fn source_is_vue_directive_used(&self, identifier: TokenText) -> bool {
        match &self.source {
            EmbeddedSource::Empty => false,
            EmbeddedSource::Workspace { db, document } => is_vue_directive_reference_used(
                db.as_ref(),
                InternedReference::new(db.as_ref(), *document, identifier),
            ),
            EmbeddedSource::Interned(data) => data.is_vue_directive_used(identifier.text()),
        }
    }

    pub(crate) fn is_known_unresolved_reference(&self, range: TextRange) -> Option<bool> {
        if self.framework_model.is_outdated() {
            None
        } else {
            self.framework_model
                .embedded_model()?
                .is_known_unresolved_reference(range)
        }
    }

    /// Returns whether framework semantics may resolve an otherwise unresolved
    /// JavaScript reference.
    pub(crate) fn may_resolve_reference(
        &self,
        range: TextRange,
        binding: TokenText,
        alternate_binding: Option<&str>,
    ) -> bool {
        if self.has_unmatched_framework_selection() {
            return true;
        }
        let unresolved = self.is_known_unresolved_reference(range);
        if unresolved == Some(false) {
            return true;
        }
        (unresolved.is_none() || self.framework_model.uses_source_supplement())
            && (self.contains_binding(binding)
                || alternate_binding.is_some_and(|name| self.contains_binding_text(name)))
    }

    pub(crate) fn contains_binding_declaration(&self, binding: &JsSyntaxToken) -> bool {
        if self.has_unmatched_framework_selection() {
            return true;
        }
        if self.framework_model.is_current() {
            let native = self
                .framework_model
                .vue_embedded_model()
                .is_some_and(|model| {
                    model.contains_binding_declaration(Binding::new(
                        binding.text_trimmed(),
                        binding.text_trimmed_range(),
                    ))
                });
            native
                || (self.framework_model.uses_source_supplement()
                    && self.source_contains_binding(binding.token_text_trimmed()))
        } else if self.framework_model.is_outdated() {
            if self.framework_model.uses_source_supplement() {
                self.source_contains_binding(binding.token_text_trimmed())
            } else {
                true
            }
        } else {
            self.source_contains_binding(binding.token_text_trimmed())
        }
    }

    pub(crate) fn binding_usage(&self, binding: &JsSyntaxToken) -> Option<BindingUsage> {
        if self.has_unmatched_framework_selection() {
            return None;
        }
        if self.framework_model.is_current() {
            let model_usage = self.framework_model.embedded_model().and_then(|model| {
                model.binding_usage(Binding::new(
                    binding.text_trimmed(),
                    binding.text_trimmed_range(),
                ))
            });
            if !self.framework_model.uses_source_supplement() {
                return model_usage;
            }
            let source_usage = self.source_binding_usage(binding);
            return model_usage.map(|mut usage| {
                usage.merge_name_usage(source_usage);
                usage
            });
        }
        if self.framework_model.is_outdated() {
            return self
                .framework_model
                .uses_source_supplement()
                .then(|| self.source_binding_usage(binding));
        }
        Some(self.source_binding_usage(binding))
    }

    pub(crate) fn binding_usage_for_const(
        &self,
        binding: &JsSyntaxToken,
        source_type: JsFileSource,
    ) -> Option<BindingUsage> {
        if matches!(
            source_type.as_embedding_kind(),
            JsEmbeddingKind::Astro {
                frontmatter: true,
                ..
            } | JsEmbeddingKind::Svelte {
                file_kind: SvelteFileKind::Component,
                embedding_kind: SvelteEmbeddingKind::Source,
                ..
            }
        ) {
            self.binding_usage(binding)
        } else if source_type.is_embedded_source() {
            None
        } else {
            Some(BindingUsage::new_known())
        }
    }

    pub(crate) fn is_binding_used(&self, binding: &JsSyntaxToken) -> bool {
        if self.framework_model.is_outdated() && !self.framework_model.uses_source_supplement() {
            true
        } else {
            self.binding_usage(binding).is_none_or(BindingUsage::any)
        }
    }

    pub(crate) fn is_binding_read(&self, binding: &JsSyntaxToken) -> bool {
        if self.framework_model.is_outdated() && !self.framework_model.uses_source_supplement() {
            true
        } else {
            self.binding_usage(binding)
                .is_none_or(BindingUsage::is_read)
        }
    }

    pub(crate) fn contains_binding(&self, binding: TokenText) -> bool {
        if self.has_unmatched_framework_selection() {
            return true;
        }
        if self.framework_model.is_current() {
            self.framework_model
                .embedded_model()
                .is_some_and(|model| model.contains_binding(binding.text()))
                || (self.framework_model.uses_source_supplement()
                    && self.source_contains_binding(binding))
        } else if self.framework_model.is_outdated() {
            !self.framework_model.uses_source_supplement() || self.source_contains_binding(binding)
        } else {
            self.source_contains_binding(binding)
        }
    }

    pub(crate) fn contains_binding_text(&self, binding: &str) -> bool {
        if self.has_unmatched_framework_selection() {
            return true;
        }
        if self.framework_model.is_current() {
            self.framework_model
                .embedded_model()
                .is_some_and(|model| model.contains_binding(binding))
                || (self.framework_model.uses_source_supplement()
                    && self.source_contains_binding_text(binding))
        } else if self.framework_model.is_outdated() {
            !self.framework_model.uses_source_supplement()
                || self.source_contains_binding_text(binding)
        } else {
            self.source_contains_binding_text(binding)
        }
    }

    pub(crate) fn is_used_as_value(&self, identifier: TokenText) -> bool {
        if self.has_unmatched_framework_selection() {
            return true;
        }
        if self.framework_model.is_current() {
            self.framework_model.embedded_model().is_some_and(|model| {
                model.is_binding_used(identifier.text(), BindingUsageKind::Value)
            }) || (self.framework_model.uses_source_supplement()
                && self.source_is_used_as_value(identifier))
        } else if self.framework_model.is_outdated() {
            !self.framework_model.uses_source_supplement()
                || self.source_is_used_as_value(identifier)
        } else {
            self.source_is_used_as_value(identifier)
        }
    }

    #[cfg(test)]
    pub(crate) fn is_used_as_type(&self, identifier: TokenText) -> bool {
        if self.has_unmatched_framework_selection() {
            return true;
        }
        if self.framework_model.is_current() {
            self.framework_model.embedded_model().is_some_and(|model| {
                model.is_binding_used(identifier.text(), BindingUsageKind::Type)
            }) || (self.framework_model.uses_source_supplement()
                && self.source_is_used_as_type(identifier))
        } else if self.framework_model.is_outdated() {
            !self.framework_model.uses_source_supplement()
                || self.source_is_used_as_type(identifier)
        } else {
            self.source_is_used_as_type(identifier)
        }
    }

    #[cfg(test)]
    pub(crate) fn is_used(&self, identifier: TokenText) -> bool {
        if self.has_unmatched_framework_selection() {
            return true;
        }
        if self.framework_model.is_current() {
            self.framework_model.embedded_model().is_some_and(|model| {
                model.is_binding_used(identifier.text(), BindingUsageKind::Any)
            }) || (self.framework_model.uses_source_supplement() && self.source_is_used(identifier))
        } else if self.framework_model.is_outdated() {
            !self.framework_model.uses_source_supplement() || self.source_is_used(identifier)
        } else {
            self.source_is_used(identifier)
        }
    }

    /// Vue custom directives are a special case. The template spells them in
    /// kebab-case (e.g. `v-highlight`), while the JS binding they refer to is
    /// spelled in camelCase (e.g. `vHighlight`).
    ///
    /// See also: https://vuejs.org/guide/reusability/custom-directives.html
    pub(crate) fn is_vue_directive_used(&self, identifier: TokenText) -> bool {
        if self.has_unmatched_framework_selection() {
            return true;
        }
        if self.framework_model.is_current() {
            self.framework_model
                .vue_embedded_model()
                .is_some_and(|model| model.is_vue_directive_used(identifier.text()))
                || (self.framework_model.uses_source_supplement()
                    && self.source_is_vue_directive_used(identifier))
        } else if self.framework_model.is_outdated() {
            !self.framework_model.uses_source_supplement()
                || self.source_is_vue_directive_used(identifier)
        } else {
            self.source_is_vue_directive_used(identifier)
        }
    }

    /// Returns the name segments of the component whose tag in the host
    /// document contains `range`, such as `Card` and `Root` for `<Card.Root>`.
    /// `range` is relative to the analyzed snippet.
    ///
    /// Returns `None` if the tag is a native element, or if no tag contains
    /// `range`.
    pub(crate) fn component_at(&self, range: TextRange) -> Option<ComponentNameSegments> {
        let range = range + self.snippet_offset;
        match &self.source {
            EmbeddedSource::Empty => None,
            EmbeddedSource::Workspace { db, document } => {
                component_at(db.as_ref(), *document, range)
            }
            EmbeddedSource::Interned(data) => data.component_at(range).cloned(),
        }
    }
}

impl std::fmt::Debug for EmbeddedService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EmbeddedService").finish_non_exhaustive()
    }
}

impl FromServices for EmbeddedService {
    fn from_services(
        rule_key: &RuleKey,
        _rule_metadata: &RuleMetadata,
        services: &ServiceBag,
    ) -> biome_diagnostics::Result<Self, ServicesDiagnostic> {
        let mut service = services
            .get_service::<Self>()
            .cloned()
            .unwrap_or_else(Self::empty);
        let semantic_model: &SemanticModel = services
            .get_service()
            .ok_or_else(|| ServicesDiagnostic::new(rule_key.rule_name(), &["SemanticModel"]))?;
        if service.analyzed_vue_model().is_none() {
            return Err(ServicesDiagnostic::new(
                rule_key.rule_name(),
                &["AnalyzedVueModel"],
            ));
        }
        service.semantic_model = Some(semantic_model.clone());
        Ok(service)
    }
}

impl Phase for EmbeddedService {
    fn phase() -> Phases {
        Phases::Semantic
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use biome_db::testing::Events;
    use biome_embeds::{EmbeddedSnippet, collect_embedded_data};
    use biome_html_parser::{HtmlParserOptions, parse_html};
    use biome_js_parser::{JsParserOptions, parse, parse_js_with_offset};
    use biome_js_syntax::AnyJsRoot;
    use biome_languages::javascript::{JsEmbeddingKind, SvelteEmbeddingKind, SvelteFileKind};
    use biome_languages::{DocumentFileSource, HtmlFileSource, JsFileSource};
    use biome_parser::AnyParse;
    use biome_parser::db::{ParseDb, SnippetOutput, SourceOutput};
    use biome_rowan::{AstNode, Direction, RawSyntaxKind};
    use camino::{Utf8Path, Utf8PathBuf};
    use salsa::{EventKind, Storage};

    #[salsa::db]
    struct TestDb {
        parsed: Option<Source>,
        /// The texts of the snippets of the document, each at its last
        /// occurrence in the document.
        snippets: Vec<String>,
        storage: Storage<Self>,
    }

    impl TestDb {
        fn new(events: Events) -> Self {
            Self {
                parsed: None,
                snippets: Vec::new(),
                storage: Storage::new(Some(Box::new(move |event| {
                    events.0.lock().unwrap().push(event)
                }))),
            }
        }
    }

    #[salsa::db]
    impl LanguageDb for TestDb {
        fn source_from_index(&self, _index: usize) -> Option<DocumentFileSource> {
            Some(DocumentFileSource::Js(JsFileSource::js_module()))
        }
    }

    #[salsa::db]
    impl ParseDb for TestDb {
        fn parse_source(&self, source: Source) -> SourceOutput {
            let text = source.text(self);
            let snippets = self
                .snippets
                .iter()
                .filter_map(|snippet| {
                    let start = TextSize::from(text.rfind(snippet.as_str())? as u32);
                    let range = TextRange::at(start, TextSize::of(snippet.as_str()));
                    let parsed = parse(
                        snippet,
                        JsFileSource::js_module(),
                        JsParserOptions::default(),
                    );
                    Some(SnippetOutput::new(parsed.into(), range, range, start, 0))
                })
                .collect();
            let parsed = parse(text, JsFileSource::js_module(), JsParserOptions::default());
            SourceOutput::new(parsed.into(), 0).with_snippets(snippets)
        }
    }

    #[salsa::db]
    impl biome_db::Db for TestDb {
        fn parsed_source_for_path(&self, _path: &Utf8Path) -> Option<Source> {
            self.parsed
        }
    }

    #[salsa::db]
    impl salsa::Database for TestDb {}

    /// Builds the service for a JavaScript module and returns it with the
    /// event log of its database. Each entry of `snippets` becomes an embedded
    /// snippet at its last occurrence in `source`.
    fn service_for(source: &str, snippets: &[&str]) -> (EmbeddedService, Events) {
        let events = Events::default();
        let mut db = TestDb::new(events.clone());
        db.snippets = snippets.iter().map(ToString::to_string).collect();
        let path = Utf8PathBuf::from("src/file.js");
        let document = Source::new(&db, path, source.into(), 0);
        db.parsed = Some(document);

        let service = EmbeddedService::new_with_globals(
            Rc::new(db),
            Some(document),
            TextSize::default(),
            false,
            &[],
        );
        (service, events)
    }

    const ASTRO_SOURCE: usize = 0;
    const ASTRO_FRONTMATTER_SOURCE: usize = 1;
    const ASTRO_EXPRESSION_SOURCE: usize = 2;
    const ASTRO_SCRIPT_SOURCE: usize = 3;

    #[salsa::db]
    struct AstroTestDb {
        parsed: Option<Source>,
        snippets: Vec<(&'static str, usize)>,
        storage: Storage<Self>,
    }

    impl AstroTestDb {
        fn new(snippets: Vec<(&'static str, usize)>) -> Self {
            Self {
                parsed: None,
                snippets,
                storage: Storage::default(),
            }
        }
    }

    #[salsa::db]
    impl LanguageDb for AstroTestDb {
        fn source_from_index(&self, index: usize) -> Option<DocumentFileSource> {
            Some(match index {
                ASTRO_SOURCE => DocumentFileSource::Html(HtmlFileSource::astro()),
                ASTRO_FRONTMATTER_SOURCE => DocumentFileSource::Js(JsFileSource::astro()),
                ASTRO_EXPRESSION_SOURCE => DocumentFileSource::Js(
                    JsFileSource::tsx().with_embedding_kind(JsEmbeddingKind::Astro {
                        frontmatter: false,
                        is_class_attribute: false,
                    }),
                ),
                ASTRO_SCRIPT_SOURCE => DocumentFileSource::Js(JsFileSource::js_module()),
                _ => return None,
            })
        }
    }

    #[salsa::db]
    impl ParseDb for AstroTestDb {
        fn parse_source(&self, source: Source) -> SourceOutput {
            let text = source.text(self);
            let source_index = source.file_source_index(self);
            let parse = parse_html(text, HtmlParserOptions::from(&HtmlFileSource::astro()));
            let snippets = self
                .snippets
                .iter()
                .filter_map(|(snippet, index)| {
                    let start = TextSize::from(text.rfind(snippet)? as u32);
                    let range = TextRange::at(start, TextSize::of(*snippet));
                    let source = self.source_from_index(*index)?.to_js_file_source()?;
                    let parsed =
                        parse_js_with_offset(snippet, start, source, JsParserOptions::default());
                    Some(SnippetOutput::new(
                        parsed.into(),
                        range,
                        range,
                        start,
                        *index,
                    ))
                })
                .collect();
            SourceOutput::new(parse.into(), source_index).with_snippets(snippets)
        }
    }

    #[salsa::db]
    impl biome_db::Db for AstroTestDb {
        fn parsed_source_for_path(&self, _path: &Utf8Path) -> Option<Source> {
            self.parsed
        }
    }

    #[salsa::db]
    impl salsa::Database for AstroTestDb {}

    fn token_text(text: &str) -> TokenText {
        TokenText::new_raw(RawSyntaxKind(0), text)
    }

    #[test]
    fn document_without_embedded_content_answers_without_the_database() {
        let source = "const used = 1; used;";
        let (service, events) = service_for(source, &[]);
        events.0.lock().unwrap().clear();

        assert!(!service.contains_binding(token_text("used")));
        assert!(!service.contains_binding_text("used"));
        assert!(!service.is_used(token_text("used")));
        assert!(!service.is_used_as_value(token_text("used")));
        assert!(!service.is_used_as_type(token_text("used")));
        assert!(!service.is_vue_directive_used(token_text("vUsed")));
        assert!(
            service
                .component_at(TextRange::up_to(TextSize::of(source)))
                .is_none()
        );

        let events = events.0.lock().unwrap();
        let database_work = events.iter().find(|event| {
            matches!(
                event.kind,
                EventKind::WillExecute { .. } | EventKind::DidInternValue { .. }
            )
        });
        assert!(database_work.is_none(), "{database_work:?}");
    }

    #[test]
    fn document_with_a_snippet_finds_its_references() {
        let (service, _) = service_for("const used = 1; html`${used}`;", &["used"]);

        assert!(service.is_used(token_text("used")));
        assert!(service.is_used_as_value(token_text("used")));
        assert!(!service.is_used(token_text("missing")));
    }

    #[test]
    fn malformed_astro_snippets_are_conservatively_used() {
        const FRONTMATTER: &str = "const visible = 1;\nconst broken =";
        let source = format!("---\n{FRONTMATTER}\n---\n");
        let frontmatter_offset = TextSize::from(source.find(FRONTMATTER).unwrap() as u32);
        let mut db = AstroTestDb::new(vec![(FRONTMATTER, ASTRO_FRONTMATTER_SOURCE)]);
        let document = Source::new(
            &db,
            Utf8PathBuf::from("src/component.astro"),
            source.into(),
            ASTRO_SOURCE,
        );
        db.parsed = Some(document);
        let service = EmbeddedService::new_with_globals(
            Rc::new(db),
            Some(document),
            frontmatter_offset,
            false,
            &[],
        );

        assert!(service.contains_binding_text("possiblyHidden"));
        assert!(service.is_used(token_text("possiblyHidden")));
        assert!(service.is_used_as_value(token_text("possiblyHidden")));
        assert!(service.is_used_as_type(token_text("possiblyHidden")));
    }

    #[test]
    fn workspace_astro_model_applies_configured_globals() {
        const SCRIPT: &str = "configuredGlobal;";
        let source = format!("<script>{SCRIPT}</script>\n");
        let mut db = AstroTestDb::new(vec![(SCRIPT, ASTRO_SCRIPT_SOURCE)]);
        let document = Source::new(
            &db,
            Utf8PathBuf::from("src/component.astro"),
            source.into(),
            ASTRO_SOURCE,
        );
        db.parsed = Some(document);
        let model = astro_model_from_source_with_options(
            &db,
            document,
            AstroSemanticModelOptions {
                globals: vec!["configuredGlobal".into()],
            },
        );

        assert!(model.references().any(|reference| {
            reference.name() == "configuredGlobal"
                && reference.resolution() == biome_astro_semantic::Resolution::Global
        }));
    }

    #[test]
    fn astro_model_answers_binding_and_reference_queries() {
        const FRONTMATTER: &str = r#"import Card from "./Card.astro";
const \u0074itle = "Hello";
interface Props {}"#;
        const EXPRESSION: &str = "title";
        let source = format!("---\n{FRONTMATTER}\n---\n<Card>{{{EXPRESSION}}}</Card>\n");
        let frontmatter_offset = TextSize::from(source.find(FRONTMATTER).unwrap() as u32);
        let expression_offset = TextSize::from(source.rfind(EXPRESSION).unwrap() as u32);
        let title_offset = TextSize::from(source.find(r"\u0074itle").unwrap() as u32);
        let mut db = AstroTestDb::new(vec![
            (FRONTMATTER, ASTRO_FRONTMATTER_SOURCE),
            (EXPRESSION, ASTRO_EXPRESSION_SOURCE),
        ]);
        let document = Source::new(
            &db,
            Utf8PathBuf::from("src/component.astro"),
            source.into(),
            ASTRO_SOURCE,
        );
        db.parsed = Some(document);
        let db: Rc<dyn LanguageDb> = Rc::new(db);
        let frontmatter = EmbeddedService::new_with_globals(
            db.clone(),
            Some(document),
            frontmatter_offset,
            false,
            &[],
        );
        let expression =
            EmbeddedService::new_with_globals(db, Some(document), expression_offset, false, &[]);

        let Some(FrameworkSemanticModel::Astro(model)) =
            frontmatter.framework_model.current_model()
        else {
            panic!("expected Astro semantics");
        };
        let snippet = model.snippet_at_offset(frontmatter_offset).unwrap();
        let title = snippet
            .scope()
            .unwrap()
            .lookup(biome_astro_semantic::Namespace::Value, "title")
            .unwrap();
        assert_eq!(
            title.host_range(),
            TextRange::at(title_offset, TextSize::of(r"\u0074itle"))
        );
        assert!(title.uses().any(|reference| {
            reference.host_range() == TextRange::at(expression_offset, TextSize::of(EXPRESSION))
        }));

        assert!(frontmatter.is_used(token_text("Card")));
        assert!(frontmatter.is_used_as_value(token_text(r"\u0074itle")));
        assert!(frontmatter.is_used_as_type(token_text("Props")));
        assert!(!frontmatter.is_used_as_value(token_text("Props")));
        assert!(!frontmatter.is_used(token_text("missing")));

        assert!(expression.contains_binding(token_text("title")));
        assert!(expression.contains_binding(token_text("Astro")));
        assert!(!expression.contains_binding(token_text("missing")));
    }

    #[test]
    fn interned_svelte_data_resolves_template_reads_writes_and_missing_names() {
        const SCRIPT: &str = "const used = 1;\nconst unused = 2;\nlet count = 0;";
        const USED: &str = "used";
        const MISSING: &str = "missing";
        const HANDLER: &str = "() => (count = 1)";
        let source = format!(
            "<script>\n{SCRIPT}\n</script>\n<p>{{{USED}}}</p>\n<p>{{{MISSING}}}</p>\n<button onclick={{{HANDLER}}}>add</button>\n"
        );
        let svelte = |embedding_kind| {
            JsFileSource::js_module().with_embedding_kind(JsEmbeddingKind::Svelte {
                embedding_kind,
                is_module_script: false,
                is_class_attribute: false,
                file_kind: SvelteFileKind::Component,
            })
        };
        let script_source = svelte(SvelteEmbeddingKind::Source);
        let text_source = svelte(SvelteEmbeddingKind::TextInterpolation);
        let handler_source = svelte(SvelteEmbeddingKind::Expression);
        let snippet = |text: &str, offset: usize, file_source: JsFileSource| {
            let offset = TextSize::from(offset as u32);
            let parse: AnyParse =
                parse_js_with_offset(text, offset, file_source, JsParserOptions::default()).into();
            (
                parse,
                TextRange::at(offset, TextSize::of(text)),
                file_source,
            )
        };
        let script = snippet(SCRIPT, source.find(SCRIPT).unwrap(), script_source);
        let used = snippet(USED, source.rfind(USED).unwrap(), text_source);
        let missing = snippet(MISSING, source.rfind(MISSING).unwrap(), text_source);
        let handler = snippet(HANDLER, source.find(HANDLER).unwrap(), handler_source);

        let host: AnyParse =
            parse_html(&source, HtmlParserOptions::from(&HtmlFileSource::svelte())).into();
        let data = Arc::new(collect_embedded_data(
            DocumentFileSource::Html(HtmlFileSource::svelte()),
            &host,
            [&script, &used, &missing, &handler]
                .into_iter()
                .map(|(parse, range, file_source)| {
                    EmbeddedSnippet::new(
                        parse,
                        *range,
                        range.start(),
                        DocumentFileSource::Js(*file_source),
                    )
                })
                .collect(),
        ));
        let script_offset = script.1.start();
        let missing_offset = missing.1.start();
        let service = EmbeddedService::from_data(data.clone(), script_offset, false);

        let root: AnyJsRoot = parse(SCRIPT, script_source, JsParserOptions::default()).tree();
        let binding = |name| {
            root.syntax()
                .descendants_tokens(Direction::Next)
                .find(|token| token.text_trimmed() == name)
                .unwrap()
        };
        let used_usage = service.binding_usage(&binding("used")).unwrap();
        assert!(used_usage.is_read());
        assert!(!used_usage.is_written());
        assert!(!service.is_binding_read(&binding("unused")));
        let count_usage = service.binding_usage(&binding("count")).unwrap();
        assert!(count_usage.writes_are_known());
        assert!(count_usage.is_written());

        let missing_root: AnyJsRoot =
            parse(MISSING, text_source, JsParserOptions::default()).tree();
        let missing_range = missing_root
            .syntax()
            .first_token()
            .unwrap()
            .text_trimmed_range();
        let missing_service = EmbeddedService::from_data(data.clone(), missing_offset, false);
        assert_eq!(
            missing_service.is_known_unresolved_reference(missing_range),
            Some(true)
        );

        let stale_service = EmbeddedService::from_data(data.clone(), script_offset, true);
        assert!(stale_service.binding_usage(&binding("used")).is_none());
        assert!(stale_service.is_binding_read(&binding("unused")));
        let stale_missing_service = EmbeddedService::from_data(data, missing_offset, true);
        assert_eq!(
            stale_missing_service.is_known_unresolved_reference(missing_range),
            None
        );
    }

    #[test]
    fn interned_astro_data_uses_host_ranges_and_cross_language_references() {
        const FRONTMATTER: &str = r#"const unused = 2;
const used = 1;
const recursive = () => recursive();
interface Props {}"#;
        const USED: &str = "used";
        const MISSING: &str = "missing";
        let source = format!("---\n{FRONTMATTER}\n---\n{{{USED}}}\n{{{MISSING}}}\n");
        let frontmatter_offset = TextSize::from(source.find(FRONTMATTER).unwrap() as u32);
        let used_offset = TextSize::from(source.rfind(USED).unwrap() as u32);
        let missing_offset = TextSize::from(source.rfind(MISSING).unwrap() as u32);
        let frontmatter_range = TextRange::at(frontmatter_offset, TextSize::of(FRONTMATTER));
        let used_range = TextRange::at(used_offset, TextSize::of(USED));
        let missing_range = TextRange::at(missing_offset, TextSize::of(MISSING));
        let expression_source = JsFileSource::tsx().with_embedding_kind(JsEmbeddingKind::Astro {
            frontmatter: false,
            is_class_attribute: false,
        });

        let host: AnyParse =
            parse_html(&source, HtmlParserOptions::from(&HtmlFileSource::astro())).into();
        let frontmatter: AnyParse = parse_js_with_offset(
            FRONTMATTER,
            frontmatter_offset,
            JsFileSource::astro(),
            JsParserOptions::default(),
        )
        .into();
        let used_expression: AnyParse = parse_js_with_offset(
            USED,
            used_offset,
            expression_source,
            JsParserOptions::default(),
        )
        .into();
        let missing_expression: AnyParse = parse_js_with_offset(
            MISSING,
            missing_offset,
            expression_source,
            JsParserOptions::default(),
        )
        .into();
        let data = Arc::new(collect_embedded_data(
            DocumentFileSource::Html(HtmlFileSource::astro()),
            &host,
            vec![
                EmbeddedSnippet::new(
                    &frontmatter,
                    frontmatter_range,
                    frontmatter_offset,
                    DocumentFileSource::Js(JsFileSource::astro()),
                ),
                EmbeddedSnippet::new(
                    &used_expression,
                    used_range,
                    used_offset,
                    DocumentFileSource::Js(expression_source),
                ),
                EmbeddedSnippet::new(
                    &missing_expression,
                    missing_range,
                    missing_offset,
                    DocumentFileSource::Js(expression_source),
                ),
            ],
        ));
        let service = EmbeddedService::from_data(data.clone(), frontmatter_offset, false);
        let missing_service = EmbeddedService::from_data(data.clone(), missing_offset, false);

        let root: AnyJsRoot = parse(
            FRONTMATTER,
            JsFileSource::astro(),
            JsParserOptions::default(),
        )
        .tree();
        let binding = |name| {
            root.syntax()
                .descendants_tokens(Direction::Next)
                .find(|token| token.text_trimmed() == name)
                .unwrap()
        };
        let used = binding("used");
        let usage = service.binding_usage(&used).unwrap();
        assert!(usage.any());
        assert!(usage.is_read());
        assert!(!usage.is_written());
        assert!(usage.is_used_as_value());
        assert!(!usage.is_used_as_type());
        assert!(service.is_binding_read(&used));
        assert!(!service.is_binding_read(&binding("unused")));
        assert!(!service.is_binding_read(&binding("recursive")));
        assert!(service.is_binding_read(&binding("Props")));

        let missing_root: AnyJsRoot =
            parse(MISSING, expression_source, JsParserOptions::default()).tree();
        let missing_token = missing_root.syntax().first_token().unwrap();
        assert_eq!(
            missing_service.is_known_unresolved_reference(missing_token.text_trimmed_range()),
            Some(true)
        );
        let stale_missing_service = EmbeddedService::from_data(data.clone(), missing_offset, true);
        assert_eq!(
            stale_missing_service.is_known_unresolved_reference(missing_token.text_trimmed_range()),
            None
        );
        assert!(stale_missing_service.contains_binding(token_text(MISSING)));
        assert!(stale_missing_service.is_used_as_value(token_text(MISSING)));
        assert!(stale_missing_service.is_used_as_type(token_text(MISSING)));
        assert!(stale_missing_service.is_used(token_text(MISSING)));

        let lengthened_frontmatter = FRONTMATTER.replace("const unused", "const _unused");
        let lengthened_root: AnyJsRoot = parse(
            &lengthened_frontmatter,
            JsFileSource::astro(),
            JsParserOptions::default(),
        )
        .tree();
        let shifted_used = lengthened_root
            .syntax()
            .descendants_tokens(Direction::Next)
            .find(|token| token.text_trimmed() == "used")
            .unwrap();
        let lengthened_service = EmbeddedService::from_data(data.clone(), frontmatter_offset, true);
        assert!(lengthened_service.binding_usage(&shifted_used).is_none());
        assert!(lengthened_service.is_binding_read(&shifted_used));

        let mutated_frontmatter = FRONTMATTER.replace("const unused", "const alterd");
        let mutated_root: AnyJsRoot = parse(
            &mutated_frontmatter,
            JsFileSource::astro(),
            JsParserOptions::default(),
        )
        .tree();
        let stale_used = mutated_root
            .syntax()
            .descendants_tokens(Direction::Next)
            .find(|token| token.text_trimmed() == "used")
            .unwrap();
        let stale_service = EmbeddedService::from_data(data, frontmatter_offset, true);
        assert!(stale_service.binding_usage(&stale_used).is_none());
        assert!(stale_service.is_binding_read(&stale_used));
    }

    #[test]
    fn interned_vue_model_answers_cross_snippet_queries() {
        const SCRIPT: &str = r#"import { User } from "./types";
const value = 1;
const vFocus = {};
const unused = 0;"#;
        const EXPRESSION: &str = "value as User";
        const MISSING: &str = "missing";
        let source = format!(
            "<script setup lang=\"ts\">{SCRIPT}</script><template><div v-focus>{{{{ {EXPRESSION} }}}}{{{{ {MISSING} }}}}</div></template>"
        );
        let script_offset = TextSize::from(source.find(SCRIPT).unwrap() as u32);
        let expression_offset = TextSize::from(source.find(EXPRESSION).unwrap() as u32);
        let missing_offset = TextSize::from(source.find(MISSING).unwrap() as u32);
        let script_range = TextRange::at(script_offset, TextSize::of(SCRIPT));
        let expression_range = TextRange::at(expression_offset, TextSize::of(EXPRESSION));
        let missing_range = TextRange::at(missing_offset, TextSize::of(MISSING));
        let setup_source =
            JsFileSource::ts().with_embedding_kind(*JsFileSource::vue_setup().as_embedding_kind());
        let expression_source = JsFileSource::ts().with_embedding_kind(JsEmbeddingKind::Vue {
            setup: false,
            is_source: false,
            event_handler: false,
            allow_statements: false,
            slot_props: false,
            generics_list: false,
            is_class_attribute: false,
        });

        let host: AnyParse =
            parse_html(&source, HtmlParserOptions::from(&HtmlFileSource::vue())).into();
        let script: AnyParse = parse_js_with_offset(
            SCRIPT,
            script_offset,
            setup_source,
            JsParserOptions::default(),
        )
        .into();
        let expression: AnyParse = parse_js_with_offset(
            EXPRESSION,
            expression_offset,
            expression_source,
            JsParserOptions::default(),
        )
        .into();
        let missing: AnyParse = parse_js_with_offset(
            MISSING,
            missing_offset,
            expression_source,
            JsParserOptions::default(),
        )
        .into();
        let data = Arc::new(collect_embedded_data(
            DocumentFileSource::Html(HtmlFileSource::vue()),
            &host,
            vec![
                EmbeddedSnippet::new(
                    &script,
                    script_range,
                    script_offset,
                    DocumentFileSource::Js(setup_source),
                ),
                EmbeddedSnippet::new(
                    &expression,
                    expression_range,
                    expression_offset,
                    DocumentFileSource::Js(expression_source),
                ),
                EmbeddedSnippet::new(
                    &missing,
                    missing_range,
                    missing_offset,
                    DocumentFileSource::Js(expression_source),
                ),
            ],
        ));
        let service = EmbeddedService::from_data(data.clone(), script_offset, false);
        assert!(service.analyzed_vue_model().is_none());
        let root: AnyJsRoot = parse(SCRIPT, setup_source, JsParserOptions::default()).tree();
        let binding = |name| {
            root.syntax()
                .descendants_tokens(Direction::Next)
                .find(|token| token.text_trimmed() == name)
                .unwrap()
        };

        let user = service.binding_usage(&binding("User")).unwrap();
        assert!(user.any());
        assert!(user.is_read());
        assert!(!user.is_used_as_value());
        assert!(user.is_used_as_type());

        let value = service.binding_usage(&binding("value")).unwrap();
        assert!(value.any());
        assert!(value.is_used_as_value());
        assert!(!value.is_used_as_type());
        assert!(service.analyzed_vue_model().is_none());

        let directive = binding("vFocus");
        assert!(service.is_binding_used(&directive));
        assert!(service.is_vue_directive_used(directive.token_text_trimmed()));

        let stale_script_service = EmbeddedService::from_data(data.clone(), script_offset, true);
        assert!(stale_script_service.is_binding_used(&binding("value")));
        assert!(!stale_script_service.is_binding_used(&binding("unused")));

        let missing_root: AnyJsRoot =
            parse(MISSING, expression_source, JsParserOptions::default()).tree();
        let missing_token = missing_root.syntax().first_token().unwrap();
        let missing_service = EmbeddedService::from_data(data.clone(), missing_offset, false);
        assert_eq!(
            missing_service.is_known_unresolved_reference(missing_token.text_trimmed_range()),
            Some(true)
        );
        let stale_service = EmbeddedService::from_data(data, missing_offset, true);
        assert_eq!(
            stale_service.is_known_unresolved_reference(missing_token.text_trimmed_range()),
            None
        );
    }
}
