use crate::bindings::EmbeddedBinding;
use crate::components::collect_embedded_elements;
use crate::data::{EmbeddedData, FrameworkSemanticModel, VueDirectiveDeclarations};
use crate::references::{EmbeddedTypeReference, EmbeddedValueReference};
use biome_astro_semantic::{AstroSemanticModel, AstroSnippet, astro_model};
use biome_db::Source;
use biome_html_syntax::{
    AnyHtmlComponentObjectName, AnyHtmlTagName, AnySvelteBindingProperty, AnySvelteBlock,
    AnySvelteBlockItem, AnySvelteDirective, AnyVueDirective, AnyVueDirectiveArgument,
    AnyVueVForBinding, AnyVueVForBindingListElement, AnyVueVForDestructuredBinding, HtmlElement,
    HtmlRoot, HtmlSelfClosingElement, VueDirective, VueVForIdentifierBinding, VueVForValue,
};
use biome_js_semantic::{SemanticModelOptions, semantic_model};
use biome_js_syntax::{
    AnyJsArrayAssignmentPatternElement, AnyJsArrayBindingPatternElement, AnyJsArrayElement,
    AnyJsAssignmentPattern, AnyJsBindingPattern, AnyJsCallArgument, AnyJsDeclarationClause,
    AnyJsExportClause, AnyJsExpression, AnyJsIdentifierReference, AnyJsModuleItem,
    AnyJsObjectAssignmentPatternMember, AnyJsObjectBindingPatternMember, AnyJsObjectMember,
    AnyJsParameter, AnyJsRoot, AnyJsStatement, AnyJsVueGenericTypeParameters,
    AnyTsIdentifierBinding, AnyTsType, JsCallExpression, JsExport, JsIdentifierAssignment,
    JsImport, JsModuleItemList, JsParameterList, JsReferenceIdentifier, JsStaticMemberExpression,
    JsSvelteDeclarationRoot, JsSvelteEachBindingRoot, JsSvelteLegacyConstRoot, JsSvelteSnippetRoot,
    JsSyntaxToken, JsVariableStatement, JsxReferenceIdentifier,
};
use biome_languages::html::HtmlVariant;
use biome_languages::javascript::{JsEmbeddingKind, SvelteEmbeddingKind};
use biome_languages::{DocumentFileSource, HtmlFileSource, JsFileSource, LanguageDb};
use biome_parser::AnyParse;
use biome_parser::db::SourceExt;
use biome_rowan::{AstNode, AstSeparatedList, TextRange, TextSize, TokenText, WalkEvent};
use biome_vue_semantic::{SfcSnippet, VueSemanticModel, sfc_model};
use std::collections::VecDeque;

/// A parsed embedded-language snippet, its source language, and its location
/// in the host document.
pub struct EmbeddedSnippet<'a> {
    parse: &'a AnyParse,
    content_range: TextRange,
    content_offset: TextSize,
    file_source: DocumentFileSource,
}

impl<'a> EmbeddedSnippet<'a> {
    /// Creates a snippet whose ranges use host-document offsets and whose
    /// `file_source` describes `parse`.
    pub fn new(
        parse: &'a AnyParse,
        content_range: TextRange,
        content_offset: TextSize,
        file_source: DocumentFileSource,
    ) -> Self {
        Self {
            parse,
            content_range,
            content_offset,
            file_source,
        }
    }
}

/// Collects bindings and references that cross language boundaries in a host
/// document and its embedded snippets.
///
/// `host_source` must describe `host_parse`. Each snippet must satisfy the
/// contract of [`EmbeddedSnippet::new`].
pub fn collect_embedded_data<'a>(
    host_source: DocumentFileSource,
    host_parse: &AnyParse,
    snippets: Vec<EmbeddedSnippet<'a>>,
) -> EmbeddedData {
    if let Some(framework_model) =
        collect_astro_model(host_source, host_parse, &snippets).map(FrameworkSemanticModel::Astro)
    {
        return EmbeddedData::new(
            Some(framework_model),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            VueDirectiveDeclarations::default(),
            collect_embedded_elements(host_source, host_parse),
        );
    }

    let framework_model =
        collect_vue_model(host_source, host_parse, &snippets).map(FrameworkSemanticModel::Vue);
    let collected_bindings = collect_embedded_bindings(host_source, host_parse, &snippets);
    let references = collect_embedded_references(host_source, host_parse, &snippets);

    EmbeddedData::new(
        framework_model,
        collected_bindings.bindings,
        references
            .as_ref()
            .map_or_else(Vec::new, build_value_references),
        references
            .as_ref()
            .map_or_else(Vec::new, build_type_references),
        collected_bindings.vue_directive_declarations,
        collect_embedded_elements(host_source, host_parse),
    )
}

