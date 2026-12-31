use super::flow::{FlowRootScanner, ModuleFlow};
use crate::css_module_info::CssClassReference;
use std::{borrow::Cow, sync::Arc};

use biome_js_semantic::{Reference, ScopeId, SemanticModel, TsBindingReference};
use biome_js_syntax::{
    AnyJsArrowFunctionParameters, AnyJsBindingPattern, AnyJsCombinedSpecifier, AnyJsDeclaration,
    AnyJsExportClause, AnyJsExportDefaultDeclaration, AnyJsExportNamedSpecifier, AnyJsExpression,
    AnyJsImportClause, AnyTsModuleName, JsArrowFunctionExpression, JsAssignmentExpression,
    JsForVariableDeclaration, JsFormalParameter, JsLanguage, JsRestParameter, JsSyntaxKind,
    JsSyntaxNode, JsVariableDeclaration, TsInferType, TsMappedType, TsModuleBlock,
    TsModuleDeclaration, TsTypeParameter, inner_string_text,
};
use biome_js_type_info::{
    FunctionParameter, FunctionParameterBinding, GenericTypeParameter, RawTypeCollector,
    RawTypeData, RawTypeId, TypeData, TypeId, TypeImportQualifier, TypeMember, TypeMemberKind,
    TypeReference, TypeStore, UnionCollector, resolved::InferredLocalTypeId,
};
use biome_rowan::{AstNode, SyntaxKindSet, Text, TextRange, TokenText};
use indexmap::IndexMap;
use rustc_hash::FxHashMap;

use super::utils::MAX_NUM_TYPES;
use super::{
    Exports, ImportSymbol, Imports, JsExport, JsImport, JsModuleInfo, JsModuleInfoDiagnostic,
    JsModuleInfoInner, JsOwnExport, JsReexport, NamespaceMember, binding::JsBindingData,
    is_named_type_declaration,
};
use crate::{ImportPathMap, JsImportKind, JsImportPath, JsImportPhase};

fn merge_import_paths(previous: &JsImportPath, current: &mut JsImportPath) {
    if previous.kind.is_static() && !current.kind.is_static() {
        current.phase = previous.phase;
    }
    current.kind = previous.kind.union(current.kind);
    if current.phase == JsImportPhase::Type
        && previous.kind.is_static()
        && previous.phase != JsImportPhase::Type
    {
        current.phase = previous.phase;
    }
}

/// Responsible for collecting all the information from which to build the
/// [`JsModuleInfo`].
///
/// This collects a lot of fields with raw information, which then goes through
/// another round of processing as we create the intermediate
/// [`JsModuleInfoBag`], and finally the [`JsModuleInfo`] itself.
pub(super) struct JsModuleInfoCollector {
    semantic_model: Arc<SemanticModel>,

    pub(super) bindings: Vec<JsBindingData>,

    /// Function parameters, both formal parameters as well as rest parameters.
    function_parameters: FxHashMap<JsSyntaxNode, FunctionParameter>,

    /// Variable declarations.
    variable_declarations: FxHashMap<JsSyntaxNode, Box<[(Text, TypeReference)]>>,

    /// Map of parsed declarations, for caching purposes.
    parsed_expressions: FxHashMap<TextRange, TypeId>,

    /// Static and dynamic import paths in source order.
    import_paths: ImportPathMap<JsImportPath>,

    /// All collected exports.
    ///
    /// When we've completed a pass over the module, we will attempt to resolve
    /// the references of these exports and construct the final exports.
    exports: Vec<JsCollectedExport>,

    /// List of all blanket re-exports.
    blanket_reexports: Vec<JsReexport>,

    /// Types collected in the module.
    types: TypeStore,

    /// Static imports mapped from the local name of the binding being imported.
    static_imports: IndexMap<Text, JsImport>,

    /// Diagnostics emitted during the collection of module graph information
    diagnostics: Vec<JsModuleInfoDiagnostic>,

    /// How much type inference work to perform when finalizing the module info
    inference_mode: TypeInferenceMode,

    /// Whether the module is a declaration file (`.d.ts`), where namespaces
    /// are ambient and their members are implicitly exported.
    pub(super) is_definition_file: bool,

    /// CSS class references from JSX `className` or `class` attributes
    /// (static string literals only).
    pub(super) referenced_classes: Vec<CssClassReference>,

    /// Values of the module's directives, without quotes, in source order.
    pub(super) directives: Box<[TokenText]>,
}

/// Intermediary representation for an exported symbol.
#[derive(Clone)]
pub(super) enum JsCollectedExport {
    ExportNamedSymbol {
        /// Name under which the symbol will be exported.
        export_name: Text,

        /// Local name of the symbol in the global scope.
        local_name: TokenText,
    },
    ExportDefault {
        /// Reference to the type being exported.
        ty: TypeReference,
    },
    ExportNamedDefault {
        /// Local name of the symbol in the global scope.
        local_name: TokenText,
    },
    ExportDefaultAssignment {
        /// Reference to the type assigned to the export.
        ty: TypeReference,
    },
    Reexport {
        /// Name under which the import will be re-exported.
        export_name: Text,

        /// Re-export definition.
        reexport: JsReexport,
    },
}

impl JsModuleInfoCollector {
    pub(super) fn new(semantic_model: Arc<SemanticModel>) -> Self {
        let mut bindings = Vec::new();

        for binding in semantic_model.all_bindings() {
            let name = binding
                .tree()
                .name_token()
                .ok()
                .map_or_default(|t| t.token_text_trimmed().into());
            let range = binding.range();

            bindings.push(JsBindingData {
                name,
                scope_id: binding.scope().id(),
                declaration_kind: binding.declaration_kind(),
                ty: TypeReference::unknown(),
                range,
            });
        }

        Self {
            semantic_model,
            bindings,
            function_parameters: FxHashMap::default(),
            variable_declarations: FxHashMap::default(),
            parsed_expressions: FxHashMap::default(),
            import_paths: ImportPathMap::default(),
            exports: Vec::new(),
            blanket_reexports: Vec::new(),
            types: TypeStore::default(),
            static_imports: IndexMap::new(),
            diagnostics: Vec::new(),
            inference_mode: TypeInferenceMode::Disabled,
            is_definition_file: false,
            referenced_classes: Vec::new(),
            directives: Box::default(),
        }
    }

