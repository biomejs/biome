use super::*;
use biome_js_syntax::{
    AnyJsDeclaration, AnyJsIdentifierReference, AnyJsRoot, JsClassDeclaration,
    JsClassExportDefaultDeclaration, JsExport, JsIdentifierAssignment, JsLanguage, JsSyntaxNode,
    TextRange, TsConditionalType, TsDeclareStatement, TsInterfaceDeclaration, TsTypeParameterName,
    unescape_js_identifier,
};
use biome_jsdoc_comment::JsdocComment;
use biome_rowan::{SyntaxKindSet, SyntaxNodePtr};
use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::hash_map::Entry;

/// The kinds of the declarations that TypeScript merges into one type when
/// they declare one name in one scope: interfaces and class declarations. A
/// class expression is left out, because its name is local to it.
const MERGEABLE_TYPE_DECLARATION_KINDS: SyntaxKindSet<JsLanguage> = JsClassDeclaration::KIND_SET
    .union(JsClassExportDefaultDeclaration::KIND_SET)
    .union(TsInterfaceDeclaration::KIND_SET);

/// Builds the [SemanticModel] consuming [SemanticEvent] and [JsSyntaxNode].
/// For a good example on how to use it see [semantic_model].
///
/// [SemanticModelBuilder] consumes all the [SemanticEvent] and build all the
/// data necessary to build a semantic model, that is allocated with an
/// [std::sync::Arc] and stored inside the [SemanticModel].
pub struct SemanticModelBuilder {
    root: AnyJsRoot,
    /// Binding and reference nodes indexed by their range start
    binding_node_by_start: FxHashMap<TextSize, JsSyntaxNode>,
    scope_node_by_range: FxHashMap<TextRange, JsSyntaxNode>,
    globals: Vec<SemanticModelGlobalBindingData>,
    globals_by_name: FxHashMap<String, Option<u32>>,
    scopes: Vec<SemanticModelScopeData>,
    scope_hoisted_to_by_range: FxHashMap<TextSize, ScopeId>,
    bindings: Vec<SemanticModelBindingData>,
    /// maps a binding range start to its index inside [SemanticModelBuilder::bindings] vec
    bindings_by_start: FxHashMap<TextSize, BindingId>,
    /// maps a reference range start to its binding index inside [SemanticModelBuilder::bindings] vec
    declared_at_by_start: FxHashMap<TextSize, BindingId>,
    exported: FxHashSet<BindingId>,
    unresolved_references: Vec<SemanticModelUnresolvedReference>,
    unresolved_references_by_start: FxHashSet<TextSize>,
    global_references_by_start: FxHashSet<TextSize>,
    flavor: SemanticFlavor,
    pub(crate) export_jsdoc_by_range: FxHashMap<TextRange, JsdocComment>,
}

impl SemanticModelBuilder {
    pub fn new(root: AnyJsRoot) -> Self {
        Self {
            root,
            binding_node_by_start: FxHashMap::default(),
            scope_node_by_range: FxHashMap::default(),
            globals: vec![],
            globals_by_name: FxHashMap::default(),
            scopes: vec![],
            scope_hoisted_to_by_range: FxHashMap::default(),
            bindings: vec![],
            bindings_by_start: FxHashMap::default(),
            declared_at_by_start: FxHashMap::default(),
            exported: FxHashSet::default(),
            unresolved_references: Vec::new(),
            unresolved_references_by_start: FxHashSet::default(),
            global_references_by_start: FxHashSet::default(),
            flavor: SemanticFlavor::default(),
            export_jsdoc_by_range: FxHashMap::default(),
        }
    }

    #[inline]
    pub fn set_flavor(&mut self, flavor: SemanticFlavor) {
        self.flavor = flavor;
    }

    /// The kinds of the nodes that [Self::push_node] reads: the ones that
    /// [SemanticEventExtractor] reads, and [JsExport].
    pub const VISITED_KINDS: SyntaxKindSet<JsLanguage> =
        SemanticEventExtractor::VISITED_KINDS.union(JsExport::KIND_SET);

