//! Shared state for the passes that build a [`VueSemanticModel`].

use super::model::*;
use super::nodes::{HtmlNodeId, JsNodeId};
use biome_html_syntax::HtmlSyntaxNode;
use biome_js_syntax::{JsLanguage, JsSyntaxNode};
use biome_rowan::{RawSyntaxKind, SyntaxNodePtr, TextRange, TextSize, TokenText};
use rustc_hash::FxHashMap;

/// What a script-level JavaScript binding stands for in a component.
///
/// The reference pass uses it to follow `props.title`, `emit('change')` and
/// similar expressions back to the component's declarations.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Role {
    pub(crate) origin: Origin,
    pub(crate) component: ComponentId,
    /// For a variable destructured from props, the prop it holds.
    pub(crate) prop: Option<SymbolId>,
}

/// Accumulates the tables of a model.
#[derive(Default)]
pub(crate) struct ModelBuilder {
    pub(crate) data: SemanticModelData,
    /// Roles of JavaScript bindings, keyed by the host range of the binding's
    /// name.
    pub(crate) roles: FxHashMap<TextRange, Role>,
    /// Whether a `<script src>` block moves declarations of the file to
    /// another file while no component was found to record that on.
    pub(crate) has_unread_script: bool,
    /// Names written as strings in component options. They are resolved by
    /// the reference pass, once every declaration is known.
    pub(crate) option_names: Vec<OptionName>,
    /// The id given to each node already in [`SemanticModelData::js_nodes`].
    js_node_ids: FxHashMap<(Option<SnippetId>, SyntaxNodePtr<JsLanguage>), JsNodeId>,
}

/// A name of the component instance written as a string in an option, as in
/// `watch: { 'user.name': 'onRename' }`.
pub(crate) struct OptionName {
    pub(crate) component: ComponentId,
    /// The host range of the string.
    pub(crate) range: TextRange,
    /// The node `range` covers.
    pub(crate) node: JsNodeId,
    pub(crate) name: TokenText,
    /// The members a dotted watch key reads after the name.
    pub(crate) path: Box<[TokenText]>,
    pub(crate) access: Access,
}

/// Everything needed to describe a new symbol.
pub(crate) struct NewSymbol {
    pub(crate) name: TokenText,
    pub(crate) range: TextRange,
    pub(crate) declaration: TextRange,
    pub(crate) snippet: Option<SnippetId>,
    pub(crate) scope: ScopeId,
    pub(crate) namespace: Namespace,
    pub(crate) kind: SymbolKind,
    pub(crate) component: Option<ComponentId>,
    pub(crate) node: Option<JsNodeId>,
    pub(crate) name_node: Option<JsNodeId>,
}

impl ModelBuilder {
    pub(crate) fn add_scope(&mut self, kind: ScopeKind, parent: Option<ScopeId>) -> ScopeId {
        self.data.scopes.push(ScopeData {
            kind,
            parent,
            symbols: Vec::new(),
        })
    }

    pub(crate) fn add_symbol(&mut self, symbol: NewSymbol) -> SymbolId {
        let scope = symbol.scope;
        let component = symbol.component;
        let kind = symbol.kind;
        let id = self.data.symbols.push(SymbolData {
            name: symbol.name,
            range: symbol.range,
            declaration: symbol.declaration,
            snippet: symbol.snippet,
            scope,
            namespace: symbol.namespace,
            kind,
            origin: Origin::None,
            parent: None,
            component,
            detail: Detail::None,
            type_only: false,
            node: symbol.node,
            name_node: symbol.name_node,
        });
        self.data.scopes[scope].symbols.push(id);
        // A template ref is declared in the template, not in the tree that
        // defines the component, so it is not one of its declarations.
        if let Some(component) = component
            && kind != SymbolKind::TemplateRef
        {
            self.data.components[component].symbols.push(id);
        }
        let uses = self.data.uses.push(Vec::new());
        debug_assert_eq!(uses, id, "`uses` must have one row per symbol");
        id
    }

    pub(crate) fn symbol_mut(&mut self, id: SymbolId) -> &mut SymbolData {
        &mut self.data.symbols[id]
    }

    /// Returns the id of `node`, a node of the tree of `snippet`.
    pub(crate) fn add_js_node(
        &mut self,
        snippet: Option<SnippetId>,
        node: &JsSyntaxNode,
    ) -> JsNodeId {
        let ptr = SyntaxNodePtr::new(node);
        *self.js_node_ids.entry((snippet, ptr)).or_insert_with(|| {
            let id = JsNodeId::new(self.data.js_nodes.len());
            self.data.js_nodes.push(JsNodeData {
                snippet,
                ptr,
                reference: None,
            });
            id
        })
    }

    /// Returns the id of `node`, the node of the host document that `row`
    /// stands for.
    pub(crate) fn add_html_node(&mut self, node: &HtmlSyntaxNode, row: HtmlRow) -> HtmlNodeId {
        let id = HtmlNodeId::new(self.data.html_nodes.len());
        self.data.html_nodes.push(HtmlNodeData {
            ptr: SyntaxNodePtr::new(node),
            row,
        });
        id
    }