    /// The kinds of the nodes that [Self::leave_node] reads.
    pub(super) const LEAVE_NODE_KINDS: SyntaxKindSet<JsLanguage> = AnyJsExpression::KIND_SET
        .union(JsFormalParameter::KIND_SET)
        .union(JsRestParameter::KIND_SET)
        .union(JsVariableDeclaration::KIND_SET)
        .union(biome_js_syntax::JsImport::KIND_SET);

    pub fn leave_node(&mut self, node: &JsSyntaxNode) {
        if let Some(expr) = AnyJsExpression::cast_ref(node) {
            let range = expr.range();
            let scope_id = self.semantic_model.scope(node).id();
            let ty = TypeData::from_any_js_expression(self, scope_id, &expr);
            let id = self.register_type(Cow::Owned(ty));
            self.parsed_expressions.insert(range, id);
        } else if let Some(param) = JsFormalParameter::cast_ref(node) {
            let scope_id = self.semantic_model.scope(node).id();
            let parsed_param = FunctionParameter::from_js_formal_parameter(self, scope_id, &param);
            self.function_parameters
                .insert(param.syntax().clone(), parsed_param);
        } else if let Some(param) = JsRestParameter::cast_ref(node) {
            let scope_id = self.semantic_model.scope(node).id();
            let parsed_param = FunctionParameter::from_js_rest_parameter(self, scope_id, &param);
            self.function_parameters
                .insert(param.syntax().clone(), parsed_param);
        } else if let Some(decl) = JsVariableDeclaration::cast_ref(node) {
            let scope_id = self.semantic_model.scope(node).id();
            let type_bindings =
                TypeData::typed_bindings_from_js_variable_declaration(self, scope_id, &decl);
            self.variable_declarations
                .insert(decl.syntax().clone(), type_bindings);
        } else if let Some(import) = biome_js_syntax::JsImport::cast_ref(node) {
            self.push_static_import(import);
        }
    }

    fn push_static_import(&mut self, node: biome_js_syntax::JsImport) -> Option<()> {
        match node.import_clause().ok()? {
            AnyJsImportClause::JsImportBareClause(_node) => {}
            AnyJsImportClause::JsImportCombinedClause(node) => {
                let source = node.source().ok()?;
                let source_token = source.as_js_module_source()?.value_token().ok()?;
                let source = inner_string_text(&source_token);
                self.import_paths.get(source.text())?;

                let default_specifier = node.default_specifier().ok()?;
                let local_name = default_specifier.local_name().ok()?;
                let local_name = local_name.as_js_identifier_binding()?;
                let local_name_token = local_name.name_token().ok()?;
                self.static_imports.insert(
                    local_name_token.token_text_trimmed().into(),
                    JsImport {
                        specifier: source.clone().into(),
                        symbol: ImportSymbol::Default,
                    },
                );

                match node.specifier().ok()? {
                    AnyJsCombinedSpecifier::JsNamedImportSpecifiers(specifiers) => {
                        for specifier in specifiers.specifiers() {
                            let specifier = specifier.ok()?;
                            let local_name = specifier.local_name()?;
                            let local_name = local_name.as_js_identifier_binding()?;
                            let local_name_token = local_name.name_token().ok()?;
                            let symbol_name = specifier
                                .imported_name()
                                .unwrap_or_else(|| local_name_token.clone())
                                .token_text_trimmed();
                            self.static_imports.insert(
                                local_name_token.token_text_trimmed().into(),
                                JsImport {
                                    specifier: source.clone().into(),
                                    symbol: ImportSymbol::Named(symbol_name.into()),
                                },
                            );
                        }
                    }
                    AnyJsCombinedSpecifier::JsNamespaceImportSpecifier(specifier) => {
                        let local_name = specifier.local_name().ok()?;
                        let local_name = local_name.as_js_identifier_binding()?;
                        let local_name_token = local_name.name_token().ok()?;
                        self.static_imports.insert(
                            local_name_token.token_text_trimmed().into(),
                            JsImport {
                                specifier: source.into(),
                                symbol: ImportSymbol::All,
                            },
                        );
                    }
                }
            }
            AnyJsImportClause::JsImportDefaultClause(node) => {
                let source = node.source().ok()?;
                let source_token = source.as_js_module_source()?.value_token().ok()?;
                let source = inner_string_text(&source_token);
                self.import_paths.get(source.text())?;

                let local_name = node.default_specifier().ok()?.local_name().ok()?;
                let local_name = local_name.as_js_identifier_binding()?;
                let local_name_token = local_name.name_token().ok()?;
                self.static_imports.insert(
                    local_name_token.token_text_trimmed().into(),
                    JsImport {
                        specifier: source.into(),
                        symbol: ImportSymbol::Default,
                    },
                );
            }
            AnyJsImportClause::JsImportNamedClause(node) => {
                let source = node.source().ok()?;
                let source_token = source.as_js_module_source()?.value_token().ok()?;
                let source = inner_string_text(&source_token);
                self.import_paths.get(source.text())?;

                for specifier in node.named_specifiers().ok()?.specifiers() {
                    let specifier = specifier.ok()?;
                    let local_name = specifier.local_name()?;
                    let local_name = local_name.as_js_identifier_binding()?;
                    let local_name_token = local_name.name_token().ok()?;
                    let symbol_name = specifier
                        .imported_name()
                        .unwrap_or_else(|| local_name_token.clone())
                        .token_text_trimmed();
                    self.static_imports.insert(
                        local_name_token.token_text_trimmed().into(),
                        JsImport {
                            specifier: source.clone().into(),
                            symbol: ImportSymbol::Named(symbol_name.into()),
                        },
                    );
                }
            }
            AnyJsImportClause::JsImportNamespaceClause(node) => {
                let source = node.source().ok()?;
                let source_token = source.as_js_module_source()?.value_token().ok()?;
                let source = inner_string_text(&source_token);
                self.import_paths.get(source.text())?;

                let specifier = node.namespace_specifier().ok()?;
                let local_name = specifier.local_name().ok()?;
                let local_name = local_name.as_js_identifier_binding()?;
                let local_name_token = local_name.name_token().ok()?;
                self.static_imports.insert(
                    local_name_token.token_text_trimmed().into(),
                    JsImport {
                        specifier: source.into(),
                        symbol: ImportSymbol::All,
                    },
                );
            }
        }

        Some(())
    }