    #[inline]
    pub fn push_node(&mut self, node: &JsSyntaxNode) {
        use JsSyntaxKind::*;
        // If you read a node kind that `SemanticEventExtractor::VISITED_KINDS`
        // doesn't contain, add it to [Self::VISITED_KINDS].
        match node.kind() {
            // Accessible from bindings and references
            JS_IDENTIFIER_BINDING
            | TS_IDENTIFIER_BINDING
            | JS_REFERENCE_IDENTIFIER
            | JSX_REFERENCE_IDENTIFIER
            | TS_TYPE_PARAMETER_NAME
            | TS_LITERAL_ENUM_MEMBER_NAME
            | JS_IDENTIFIER_ASSIGNMENT => {
                self.binding_node_by_start
                    .insert(node.text_trimmed_range().start(), node.clone());
            }

            // Accessible from scopes, closures
            JS_MODULE
            | JS_SCRIPT
            | JS_EXPRESSION_TEMPLATE_ROOT
            | JS_SVELTE_DECLARATION_ROOT
            | JS_SVELTE_AWAIT_BINDING_ROOT
            | JS_SVELTE_EACH_BINDING_ROOT
            | JS_SVELTE_LEGACY_CONST_ROOT
            | JS_SVELTE_SNIPPET_ROOT
            | JS_VUE_SLOT_PROPS_ROOT
            | JS_VUE_GENERIC_ROOT
            | JSX_SINGLE_TAG_ROOT
            | TS_DECLARATION_MODULE
            | JS_FUNCTION_DECLARATION
            | JS_FUNCTION_EXPRESSION
            | JS_ARROW_FUNCTION_EXPRESSION
            | JS_CONSTRUCTOR_CLASS_MEMBER
            | JS_METHOD_CLASS_MEMBER
            | JS_GETTER_CLASS_MEMBER
            | JS_SETTER_CLASS_MEMBER
            | JS_METHOD_OBJECT_MEMBER
            | JS_GETTER_OBJECT_MEMBER
            | JS_SETTER_OBJECT_MEMBER
            | JS_FUNCTION_EXPORT_DEFAULT_DECLARATION
            | JS_CLASS_DECLARATION
            | JS_CLASS_EXPORT_DEFAULT_DECLARATION
            | JS_CLASS_EXPRESSION
            | JS_FUNCTION_BODY
            | JS_STATIC_INITIALIZATION_BLOCK_CLASS_MEMBER
            | TS_MODULE_DECLARATION
            | TS_EXTERNAL_MODULE_DECLARATION
            | TS_INTERFACE_DECLARATION
            | TS_ENUM_DECLARATION
            | TS_TYPE_ALIAS_DECLARATION
            | TS_DECLARE_FUNCTION_DECLARATION
            | TS_DECLARE_FUNCTION_EXPORT_DEFAULT_DECLARATION
            | TS_CALL_SIGNATURE_TYPE_MEMBER
            | TS_CONSTRUCT_SIGNATURE_TYPE_MEMBER
            | TS_CONSTRUCTOR_SIGNATURE_CLASS_MEMBER
            | TS_METHOD_SIGNATURE_CLASS_MEMBER
            | TS_METHOD_SIGNATURE_TYPE_MEMBER
            | TS_GETTER_SIGNATURE_CLASS_MEMBER
            | TS_SETTER_SIGNATURE_CLASS_MEMBER
            | TS_INDEX_SIGNATURE_CLASS_MEMBER
            | TS_INDEX_SIGNATURE_TYPE_MEMBER
            | JS_BLOCK_STATEMENT
            | JS_FOR_STATEMENT
            | JS_FOR_OF_STATEMENT
            | JS_FOR_IN_STATEMENT
            | JS_SWITCH_STATEMENT
            | JS_CATCH_CLAUSE
            | TS_CONSTRUCTOR_TYPE
            | TS_FUNCTION_TYPE
            | TS_MAPPED_TYPE => {
                self.scope_node_by_range
                    .insert(node.text_trimmed_range(), node.clone());
            }
            JS_EXPORT => {
                if let Ok(jsdoc) = JsdocComment::try_from(node) {
                    self.export_jsdoc_by_range
                        .insert(node.text_trimmed_range(), jsdoc);
                }
            }
            _ => {
                if let Some(conditional_type) = TsConditionalType::cast_ref(node)
                    && let Ok(conditional_true_type) = conditional_type.true_type()
                {
                    let syntax = conditional_true_type.into_syntax();
                    self.scope_node_by_range
                        .insert(syntax.text_trimmed_range(), syntax);
                }
            }
        }
    }