fn collect_astro_model(
    host_source: DocumentFileSource,
    host_parse: &AnyParse,
    snippets: &[EmbeddedSnippet<'_>],
) -> Option<AstroSemanticModel> {
    let DocumentFileSource::Html(html) = host_source else {
        return None;
    };
    if !html.is_astro() {
        return None;
    }

    let host: HtmlRoot = host_parse.tree();
    let parsed: Vec<_> = snippets
        .iter()
        .filter_map(|snippet| {
            let source = snippet.file_source.to_js_file_source()?;
            let root: AnyJsRoot = snippet.parse.tree();
            let js = semantic_model(&root, SemanticModelOptions::from(&source));
            Some((
                root,
                js,
                source,
                snippet.content_range,
                snippet.content_offset,
                snippet.parse.has_errors(),
            ))
        })
        .collect();
    let snippets: Vec<_> = parsed
        .iter()
        .map(
            |(root, js, source, content_range, content_offset, has_errors)| AstroSnippet {
                root,
                js,
                source: *source,
                content_range: *content_range,
                content_offset: *content_offset,
                has_errors: *has_errors,
            },
        )
        .collect();

    Some(astro_model(&host, &snippets))
}

fn collect_vue_model(
    host_source: DocumentFileSource,
    host_parse: &AnyParse,
    snippets: &[EmbeddedSnippet<'_>],
) -> Option<VueSemanticModel> {
    if let DocumentFileSource::Html(html) = host_source
        && html.is_vue()
    {
        let host: HtmlRoot = host_parse.tree();
        let parsed: Vec<_> = snippets
            .iter()
            .filter_map(|snippet| {
                let source = snippet.file_source.to_js_file_source()?;
                let root: AnyJsRoot = snippet.parse.tree();
                let js = semantic_model(&root, SemanticModelOptions::from(&source));
                Some((
                    root,
                    js,
                    source,
                    snippet.content_range,
                    snippet.content_offset,
                ))
            })
            .collect();
        let snippets: Vec<_> = parsed
            .iter()
            .map(
                |(root, js, source, content_range, content_offset)| SfcSnippet {
                    root,
                    js,
                    source: *source,
                    content_range: *content_range,
                    content_offset: *content_offset,
                },
            )
            .collect();

        Some(sfc_model(&host, &snippets))
    } else {
        None
    }
}

#[derive(Debug, Default, Clone, Copy)]
enum EmbeddedBlockKind {
    Svelte(SvelteBlockKind),
    #[default]
    Neutral,
}

#[derive(Debug, Clone, Copy)]
enum SvelteBlockKind {
    Render,
    Snippet,
    Const,
    Declaration,
}

impl From<&AnySvelteBlock> for EmbeddedBlockKind {
    fn from(value: &AnySvelteBlock) -> Self {
        match value {
            AnySvelteBlock::SvelteAwaitBlock(_)
            | AnySvelteBlock::SvelteBogusBlock(_)
            | AnySvelteBlock::SvelteDebugBlock(_)
            | AnySvelteBlock::SvelteEachBlock(_)
            | AnySvelteBlock::SvelteHtmlBlock(_)
            | AnySvelteBlock::SvelteIfBlock(_)
            | AnySvelteBlock::SvelteKeyBlock(_) => Self::Neutral,
            AnySvelteBlock::SvelteConstBlock(_) => Self::Svelte(SvelteBlockKind::Const),
            AnySvelteBlock::SvelteDeclarationBlock(_) => Self::Svelte(SvelteBlockKind::Declaration),
            AnySvelteBlock::SvelteRenderBlock(_) => Self::Svelte(SvelteBlockKind::Render),
            AnySvelteBlock::SvelteSnippetBlock(_) => Self::Svelte(SvelteBlockKind::Snippet),
        }
    }
}

#[salsa::tracked]
pub fn embedded_bindings_from_source(
    db: &dyn LanguageDb,
    file: Source,
) -> Vec<Vec<EmbeddedBinding>> {
    let Some(host_source) = db.source_from_index(file.document_source_index(db)) else {
        return Vec::new();
    };
    let snippets = file
        .snippets(db)
        .iter()
        .filter_map(|snippet| {
            let file_source = db.source_from_index(snippet.document_source_index(db))?;
            Some(EmbeddedSnippet::new(
                snippet.parsed(db),
                snippet.content_range(db),
                snippet.content_offset(db),
                file_source,
            ))
        })
        .collect::<Vec<_>>();

    vec![collect_embedded_bindings(host_source, file.parsed(db), &snippets).bindings]
}

/// Collects custom Vue directive declarations from a host document.
#[salsa::tracked]
pub fn vue_directive_declarations_from_source(
    db: &dyn LanguageDb,
    file: Source,
) -> VueDirectiveDeclarations {
    let Some(host_source) = db.source_from_index(file.document_source_index(db)) else {
        return VueDirectiveDeclarations::unknown();
    };
    let snippets = file
        .snippets(db)
        .iter()
        .filter_map(|snippet| {
            let file_source = db.source_from_index(snippet.document_source_index(db))?;
            Some(EmbeddedSnippet::new(
                snippet.parsed(db),
                snippet.content_range(db),
                snippet.content_offset(db),
                file_source,
            ))
        })
        .collect::<Vec<_>>();

    collect_embedded_bindings(host_source, file.parsed(db), &snippets).vue_directive_declarations
}

/// Walks the host document and its script snippets once, collecting both the
/// cross-language bindings and the Vue directive declarations.
///
/// The two results come from the same traversal because a `<script setup>`
/// binding is simultaneously a binding the template can reference and a
/// potential custom-directive declaration.
fn collect_embedded_bindings(
    host_source: DocumentFileSource,
    host_parse: &AnyParse,
    snippets: &[EmbeddedSnippet],
) -> CollectedEmbeddedBindings {
    if is_mdx_document(snippets) {
        return collect_mdx_bindings(snippets);
    }

    let Some(host_file_source) = host_source.to_html_file_source() else {
        return CollectedEmbeddedBindings::default();
    };

    let html_root: HtmlRoot = host_parse.tree();
    let mut builder = EmbeddedBindingsBuilder::new();

    if host_file_source.is_vue() {
        builder.visit_vue_html_root(&html_root, snippets);
        builder.has_unknown_vue_directive_options |= has_external_script_element(&html_root);
    } else if host_file_source.is_svelte() {
        builder.visit_svelte_html_root(&html_root, snippets);
    }

    for snippet in snippets {
        let Some(js_file_source) = snippet.file_source.to_js_file_source() else {
            continue;
        };

        if js_file_source.is_embedded_source()
            || host_file_source.is_svelte()
            || is_script_element_snippet(&html_root, snippet.content_range)
        {
            let block_kind = block_kind_from_js_source(&js_file_source)
                .or_else(|| block_kind_for_snippet(&html_root, snippet.content_range));
            builder.visit_js_source_snippet(
                &snippet.parse.tree(),
                &host_file_source,
                &js_file_source,
                block_kind.as_ref(),
            );
        }
    }

    CollectedEmbeddedBindings {
        bindings: builder
            .js_bindings
            .into_iter()
            .map(|(range, text, source)| EmbeddedBinding {
                range,
                text,
                source,
            })
            .collect(),
        vue_directive_declarations: VueDirectiveDeclarations::new(
            builder.vue_setup_bindings,
            builder.vue_directive_option_names,
            builder.has_unknown_vue_directive_options,
        ),
    }
}

/// Returns whether `snippets` come from an MDX document, whose JavaScript is
/// split into ESM, expression, and tag snippets.
fn is_mdx_document(snippets: &[EmbeddedSnippet]) -> bool {
    snippets.iter().any(|snippet| {
        snippet
            .file_source
            .to_js_file_source()
            .is_some_and(|source| source.as_embedding_kind().is_mdx())
    })
}

/// Collects the bindings of an MDX document: the imports and declarations of
/// its ESM snippets, which its expressions and JSX tags can reference.
fn collect_mdx_bindings(snippets: &[EmbeddedSnippet]) -> CollectedEmbeddedBindings {
    let mut builder = EmbeddedBindingsBuilder::new();
    for snippet in snippets {
        let is_esm = snippet
            .file_source
            .to_js_file_source()
            .is_some_and(|source| source.as_embedding_kind().is_mdx_esm());
        if let AnyJsRoot::JsModule(module) = snippet.parse.tree()
            && is_esm
        {
            builder.visit_module_item_list(module.items());
        }
    }
    CollectedEmbeddedBindings {
        bindings: builder
            .js_bindings
            .into_iter()
            .map(|(range, text, source)| EmbeddedBinding {
                range,
                text,
                source,
            })
            .collect(),
        vue_directive_declarations: VueDirectiveDeclarations::default(),
    }
}

/// Everything [`collect_embedded_bindings`] produces from one traversal.
#[derive(Default)]
struct CollectedEmbeddedBindings {
    bindings: Vec<EmbeddedBinding>,
    vue_directive_declarations: VueDirectiveDeclarations,
}

#[salsa::tracked]
pub fn embedded_references_from_source(
    db: &dyn LanguageDb,
    file: Source,
) -> Vec<Vec<EmbeddedValueReference>> {
    let Some(builder) = collect_embedded_references_from_source(db, file) else {
        return Vec::new();
    };

    vec![build_value_references(&builder)]
}

#[salsa::tracked]
pub fn embedded_type_references_from_source(
    db: &dyn LanguageDb,
    file: Source,
) -> Vec<Vec<EmbeddedTypeReference>> {
    let Some(builder) = collect_embedded_references_from_source(db, file) else {
        return Vec::new();
    };

    vec![build_type_references(&builder)]
}

fn collect_embedded_references_from_source(
    db: &dyn LanguageDb,
    file: Source,
) -> Option<EmbeddedReferencesBuilder> {
    let host_source = db.source_from_index(file.document_source_index(db))?;
    let snippets = file
        .snippets(db)
        .iter()
        .filter_map(|snippet| {
            let file_source = db.source_from_index(snippet.document_source_index(db))?;
            Some(EmbeddedSnippet::new(
                snippet.parsed(db),
                snippet.content_range(db),
                snippet.content_offset(db),
                file_source,
            ))
        })
        .collect::<Vec<_>>();

    collect_embedded_references(host_source, file.parsed(db), &snippets)
}

fn collect_embedded_references(
    host_source: DocumentFileSource,
    host_parse: &AnyParse,
    snippets: &[EmbeddedSnippet],
) -> Option<EmbeddedReferencesBuilder> {
    let is_svelte = host_source
        .to_html_file_source()
        .is_some_and(|s| s.is_svelte());
    // An MDX document compiles to one module, so a binding of one ESM block
    // counts as used when another ESM block references it.
    let is_mdx = is_mdx_document(snippets);

    let mut builder = EmbeddedReferencesBuilder::new();
    let generic_names: Vec<_> = generic_parameter_names(snippets)
        .map(|token| token.token_text_trimmed())
        .collect();

    for snippet in snippets {
        let Some(js_file_source) = snippet.file_source.to_js_file_source() else {
            continue;
        };
        // Templates always; for Svelte also the sibling `<script>` blocks.
        // A Svelte component's `<script module>` and `<script>` compile to
        // one module and share a top-level scope, so a binding used only in
        // the other block must still count as used.
        // In an MDX document, only the snippets of MDX constructs are part of
        // the module: code fences are examples.
        if is_mdx {
            if js_file_source.as_embedding_kind().is_mdx() {
                builder.visit_non_source_snippet(&snippet.parse.tree(), &js_file_source);
            }
        } else if !js_file_source.is_embedded_source() || is_svelte {
            builder.visit_non_source_snippet(&snippet.parse.tree(), &js_file_source);
        } else if js_file_source.as_embedding_kind().is_vue_setup() && !generic_names.is_empty() {
            builder.visit_vue_setup_generic_references(&snippet.parse.tree(), &generic_names);
        }
    }

    if let Some(html_file_source) = host_source.to_html_file_source()
        && html_file_source.supports_components()
    {
        let html_root: HtmlRoot = host_parse.tree();
        builder.visit_html_root(&html_root, &html_file_source);
    }

    Some(builder)
}

fn build_value_references(builder: &EmbeddedReferencesBuilder) -> Vec<EmbeddedValueReference> {
    builder
        .value_references
        .iter()
        .map(|(range, text)| EmbeddedValueReference {
            range: *range,
            text: text.clone(),
        })
        .collect()
}

fn build_type_references(builder: &EmbeddedReferencesBuilder) -> Vec<EmbeddedTypeReference> {
    builder
        .type_references
        .iter()
        .map(|(range, text)| EmbeddedTypeReference {
            range: *range,
            text: text.clone(),
        })
        .collect()
}

/// Returns the names declared by Vue `generic` and Svelte `generics`
/// attributes. An attribute that fails to parse declares no names.
fn generic_parameter_names<'a>(
    snippets: &'a [EmbeddedSnippet],
) -> impl Iterator<Item = JsSyntaxToken> + 'a {
    snippets
        .iter()
        .filter(|snippet| {
            snippet
                .file_source
                .to_js_file_source()
                .is_some_and(|source| source.is_generics_list())
        })
        .filter_map(|snippet| {
            let root = snippet.parse.tree::<AnyJsRoot>();
            match root.as_js_vue_generic_root()?.items().ok()? {
                AnyJsVueGenericTypeParameters::TsTypeParameterList(items) => Some(items),
                _ => None,
            }
        })
        .flat_map(|items| items.iter())
        .filter_map(|type_parameter| type_parameter.ok()?.name().ok()?.ident_token().ok())
}

fn block_kind_from_js_source(source: &JsFileSource) -> Option<EmbeddedBlockKind> {
    match source.as_embedding_kind() {
        JsEmbeddingKind::Svelte {
            embedding_kind: SvelteEmbeddingKind::SnippetSignature,
            ..
        } => Some(EmbeddedBlockKind::Svelte(SvelteBlockKind::Snippet)),
        JsEmbeddingKind::Svelte {
            embedding_kind: SvelteEmbeddingKind::LegacyConst,
            ..
        } => Some(EmbeddedBlockKind::Svelte(SvelteBlockKind::Const)),
        JsEmbeddingKind::Svelte {
            embedding_kind: SvelteEmbeddingKind::Declaration,
            ..
        } => Some(EmbeddedBlockKind::Svelte(SvelteBlockKind::Declaration)),
        _ => None,
    }
}

fn block_kind_for_snippet(root: &HtmlRoot, content_range: TextRange) -> Option<EmbeddedBlockKind> {
    for node in root.syntax().descendants() {
        let Some(block) = AnySvelteBlock::cast_ref(&node) else {
            continue;
        };
        if block.range().contains_range(content_range) {
            return Some(EmbeddedBlockKind::from(&block));
        }
    }
    None
}