    pub fn register_export(&mut self, export: JsCollectedExport) {
        self.exports.push(export)
    }

    pub fn register_export_with_name(
        &mut self,
        export_name: impl Into<Text>,
        local_name: TokenText,
    ) {
        self.register_export(JsCollectedExport::ExportNamedSymbol {
            export_name: export_name.into(),
            local_name,
        })
    }

    pub fn register_default_export_declaration(
        &mut self,
        declaration: &AnyJsExportDefaultDeclaration,
    ) {
        let type_data =
            TypeData::from_any_js_export_default_declaration(self, ScopeId::GLOBAL, declaration);
        let ty = TypeReference::from(self.register_and_resolve(type_data));
        self.register_export(JsCollectedExport::ExportDefault { ty });
    }

    pub fn register_blanket_reexport(&mut self, reexport: JsReexport) {
        self.blanket_reexports.push(reexport);
    }

    pub fn register_static_import_path(&mut self, specifier: TokenText, phase: JsImportPhase) {
        let import_path = JsImportPath {
            specifier: specifier.clone().into(),
            phase,
            kind: JsImportKind::Static,
        };
        self.import_paths
            .insert_with(specifier.into(), import_path, merge_import_paths);
    }

    pub fn register_dynamic_import_path(&mut self, specifier: TokenText, phase: JsImportPhase) {
        let import_path = JsImportPath {
            specifier: specifier.clone().into(),
            phase,
            kind: JsImportKind::Dynamic,
        };
        self.import_paths
            .insert_with(specifier.into(), import_path, merge_import_paths);
    }

    fn finalise(&mut self, semantic_model: &SemanticModel) -> FinalisedModuleTypes {
        if self.inference_mode != TypeInferenceMode::Disabled {
            self.infer_all_types(semantic_model);
        }

        let exports = self.collect_exports_from(self.exports.clone());

        let (raw_types, raw_expressions, raw_binding_types) =
            if self.inference_mode == TypeInferenceMode::Disabled {
                (Vec::new(), FxHashMap::default(), FxHashMap::default())
            } else {
                (
                    self.take_raw_types(),
                    self.raw_expressions(),
                    self.raw_binding_types(),
                )
            };

        FinalisedModuleTypes {
            exports,
            raw_types,
            raw_expressions,
            raw_binding_types,
        }
    }

    fn take_raw_types(&mut self) -> Vec<RawTypeData> {
        std::mem::take(&mut self.types).into()
    }

    fn raw_expressions(&self) -> FxHashMap<TextRange, TypeReference> {
        self.parsed_expressions
            .iter()
            .map(|(range, id)| (*range, TypeReference::Resolved(RawTypeId::Local(*id))))
            .collect()
    }

    fn raw_binding_types(&self) -> FxHashMap<TextRange, TypeReference> {
        self.bindings
            .iter()
            .map(|binding| (binding.range, binding.ty.clone()))
            .collect()
    }

    fn infer_all_types(&mut self, semantic_model: &biome_js_semantic::SemanticModel) {
        for index in 0..self.bindings.len() {
            let binding = &self.bindings[index];
            if let Some(node) = semantic_model
                .as_binding_by_range(binding.range)
                .map(|b| b.syntax().clone())
            {
                let scope_id = semantic_model.scope_for_range(binding.range).id();
                let ty = self.infer_type(&node, binding.clone(), scope_id, semantic_model);
                self.bindings[index].ty = ty;
            }
        }

        // A set of same-name function overloads becomes an object with one call
        // signature per declaration, placed on the binding that name resolution
        // returns for the set (its last one) so a call site can select among them.
        let carriers: Vec<(usize, Vec<TypeMember>)> = semantic_model
            .scopes()
            .flat_map(|scope| scope.overload_sets())
            .map(|set| {
                let signatures = set
                    .iter()
                    .map(|id| TypeMember {
                        kind: TypeMemberKind::CallSignature,
                        ty: self.bindings[id.index()].ty.clone(),
                    })
                    .collect();
                let representative = set.last().expect("overload set has 2+ entries").index();
                (representative, signatures)
            })
            .collect();
        for (representative, signatures) in carriers {
            let ty = self.reference_to_owned_data(TypeData::object_with_members(signatures.into()));
            self.bindings[representative].ty = ty;
        }
    }

    fn has_writable_reference(&self, semantic_model: &SemanticModel, range: TextRange) -> bool {
        semantic_model
            .as_binding_by_range(range)
            .is_some_and(|binding| binding.all_writes().next().is_some())
    }

    fn get_writable_references(
        &self,
        semantic_model: &SemanticModel,
        range: TextRange,
    ) -> Vec<Reference> {
        semantic_model
            .as_binding_by_range(range)
            .map_or_default(|binding| binding.all_writes().collect())
    }