    #[inline]
    pub fn push_global(&mut self, name: impl Into<String>) {
        let name = name.into();
        let decoded = match unescape_js_identifier(&name) {
            std::borrow::Cow::Borrowed(_) => None,
            std::borrow::Cow::Owned(decoded) => Some(decoded),
        };
        self.globals_by_name.insert(decoded.unwrap_or(name), None);
    }

    #[inline]
    pub fn push_event(&mut self, e: SemanticEvent) {
        use SemanticEvent::*;
        match e {
            ScopeStarted {
                range,
                parent_scope_id,
                is_closure,
            } => {
                // Scopes will be raised in order
                let scope_id = ScopeId::new(self.scopes.len());

                self.scopes.push(SemanticModelScopeData {
                    range,
                    parent: parent_scope_id,
                    children: vec![],
                    bindings: vec![],
                    bindings_by_name: FxHashMap::default(),
                    overloads_by_name: FxHashMap::default(),
                    type_declarations_by_name: FxHashMap::default(),
                    read_references: vec![],
                    write_references: vec![],
                    is_closure,
                });

                if let Some(parent_scope_id) = parent_scope_id {
                    self.scopes[parent_scope_id.index()].children.push(scope_id);
                }
            }
            ScopeEnded { .. } => {}
            DeclarationFound {
                range,
                scope_id,
                hoisted_scope_id,
                declaration_kind,
            } => {
                let binding_scope_id = hoisted_scope_id.unwrap_or(scope_id);

                // SAFETY: this scope id is guaranteed to exist because they were generated by the
                // event extractor
                debug_assert!((binding_scope_id.index()) < self.scopes.len());

                let binding_id = BindingId::new(self.bindings.len());
                let jsdoc = self
                    .binding_node_by_start
                    .get(&range.start())
                    .and_then(find_jsdoc);
                self.bindings.push(SemanticModelBindingData {
                    range,
                    references: Vec::new(),
                    export_ranges: smallvec::SmallVec::new(),
                    declaration_kind,
                    jsdoc,
                });
                self.bindings_by_start.insert(range.start(), binding_id);

                let scope = &mut self.scopes[binding_scope_id.index()];

                scope.bindings.push(binding_id);
                // Handle bindings with a bogus name
                if let Some(node) = self.binding_node_by_start.get(&range.start()) {
                    let name = if let Some(node) = JsIdentifierBinding::cast_ref(node) {
                        node.name_token()
                            .ok()
                            .map(|t| crate::identifier_name(t.token_text_trimmed()))
                    } else if let Some(node) = TsIdentifierBinding::cast_ref(node) {
                        node.name_token()
                            .ok()
                            .map(|t| crate::identifier_name(t.token_text_trimmed()))
                    } else if let Some(node) = TsTypeParameterName::cast_ref(node) {
                        node.ident_token()
                            .ok()
                            .map(|t| crate::identifier_name(t.token_text_trimmed()))
                    } else {
                        None
                    };

                    if let Some(name) = name {
                        let binding_reference =
                            TsBindingReference::from_binding_and_declaration_kind(
                                binding_id,
                                declaration_kind,
                            );

                        // Update `bindings_by_name` (declaration merging), keeping
                        // the previous reference so we can detect same-name
                        // function overloads on collision.
                        let previous = match scope.bindings_by_name.entry(name.clone()) {
                            Entry::Occupied(mut existing) => {
                                let previous = *existing.get();
                                *existing.get_mut() = previous.union_with(binding_reference);
                                Some(previous)
                            }
                            Entry::Vacant(slot) => {
                                slot.insert(binding_reference);
                                None
                            }
                        };

                        // Record an overload set only when a function follows a
                        // same-name function, and a merge set only when an
                        // interface or a class declaration follows a same-name
                        // interface or class declaration (both rare). The common
                        // case of a unique name adds nothing beyond the check
                        // above, keeping the hot build path allocation- and
                        // rehash-free.
                        match (declaration_kind, previous) {
                            (JsDeclarationKind::Function, Some(previous)) => {
                                let previous_id = previous.value_ty_or_ty();
                                if self.bindings[previous_id.index()].declaration_kind
                                    == JsDeclarationKind::Function
                                {
                                    scope
                                        .overloads_by_name
                                        .entry(name)
                                        .or_insert_with(|| smallvec::smallvec![previous_id])
                                        .push(binding_id);
                                }
                            }
                            (
                                JsDeclarationKind::Class | JsDeclarationKind::Interface,
                                Some(previous),
                            ) => {
                                let declares_mergeable_type = |start| {
                                    self.binding_node_by_start
                                        .get(&start)
                                        .and_then(JsSyntaxNode::parent)
                                        .is_some_and(|declaration| {
                                            MERGEABLE_TYPE_DECLARATION_KINDS
                                                .matches(declaration.kind())
                                        })
                                };
                                // Two classes of one name don't merge (TS2300).
                                if let Some(previous_id) = previous.type_binding()
                                    && !(declaration_kind == JsDeclarationKind::Class
                                        && self.bindings[previous_id.index()].declaration_kind
                                            == JsDeclarationKind::Class)
                                    && declares_mergeable_type(
                                        self.bindings[previous_id.index()].range.start(),
                                    )
                                    && declares_mergeable_type(range.start())
                                {
                                    scope
                                        .type_declarations_by_name
                                        .entry(name)
                                        .or_insert_with(|| smallvec::smallvec![previous_id])
                                        .push(binding_id);
                                }
                            }
                            _ => {}
                        }
                    }
                }

                if let Some(hoisted_scope_id) = hoisted_scope_id {
                    self.scope_hoisted_to_by_range
                        .insert(range.start(), hoisted_scope_id);
                }
            }
            Read {
                range,
                declaration_at,
                scope_id,
            } => {
                let binding_id = self.bindings_by_start[&declaration_at];
                let binding = &mut self.bindings[binding_id.index()];
                let reference_id = ReferenceId::new(binding_id, binding.references.len());
                binding.references.push(SemanticModelReference {
                    range_start: range.start(),
                    ty: SemanticModelReferenceType::Read { hoisted: false },
                });

                let scope = &mut self.scopes[scope_id.index()];
                scope.read_references.push(reference_id);

                // `$store = ...` in Svelte is not a write to the `store` binding itself.
                // Skipping this index keeps write-sensitive rules from reporting false positives.
                if !self.is_svelte_store_assignment(range) {
                    self.declared_at_by_start.insert(range.start(), binding_id);
                }
            }
            HoistedRead {
                range,
                declaration_at,
                scope_id,
            } => {
                let binding_id = self.bindings_by_start[&declaration_at];
                let binding = &mut self.bindings[binding_id.index()];
                let reference_id = ReferenceId::new(binding_id, binding.references.len());
                binding.references.push(SemanticModelReference {
                    range_start: range.start(),
                    ty: SemanticModelReferenceType::Read { hoisted: true },
                });

                let scope = &mut self.scopes[scope_id.index()];
                scope.read_references.push(reference_id);

                if !self.is_svelte_store_assignment(range) {
                    self.declared_at_by_start.insert(range.start(), binding_id);
                }
            }
            Write {
                range,
                declaration_at,
                scope_id,
            } => {
                let binding_id = self.bindings_by_start[&declaration_at];
                let binding = &mut self.bindings[binding_id.index()];
                let reference_id = ReferenceId::new(binding_id, binding.references.len());
                binding.references.push(SemanticModelReference {
                    range_start: range.start(),
                    ty: SemanticModelReferenceType::Write { hoisted: false },
                });

                let scope = &mut self.scopes[scope_id.index()];
                scope.read_references.push(reference_id);

                self.declared_at_by_start.insert(range.start(), binding_id);
            }
            HoistedWrite {
                range,
                declaration_at,
                scope_id,
            } => {
                let binding_id = self.bindings_by_start[&declaration_at];
                let binding = &mut self.bindings[binding_id.index()];
                let reference_id = ReferenceId::new(binding_id, binding.references.len());
                binding.references.push(SemanticModelReference {
                    range_start: range.start(),
                    ty: SemanticModelReferenceType::Write { hoisted: true },
                });

                let scope = &mut self.scopes[scope_id.index()];
                scope.read_references.push(reference_id);

                self.declared_at_by_start.insert(range.start(), binding_id);
            }
            UnresolvedReference { is_read, range } => {
                let ty = if is_read {
                    SemanticModelReferenceType::Read { hoisted: false }
                } else {
                    SemanticModelReferenceType::Write { hoisted: false }
                };

                let node = &self.binding_node_by_start[&range.start()];
                let unresolved_name = AnyJsIdentifierReference::cast_ref(node)
                    .and_then(|reference| reference.value_token().ok())
                    .map_or_else(
                        || node.text_trimmed().to_string().into(),
                        |token| crate::identifier_name(token.token_text_trimmed()),
                    );

                if let Some(global_name) = self.resolve_global_name(unresolved_name.text()) {
                    self.global_references_by_start.insert(range.start());
                    if let Some(index) = self.globals_by_name[global_name] {
                        self.globals[index as usize].references.push(
                            SemanticModelGlobalReferenceData {
                                range_start: range.start(),
                                ty,
                            },
                        );
                    } else {
                        let id = self.globals.len() as u32;
                        self.globals.push(SemanticModelGlobalBindingData {
                            references: vec![SemanticModelGlobalReferenceData {
                                range_start: range.start(),
                                ty,
                            }],
                        });
                        *self
                            .globals_by_name
                            .get_mut(global_name)
                            .expect("resolved global name must exist in globals_by_name") =
                            Some(id);
                    }
                } else {
                    self.unresolved_references_by_start.insert(range.start());
                    self.unresolved_references
                        .push(SemanticModelUnresolvedReference { range });
                }
            }
            Export {
                declaration_at,
                range,
            } => {
                let binding_id = self.bindings_by_start[&declaration_at];
                let binding = &mut self.bindings[binding_id.index()];
                self.exported.insert(binding_id);
                binding.export_ranges.push(range);
            }
        }
    }