fn is_script_element_snippet(root: &HtmlRoot, content_range: TextRange) -> bool {
    root.syntax().descendants().any(|node| {
        HtmlElement::cast_ref(&node).is_some_and(|element| {
            element.is_script_tag() && element.range().contains_range(content_range)
        })
    })
}

/// Returns whether the document has a `<script src="...">` block.
///
/// Vue single-file components can move a language block into a separate file
/// through the `src` attribute. Such a block has no inline content and thus no
/// embedded snippet, so any `<script setup>` binding or `directives` option it
/// defines is invisible to the visitor. Callers treat its presence as a reason
/// to mark the component's directive declarations as unknown.
fn has_external_script_element(root: &HtmlRoot) -> bool {
    root.syntax().descendants().any(|node| {
        if let Some(element) = HtmlElement::cast_ref(&node) {
            return element.is_script_tag() && element.find_attribute_by_name("src").is_some();
        }

        // `<script src="…" />` parses as a self-closing element, which has no
        // `is_script_tag` of its own because it has no opening element to read.
        HtmlSelfClosingElement::cast_ref(&node).is_some_and(|element| {
            element
                .tag_name()
                .is_some_and(|name| name.text().eq_ignore_ascii_case("script"))
                && element.find_attribute_by_name("src").is_some()
        })
    })
}

/// Whether a binding survives TypeScript compilation.
///
/// Every binding is recorded for cross-language reference checks, since a
/// template may legitimately reference a type. Only runtime bindings can back
/// a Vue custom directive, so the distinction decides whether a
/// `<script setup>` binding is also recorded as a directive declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BindingErasure {
    /// The binding exists in the compiled JavaScript.
    Runtime,
    /// The binding is erased by TypeScript: `type`, `interface`,
    /// `import type { X }`, or `import { type X }`.
    TypeOnly,
}

#[derive(Debug)]
struct EmbeddedBindingsBuilder {
    js_bindings: Vec<(TextRange, TokenText, Option<TokenText>)>,
    /// Runtime bindings declared at the top level of a Vue `<script setup>`
    /// block; see [`VueDirectiveDeclarations`].
    vue_setup_bindings: Vec<TokenText>,
    /// Keys of the `directives` option found in the component's options
    /// object; see [`VueDirectiveDeclarations`].
    vue_directive_option_names: Vec<TokenText>,
    /// Set when a Vue declaration site cannot be read statically, which
    /// turns unresolved directives into [`VueDirectiveResolution::Unknown`].
    ///
    /// [`VueDirectiveResolution::Unknown`]: crate::VueDirectiveResolution::Unknown
    has_unknown_vue_directive_options: bool,
    /// Whether the host document is a Vue single-file component. Only Vue
    /// scripts are inspected for a component options object.
    is_vue_source: bool,
    /// Whether the snippet being visited is a Vue `<script setup>` block, in
    /// which top-level bindings are exposed to the template. Nested scopes
    /// are visited for cross-language references but do not contribute
    /// directive declarations, because Vue does not expose them.
    is_vue_setup: bool,
}

impl EmbeddedBindingsBuilder {
    fn new() -> Self {
        Self {
            js_bindings: Vec::default(),
            vue_setup_bindings: Vec::default(),
            vue_directive_option_names: Vec::default(),
            has_unknown_vue_directive_options: false,
            is_vue_source: false,
            is_vue_setup: false,
        }
    }

    fn register_binding(&mut self, range: TextRange, text: TokenText) {
        self.push_binding(range, text, None, BindingErasure::Runtime);
    }

    fn register_type_only_binding(&mut self, range: TextRange, text: TokenText) {
        self.push_binding(range, text, None, BindingErasure::TypeOnly);
    }

    fn push_binding(
        &mut self,
        range: TextRange,
        text: TokenText,
        source: Option<TokenText>,
        erasure: BindingErasure,
    ) {
        if self.is_vue_setup && erasure == BindingErasure::Runtime {
            self.vue_setup_bindings.push(text.clone());
        }
        self.js_bindings.push((range, text, source));
    }

    fn visit_vue_html_root(&mut self, root: &HtmlRoot, snippets: &[EmbeddedSnippet]) {
        for node in root.syntax().descendants() {
            if let Some(value) = VueVForValue::cast_ref(&node) {
                self.visit_vue_v_for_value(&value);
            }

            let initializer = match AnyVueDirective::cast_ref(&node) {
                Some(AnyVueDirective::VueVSlotShorthandDirective(directive)) => {
                    directive.initializer()
                }
                Some(AnyVueDirective::VueDirective(directive))
                    if directive
                        .name_token()
                        .is_ok_and(|name| name.text_trimmed() == "v-slot") =>
                {
                    directive.initializer()
                }
                _ => None,
            };
            if let Some(initializer) = initializer
                && let Some(snippet) = snippets
                    .iter()
                    .find(|snippet| initializer.range().contains_range(snippet.content_range))
                && let Some(root) = snippet
                    .parse
                    .tree::<AnyJsRoot>()
                    .as_js_vue_slot_props_root()
            {
                self.visit_parameter_list_bindings(&root.parameters());
            }
        }

        for token in generic_parameter_names(snippets) {
            self.register_type_only_binding(token.text_trimmed_range(), token.token_text_trimmed());
        }
    }

    fn visit_svelte_html_root(&mut self, root: &HtmlRoot, snippets: &[EmbeddedSnippet]) {
        for node in root.syntax().descendants() {
            if let Some(AnySvelteBlock::SvelteEachBlock(each_block)) =
                AnySvelteBlock::cast_ref(&node)
                && let Ok(opening_block) = each_block.opening_block()
                && let Some(AnySvelteBlockItem::SvelteEachKeyedItem(keyed)) = opening_block.item()
                && let Some(index) = keyed.index()
                && let Ok(value) = index.value()
                && let Ok(token) = value.ident_token()
            {
                self.register_binding(token.text_trimmed_range(), token.token_text_trimmed());
            }
        }

        for token in generic_parameter_names(snippets) {
            self.register_type_only_binding(token.text_trimmed_range(), token.token_text_trimmed());
        }
    }

    fn visit_vue_v_for_value(&mut self, value: &VueVForValue) -> Option<()> {
        let binding = value.binding().ok()?;
        self.visit_vue_v_for_binding(&binding)
    }

    fn visit_vue_v_for_binding(&mut self, binding: &AnyVueVForBinding) -> Option<()> {
        match binding {
            AnyVueVForBinding::VueVForIdentifierBinding(binding) => {
                self.register_vue_v_for_identifier_binding(binding);
            }
            AnyVueVForBinding::VueVForTupleBinding(tuple) => {
                self.visit_vue_v_for_binding(&tuple.value().ok()?);
                if let Some(second) = tuple.second() {
                    self.visit_vue_v_for_binding(&second.binding().ok()?);
                }
                if let Some(third) = tuple.third() {
                    self.visit_vue_v_for_binding(&third.binding().ok()?);
                }
            }
            AnyVueVForBinding::AnyVueVForDestructuredBinding(binding) => {
                self.visit_vue_v_for_destructured_binding(binding);
            }
            AnyVueVForBinding::VueVForDefaultBinding(binding) => {
                self.visit_vue_v_for_binding(&binding.binding().ok()?);
            }
        }

        Some(())
    }

    fn visit_vue_v_for_destructured_binding(
        &mut self,
        binding: &AnyVueVForDestructuredBinding,
    ) -> Option<()> {
        let bindings = match binding {
            AnyVueVForDestructuredBinding::VueVForArrayBinding(binding) => binding.bindings(),
            AnyVueVForDestructuredBinding::VueVForObjectBinding(binding) => binding.bindings(),
        };

        for binding in bindings.iter().flatten() {
            self.visit_vue_v_for_binding_list_element(&binding);
        }

        Some(())
    }

    fn visit_vue_v_for_binding_list_element(
        &mut self,
        binding: &AnyVueVForBindingListElement,
    ) -> Option<()> {
        match binding {
            AnyVueVForBindingListElement::VueVForIdentifierBinding(binding) => {
                self.register_vue_v_for_identifier_binding(binding);
            }
            AnyVueVForBindingListElement::VueVForObjectPropertyBinding(binding) => {
                self.visit_vue_v_for_binding(&binding.binding().ok()?);
            }
            AnyVueVForBindingListElement::VueVForRestBinding(binding) => {
                self.register_vue_v_for_identifier_binding(&binding.binding().ok()?);
            }
            AnyVueVForBindingListElement::AnyVueVForDestructuredBinding(binding) => {
                self.visit_vue_v_for_destructured_binding(binding);
            }
            AnyVueVForBindingListElement::VueVForDefaultBinding(binding) => {
                self.visit_vue_v_for_binding(&binding.binding().ok()?);
            }
        }

        Some(())
    }

    fn register_vue_v_for_identifier_binding(
        &mut self,
        binding: &VueVForIdentifierBinding,
    ) -> Option<()> {
        let token = binding.name_token().ok()?;
        self.register_binding(token.text_trimmed_range(), token.token_text_trimmed());
        Some(())
    }