    fn infer_type(
        &mut self,
        node: &JsSyntaxNode,
        binding: JsBindingData,
        scope_id: ScopeId,
        semantic_model: &SemanticModel,
    ) -> TypeReference {
        let binding_name = &binding.name.clone();

        // If this binding is an import, create a TypeReference::Import directly
        if binding.declaration_kind.is_import_declaration()
            && let Some(import) = self.static_imports.get(binding_name)
        {
            return TypeReference::from(TypeImportQualifier {
                symbol: import.symbol.clone(),
                specifier: Arc::new(import.specifier.clone()),
                type_only: binding.declaration_kind.is_import_type_declaration(),
            });
        }

        for ancestor in node.ancestors() {
            if let Some(decl) = AnyJsDeclaration::cast_ref(&ancestor) {
                let ty = if let Some(typed_bindings) = decl
                    .as_js_variable_declaration()
                    .and_then(|decl| self.variable_declarations.get(decl.syntax()))
                {
                    let ty = typed_bindings
                        .iter()
                        .find_map(|(name, ty)| (name == binding_name).then(|| ty.clone()))
                        .unwrap_or_default();

                    if self.has_writable_reference(semantic_model, binding.range) {
                        self.widen_binding_from_writable_references(
                            scope_id,
                            &binding,
                            &ty,
                            semantic_model,
                        )
                    } else {
                        ty
                    }
                } else {
                    let data = TypeData::from_any_js_declaration(self, scope_id, &decl);
                    self.reference_to_owned_data(data)
                };

                return ty;
            } else if let Some(declaration) = AnyJsExportDefaultDeclaration::cast_ref(&ancestor) {
                let data =
                    TypeData::from_any_js_export_default_declaration(self, scope_id, &declaration);
                return self.reference_to_owned_data(data);
            } else if let Some(typed_bindings) = JsForVariableDeclaration::cast_ref(&ancestor)
                .and_then(|decl| {
                    // The iterable follows the declaration in source order, so its
                    // expressions are only cached after leaving the declaration.
                    TypeData::typed_bindings_from_js_for_statement(self, scope_id, &decl)
                })
            {
                return typed_bindings
                    .iter()
                    .find_map(|(name, ty)| (name == binding_name).then(|| ty.clone()))
                    .unwrap_or_default();
            } else if let Some(param) = JsFormalParameter::cast_ref(&ancestor) {
                if let Some(ty) =
                    self.contextual_parameter_binding_type(scope_id, &param, binding_name)
                {
                    return ty;
                }
                let ty = self
                    .function_parameters
                    .get(param.syntax())
                    .map_or_default(|param| param.binding_type(binding_name));
                if self.has_writable_reference(semantic_model, binding.range) {
                    return ty;
                }
                return self.defaulted_parameter_binding_type(scope_id, &param, ty);
            } else if let Some(param) = JsRestParameter::cast_ref(&ancestor) {
                return self
                    .function_parameters
                    .get(param.syntax())
                    .map_or_default(|param| param.binding_type(binding_name));
            } else if let Some(arrow) = JsArrowFunctionExpression::cast_ref(&ancestor)
                && let Ok(AnyJsArrowFunctionParameters::AnyJsBinding(param)) = arrow.parameters()
                && param.syntax().text_trimmed_range() == node.text_trimmed_range()
            {
                // `value => value` has no `JsFormalParameter` node.
                return TypeData::from_contextual_js_arrow_function_binding(self, scope_id, &arrow)
                    .map_or_default(|ty| self.reference_to_owned_data(ty));
            } else if let Some(param) = TsTypeParameter::cast_ref(&ancestor) {
                return match GenericTypeParameter::from_ts_type_parameter(self, scope_id, &param) {
                    Some(generic) => self.reference_to_owned_data(TypeData::from(generic)),
                    None => TypeReference::unknown(),
                };
            } else if let Some(mapped) = TsMappedType::cast_ref(&ancestor) {
                return match GenericTypeParameter::from_ts_mapped_type(&mapped) {
                    Some(generic) => self.reference_to_owned_data(TypeData::from(generic)),
                    None => TypeReference::unknown(),
                };
            } else if let Some(infer) = TsInferType::cast_ref(&ancestor) {
                return match GenericTypeParameter::from_ts_infer_type(self, scope_id, &infer) {
                    Some(generic) => self.reference_to_owned_data(TypeData::from(generic)),
                    None => TypeReference::unknown(),
                };
            }
        }

        TypeReference::unknown()
    }

    /// Binding type of an unannotated callback parameter, or `None` when the
    /// parameter is not contextually typed.
    fn contextual_parameter_binding_type(
        &mut self,
        scope_id: ScopeId,
        param: &JsFormalParameter,
        binding_name: &Text,
    ) -> Option<TypeReference> {
        let ty = TypeData::from_contextual_js_formal_parameter(self, scope_id, param)?;
        let pattern = param.binding().ok()?;
        let bindings = FunctionParameterBinding::bindings_from_any_js_binding_pattern_of_type(
            self, scope_id, &pattern, &ty,
        )?;
        let ty = bindings
            .iter()
            .find_map(|binding| (binding.name == *binding_name).then(|| binding.ty.clone()))?;
        if param.question_mark_token().is_some()
            && matches!(pattern, AnyJsBindingPattern::AnyJsBinding(_))
        {
            return Some(RawTypeId::Local(self.optional(ty)).into());
        }
        Some(ty)
    }

    /// Binding type of a parameter declared as `name: T = default`, whose
    /// default replaces `undefined` in `ty`. Returns `ty` for any other
    /// parameter.
    ///
    /// The caller must keep `ty` for a parameter that is reassigned, since an
    /// assignment can bring `undefined` back.
    fn defaulted_parameter_binding_type(
        &mut self,
        scope_id: ScopeId,
        param: &JsFormalParameter,
        ty: TypeReference,
    ) -> TypeReference {
        let Some(default) = param
            .initializer()
            .and_then(|initializer| initializer.expression().ok())
        else {
            return ty;
        };
        if param.type_annotation().is_none()
            || !matches!(param.binding(), Ok(AnyJsBindingPattern::AnyJsBinding(_)))
        {
            return ty;
        }
        let data = TypeData::from_defaulted_parameter(self, scope_id, ty, &default);
        self.reference_to_owned_data(data)
    }

    /// Widen the type of binding from its writable references.
    fn widen_binding_from_writable_references(
        &mut self,
        scope_id: ScopeId,
        binding: &JsBindingData,
        ty: &TypeReference,
        semantic_model: &SemanticModel,
    ) -> TypeReference {
        let references = self.get_writable_references(semantic_model, binding.range);
        let mut union_collector = UnionCollector::new();
        union_collector.add(ty.clone());
        let mut saw_widening_reference = false;
        for reference in references {
            let node = reference.syntax();
            let reference_scope = reference.scope().id();

            // We don't want to widen types inside the same scope
            if binding.scope_id == reference_scope {
                continue;
            }
            let assignment = node
                .ancestors()
                .skip(1)
                .find_map(|ancestor| JsAssignmentExpression::cast_ref(&ancestor))
                .and_then(|assignment| assignment.right().ok());
            if let Some(right) = assignment {
                let data = TypeData::from_any_js_expression(self, scope_id, &right);
                let assigned_type = self.reference_to_owned_data(data);
                union_collector.add(assigned_type);
                saw_widening_reference = true;
            }
        }

        if !saw_widening_reference {
            return ty.clone();
        }

        let id = self.register_type(union_collector.finish());
        RawTypeId::Local(id).into()
    }

    fn find_binding_in_scope(&self, name: &str, scope_id: ScopeId) -> Option<TsBindingReference> {
        let mut scope = self.semantic_model.scope_from_id(scope_id);
        loop {
            if let Some(binding_ref) = scope.get_binding_reference(name) {
                return Some(binding_ref);
            }
            match scope.parent() {
                Some(parent) => scope = parent,
                None => break,
            }
        }
        None
    }