    /// Adds a component defined by `definition`, a node of the tree of
    /// `snippet` that starts at `offset` in the host document.
    pub(crate) fn add_component(
        &mut self,
        kind: ComponentKind,
        definition: &JsSyntaxNode,
        snippet: Option<SnippetId>,
        offset: TextSize,
    ) -> ComponentId {
        let id = self.data.components.next_id();
        let instance = self.add_scope(ScopeKind::Instance(id), None);
        let node = self.add_js_node(snippet, definition);
        let pushed = self.data.components.push(ComponentData {
            kind,
            definition: to_host(definition.text_trimmed_range(), offset),
            node,
            snippet,
            has_template: false,
            instance,
            name: None,
            inherit_attrs: Tri::Unknown,
            render: None,
            model_option: None,
            decl_open: [OpenReasons::default(); Namespace::COUNT],
            uses_open: [false; Namespace::COUNT],
            macro_options: MacroOptions::empty(),
            data_function: None,
            setup_function: None,
            options_object: None,
            mixins: None,
            options_literal: None,
            is_defined_in_place: false,
            is_default_export: false,
            merged: None,
            merged_into: None,
            symbols: Vec::new(),
        });
        debug_assert_eq!(pushed, id);
        id
    }

    /// Returns `component` followed by the component whose declarations in
    /// `namespace` it also sees, if any.
    ///
    /// Both script blocks of a file emit on the same instance, so each sees
    /// the events of the other. Other names are only seen in the direction
    /// Vue merges the blocks.
    fn with_merged(
        &self,
        component: ComponentId,
        namespace: Namespace,
    ) -> impl Iterator<Item = ComponentId> {
        let other = match namespace {
            Namespace::Emit => self.paired(component),
            _ => self.data.components[component.index()].merged,
        };
        std::iter::once(component).chain(other)
    }

    /// Returns the component Vue combines with `component` into one
    /// instance, if any: the default export of the plain `<script>` block
    /// for a `<script setup>` component, and the reverse.
    pub(crate) fn paired(&self, component: ComponentId) -> Option<ComponentId> {
        let component = &self.data.components[component.index()];
        component.merged.or(component.merged_into)
    }

    /// Returns whether the declarations `component` makes in `namespace` may
    /// be incomplete.
    pub(crate) fn is_open(&self, component: Option<ComponentId>, namespace: Namespace) -> bool {
        match component {
            Some(component) => self.with_merged(component, namespace).any(|id| {
                !self.data.components[id.index()].decl_open[namespace.index()].is_empty()
            }),
            None => self.has_unread_script,
        }
    }

    /// Finds the declaration of `component` in `namespace` that `matches`.
    ///
    /// When there is none, the result says whether one could exist where the
    /// model cannot see it.
    pub(crate) fn resolve_declaration(
        &self,
        component: Option<ComponentId>,
        namespace: Namespace,
        matches: impl Fn(&SymbolData) -> bool,
    ) -> Resolution {
        let is_match = |id: &SymbolId| {
            let symbol = &self.data.symbols[id.index()];
            symbol.namespace == namespace && symbol.parent.is_none() && matches(symbol)
        };
        let found = if namespace == Namespace::TemplateRef {
            // Template refs belong to the template, which is always readable.
            return self
                .data
                .symbols
                .ids()
                .find(is_match)
                .map_or(Resolution::Unresolved, Resolution::Symbol);
        } else {
            component.and_then(|component| {
                self.with_merged(component, namespace).find_map(|id| {
                    self.data.components[id.index()]
                        .symbols
                        .iter()
                        .copied()
                        .find(is_match)
                })
            })
        };
        match found {
            Some(id) => Resolution::Symbol(id),
            None if self.is_open(component, namespace) => Resolution::Unknowable,
            None => Resolution::Unresolved,
        }
    }

    pub(crate) fn component_mut(&mut self, id: ComponentId) -> &mut ComponentData {
        &mut self.data.components[id]
    }

    /// Marks the declarations of `namespace` as possibly incomplete.
    pub(crate) fn open(&mut self, component: ComponentId, namespace: Namespace, why: OpenReason) {
        self.component_mut(component).decl_open[namespace.index()].insert(why);
    }

    /// Marks every namespace of `component` as possibly incomplete.
    pub(crate) fn open_all(&mut self, component: ComponentId, why: OpenReason) {
        for reasons in &mut self.component_mut(component).decl_open {
            reasons.insert(why);
        }
    }

    /// Marks the uses of `namespace` as possibly incomplete for `component`
    /// and for the component Vue combines with it.
    pub(crate) fn open_uses(&mut self, component: ComponentId, namespace: Namespace) {
        for id in std::iter::once(component).chain(self.paired(component)) {
            self.component_mut(id).uses_open[namespace.index()] = true;
        }
    }

    /// Marks the uses of every namespace as possibly incomplete for
    /// `component` and for the component Vue combines with it.
    pub(crate) fn open_all_uses(&mut self, component: ComponentId) {
        for id in std::iter::once(component).chain(self.paired(component)) {
            self.component_mut(id).uses_open = [true; Namespace::COUNT];
        }
    }

    pub(crate) fn add_reference(&mut self, reference: ReferenceData) -> ReferenceId {
        let resolution = reference.resolution;
        let node = reference.node;
        let snippet = reference.snippet;
        let id = self.data.references.push(reference);
        if let Resolution::Symbol(symbol) = resolution {
            self.data.uses[symbol].push(id);
        }
        if let Some(node) = node {
            self.data.js_nodes[node.index()].reference.get_or_insert(id);
        }
        let slot = snippet.map_or(0, |snippet| snippet.index() + 1);
        if self.data.references_by_snippet.len() <= slot {
            self.data
                .references_by_snippet
                .resize_with(slot + 1, Vec::new);
        }
        self.data.references_by_snippet[slot].push(id);
        id
    }

    pub(crate) fn finish(self) -> VueSemanticModel {
        VueSemanticModel::new(self.data)
    }
}

/// Creates token text for a name that is not written as a single token.
pub(crate) fn synthetic_name(text: &str) -> TokenText {
    TokenText::new_raw(RawSyntaxKind(0), text)
}

/// Converts a range of a snippet's tree to the host document.
pub(crate) fn to_host(range: TextRange, offset: TextSize) -> TextRange {
    range + offset
}