    fn visit_js_source_snippet(
        &mut self,
        root: &AnyJsRoot,
        host_file_source: &HtmlFileSource,
        js_file_source: &JsFileSource,
        embed_block_kind: Option<&EmbeddedBlockKind>,
    ) {
        let previous_is_vue_source = self.is_vue_source;
        let previous_is_vue_setup = self.is_vue_setup;
        self.is_vue_source = host_file_source.is_vue();
        self.is_vue_setup = self.is_vue_source && js_file_source.as_embedding_kind().is_vue_setup();

        let kinds = JsModuleItemList::KIND_SET
            .union(JsCallExpression::KIND_SET)
            .union(JsSvelteSnippetRoot::KIND_SET)
            .union(JsSvelteEachBindingRoot::KIND_SET)
            .union(JsSvelteLegacyConstRoot::KIND_SET)
            .union(JsSvelteDeclarationRoot::KIND_SET);

        for event in root.syntax().preorder_of_kinds(kinds) {
            match event {
                WalkEvent::Enter(node) => {
                    if let Some(module_item) = JsModuleItemList::cast_ref(&node) {
                        self.visit_module_item_list(module_item);
                    } else if let Some(expr) = JsCallExpression::cast_ref(&node) {
                        match host_file_source.variant() {
                            HtmlVariant::Standard(_) | HtmlVariant::Astro => {}
                            HtmlVariant::Vue => {
                                self.visit_define_props_call(&expr);
                            }
                            HtmlVariant::Svelte => {
                                self.visit_svelte_block_call_expressions(&expr, embed_block_kind);
                            }
                            // TODO: Angular support
                            HtmlVariant::Angular => {}
                        }
                    } else if let Some(root) = JsSvelteSnippetRoot::cast_ref(&node)
                        && host_file_source.is_svelte()
                    {
                        self.visit_svelte_snippet_declaration(&root, embed_block_kind);
                    } else if let Some(root) = JsSvelteEachBindingRoot::cast_ref(&node)
                        && host_file_source.is_svelte()
                    {
                        self.visit_svelte_each_binding(&root);
                    } else if let Some(root) = JsSvelteDeclarationRoot::cast_ref(&node)
                        && host_file_source.is_svelte()
                    {
                        self.visit_svelte_declaration(&root, embed_block_kind);
                    } else if let Some(root) = JsSvelteLegacyConstRoot::cast_ref(&node)
                        && host_file_source.is_svelte()
                    {
                        self.visit_svelte_legacy_const_declaration(&root, embed_block_kind);
                    }
                }
                WalkEvent::Leave(_) => {}
            }
        }

        self.is_vue_source = previous_is_vue_source;
        self.is_vue_setup = previous_is_vue_setup;
    }

    fn visit_svelte_snippet_declaration(
        &mut self,
        root: &JsSvelteSnippetRoot,
        embed_block_kind: Option<&EmbeddedBlockKind>,
    ) -> Option<()> {
        let EmbeddedBlockKind::Svelte(SvelteBlockKind::Snippet) = embed_block_kind? else {
            return None;
        };

        if let Ok(name) = root.name()
            && let Some(name) = name.as_js_identifier_binding()
            && let Ok(token) = name.name_token()
        {
            self.register_binding(token.text_trimmed_range(), token.token_text_trimmed());
        }

        if let Ok(parameters) = root.parameters()
            && let Some(parameters) = parameters.as_js_parameters()
        {
            for param in parameters.items().iter().flatten() {
                if let Some(formal) = param
                    .as_any_js_formal_parameter()
                    .and_then(|fp| fp.as_js_formal_parameter())
                    && let Ok(binding) = formal.binding()
                {
                    self.visit_any_js_binding_pattern(&binding);
                }
            }
        }

        None
    }

    fn visit_svelte_each_binding(&mut self, root: &JsSvelteEachBindingRoot) -> Option<()> {
        self.visit_any_js_binding_pattern(&root.context().ok()?)?;
        if let Some(index) = root.index() {
            self.register_js_binding(index.binding())?;
        }
        Some(())
    }

    fn visit_parameter_list_bindings(&mut self, parameters: &JsParameterList) {
        for parameter in parameters.iter().flatten() {
            let binding = match parameter {
                AnyJsParameter::AnyJsFormalParameter(parameter) => parameter
                    .as_js_formal_parameter()
                    .and_then(|parameter| parameter.binding().ok()),
                AnyJsParameter::JsRestParameter(parameter) => parameter.binding().ok(),
                AnyJsParameter::TsThisParameter(_) => None,
            };
            if let Some(binding) = binding {
                self.visit_any_js_binding_pattern(&binding);
            }
        }
    }

    fn visit_svelte_declaration(
        &mut self,
        root: &JsSvelteDeclarationRoot,
        embed_block_kind: Option<&EmbeddedBlockKind>,
    ) -> Option<()> {
        let EmbeddedBlockKind::Svelte(SvelteBlockKind::Declaration) = embed_block_kind? else {
            return None;
        };

        let declaration = root.declaration().ok()?;
        let declaration = declaration.as_js_variable_declaration()?;
        for declarator in declaration.declarators().iter().flatten() {
            self.visit_any_js_binding_pattern(&declarator.id().ok()?)?;
        }

        Some(())
    }

    fn visit_svelte_legacy_const_declaration(
        &mut self,
        root: &JsSvelteLegacyConstRoot,
        embed_block_kind: Option<&EmbeddedBlockKind>,
    ) -> Option<()> {
        let EmbeddedBlockKind::Svelte(SvelteBlockKind::Const) = embed_block_kind? else {
            return None;
        };
        let declarator = root.declarator().ok()?;
        let declarator = declarator.as_js_variable_declarator()?;
        self.visit_any_js_binding_pattern(&declarator.id().ok()?)
    }

    fn visit_svelte_block_call_expressions(
        &mut self,
        call_expression: &JsCallExpression,
        embed_block_kind: Option<&EmbeddedBlockKind>,
    ) -> Option<()> {
        let embed_block_kind = embed_block_kind?;
        match embed_block_kind {
            EmbeddedBlockKind::Svelte(svelte) => match svelte {
                SvelteBlockKind::Render => {
                    let callee = call_expression.callee().ok()?;
                    let ident = callee.as_js_identifier_expression()?;
                    let token = ident.name().ok()?.value_token().ok()?;
                    self.register_binding(token.text_trimmed_range(), token.token_text_trimmed())
                }
                SvelteBlockKind::Snippet => {
                    let callee = call_expression.callee().ok()?;
                    let ident = callee.as_js_identifier_expression()?;
                    let token = ident.name().ok()?.value_token().ok()?;
                    self.register_binding(token.text_trimmed_range(), token.token_text_trimmed());

                    let arguments = call_expression.arguments().ok()?;

                    for argument in arguments.args().iter().flatten() {
                        match argument {
                            AnyJsCallArgument::AnyJsExpression(expr) => {
                                self.visit_expression_bindings(&expr);
                            }
                            AnyJsCallArgument::JsSpread(spread) => {
                                let expr = spread.argument().ok()?;
                                self.visit_expression_bindings(&expr);
                            }
                        }
                    }
                }
                SvelteBlockKind::Const | SvelteBlockKind::Declaration => {}
            },
            EmbeddedBlockKind::Neutral => return None,
        }

        None
    }

    fn visit_expression_bindings(&mut self, expression: &AnyJsExpression) -> Option<()> {
        match expression {
            AnyJsExpression::JsIdentifierExpression(ident) => {
                let token = ident.name().ok()?.value_token().ok()?;
                self.register_binding(token.text_trimmed_range(), token.token_text_trimmed());
            }
            AnyJsExpression::JsObjectExpression(object) => {
                for member in object.members().iter().flatten() {
                    match member {
                        AnyJsObjectMember::JsShorthandPropertyObjectMember(prop) => {
                            let token = prop.name().ok()?.value_token().ok()?;
                            self.register_binding(
                                token.text_trimmed_range(),
                                token.token_text_trimmed(),
                            );
                        }
                        AnyJsObjectMember::JsPropertyObjectMember(prop) => {
                            let value = prop.value().ok()?;
                            self.visit_expression_bindings(&value);
                        }
                        AnyJsObjectMember::JsSpread(spread) => {
                            let argument = spread.argument().ok()?;
                            self.visit_expression_bindings(&argument);
                        }
                        AnyJsObjectMember::JsBogusMember(_)
                        | AnyJsObjectMember::JsGetterObjectMember(_)
                        | AnyJsObjectMember::JsMetavariable(_)
                        | AnyJsObjectMember::JsMethodObjectMember(_)
                        | AnyJsObjectMember::JsSetterObjectMember(_) => {}
                    }
                }
            }
            AnyJsExpression::JsArrayExpression(array) => {
                for element in array.elements().iter().flatten() {
                    match element {
                        AnyJsArrayElement::AnyJsExpression(expr) => {
                            self.visit_expression_bindings(&expr);
                        }
                        AnyJsArrayElement::JsSpread(spread) => {
                            let argument = spread.argument().ok()?;
                            self.visit_expression_bindings(&argument);
                        }
                        AnyJsArrayElement::JsArrayHole(_) => {}
                    }
                }
            }
            AnyJsExpression::JsAssignmentExpression(assign) => {
                let left = assign.left().ok()?;
                self.visit_svelte_assignment_pattern(left);
            }
            _ => {}
        }

        None
    }

    fn visit_svelte_assignment_pattern(&mut self, pattern: AnyJsAssignmentPattern) -> Option<()> {
        let mut queue: VecDeque<AnyJsAssignmentPattern> = VecDeque::new();
        queue.push_back(pattern);

        while let Some(current) = queue.pop_front() {
            self.process_svelte_assignment_pattern_step(current, &mut queue);
        }

        Some(())
    }

    fn process_svelte_assignment_pattern_step(
        &mut self,
        current: AnyJsAssignmentPattern,
        queue: &mut VecDeque<AnyJsAssignmentPattern>,
    ) -> Option<()> {
        match current {
            AnyJsAssignmentPattern::AnyJsAssignment(assignment) => {
                let ident = assignment.as_js_identifier_assignment()?;
                let token = ident.name_token().ok()?;
                self.register_binding(token.text_trimmed_range(), token.token_text_trimmed());
            }
            AnyJsAssignmentPattern::JsObjectAssignmentPattern(object) => {
                for member in object.properties().iter().flatten() {
                    self.process_svelte_object_assignment_member(member, queue);
                }
            }
            AnyJsAssignmentPattern::JsArrayAssignmentPattern(array) => {
                for element in array.elements().iter().flatten() {
                    self.process_svelte_array_assignment_element(element, queue);
                }
            }
        }
        Some(())
    }