    /// Given a binding name and scope, looks up the binding and, if it is a
    /// namespace or module declaration, inserts the bindings declared directly
    /// in its body into `exports`.
    fn collect_namespace_exports_for_binding(
        &self,
        name: &str,
        scope_id: ScopeId,
        exports: &mut IndexMap<Text, JsExport>,
    ) {
        let Some(binding_ref) = self.find_binding_in_scope(name, scope_id) else {
            return;
        };

        let binding_id = binding_ref.value_ty_or_ty();
        let binding = &self.bindings[binding_id.index()];

        if !binding.declaration_kind.declares_namespace() {
            return;
        }

        let Some(declaration) = self
            .semantic_model
            .as_binding_by_range(binding.range)
            .and_then(|binding| binding.tree().declaration())
            .and_then(|declaration| TsModuleDeclaration::cast(declaration.into_syntax()))
        else {
            return;
        };

        // A namespace may be declared in several blocks, which TypeScript
        // merges. For each block, members of an ambient namespace
        // (`declare namespace`, or any namespace in a declaration file) are
        // exported implicitly, unless the block has an export declaration such
        // as `export {}`. Otherwise, only members with an `export` modifier
        // are exported.
        let bodies: Vec<(TsModuleBlock, bool)> = merged_namespace_declarations(&declaration)
            .into_iter()
            .filter_map(|declaration| {
                let body = declaration.body().ok()?;
                let exports_all_members = (self.is_definition_file
                    || is_in_ambient_context(declaration.syntax()))
                    && !has_export_declaration(&body);
                Some((body, exports_all_members))
            })
            .collect();

        // We look at the syntax rather than at scopes, because members such as
        // `const` declarations live in the namespace's own scope while
        // functions, interfaces and type aliases each create a child scope.
        // This also keeps nested bindings, such as type parameters, out of the
        // exports.
        let mut members = Vec::new();
        for child_binding in &self.bindings {
            if child_binding.name.is_empty() {
                continue;
            }

            let Some((block, membership)) = self
                .semantic_model
                .as_binding_by_range(child_binding.range)
                .and_then(|binding| namespace_membership(binding.tree().syntax()))
            else {
                continue;
            };
            let Some(body_index) = bodies.iter().position(|(body, _)| body.syntax() == &block)
            else {
                continue;
            };

            let is_exported = match membership {
                NamespaceMembership::Exported => true,
                NamespaceMembership::NotExported => bodies[body_index].1,
            };
            if is_exported {
                exports
                    .entry(child_binding.name.clone())
                    .or_insert_with(|| JsExport::Own(JsOwnExport::Binding(child_binding.range)));
            }
            members.push((body_index, child_binding));
        }

        // Members listed in an export clause, such as `export { run }`.
        for (body_index, (body, _)) in bodies.iter().enumerate() {
            for (local_name, exported_name) in namespace_export_specifiers(body) {
                let member = members.iter().find(|(index, member)| {
                    *index == body_index && member.name.text() == local_name.text()
                });
                if let Some((_, member)) = member {
                    exports
                        .entry(exported_name)
                        .or_insert_with(|| JsExport::Own(JsOwnExport::Binding(member.range)));
                }
            }
        }
    }

    fn collect_exports_from(
        &mut self,
        exports: Vec<JsCollectedExport>,
    ) -> IndexMap<Text, JsExport> {
        let mut finalised_exports = IndexMap::new();

        for export in exports {
            match export {
                JsCollectedExport::ExportNamedSymbol {
                    export_name,
                    local_name,
                } => {
                    if let Some(export) = self.get_export_for_local_name(local_name) {
                        finalised_exports.insert(export_name, JsExport::Own(export));
                    }
                }
                JsCollectedExport::ExportNamedDefault { local_name } => {
                    if let Some(export) = self.get_export_for_local_name(local_name) {
                        finalised_exports
                            .insert(Text::new_static("default"), JsExport::Own(export));
                    }
                }
                JsCollectedExport::ExportDefault { ty } => {
                    let resolved = self.raw_resolved_id(&ty);

                    let export = JsExport::Own(JsOwnExport::Type(resolved));
                    finalised_exports.insert(Text::new_static("default"), export);
                }
                JsCollectedExport::ExportDefaultAssignment { ty } => {
                    let resolved = self.raw_resolved_id(&ty);
                    let mut found_members = false;

                    if let Some(data) = self.raw_type_by_resolved_id(resolved) {
                        for member in data.own_members() {
                            let Some(name) = member.name() else {
                                continue;
                            };

                            // DANGER: Normally, when resolving a type reference
                            //         retrieved through `as_raw_data()`, we
                            //         should call
                            //         `apply_module_id_to_reference()` on the
                            //         reference first. But because we know we
                            //         are resolving inside the collector,
                            //         before any module IDs _could_ be applied,
                            //         we can omit this here.
                            if let TypeReference::Resolved(RawTypeId::Local(resolved_member)) =
                                member.ty
                            {
                                let export = JsExport::Own(JsOwnExport::Type(resolved_member));
                                finalised_exports.insert(name, export);
                                found_members = true;
                            }
                        }
                    }

                    // If the resolved type has no members (e.g., the
                    // reference is still an unresolved qualifier), fall back
                    // to the scope tree to collect namespace bindings directly.
                    if !found_members
                        && let Some(data) = self.raw_type_by_resolved_id(resolved)
                        && let TypeData::Reference(TypeReference::Qualifier(qualifier)) = data
                        && let Some(first_part) = qualifier.path.iter().next()
                    {
                        self.collect_namespace_exports_for_binding(
                            first_part,
                            qualifier.scope_id,
                            &mut finalised_exports,
                        );
                    }

                    let export = JsExport::Own(JsOwnExport::Type(resolved));
                    finalised_exports.insert(Text::new_static("default"), export);
                }
                JsCollectedExport::Reexport {
                    export_name,
                    reexport,
                } => {
                    // `export * as Foo from "..."` creates a namespace export:
                    // `Foo` is an own symbol of this module (a namespace object),
                    // not a forwarded individual symbol from the target.
                    // We store the full `JsReexport` so that the JSDoc comment
                    // and resolved target path are preserved for documentation
                    // tooling and type inference.
                    if reexport.import.symbol == ImportSymbol::All {
                        finalised_exports
                            .insert(export_name, JsExport::Own(JsOwnExport::Namespace(reexport)));
                    } else {
                        finalised_exports.insert(export_name, JsExport::Reexport(reexport));
                    }
                }
            }
        }

        finalised_exports
    }