    #[inline]
    pub fn build(self) -> SemanticModel {
        let data = SemanticModelData {
            root: self.root.syntax().as_send().expect("To be a root node"),
            scope_by_range: ScopeRangeIndex::from_scopes(&self.scopes),
            flavor: self.flavor,
            scopes: self.scopes,
            scope_hoisted_to_by_range: self.scope_hoisted_to_by_range,
            binding_node_by_start: self
                .binding_node_by_start
                .into_iter()
                .map(|(pos, node)| (pos, SyntaxNodePtr::new(&node)))
                .collect(),
            scope_node_by_range: self
                .scope_node_by_range
                .into_iter()
                .map(|(pos, node)| (pos, SyntaxNodePtr::new(&node)))
                .collect(),
            bindings: self.bindings,
            bindings_by_start: self.bindings_by_start,
            declared_at_by_start: self.declared_at_by_start,
            exported: self.exported,
            unresolved_references: self.unresolved_references,
            unresolved_references_by_start: self.unresolved_references_by_start,
            global_references_by_start: self.global_references_by_start,
            globals: self.globals,
            export_jsdoc_by_range: self.export_jsdoc_by_range,
        };
        SemanticModel::new(data)
    }

    fn resolve_global_name<'a>(&self, unresolved_name: &'a str) -> Option<&'a str> {
        if self.globals_by_name.contains_key(unresolved_name) {
            return Some(unresolved_name);
        }

        if self.flavor == SemanticFlavor::Svelte
            && let Some(store_name) = self.flavor.store_reference_name(unresolved_name)
            && self.globals_by_name.contains_key(store_name)
        {
            return Some(store_name);
        }

        None
    }

    /// Returns true for references that come from Svelte `$store = ...` updates.
    /// Those updates should not be treated like writes to the backing `store` binding.
    fn is_svelte_store_assignment(&self, range: TextRange) -> bool {
        if self.flavor != SemanticFlavor::Svelte {
            return false;
        }
        let Some(node) = self.binding_node_by_start.get(&range.start()) else {
            return false;
        };
        if node.kind() != JsSyntaxKind::JS_IDENTIFIER_ASSIGNMENT {
            return false;
        }

        let Some(identifier_assignment) = JsIdentifierAssignment::cast_ref(node) else {
            return false;
        };
        let Ok(reference_name) = identifier_assignment.name_token() else {
            return false;
        };
        let reference_name = crate::identifier_name(reference_name.token_text_trimmed());
        self.flavor
            .store_reference_name(reference_name.text())
            .is_some()
    }
}

fn find_jsdoc(node: &JsSyntaxNode) -> Option<JsdocComment> {
    node.ancestors().find_map(|ancestor| {
        if let Some(export) = JsExport::cast_ref(&ancestor) {
            JsdocComment::try_from(export.syntax()).ok()
        } else if let Some(decl) = TsDeclareStatement::cast_ref(&ancestor) {
            JsdocComment::try_from(decl.syntax()).ok()
        } else if let Some(decl) = AnyJsDeclaration::cast(ancestor) {
            JsdocComment::try_from(decl.syntax()).ok()
        } else {
            None
        }
    })
}