    fn process_svelte_object_assignment_member(
        &mut self,
        member: AnyJsObjectAssignmentPatternMember,
        queue: &mut VecDeque<AnyJsAssignmentPattern>,
    ) -> Option<()> {
        match member {
            AnyJsObjectAssignmentPatternMember::JsObjectAssignmentPatternProperty(prop) => {
                let inner = prop.pattern().ok()?;
                queue.push_back(inner);
            }
            AnyJsObjectAssignmentPatternMember::JsObjectAssignmentPatternShorthandProperty(
                prop,
            ) => {
                let identifier = prop.identifier().ok()?;
                let token = identifier.name_token().ok()?;
                self.register_binding(token.text_trimmed_range(), token.token_text_trimmed());
            }
            AnyJsObjectAssignmentPatternMember::JsObjectAssignmentPatternRest(rest) => {
                let target = rest.target().ok()?;
                let ident = target.as_js_identifier_assignment()?;
                let token = ident.name_token().ok()?;
                self.register_binding(token.text_trimmed_range(), token.token_text_trimmed());
            }
            AnyJsObjectAssignmentPatternMember::JsBogusAssignment(_) => {}
        }
        Some(())
    }

    fn process_svelte_array_assignment_element(
        &mut self,
        element: AnyJsArrayAssignmentPatternElement,
        queue: &mut VecDeque<AnyJsAssignmentPattern>,
    ) -> Option<()> {
        match element {
            AnyJsArrayAssignmentPatternElement::JsArrayAssignmentPatternElement(el) => {
                let inner = el.pattern().ok()?;
                queue.push_back(inner);
            }
            AnyJsArrayAssignmentPatternElement::JsArrayAssignmentPatternRestElement(rest) => {
                let inner = rest.pattern().ok()?;
                queue.push_back(inner);
            }
            AnyJsArrayAssignmentPatternElement::JsArrayHole(_) => {}
        }
        Some(())
    }

    fn visit_module_item_list(&mut self, list: JsModuleItemList) {
        for item in list {
            match item {
                AnyJsModuleItem::AnyJsStatement(statement) => match statement {
                    AnyJsStatement::JsVariableStatement(variable_statement) => {
                        self.visit_js_variable_statement(variable_statement.clone());
                    }
                    AnyJsStatement::JsExpressionStatement(expr_statement) => {
                        self.visit_js_expression_statement(expr_statement.clone());
                    }
                    AnyJsStatement::JsFunctionDeclaration(decl) => {
                        self.register_js_binding(decl.id());
                    }
                    AnyJsStatement::JsClassDeclaration(decl) => {
                        self.register_js_binding(decl.id());
                    }
                    AnyJsStatement::TsEnumDeclaration(decl) => {
                        self.register_js_binding(decl.id());
                    }
                    AnyJsStatement::TsInterfaceDeclaration(decl) => {
                        self.register_ts_identifier_binding(decl.id());
                    }
                    AnyJsStatement::TsTypeAliasDeclaration(decl) => {
                        self.register_ts_identifier_binding(decl.binding_identifier());
                    }
                    AnyJsStatement::TsDeclareFunctionDeclaration(decl) => {
                        self.register_js_binding(decl.id());
                    }
                    _ => {}
                },
                AnyJsModuleItem::JsExport(export) => {
                    self.visit_js_export(export);
                }
                AnyJsModuleItem::JsImport(import) => {
                    self.visit_js_import(import);
                }
            }
        }
    }

    fn visit_js_import(&mut self, import: JsImport) -> Option<()> {
        let clause = import.import_clause().ok()?;
        // `import type { X }` marks the whole clause; `import { type X }` marks the
        // single specifier. Either way the binding is erased before the code runs.
        let clause_erasure = if clause.type_token().is_some() {
            BindingErasure::TypeOnly
        } else {
            BindingErasure::Runtime
        };
        if let Some(named_specifiers) = clause.named_specifiers() {
            for specifier in named_specifiers.specifiers().iter().flatten() {
                let Some(local_name) = specifier.local_name() else {
                    continue;
                };
                let Some(local_name) = local_name.as_js_identifier_binding() else {
                    continue;
                };
                let Ok(local_name) = local_name.name_token() else {
                    continue;
                };
                let erasure = if specifier.type_token().is_some() {
                    BindingErasure::TypeOnly
                } else {
                    clause_erasure
                };
                self.push_binding(
                    local_name.text_trimmed_range(),
                    local_name.token_text_trimmed(),
                    None,
                    erasure,
                );
            }
        }

        if let Some(default_specifiers) = clause.default_specifiers() {
            let local_name = default_specifiers.local_name().ok()?;
            let local_name = local_name.as_js_identifier_binding()?;
            let local_name = local_name.name_token().ok()?;
            self.push_binding(
                local_name.text_trimmed_range(),
                local_name.token_text_trimmed(),
                None,
                clause_erasure,
            );
        }

        if let Some(this_import) = clause.as_js_import_default_clause() {
            let name = this_import.default_specifier().ok()?;
            let name = name.local_name().ok()?;
            let name = name.as_js_identifier_binding()?;
            let name = name.name_token().ok()?;
            let source = import.source_text().ok()?;

            self.push_binding(
                name.text_trimmed_range(),
                name.token_text_trimmed(),
                Some(source),
                clause_erasure,
            );
        }

        if let Some(this_import) = clause.as_js_import_namespace_clause() {
            let specifier = this_import.namespace_specifier().ok()?;
            let name = specifier.local_name().ok()?;
            let name = name.as_js_identifier_binding()?;
            let name = name.name_token().ok()?;
            let source = import.source_text().ok()?;

            self.push_binding(
                name.text_trimmed_range(),
                name.token_text_trimmed(),
                Some(source),
                clause_erasure,
            );
        }

        Some(())
    }

    fn visit_js_export(&mut self, export: JsExport) -> Option<()> {
        let clause = export.export_clause().ok()?;

        // `export const foo = ...`, `export function foo() {}`, etc. declare a
        // binding just like their non-exported counterparts. This matters for
        // Svelte's `<script module>` and Vue's non-`setup` `<script>`, whose
        // top-level bindings (exported or not) are visible from sibling
        // script blocks.
        if let Some(declaration_clause) = clause.as_any_js_declaration_clause() {
            self.register_exported_declaration(declaration_clause);
        }

        if self.is_vue_source && !self.is_vue_setup {
            if let Some(default_clause) = clause.as_js_export_default_expression_clause() {
                if let Ok(expression) = default_clause.expression() {
                    self.visit_vue_default_export(&expression);
                } else {
                    self.has_unknown_vue_directive_options = true;
                }
            } else if has_non_expression_default_export(&clause) {
                self.has_unknown_vue_directive_options = true;
            }
        }
        let default_clause = clause.as_js_export_default_expression_clause()?;
        let expression = default_clause.expression().ok()?;
        let object_expr = expression.as_js_object_expression()?;

        for member in object_expr.members() {
            let props_value = if let Ok(AnyJsObjectMember::JsPropertyObjectMember(prop)) = member
                && let Ok(name) = prop.name()
                && name.name().as_deref() == Some("props")
                && let Ok(props_value) = prop.value()
            {
                props_value
            } else {
                continue;
            };

            match props_value {
                AnyJsExpression::JsObjectExpression(props_object) => {
                    for props_member in props_object.members() {
                        let Ok(AnyJsObjectMember::JsPropertyObjectMember(prop_entry)) =
                            props_member
                        else {
                            continue;
                        };
                        if let Ok(prop_name) = prop_entry.name()
                            && let Some(literal_name) = prop_name.as_js_literal_member_name()
                            && let Ok(token) = literal_name.value()
                        {
                            self.register_binding(
                                token.text_trimmed_range(),
                                token.token_text_trimmed(),
                            );
                        }
                    }
                }
                AnyJsExpression::JsArrayExpression(props_array) => {
                    use biome_js_syntax::{AnyJsArrayElement, AnyJsLiteralExpression};
                    for element in props_array.elements() {
                        let Ok(AnyJsArrayElement::AnyJsExpression(
                            AnyJsExpression::AnyJsLiteralExpression(
                                AnyJsLiteralExpression::JsStringLiteralExpression(string_lit),
                            ),
                        )) = element
                        else {
                            continue;
                        };
                        if let Ok(inner) = string_lit.inner_string_text() {
                            self.register_binding(string_lit.range(), inner);
                        }
                    }
                }
                _ => {}
            }
        }

        Some(())
    }

    /// Reads the component options passed to `defineOptions(...)` inside
    /// `<script setup>`, which is where such a component declares its
    /// `directives` option.
    fn visit_define_options_call(&mut self, call_expression: &JsCallExpression) {
        let Ok(callee) = call_expression.callee() else {
            return;
        };
        if callee.syntax().text_trimmed() != "defineOptions" {
            return;
        }

        let Some(Ok(argument)) = call_expression
            .arguments()
            .ok()
            .and_then(|args| args.args().first())
        else {
            self.has_unknown_vue_directive_options = true;
            return;
        };
        let Some(expression) = argument.as_any_js_expression() else {
            self.has_unknown_vue_directive_options = true;
            return;
        };
        let Some(object) = expression
            .clone()
            .inner_expression()
            .and_then(|expression| expression.as_js_object_expression().cloned())
        else {
            self.has_unknown_vue_directive_options = true;
            return;
        };

        self.visit_vue_options_object(&object);
    }