    fn get_export_for_local_name(&mut self, local_name: TokenText) -> Option<JsOwnExport> {
        let binding_ref = self
            .semantic_model
            .global_scope()
            .get_binding_reference(&local_name)?;

        let export = match binding_ref {
            TsBindingReference::Merged {
                ty,
                value_ty,
                namespace_ty,
            } => {
                let ty = ty.map(|ty| &self.bindings[ty.index()].ty);
                let value_ty = value_ty.map(|ty| &self.bindings[ty.index()].ty);
                let namespace_ty = namespace_ty.map(|ty| &self.bindings[ty.index()].ty);
                match (ty, value_ty, namespace_ty) {
                    (Some(ty1), Some(ty2), None)
                    | (Some(ty1), None, Some(ty2))
                    | (None, Some(ty1), Some(ty2))
                        if ty1 == ty2 =>
                    {
                        let ty = self.register_and_resolve(TypeData::reference(ty1.clone()));
                        JsOwnExport::Type(self.raw_id_to_local(ty))
                    }
                    (Some(ty1), Some(ty2), Some(ty3)) if ty1 == ty2 && ty2 == ty3 => {
                        let ty = self.register_and_resolve(TypeData::reference(ty1.clone()));
                        JsOwnExport::Type(self.raw_id_to_local(ty))
                    }
                    _ => {
                        let ty = self.register_and_resolve(TypeData::merged_reference(
                            ty.cloned(),
                            value_ty.cloned(),
                            namespace_ty.cloned(),
                        ));
                        JsOwnExport::Type(self.raw_id_to_local(ty))
                    }
                }
            }
            TsBindingReference::Type(binding_id)
            | TsBindingReference::ValueType(binding_id)
            | TsBindingReference::TypeAndValueType(binding_id)
            | TsBindingReference::NamespaceAndValueType(binding_id) => {
                // Get the binding range instead of storing the BindingId
                let binding_range = self.bindings[binding_id.index()].range;
                JsOwnExport::Binding(binding_range)
            }
        };

        Some(export)
    }

    fn raw_resolved_id(&mut self, ty: &TypeReference) -> TypeId {
        match ty {
            TypeReference::Resolved(RawTypeId::Local(id)) => *id,
            _ => self.register_type(Cow::Owned(TypeData::reference(ty.clone()))),
        }
    }

    fn raw_id_to_local(&mut self, id: RawTypeId) -> TypeId {
        match id {
            RawTypeId::Local(id) => id,
            RawTypeId::Global(id) => self.register_type(Cow::Owned(TypeData::reference(
                TypeReference::Resolved(RawTypeId::Global(id)),
            ))),
        }
    }

    fn raw_type_by_resolved_id(&self, id: TypeId) -> Option<&TypeData> {
        self.types.as_slice().get(id.index())
    }
}

impl RawTypeCollector for JsModuleInfoCollector {
    fn scope_for_node(&self, node: &JsSyntaxNode) -> Option<ScopeId> {
        Some(self.semantic_model.scope(node).id())
    }

    fn find_type(&self, type_data: &TypeData) -> Option<TypeId> {
        self.types.find(type_data)
    }

    fn get_by_id(&self, id: TypeId) -> &TypeData {
        self.types.get_by_id(id)
    }

    fn register_type(&mut self, type_data: Cow<TypeData>) -> TypeId {
        register_type_with_limit(
            &mut self.types,
            &mut self.diagnostics,
            type_data,
            MAX_NUM_TYPES,
        )
    }

    fn resolve_expression(
        &mut self,
        _scope_id: ScopeId,
        expr: &AnyJsExpression,
    ) -> Cow<'_, TypeData> {
        match self.parsed_expressions.get(&expr.range()) {
            Some(id) => Cow::Borrowed(self.get_by_id(*id)),
            None => Cow::Owned(TypeData::unknown()),
        }
    }

    fn reference_to_resolved_expression(
        &mut self,
        _scope_id: ScopeId,
        expression: &AnyJsExpression,
    ) -> TypeReference {
        self.parsed_expressions
            .get(&expression.range())
            .map_or_default(|id| TypeReference::Resolved(RawTypeId::Local(*id)))
    }
}

fn register_type_with_limit(
    types: &mut TypeStore,
    diagnostics: &mut Vec<JsModuleInfoDiagnostic>,
    type_data: Cow<TypeData>,
    limit: usize,
) -> TypeId {
    if let Some(id) = types.find(&type_data) {
        return id;
    }
    let unknown = TypeData::unknown();
    if type_data.as_ref() == &unknown {
        return types.insert_cow(type_data);
    }
    let unknown_id = types.find(&unknown);
    let reserved_slots = usize::from(unknown_id.is_none());
    if types.len() < limit.saturating_sub(reserved_slots) {
        return types.insert_cow(type_data);
    }

    if diagnostics.is_empty() {
        diagnostics.push(JsModuleInfoDiagnostic::exceeded_types_limit());
    }
    unknown_id.unwrap_or_else(|| types.insert_cow(Cow::Owned(unknown)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn type_limit_uses_unknown_without_growing_past_limit() {
        let mut types = TypeStore::default();
        let mut diagnostics = Vec::new();

        let number = register_type_with_limit(
            &mut types,
            &mut diagnostics,
            Cow::Owned(TypeData::Number),
            3,
        );
        let string = register_type_with_limit(
            &mut types,
            &mut diagnostics,
            Cow::Owned(TypeData::String),
            3,
        );
        let overflow = register_type_with_limit(
            &mut types,
            &mut diagnostics,
            Cow::Owned(TypeData::Boolean),
            3,
        );
        let repeated_overflow = register_type_with_limit(
            &mut types,
            &mut diagnostics,
            Cow::Owned(TypeData::BigInt),
            3,
        );

        assert_ne!(number, string);
        assert_eq!(overflow, repeated_overflow);
        assert_eq!(types.get_by_id(overflow), &TypeData::unknown());
        assert_eq!(types.len(), 3);
        assert_eq!(diagnostics.len(), 1);

        let mut types = TypeStore::from_types([TypeData::unknown()]);
        let mut diagnostics = Vec::new();
        register_type_with_limit(
            &mut types,
            &mut diagnostics,
            Cow::Owned(TypeData::Number),
            3,
        );
        register_type_with_limit(
            &mut types,
            &mut diagnostics,
            Cow::Owned(TypeData::String),
            3,
        );
        let overflow = register_type_with_limit(
            &mut types,
            &mut diagnostics,
            Cow::Owned(TypeData::Boolean),
            3,
        );

        assert_eq!(types.len(), 3);
        assert_eq!(types.get_by_id(overflow), &TypeData::unknown());
        assert_eq!(diagnostics.len(), 1);
    }
}

/// Selects how much type inference work the collector performs while
/// finalizing a module.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TypeInferenceMode {
    /// No type inference at all.
    Disabled,
    /// Collects raw type tables without resolving and flattening complete tables.
    RawTypesOnly,
}

impl JsModuleInfo {
    pub(super) fn new(
        mut collector: JsModuleInfoCollector,
        semantic_model: std::sync::Arc<biome_js_semantic::SemanticModel>,
        inference_mode: TypeInferenceMode,
        flow_roots: FlowRootScanner,
    ) -> Self {
        collector.inference_mode = inference_mode;
        let finalised = collector.finalise(&semantic_model);
        let mut named_type_ids = finalised
            .raw_binding_types
            .iter()
            .filter_map(|(range, reference)| {
                let binding = semantic_model.as_binding_by_range(*range)?;
                if !is_named_type_declaration(binding.declaration_kind()) {
                    return None;
                }
                let TypeReference::Resolved(RawTypeId::Local(type_id)) = reference else {
                    return None;
                };
                Some(InferredLocalTypeId::new(type_id.index()))
            })
            .collect::<Vec<_>>();
        named_type_ids.sort_unstable();
        named_type_ids.dedup();
        let namespace_members = collect_namespace_members(
            &semantic_model,
            &finalised.raw_types,
            &finalised.raw_binding_types,
        );
        let flow = if collector.inference_mode == TypeInferenceMode::Disabled {
            ModuleFlow::default()
        } else {
            ModuleFlow::collect(
                flow_roots,
                &semantic_model,
                &finalised.raw_types,
                &finalised.raw_binding_types,
            )
        };

        Self(Arc::new(JsModuleInfoInner {
            static_imports: Imports(collector.static_imports),
            import_paths: collector.import_paths,
            exports: Exports(finalised.exports),
            blanket_reexports: collector.blanket_reexports,
            semantic_model,
            raw_types: finalised.raw_types,
            raw_expressions: finalised.raw_expressions,
            raw_binding_types: finalised.raw_binding_types,
            named_type_ids: named_type_ids.into_boxed_slice(),
            namespace_members,
            diagnostics: collector.diagnostics.into_iter().map(Into::into).collect(),
            infer_types: collector.inference_mode != TypeInferenceMode::Disabled,
            flow,
            referenced_classes: collector.referenced_classes,
            directives: collector.directives,
        }))
    }
}

/// Whether a binding declared directly in a namespace body is exported.
enum NamespaceMembership {
    /// The member has an `export` modifier.
    Exported,
    /// The member has no `export` modifier.
    NotExported,
}

/// Returns the namespace body in which the binding with the identifier
/// `binding` is declared directly, and whether it's exported from it. Returns
/// `None` if it isn't declared directly in a namespace body, such as a
/// parameter, a type parameter, or a member of a nested namespace.
fn namespace_membership(binding: &JsSyntaxNode) -> Option<(JsSyntaxNode, NamespaceMembership)> {
    let mut declaration = binding.parent()?;

    // In `namespace B.C {}`, only `B` is a member of the enclosing namespace.
    while declaration.kind() == JsSyntaxKind::TS_QUALIFIED_MODULE_NAME {
        if declaration.text_trimmed_range().start() != binding.text_trimmed_range().start() {
            return None;
        }
        declaration = declaration.parent()?;
    }

    // In `const { a, b: [c] } = value`, the declaration is the declarator.
    while matches!(
        declaration.kind(),
        JsSyntaxKind::JS_OBJECT_BINDING_PATTERN_SHORTHAND_PROPERTY
            | JsSyntaxKind::JS_OBJECT_BINDING_PATTERN_PROPERTY
            | JsSyntaxKind::JS_OBJECT_BINDING_PATTERN_REST
            | JsSyntaxKind::JS_OBJECT_BINDING_PATTERN_PROPERTY_LIST
            | JsSyntaxKind::JS_OBJECT_BINDING_PATTERN
            | JsSyntaxKind::JS_ARRAY_BINDING_PATTERN_ELEMENT
            | JsSyntaxKind::JS_ARRAY_BINDING_PATTERN_REST_ELEMENT
            | JsSyntaxKind::JS_ARRAY_BINDING_PATTERN_ELEMENT_LIST
            | JsSyntaxKind::JS_ARRAY_BINDING_PATTERN
    ) {
        declaration = declaration.parent()?;
    }

    if !matches!(
        declaration.kind(),
        JsSyntaxKind::JS_VARIABLE_DECLARATOR
            | JsSyntaxKind::JS_FUNCTION_DECLARATION
            | JsSyntaxKind::JS_CLASS_DECLARATION
            | JsSyntaxKind::TS_DECLARE_FUNCTION_DECLARATION
            | JsSyntaxKind::TS_ENUM_DECLARATION
            | JsSyntaxKind::TS_INTERFACE_DECLARATION
            | JsSyntaxKind::TS_MODULE_DECLARATION
            | JsSyntaxKind::TS_TYPE_ALIAS_DECLARATION
            | JsSyntaxKind::TS_IMPORT_EQUALS_DECLARATION
    ) {
        return None;
    }

    let mut is_exported = false;
    for ancestor in declaration.ancestors().skip(1) {
        match ancestor.kind() {
            JsSyntaxKind::TS_MODULE_BLOCK => {
                let membership = if is_exported {
                    NamespaceMembership::Exported
                } else if declaration.kind() == JsSyntaxKind::TS_IMPORT_EQUALS_DECLARATION {
                    // An `import X = ...` alias is only a member when exported
                    // explicitly, even in an ambient namespace.
                    return None;
                } else {
                    NamespaceMembership::NotExported
                };
                return Some((ancestor, membership));
            }
            JsSyntaxKind::JS_EXPORT => is_exported = true,
            JsSyntaxKind::JS_VARIABLE_DECLARATOR_LIST
            | JsSyntaxKind::JS_VARIABLE_DECLARATION
            | JsSyntaxKind::JS_VARIABLE_STATEMENT
            | JsSyntaxKind::JS_VARIABLE_DECLARATION_CLAUSE
            | JsSyntaxKind::JS_MODULE_ITEM_LIST
            | JsSyntaxKind::TS_DECLARE_STATEMENT
            | JsSyntaxKind::TS_EXPORT_DECLARE_CLAUSE => {}
            _ => return None,
        }
    }

    None
}

/// Returns `declaration` together with the other declarations of the same
/// namespace in the same scope, which TypeScript merges into one namespace.
fn merged_namespace_declarations(declaration: &TsModuleDeclaration) -> Vec<TsModuleDeclaration> {
    let name = |declaration: &TsModuleDeclaration| {
        declaration.name().ok().and_then(|name| match name {
            AnyTsModuleName::AnyTsIdentifierBinding(binding) => {
                Some(binding.syntax().text_trimmed().to_string())
            }
            AnyTsModuleName::TsQualifiedModuleName(_) => None,
        })
    };
    let is_list = |node: &JsSyntaxNode| {
        matches!(
            node.kind(),
            JsSyntaxKind::JS_MODULE_ITEM_LIST | JsSyntaxKind::JS_STATEMENT_LIST
        )
    };

    let container = declaration.syntax().ancestors().skip(1).find(is_list);
    let (Some(container), Some(target_name)) = (container, name(declaration)) else {
        return vec![declaration.clone()];
    };

    container
        .descendants()
        .filter_map(TsModuleDeclaration::cast)
        .filter(|candidate| {
            candidate
                .syntax()
                .ancestors()
                .skip(1)
                .find(is_list)
                .as_ref()
                == Some(&container)
                && name(candidate).as_ref() == Some(&target_name)
        })
        .collect()
}

/// Returns the local and exported names of the specifiers in the export
/// clauses of a namespace body, such as `export { run, load as fetch }`.
fn namespace_export_specifiers(body: &TsModuleBlock) -> Vec<(TokenText, Text)> {
    let mut specifiers = Vec::new();
    for item in body.items() {
        let Some(clause) = biome_js_syntax::JsExport::cast(item.into_syntax())
            .and_then(|export| export.export_clause().ok())
        else {
            continue;
        };
        let AnyJsExportClause::JsExportNamedClause(clause) = clause else {
            continue;
        };
        for specifier in clause.specifiers().into_iter().flatten() {
            let local_name = match &specifier {
                AnyJsExportNamedSpecifier::JsExportNamedShorthandSpecifier(specifier) => {
                    specifier.name()
                }
                AnyJsExportNamedSpecifier::JsExportNamedSpecifier(specifier) => {
                    specifier.local_name()
                }
            }
            .and_then(|name| name.value_token());
            if let (Ok(local_name), Ok(exported_name)) = (local_name, specifier.exported_name()) {
                specifiers.push((local_name.token_text_trimmed(), exported_name));
            }
        }
    }
    specifiers
}

/// Returns whether the namespace `declaration` is in an ambient context, that
/// is, declared with `declare` or nested in a namespace declared with it.
fn is_in_ambient_context(declaration: &JsSyntaxNode) -> bool {
    declaration.ancestors().skip(1).any(|ancestor| {
        matches!(
            ancestor.kind(),
            JsSyntaxKind::TS_DECLARE_STATEMENT | JsSyntaxKind::TS_EXPORT_DECLARE_CLAUSE
        )
    })
}

/// Returns whether the namespace body has an export declaration such as
/// `export {}` or `export * from "..."`, which turns off the implicit export
/// of the members of an ambient namespace.
fn has_export_declaration(body: &TsModuleBlock) -> bool {
    body.items().into_iter().any(|item| {
        biome_js_syntax::JsExport::cast(item.into_syntax())
            .and_then(|export| export.export_clause().ok())
            .is_some_and(|clause| {
                matches!(
                    clause,
                    AnyJsExportClause::JsExportNamedClause(_)
                        | AnyJsExportClause::JsExportNamedFromClause(_)
                        | AnyJsExportClause::JsExportFromClause(_)
                )
            })
    })
}

/// Groups the bindings declared inside each `namespace` or `module`
/// declaration by the raw type ID of that declaration.
///
/// See [`JsModuleInfoInner::namespace_members`] for the ordering contract.
fn collect_namespace_members(
    semantic_model: &SemanticModel,
    raw_types: &[RawTypeData],
    raw_binding_types: &FxHashMap<TextRange, TypeReference>,
) -> FxHashMap<TypeId, Box<[NamespaceMember]>> {
    let mut members = FxHashMap::<TypeId, Vec<NamespaceMember>>::default();
    for binding in semantic_model.all_bindings() {
        let Some(TypeReference::Resolved(RawTypeId::Local(type_id))) =
            raw_binding_types.get(&binding.range())
        else {
            continue;
        };
        if !matches!(
            raw_types.get(type_id.index()),
            Some(RawTypeData::Module(_) | RawTypeData::Namespace(_))
        ) {
            continue;
        }
        let Some(declaration) = binding
            .tree()
            .declaration()
            .and_then(|declaration| TsModuleDeclaration::cast(declaration.into_syntax()))
        else {
            continue;
        };

        let entry = members.entry(*type_id).or_default();
        for member in semantic_model.scope(declaration.syntax()).bindings() {
            let Ok(name) = member.tree().name_token() else {
                continue;
            };
            entry.push(NamespaceMember {
                name: name.token_text_trimmed().into(),
                range: member.range(),
            });
        }
    }

    members
        .into_iter()
        .filter(|(_, members)| !members.is_empty())
        .map(|(type_id, members)| (type_id, members.into_boxed_slice()))
        .collect()
}

struct FinalisedModuleTypes {
    exports: IndexMap<Text, JsExport>,
    raw_types: Vec<RawTypeData>,
    raw_expressions: FxHashMap<TextRange, TypeReference>,
    raw_binding_types: FxHashMap<TextRange, TypeReference>,
}