    /// Reads the component options out of `export default <expression>`.
    ///
    /// Only an object literal, or a `defineComponent(...)` call whose last
    /// argument is an object literal, can be inspected. Anything else marks
    /// the directive options as unknown.
    fn visit_vue_default_export(&mut self, expression: &AnyJsExpression) {
        let Some(expression) = expression.clone().inner_expression() else {
            self.has_unknown_vue_directive_options = true;
            return;
        };

        match expression {
            AnyJsExpression::JsObjectExpression(object) => self.visit_vue_options_object(&object),
            AnyJsExpression::JsCallExpression(call) => {
                let Ok(callee) = call.callee() else {
                    self.has_unknown_vue_directive_options = true;
                    return;
                };
                if callee.syntax().text_trimmed() != "defineComponent" {
                    self.has_unknown_vue_directive_options = true;
                    return;
                }
                let Some(Ok(argument)) = call
                    .arguments()
                    .ok()
                    .and_then(|arguments| arguments.args().last())
                else {
                    self.has_unknown_vue_directive_options = true;
                    return;
                };
                let Some(expression) = argument.as_any_js_expression() else {
                    self.has_unknown_vue_directive_options = true;
                    return;
                };
                let Some(object) = expression
                    .clone()
                    .inner_expression()
                    .and_then(|expression| expression.as_js_object_expression().cloned())
                else {
                    self.has_unknown_vue_directive_options = true;
                    return;
                };
                self.visit_vue_options_object(&object);
            }
            _ => self.has_unknown_vue_directive_options = true,
        }
    }

    /// Reads the `directives` member of a component options object.
    ///
    /// `extends` and `mixins` pull directives from other modules, so their
    /// presence marks the options as unknown. So does a `directives` value
    /// that is not an object literal, since its keys cannot be enumerated.
    fn visit_vue_options_object(&mut self, object: &biome_js_syntax::JsObjectExpression) {
        for member in object.members().iter().flatten() {
            let Some(name) = member.name() else {
                self.has_unknown_vue_directive_options = true;
                continue;
            };

            match name.text() {
                "directives" => {
                    let AnyJsObjectMember::JsPropertyObjectMember(property) = member else {
                        self.has_unknown_vue_directive_options = true;
                        continue;
                    };
                    let Ok(value) = property.value() else {
                        self.has_unknown_vue_directive_options = true;
                        continue;
                    };
                    let Some(registry) = value
                        .inner_expression()
                        .and_then(|expression| expression.as_js_object_expression().cloned())
                    else {
                        self.has_unknown_vue_directive_options = true;
                        continue;
                    };
                    self.visit_vue_directive_registry(&registry);
                }
                "extends" | "mixins" => self.has_unknown_vue_directive_options = true,
                _ => {}
            }
        }
    }

    /// Records every statically named key of a `directives` object literal.
    ///
    /// A computed key with a literal value, such as `["focus"]`, has a static
    /// name. A spread or a computed key built from an expression does not,
    /// and marks the options as unknown because the registry may contain
    /// names that are not listed.
    fn visit_vue_directive_registry(&mut self, registry: &biome_js_syntax::JsObjectExpression) {
        for member in registry.members().iter().flatten() {
            let Some(name) = member.name() else {
                self.has_unknown_vue_directive_options = true;
                continue;
            };
            self.vue_directive_option_names.push(name);
        }
    }

    fn register_exported_declaration(
        &mut self,
        declaration: &AnyJsDeclarationClause,
    ) -> Option<()> {
        match declaration {
            AnyJsDeclarationClause::JsVariableDeclarationClause(clause) => {
                for declarator in clause.declaration().ok()?.declarators().iter().flatten() {
                    let id = declarator.id().ok()?;
                    self.visit_any_js_binding_pattern(&id)?;
                }
            }
            AnyJsDeclarationClause::JsFunctionDeclaration(decl) => {
                self.register_js_binding(decl.id());
            }
            AnyJsDeclarationClause::JsClassDeclaration(decl) => {
                self.register_js_binding(decl.id());
            }
            AnyJsDeclarationClause::TsEnumDeclaration(decl) => {
                self.register_js_binding(decl.id());
            }
            AnyJsDeclarationClause::TsInterfaceDeclaration(decl) => {
                self.register_ts_identifier_binding(decl.id());
            }
            AnyJsDeclarationClause::TsTypeAliasDeclaration(decl) => {
                self.register_ts_identifier_binding(decl.binding_identifier());
            }
            AnyJsDeclarationClause::TsDeclareFunctionDeclaration(decl) => {
                self.register_js_binding(decl.id());
            }
            _ => {}
        }
        Some(())
    }

    fn register_js_binding(
        &mut self,
        result: biome_rowan::SyntaxResult<biome_js_syntax::AnyJsBinding>,
    ) -> Option<()> {
        let binding = result.ok()?;
        let identifier = binding.as_js_identifier_binding()?;
        let token = identifier.name_token().ok()?;
        self.register_binding(token.text_trimmed_range(), token.token_text_trimmed());
        Some(())
    }

    fn register_ts_identifier_binding(
        &mut self,
        result: biome_rowan::SyntaxResult<AnyTsIdentifierBinding>,
    ) -> Option<()> {
        let binding = result.ok()?;
        let identifier = binding.as_ts_identifier_binding()?;
        let token = identifier.name_token().ok()?;
        self.register_type_only_binding(token.text_trimmed_range(), token.token_text_trimmed());
        Some(())
    }

    fn visit_js_variable_statement(&mut self, statement: JsVariableStatement) -> Option<()> {
        let declaration = statement.declaration().ok()?;
        for declarator in declaration.declarators().iter().flatten() {
            if let Some(initializer) = declarator.initializer()
                && let Ok(AnyJsExpression::JsCallExpression(call)) = initializer.expression()
            {
                self.visit_define_props_call(&call);
            }

            let id = declarator.id().ok()?;
            self.visit_any_js_binding_pattern(&id)?;
        }

        Some(())
    }

    fn visit_any_js_binding_pattern(&mut self, binding: &AnyJsBindingPattern) -> Option<()> {
        match binding {
            AnyJsBindingPattern::AnyJsBinding(binding) => {
                let identifier = binding.as_js_identifier_binding()?;
                let token = identifier.name_token().ok()?;
                self.register_binding(token.text_trimmed_range(), token.token_text_trimmed());
            }
            AnyJsBindingPattern::JsArrayBindingPattern(array_binding_pattern) => {
                for element in array_binding_pattern.elements().iter().flatten() {
                    match element {
                        AnyJsArrayBindingPatternElement::JsArrayBindingPatternElement(element) => {
                            self.track_any_js_binding_pattern(VecDeque::from([element
                                .pattern()
                                .ok()?]))?;
                        }
                        AnyJsArrayBindingPatternElement::JsArrayBindingPatternRestElement(rest) => {
                            self.track_any_js_binding_pattern(VecDeque::from([rest
                                .pattern()
                                .ok()?]))?;
                        }
                        AnyJsArrayBindingPatternElement::JsArrayHole(_) => {}
                    }
                }
            }
            AnyJsBindingPattern::JsObjectBindingPattern(object_binding_pattern) => {
                for property in object_binding_pattern.properties().iter().flatten() {
                    self.visit_object_binding_pattern_member(property)?;
                }
            }
        }

        Some(())
    }

    fn visit_js_expression_statement(&mut self, statement: biome_js_syntax::JsExpressionStatement) {
        let Ok(AnyJsExpression::JsCallExpression(call_expression)) = statement.expression() else {
            return;
        };
        self.visit_define_props_call(&call_expression);
        if self.is_vue_setup {
            self.visit_define_options_call(&call_expression);
        }
    }

    fn visit_define_props_call(&mut self, call_expression: &JsCallExpression) {
        let Ok(callee) = call_expression.callee() else {
            return;
        };

        let callee_text = callee.syntax().text_trimmed();
        if callee_text != "defineProps" {
            return;
        }

        if let Some(type_arguments) = call_expression.type_arguments()
            && let Some(Ok(AnyTsType::TsObjectType(object_type))) =
                type_arguments.ts_type_argument_list().iter().next()
        {
            for member in object_type.members() {
                if let biome_js_syntax::AnyTsTypeMember::TsPropertySignatureTypeMember(property) =
                    member
                    && let Ok(name) = property.name()
                    && let Some(literal_name) = name.as_js_literal_member_name()
                    && let Ok(value) = literal_name.value()
                {
                    self.register_binding(value.text_trimmed_range(), value.token_text_trimmed());
                }
            }
            return;
        }

        let Ok(arguments) = call_expression.arguments() else {
            return;
        };
        let Some(Ok(first_arg)) = arguments.args().iter().next() else {
            return;
        };
        let Some(first_expr) = first_arg.as_any_js_expression() else {
            return;
        };

        match first_expr {
            AnyJsExpression::JsObjectExpression(obj) => {
                for member in obj.members() {
                    let Ok(AnyJsObjectMember::JsPropertyObjectMember(prop)) = member else {
                        continue;
                    };
                    if let Ok(name) = prop.name()
                        && let Some(literal_name) = name.as_js_literal_member_name()
                        && let Ok(token) = literal_name.value()
                    {
                        self.register_binding(
                            token.text_trimmed_range(),
                            token.token_text_trimmed(),
                        );
                    }
                }
            }
            AnyJsExpression::JsArrayExpression(arr) => {
                use biome_js_syntax::{AnyJsArrayElement, AnyJsLiteralExpression};
                for element in arr.elements() {
                    let Ok(AnyJsArrayElement::AnyJsExpression(
                        AnyJsExpression::AnyJsLiteralExpression(
                            AnyJsLiteralExpression::JsStringLiteralExpression(string_lit),
                        ),
                    )) = element
                    else {
                        continue;
                    };
                    if let Ok(inner) = string_lit.inner_string_text() {
                        self.register_binding(string_lit.range(), inner);
                    }
                }
            }
            _ => {}
        }
    }

    fn visit_object_binding_pattern_member(
        &mut self,
        property: AnyJsObjectBindingPatternMember,
    ) -> Option<()> {
        match property {
            AnyJsObjectBindingPatternMember::JsBogusBinding(_) => {}
            AnyJsObjectBindingPatternMember::JsMetavariable(_) => {}
            AnyJsObjectBindingPatternMember::JsObjectBindingPatternProperty(property) => {
                self.track_any_js_binding_pattern(VecDeque::from([property.pattern().ok()?]))?;
            }
            AnyJsObjectBindingPatternMember::JsObjectBindingPatternRest(rest) => {
                let binding = rest.binding().ok()?;
                let binding = binding.as_js_identifier_binding()?;
                let token = binding.name_token().ok()?;
                self.register_binding(token.text_trimmed_range(), token.token_text_trimmed());
            }
            AnyJsObjectBindingPatternMember::JsObjectBindingPatternShorthandProperty(property) => {
                let identifier = property.identifier().ok()?;
                let identifier = identifier.as_js_identifier_binding()?;
                let token = identifier.name_token().ok()?;
                self.register_binding(token.text_trimmed_range(), token.token_text_trimmed());
            }
        }

        Some(())
    }

    fn track_any_js_binding_pattern(
        &mut self,
        mut queue: VecDeque<AnyJsBindingPattern>,
    ) -> Option<()> {
        while let Some(pattern) = queue.pop_front() {
            match pattern {
                AnyJsBindingPattern::AnyJsBinding(binding) => {
                    let identifier = binding.as_js_identifier_binding()?;
                    let token = identifier.name_token().ok()?;
                    self.register_binding(token.text_trimmed_range(), token.token_text_trimmed());
                }
                AnyJsBindingPattern::JsArrayBindingPattern(binding_pattern) => {
                    for element in binding_pattern.elements().iter().flatten() {
                        match element {
                            AnyJsArrayBindingPatternElement::JsArrayBindingPatternElement(
                                element,
                            ) => {
                                let pattern = element.pattern().ok()?;
                                queue.push_back(pattern);
                            }
                            AnyJsArrayBindingPatternElement::JsArrayBindingPatternRestElement(
                                rest_element,
                            ) => {
                                let pattern = rest_element.pattern().ok()?;
                                queue.push_back(pattern);
                            }
                            AnyJsArrayBindingPatternElement::JsArrayHole(_) => {}
                        }
                    }
                }
                AnyJsBindingPattern::JsObjectBindingPattern(object) => {
                    for property in object.properties().iter().flatten() {
                        self.visit_object_binding_pattern_member(property)?;
                    }
                }
            }
        }

        Some(())
    }
}

/// Returns whether `clause` exports a default binding through a form other
/// than `export default <expression>`: a declaration (`export default class`),
/// a renamed specifier (`export { options as default }`), or a re-export
/// (`export { default } from "./options"`).
///
/// A Vue component whose options arrive this way cannot be inspected, since
/// the options object is not written in the export itself.
fn has_non_expression_default_export(clause: &AnyJsExportClause) -> bool {
    match clause {
        AnyJsExportClause::JsExportDefaultDeclarationClause(_) => true,
        AnyJsExportClause::JsExportNamedClause(clause) => {
            clause.specifiers().iter().any(|specifier| {
                let Ok(specifier) = specifier else {
                    return false;
                };
                specifier
                    .as_js_export_named_specifier()
                    .and_then(|specifier| specifier.exported_name().ok())
                    .is_some_and(|name| name.is_default())
            })
        }
        AnyJsExportClause::JsExportNamedFromClause(clause) => {
            clause.specifiers().iter().any(|specifier| {
                let Ok(specifier) = specifier else {
                    return false;
                };
                // `export { options as default } from "…"` renames the export, while
                // `export { default } from "…"` re-exports under the source name.
                let exported_name = match specifier.export_as() {
                    Some(export_as) => export_as.exported_name().ok(),
                    None => specifier.source_name().ok(),
                };
                exported_name.is_some_and(|name| name.is_default())
            })
        }
        AnyJsExportClause::AnyJsDeclarationClause(_)
        | AnyJsExportClause::JsExportDefaultExpressionClause(_)
        | AnyJsExportClause::JsExportFromClause(_)
        | AnyJsExportClause::TsExportAsNamespaceClause(_)
        | AnyJsExportClause::TsExportAssignmentClause(_)
        | AnyJsExportClause::TsExportDeclareClause(_) => false,
    }
}

#[derive(Debug)]
struct EmbeddedReferencesBuilder {
    value_references: Vec<(TextRange, TokenText)>,
    type_references: Vec<(TextRange, TokenText)>,
}

impl EmbeddedReferencesBuilder {
    fn new() -> Self {
        Self {
            value_references: Vec::default(),
            type_references: Vec::default(),
        }
    }

    fn register_reference(&mut self, range: TextRange, text: TokenText) {
        self.value_references.push((range, text));
    }

    fn register_type_reference(&mut self, range: TextRange, text: TokenText) {
        self.type_references.push((range, text));
    }

    fn visit_non_source_snippet(&mut self, root: &AnyJsRoot, file_source: &JsFileSource) {
        let kinds = JsxReferenceIdentifier::KIND_SET
            .union(JsReferenceIdentifier::KIND_SET)
            .union(JsIdentifierAssignment::KIND_SET)
            .union(JsStaticMemberExpression::KIND_SET);

        for event in root.syntax().preorder_of_kinds(kinds) {
            match event {
                WalkEvent::Enter(node) => {
                    if let Some(reference) = JsxReferenceIdentifier::cast_ref(&node) {
                        self.visit_jsx_reference_identifier(reference);
                    } else if let Some(reference) = JsReferenceIdentifier::cast_ref(&node) {
                        self.visit_reference_identifier(reference);
                    } else if let Some(assignment) = JsIdentifierAssignment::cast_ref(&node)
                        && matches!(file_source.as_embedding_kind(), JsEmbeddingKind::Vue { .. })
                    {
                        self.visit_identifier_assignment(assignment);
                    } else if let Some(member) = JsStaticMemberExpression::cast_ref(&node) {
                        self.visit_static_member_expression(member);
                    }
                }
                WalkEvent::Leave(_) => {}
            }
        }
    }

    /// Registers the type references of a Vue `<script setup>` that refer to one of the
    /// `generic_names` declared by its `generic` attribute.
    fn visit_vue_setup_generic_references(
        &mut self,
        root: &AnyJsRoot,
        generic_names: &[TokenText],
    ) {
        for node in root.syntax().descendants() {
            if let Some(reference) = JsReferenceIdentifier::cast_ref(&node)
                && let Ok(name_token) = reference.value_token()
                && AnyJsIdentifierReference::from(reference).is_only_type()
                && generic_names
                    .iter()
                    .any(|name| name.text() == name_token.text_trimmed())
            {
                self.register_type_reference(
                    name_token.text_trimmed_range(),
                    name_token.token_text_trimmed(),
                );
            }
        }
    }

    fn visit_html_root(&mut self, root: &HtmlRoot, file_source: &HtmlFileSource) {
        let is_svelte = file_source.is_svelte();
        let is_vue = file_source.is_vue();
        for node in root.syntax().descendants() {
            if let Some(element) = HtmlElement::cast_ref(&node) {
                self.visit_html_element(&element);
            }

            if let Some(element) = HtmlSelfClosingElement::cast_ref(&node) {
                self.visit_html_self_closing_element(&element);
            }

            if is_svelte && let Some(directive) = AnySvelteDirective::cast_ref(&node) {
                self.register_svelte_directive_reference(&directive);
            }

            if is_vue && let Some(directive) = AnyVueDirective::cast_ref(&node) {
                self.register_vue_directive_reference(&directive);
            }
        }
    }

    fn register_svelte_directive_reference(
        &mut self,
        directive: &AnySvelteDirective,
    ) -> Option<()> {
        let value = match directive {
            AnySvelteDirective::SvelteUseDirective(directive) => directive.value().ok()?,
            AnySvelteDirective::SvelteTransitionDirective(directive) => directive.value().ok()?,
            AnySvelteDirective::SvelteInDirective(directive) => directive.value().ok()?,
            AnySvelteDirective::SvelteOutDirective(directive) => directive.value().ok()?,
            AnySvelteDirective::SvelteAnimateDirective(directive) => directive.value().ok()?,
            AnySvelteDirective::SvelteBindDirective(directive) => {
                let value = directive.value().ok()?;
                if value.initializer().is_some() {
                    return None;
                }
                value
            }
            AnySvelteDirective::SvelteStyleDirective(directive) => {
                let value = directive.value().ok()?;
                if value.initializer().is_some() {
                    return None;
                }
                value
            }
            AnySvelteDirective::SvelteClassDirective(directive) => {
                let value = directive.value().ok()?;
                if value.initializer().is_some() {
                    return None;
                }
                value
            }
        };

        self.register_svelte_binding_property(value.property().ok())
    }

    fn register_svelte_binding_property(
        &mut self,
        property: Option<AnySvelteBindingProperty>,
    ) -> Option<()> {
        let token = match property? {
            AnySvelteBindingProperty::SvelteName(name) => name.ident_token().ok()?,
            AnySvelteBindingProperty::SvelteLiteral(literal) => literal.value_token().ok()?,
            AnySvelteBindingProperty::SvelteMemberProperty(_) => return None,
        };

        self.register_reference(token.text_trimmed_range(), token.token_text_trimmed());
        Some(())
    }

    fn register_vue_directive_reference(&mut self, directive: &AnyVueDirective) -> Option<()> {
        let value = match directive {
            AnyVueDirective::VueVBindShorthandDirective(directive)
                if directive.initializer().is_none() =>
            {
                directive.arg().ok()?
            }
            AnyVueDirective::VueDirective(directive)
                if directive.is_binding() && directive.initializer().is_none() =>
            {
                directive.arg()?
            }
            AnyVueDirective::VueDirective(directive) if !directive.is_builtin() => {
                self.register_vue_custom_directive(directive);
                return None;
            }
            _ => return None,
        };

        self.register_vue_binding_attribute(value.arg())
    }

    fn register_vue_binding_attribute(
        &mut self,
        arg: Option<AnyVueDirectiveArgument>,
    ) -> Option<()> {
        let token = match arg? {
            AnyVueDirectiveArgument::VueStaticArgument(arg) => arg.name_token().ok()?,
            _ => return None,
        };

        self.register_reference(token.text_trimmed_range(), token.token_text_trimmed());
        Some(())
    }

    fn register_vue_custom_directive(&mut self, directive: &VueDirective) -> Option<()> {
        let token = directive.name_token().ok()?;

        self.register_reference(token.text_trimmed_range(), token.token_text_trimmed());
        Some(())
    }

    fn visit_html_element(&mut self, element: &HtmlElement) -> Option<()> {
        if element.is_script_tag() || element.is_style_tag() {
            return None;
        }

        let opening = element.opening_element().ok()?;
        let name = opening.name().ok()?;

        self.track_component_reference(&name);

        Some(())
    }

    fn visit_html_self_closing_element(&mut self, element: &HtmlSelfClosingElement) -> Option<()> {
        let name = element.name().ok()?;

        self.track_component_reference(&name);

        Some(())
    }

    fn track_component_reference(&mut self, name: &AnyHtmlTagName) {
        match name {
            AnyHtmlTagName::HtmlComponentName(component) => {
                if let Ok(token) = component.value_token() {
                    self.register_reference(token.text_trimmed_range(), token.token_text_trimmed());
                }
            }
            AnyHtmlTagName::HtmlMemberName(member) => {
                if let Ok(object) = member.object() {
                    self.track_component_object(&object);
                }
            }
            AnyHtmlTagName::HtmlTagName(_) => {}
        }
    }

    fn track_component_object(&mut self, object: &AnyHtmlComponentObjectName) {
        match object {
            AnyHtmlComponentObjectName::HtmlTagName(tag) => {
                if let Ok(token) = tag.value_token() {
                    self.register_reference(token.text_trimmed_range(), token.token_text_trimmed());
                }
            }
            AnyHtmlComponentObjectName::HtmlComponentName(component) => {
                if let Ok(token) = component.value_token() {
                    self.register_reference(token.text_trimmed_range(), token.token_text_trimmed());
                }
            }
            AnyHtmlComponentObjectName::HtmlMemberName(member) => {
                if let Ok(object) = member.object() {
                    self.track_component_object(&object);
                }
            }
        }
    }

    fn visit_jsx_reference_identifier(&mut self, reference: JsxReferenceIdentifier) -> Option<()> {
        let name_token = reference.value_token().ok()?;
        self.register_reference(
            name_token.text_trimmed_range(),
            name_token.token_text_trimmed(),
        );
        Some(())
    }

    fn visit_reference_identifier(&mut self, reference: JsReferenceIdentifier) -> Option<()> {
        let reference = AnyJsIdentifierReference::from(reference.clone());
        let name_token = reference.value_token().ok()?;
        if reference.is_only_type() {
            self.register_type_reference(
                name_token.text_trimmed_range(),
                name_token.token_text_trimmed(),
            );
        } else {
            self.register_reference(
                name_token.text_trimmed_range(),
                name_token.token_text_trimmed(),
            );
        }
        Some(())
    }

    fn visit_identifier_assignment(&mut self, assignment: JsIdentifierAssignment) -> Option<()> {
        let name_token = assignment.name_token().ok()?;
        self.register_reference(
            name_token.text_trimmed_range(),
            name_token.token_text_trimmed(),
        );
        Some(())
    }

    fn visit_static_member_expression(&mut self, member: JsStaticMemberExpression) -> Option<()> {
        let object = member.object().ok()?;
        if let Some(reference) = object.as_js_reference_identifier() {
            self.visit_reference_identifier(reference.clone())?;
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bindings::{InternedBindingTokenText, get_binding_by_name};
    use crate::components::component_at;
    use crate::references::{InternedReference, is_reference_used};
    use crate::testing::{
        SVELTE_EACH_BINDING_SOURCE_INDEX, SVELTE_SOURCE_INDEX, TestDb, TestSnippet,
        VUE_SCRIPT_SETUP_SOURCE_INDEX, VUE_SCRIPT_SOURCE_INDEX, document,
        parse_html_source_with_js_snippet, parse_js_source, parse_vue_source, token_text,
    };
    use biome_languages::has_embedded_content;
    use biome_rowan::TextSize;

    #[test]
    fn svelte_each_binding_clause_declares_its_pattern_and_index() {
        let db = TestDb::new();
        let clause = "{ [key]: [value = fallback, ...rest] }, index (value)";
        let host = format!("{{#each items as {clause}}}{{value}}{{/each}}");
        let content_range = TextRange::at(
            TextSize::try_from(host.find(clause).unwrap()).unwrap(),
            TextSize::of(clause),
        );
        let path = camino::Utf8Path::new("src/App.svelte");
        db.insert_document(
            path,
            &host,
            SVELTE_SOURCE_INDEX,
            vec![TestSnippet {
                text: clause.to_string(),
                element_range: content_range,
                content_range,
                content_offset: content_range.start(),
                source_index: SVELTE_EACH_BINDING_SOURCE_INDEX,
            }],
        );
        let file = document(&db, path);
        assert!(!file.parsed(&db).has_errors());
        let binding = |name| {
            get_binding_by_name(
                &db,
                InternedBindingTokenText::new(&db, file, token_text(name)),
            )
        };
        let is_used =
            |name| is_reference_used(&db, InternedReference::new(&db, file, token_text(name)));

        for name in ["value", "rest", "index"] {
            assert!(binding(name).is_some(), "{name} should be declared");
        }
        // A computed key and a default value read names from the enclosing scope.
        for name in ["key", "fallback"] {
            assert!(binding(name).is_none(), "{name} should not be declared");
            assert!(is_used(name), "{name} should count as used");
        }
    }

    #[test]
    fn has_embedded_content_is_false_for_a_plain_script() {
        let db = TestDb::new();
        let source = "import Component from \"./Component.vue\"; Component;";
        let path = parse_js_source(&db, source, Vec::new());

        assert!(!has_embedded_content(&db, document(&db, &path)));

        // The lookups that a `false` answer lets callers skip find nothing.
        assert!(
            get_binding_by_name(
                &db,
                InternedBindingTokenText::new(&db, document(&db, &path), token_text("Component"))
            )
            .is_none()
        );
        assert!(!is_reference_used(
            &db,
            InternedReference::new(&db, document(&db, &path), token_text("Component"))
        ));
        let whole_file = TextRange::up_to(TextSize::of(source));
        assert!(component_at(&db, document(&db, &path), whole_file).is_none());
    }

    #[test]
    fn collected_vue_data_tracks_every_script_snippet() {
        let db = TestDb::new();
        let setup = "const setup = true;";
        let script = "export default {};";
        let source = format!("<script setup>{setup}</script><script>{script}</script><template />");
        let range_of = |text: &str| {
            TextRange::at(
                TextSize::from(source.find(text).unwrap() as u32),
                TextSize::of(text),
            )
        };
        let setup_range = range_of(setup);
        let script_range = range_of(script);
        let setup_offset = TextSize::from(1_000);
        let path = camino::Utf8Path::new("src/App.vue");
        db.insert_document(
            path,
            &source,
            0,
            vec![
                TestSnippet {
                    text: setup.to_string(),
                    element_range: setup_range,
                    content_range: setup_range,
                    content_offset: setup_offset,
                    source_index: VUE_SCRIPT_SETUP_SOURCE_INDEX,
                },
                TestSnippet {
                    text: script.to_string(),
                    element_range: script_range,
                    content_range: script_range,
                    content_offset: script_range.start(),
                    source_index: VUE_SCRIPT_SOURCE_INDEX,
                },
            ],
        );
        let file = document(&db, path);
        let snippets: Vec<_> = file
            .snippets(&db)
            .iter()
            .map(|snippet| {
                EmbeddedSnippet::new(
                    snippet.parsed(&db),
                    snippet.content_range(&db),
                    snippet.content_offset(&db),
                    db.source_from_index(snippet.document_source_index(&db))
                        .expect("a snippet source"),
                )
            })
            .collect();
        let data = collect_embedded_data(
            DocumentFileSource::Html(HtmlFileSource::vue()),
            file.parsed(&db),
            snippets,
        );
        let model = data.vue_model().expect("a Vue model");
        let offsets: Vec<_> = model.snippets().map(|snippet| snippet.offset()).collect();

        assert_eq!(offsets, [setup_offset, script_range.start()]);
    }

    #[test]
    fn has_embedded_content_is_true_for_an_html_like_host() {
        let db = TestDb::new();
        let path = parse_vue_source(&db, "<template><Component /></template>");

        assert!(has_embedded_content(&db, document(&db, &path)));
    }

    #[test]
    fn has_embedded_content_is_true_for_an_html_host_with_a_snippet() {
        let db = TestDb::new();
        let js = "const schema = {};";
        let path = parse_html_source_with_js_snippet(
            &db,
            &format!(r#"<script type="module">{js}</script>"#),
            js,
        );

        assert!(has_embedded_content(&db, document(&db, &path)));
    }

    #[test]
    fn has_embedded_content_is_true_for_a_script_with_a_snippet() {
        let db = TestDb::new();
        let source = "const used = 1; html`${used}`;";
        let content_start = TextSize::from(source.find("${used}").unwrap() as u32 + 2);
        let content_range = TextRange::at(content_start, TextSize::of("used"));
        let snippet = TestSnippet {
            text: "used".to_string(),
            element_range: content_range,
            content_range,
            content_offset: content_start,
            source_index: 3,
        };
        let path = parse_js_source(&db, source, vec![snippet]);

        assert!(has_embedded_content(&db, document(&db, &path)));
        assert!(is_reference_used(
            &db,
            InternedReference::new(&db, document(&db, &path), token_text("used"))
        ));
    }
}
