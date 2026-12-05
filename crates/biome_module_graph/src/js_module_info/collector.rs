use super::flow::{FlowRootScanner, ModuleFlow};
use crate::css_module_info::CssClassReference;
use std::{borrow::Cow, sync::Arc};

use biome_js_semantic::{BindingId, Reference, ScopeId, SemanticModel, TsBindingReference};
use biome_js_syntax::{
    AnyJsArrowFunctionParameters, AnyJsBindingPattern, AnyJsCombinedSpecifier, AnyJsDeclaration,
    AnyJsExportDefaultDeclaration, AnyJsExpression, AnyJsImportClause, AnyTsType,
    JsArrowFunctionExpression, JsAssignmentExpression, JsCatchDeclaration,
    JsForVariableDeclaration, JsFormalParameter, JsIdentifierExpression, JsLanguage,
    JsRestParameter, JsSyntaxNode, JsVariableDeclaration, JsVariableKind, TsEnumDeclaration,
    TsEnumMember, TsEnumMemberList, TsGlobalDeclaration, TsInferType, TsInterfaceDeclaration,
    TsLiteralEnumMemberName, TsMappedType, TsModuleDeclaration, TsTypeParameter,
    binding_ext::AnyJsBindingDeclaration, inner_string_text,
};
use biome_js_type_info::{
    Class, EnumTypes, Function, FunctionParameter, FunctionParameterBinding, GenericTypeParameter,
    Interface, RawTypeCollector, RawTypeData, RawTypeId, TypeData, TypeId, TypeImportQualifier,
    TypeMember, TypeMemberKind, TypeReference, TypeStore, UnionCollector,
    global_type_id_for_type_name, resolved::InferredLocalTypeId, specialized_first,
};
use biome_rowan::{AstNode, SyntaxKindSet, Text, TextRange, TokenText};
use indexmap::IndexMap;
use rustc_hash::FxHashMap;

use super::utils::MAX_NUM_TYPES;
use super::{
    ContributedInterface, Exports, ImportSymbol, Imports, JsExport, JsImport, JsModuleInfo,
    JsModuleInfoDiagnostic, JsModuleInfoInner, JsOwnExport, JsReexport, ModuleAugmentation,
    ModuleContributions, NamespaceMember, binding::JsBindingData, is_named_type_declaration,
    order_merged_overloads,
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

    /// The types of the enum declarations whose name or members have had
    /// their types inferred, by the range of the declaration.
    enum_declarations: FxHashMap<TextRange, EnumTypes>,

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

    /// CSS class references from JSX `className` or `class` attributes
    /// (static string literals only).
    pub(super) referenced_classes: Vec<CssClassReference>,

    /// Values of the module's directives, without quotes, in source order.
    pub(super) directives: Box<[TokenText]>,
    /// The interfaces that [`Self::register_contribution`] registered, until
    /// [`Self::finalise_contributions`] records them.
    contribution_declarations: Vec<ContributionDeclaration>,

    /// The interfaces that the module merges into declarations that it
    /// doesn't own, once finalised.
    pub(super) contributions: ModuleContributions,
}

/// Where an interface that a module declares merges, as TypeScript merges
/// it.
pub(super) enum ContributionTarget {
    /// Into the module that the specifier of its `declare module
    /// "specifier" {}` block names.
    Module(TokenText),
    /// Into the globals, from a `declare global {}` block or the top level
    /// of a declaration script.
    Global,
}

/// An interface that a module merges into a declaration that it doesn't
/// own, before its type is collected.
struct ContributionDeclaration {
    target: ContributionTarget,
    name: TokenText,
    /// The range of the interface's name, which identifies its binding.
    range: TextRange,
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
            enum_declarations: FxHashMap::default(),
            parsed_expressions: FxHashMap::default(),
            import_paths: ImportPathMap::default(),
            exports: Vec::new(),
            blanket_reexports: Vec::new(),
            types: TypeStore::default(),
            static_imports: IndexMap::new(),
            diagnostics: Vec::new(),
            inference_mode: TypeInferenceMode::Disabled,
            referenced_classes: Vec::new(),
            directives: Box::default(),
            contribution_declarations: Vec::new(),
            contributions: ModuleContributions::default(),
        }
    }

    /// Registers `interface` as merging into `target`. Nothing is recorded
    /// when the interface has no name.
    pub(super) fn register_contribution(
        &mut self,
        target: ContributionTarget,
        interface: &TsInterfaceDeclaration,
    ) {
        let Some(id) = interface
            .id()
            .ok()
            .and_then(|id| id.as_ts_identifier_binding().cloned())
        else {
            return;
        };
        let Ok(name) = id.name_token() else {
            return;
        };
        self.contribution_declarations
            .push(ContributionDeclaration {
                target,
                name: name.token_text_trimmed(),
                range: id.syntax().text_trimmed_range(),
            });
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
            self.finalise_contributions();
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

        for scope in semantic_model.scopes() {
            let scope_range = scope.range();
            for set in scope.merged_type_declarations() {
                // TypeScript merges a declaration in a `declare global` block
                // into the global type, not into the module's declarations
                // of the name, while Biome binds both in the module's scope.
                let (global, local): (Vec<_>, Vec<_>) = set.into_iter().partition(|id| {
                    semantic_model
                        .as_binding_by_range(self.bindings[id.index()].range)
                        .is_some_and(|binding| {
                            binding
                                .syntax()
                                .ancestors()
                                .find(|node| TsGlobalDeclaration::can_cast(node.kind()))
                                .is_some_and(|global| {
                                    scope_range.contains_range(global.text_trimmed_range())
                                })
                        })
                });
                for set in [local, global] {
                    if set.len() > 1 {
                        self.merge_type_declarations(&set);
                    }
                }
            }
        }

        // A set of same-name function overloads becomes an object with one call
        // signature per declaration, in the order that TypeScript tries them,
        // placed on the binding that name resolution returns for the set (its
        // last one) so a call site can select among them.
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
                let signatures = specialized_first(self, signatures, |member| &member.ty);
                let representative = set.last().expect("overload set has 2+ entries").index();
                (representative, signatures)
            })
            .collect();
        for (representative, signatures) in carriers {
            let ty = self.reference_to_owned_data(TypeData::object_with_members(signatures.into()));
            self.bindings[representative].ty = ty;
        }
    }

    /// Gives every binding of `set` the one type that TypeScript merges its
    /// declarations into. `set` holds the interface and class declarations of
    /// one name in one scope, in source order. Name resolution and exports can
    /// pick any binding of the set, in a type or a value position, and each
    /// one names the merged type.
    ///
    /// Interfaces merge into an interface with the `extends` clauses and
    /// members of all of them in source order. A class and interfaces merge
    /// into the class, with the class's members first, and the `extends`
    /// clauses of the interfaces as its [`Class::interface_bases`]. The
    /// merged type has the type parameters of the declaration that lists the
    /// most of them. Member lookup takes the first member of a name, so the
    /// first declaration of a property decides its type and whether it is
    /// readonly, as in TypeScript. A method that several declarations declare
    /// becomes one member with the overloads of all of them, in TypeScript's
    /// order (see [`Self::with_merged_methods`]). The merged type keeps the
    /// scope of the class or the first interface, which tells it apart from
    /// an equal set in another scope.
    ///
    /// The bindings keep their own types when the set has two classes, which
    /// TypeScript rejects (TS2300), or when a declaration has no collected
    /// type. The bindings get Unknown in two cases:
    ///
    /// - A declaration's type parameters don't match the first type
    ///   parameters of the merged type by name, or leave out one without a
    ///   default (TS2428).
    /// - An interface gives a class a construct signature. Biome would take
    ///   that signature as the class's constructor.
    fn merge_type_declarations(&mut self, set: &[BindingId]) {
        let mut type_ids = Vec::with_capacity(set.len());
        for id in set {
            let TypeReference::Resolved(RawTypeId::Local(type_id)) = self.bindings[id.index()].ty
            else {
                return;
            };
            type_ids.push(type_id);
        }

        let mut class = None;
        let mut interfaces = Vec::with_capacity(type_ids.len());
        for type_id in &type_ids {
            match self.types.get_by_id(*type_id) {
                TypeData::Class(declaration) if class.is_none() => class = Some(declaration),
                TypeData::Interface(declaration) => interfaces.push(declaration),
                _ => return,
            }
        }
        let declared_type_parameters: Vec<_> = class
            .map(|class| &class.type_parameters)
            .into_iter()
            .chain(
                interfaces
                    .iter()
                    .map(|interface| &interface.type_parameters),
            )
            .collect();
        let Some(type_parameters) =
            declared_type_parameters
                .iter()
                .copied()
                .reduce(|longest, next| {
                    if next.len() > longest.len() {
                        next
                    } else {
                        longest
                    }
                })
        else {
            return;
        };
        let generic = |reference: &TypeReference| match reference {
            TypeReference::Resolved(RawTypeId::Local(id)) => match self.types.get_by_id(*id) {
                TypeData::Generic(generic) => Some(generic),
                _ => None,
            },
            _ => None,
        };
        // As in TypeScript, a declaration can list a prefix of the type
        // parameters of the merged type, when each one it leaves out has a
        // default, as in `interface S {}` next to `class S<T = {}> {}`.
        let declares_type_parameters = |declared: &[TypeReference]| {
            declared.len() <= type_parameters.len()
                && declared
                    .iter()
                    .zip(type_parameters.iter())
                    .all(|(own, merged)| {
                        generic(own)
                            .zip(generic(merged))
                            .is_some_and(|(own, merged)| own.name == merged.name)
                    })
                && type_parameters[declared.len()..]
                    .iter()
                    .all(|merged| generic(merged).is_some_and(|merged| merged.default.is_known()))
        };
        let is_unmergeable = !declared_type_parameters
            .iter()
            .all(|declared| declares_type_parameters(declared))
            || class.is_some()
                && interfaces
                    .iter()
                    .flat_map(|interface| interface.members.iter())
                    .any(TypeMember::is_constructor);

        let ty = if is_unmergeable {
            TypeReference::unknown()
        } else {
            let extends = interfaces
                .iter()
                .flat_map(|interface| interface.extends.iter().cloned());
            let interface_members = interfaces
                .iter()
                .flat_map(|interface| interface.members.iter().cloned());
            let merged = match (class, interfaces.first()) {
                (Some(class), _) => TypeData::Class(Box::new(Class {
                    name: class.name.clone(),
                    type_parameters: type_parameters.clone(),
                    extends: class.extends.clone(),
                    implements: class.implements.clone(),
                    interface_bases: extends.collect(),
                    members: class
                        .members
                        .iter()
                        .cloned()
                        .chain(interface_members)
                        .collect(),
                    scope_id: class.scope_id,
                })),
                (None, Some(first)) => TypeData::Interface(Box::new(Interface {
                    name: first.name.clone(),
                    type_parameters: type_parameters.clone(),
                    extends: extends.collect(),
                    members: interface_members.collect(),
                    scope_id: first.scope_id,
                })),
                (None, None) => return,
            };
            let merged = self.with_merged_methods(&type_ids, merged);
            self.reference_to_owned_data(merged)
        };
        for id in set {
            self.bindings[id.index()].ty = ty.clone();
        }
    }

    /// Returns the merged class or interface `merged` with the overloads of
    /// each method that two or more of its `declarations` declare merged
    /// into one member.
    ///
    /// `declarations` are in source order. The merged member orders the
    /// overloads as TypeScript does, so a later declaration's overloads are
    /// tried first (see [`order_merged_overloads`]). It takes the place of
    /// the method's first member, and the method's other members are
    /// removed.
    ///
    /// A method keeps its first declaration's member when a declaration
    /// gives its name to something else, such as a property, which
    /// TypeScript rejects, or when the declarations disagree on whether it
    /// is optional.
    ///
    /// For example, `[o.f(0)]` is `[2]` with these declarations:
    ///
    /// ```ts
    /// interface O { f(x: unknown): 1 }
    /// interface O { f(x: unknown): 2 }
    /// ```
    fn with_merged_methods(&mut self, declarations: &[TypeId], merged: TypeData) -> TypeData {
        struct Method {
            name: Text,
            is_optional: bool,
            signatures: Vec<Vec<(TypeReference, bool)>>,
            is_mergeable: bool,
        }

        let mut methods: Vec<Method> = Vec::new();
        let mut method_indices: FxHashMap<_, usize> = FxHashMap::default();
        for type_id in declarations {
            let members = match self.types.get_by_id(*type_id) {
                TypeData::Class(class) => &class.members,
                TypeData::Interface(interface) => &interface.members,
                _ => continue,
            };
            for member in members.iter() {
                if member.kind.is_static() {
                    continue;
                }
                let Some(name) = member.kind.name() else {
                    continue;
                };
                let method = match &member.kind {
                    TypeMemberKind::Named(_) => self.method_signatures(&member.ty, false),
                    TypeMemberKind::NamedOptional(_) => self.method_signatures(&member.ty, true),
                    _ => None,
                };
                let is_optional = member.kind.is_optional();
                match method_indices.get(&name) {
                    Some(&index) => {
                        let entry = &mut methods[index];
                        match method {
                            Some(signatures) if entry.is_optional == is_optional => {
                                entry.signatures.push(signatures);
                            }
                            _ => entry.is_mergeable = false,
                        }
                    }
                    None => {
                        method_indices.insert(name.clone(), methods.len());
                        methods.push(Method {
                            name,
                            is_optional,
                            is_mergeable: method.is_some(),
                            signatures: method.into_iter().collect(),
                        });
                    }
                }
            }
        }

        let mut merged_types = FxHashMap::default();
        for method in methods {
            if !method.is_mergeable || method.signatures.len() < 2 {
                continue;
            }
            let signatures = order_merged_overloads(method.signatures);
            let ty = match signatures.as_slice() {
                [signature] => signature.clone(),
                _ => self.reference_to_owned_data(TypeData::object_with_members(
                    signatures
                        .into_iter()
                        .map(|ty| TypeMember {
                            kind: TypeMemberKind::CallSignature,
                            ty,
                        })
                        .collect(),
                )),
            };
            let ty = if method.is_optional {
                RawTypeId::Local(self.optional(ty)).into()
            } else {
                ty
            };
            merged_types.insert(method.name, (ty, false));
        }
        if merged_types.is_empty() {
            return merged;
        }

        let mut merge_members = |members: &[TypeMember]| -> Box<[TypeMember]> {
            members
                .iter()
                .filter_map(|member| {
                    let name = member.kind.name().filter(|_| !member.kind.is_static());
                    let Some((ty, placed)) = name.and_then(|name| merged_types.get_mut(&name))
                    else {
                        return Some(member.clone());
                    };
                    if std::mem::replace(placed, true) {
                        return None;
                    }
                    Some(TypeMember {
                        kind: member.kind.clone(),
                        ty: ty.clone(),
                    })
                })
                .collect()
        };
        match merged {
            TypeData::Class(mut class) => {
                class.members = merge_members(&class.members);
                TypeData::Class(class)
            }
            TypeData::Interface(mut interface) => {
                interface.members = merge_members(&interface.members);
                TypeData::Interface(interface)
            }
            other => other,
        }
    }

    /// Returns the call signatures of a method whose type is `ty`, each
    /// paired with whether it is specialized (see [`Self::is_specialized`]).
    /// Returns `None` when `ty` isn't a method's type, as for a property.
    ///
    /// A method's type is a named function, or an object with one call
    /// signature per overload. An optional method's type also includes
    /// `undefined`.
    fn method_signatures(
        &self,
        ty: &TypeReference,
        is_optional: bool,
    ) -> Option<Vec<(TypeReference, bool)>> {
        let data = self.local_data(ty)?;
        if is_optional {
            // The type of an optional method is the method's type and
            // `undefined`, as `RawTypeCollector::optional` builds it.
            let TypeData::Union(union) = data else {
                return None;
            };
            let [function, _undefined] = union.types() else {
                return None;
            };
            return self.method_signatures(function, false);
        }
        match data {
            TypeData::Function(function) if function.name.is_some() => {
                Some(vec![(ty.clone(), self.is_specialized(function))])
            }
            TypeData::Object(object)
                if object.prototype.is_none()
                    && !object.members.is_empty()
                    && object
                        .members
                        .iter()
                        .all(|member| member.kind.is_call_signature()) =>
            {
                object
                    .members
                    .iter()
                    .map(|member| match self.local_data(&member.ty)? {
                        TypeData::Function(function) => {
                            Some((member.ty.clone(), self.is_specialized(function)))
                        }
                        _ => None,
                    })
                    .collect()
            }
            _ => None,
        }
    }

    /// Returns whether TypeScript tries `function` before the other
    /// overloads of its method, as [`Function::is_specialized`] tells.
    fn is_specialized(&self, function: &Function) -> bool {
        function.is_specialized(|ty| self.local_data(ty))
    }

    /// Returns the data of a reference to the module's own table.
    fn local_data(&self, reference: &TypeReference) -> Option<&TypeData> {
        let TypeReference::Resolved(RawTypeId::Local(id)) = reference else {
            return None;
        };
        Some(self.types.get_by_id(*id))
    }

    /// Records the interfaces that [`Self::register_contribution`]
    /// registered in [`Self::contributions`], with the raw types of their
    /// declarations.
    ///
    /// Also makes each interface's name refer to what the interface merges
    /// into: the export of the augmented module, or the global that the
    /// standard library declares with the name. A global name that the library
    /// doesn't declare keeps naming the module's declaration. This matches
    /// TypeScript, where the declaring module sees the merged type. For
    /// example, `X` names the merged `X` of `./a` inside
    /// `declare module "./a" { interface X { self(): X } }`, and `String`
    /// names the global `String` after `declare global { interface String {} }`.
    ///
    /// Runs after the collector merges the interfaces of one name in one
    /// block, so an interface declared twice in a block is one contribution.
    /// An interface whose type isn't collected, as for a merge that
    /// TypeScript rejects, contributes nothing.
    fn finalise_contributions(&mut self) {
        if self.contribution_declarations.is_empty() {
            return;
        }
        let bindings_by_range: FxHashMap<_, _> = self
            .bindings
            .iter()
            .enumerate()
            .map(|(index, binding)| (binding.range, index))
            .collect();
        let mut augmentations: Vec<(JsImport, Vec<ContributedInterface>)> = Vec::new();
        let mut globals: Vec<ContributedInterface> = Vec::new();
        for declaration in std::mem::take(&mut self.contribution_declarations) {
            let Some(&index) = bindings_by_range.get(&declaration.range) else {
                continue;
            };
            let TypeReference::Resolved(RawTypeId::Local(type_id)) = self.bindings[index].ty else {
                continue;
            };
            if !matches!(self.types.get_by_id(type_id), TypeData::Interface(_)) {
                continue;
            }
            let name = Text::from(declaration.name);
            let interface = ContributedInterface {
                name: name.clone(),
                type_id,
            };
            let interfaces = match declaration.target {
                ContributionTarget::Module(specifier) => {
                    let specifier = Text::from(specifier);
                    self.bindings[index].ty = TypeReference::from(TypeImportQualifier {
                        symbol: ImportSymbol::Named(name),
                        specifier: Arc::new(specifier.clone()),
                        type_only: true,
                    });
                    match augmentations
                        .iter()
                        .position(|(import, _)| import.specifier == specifier)
                    {
                        Some(position) => &mut augmentations[position].1,
                        None => {
                            augmentations.push((
                                JsImport {
                                    specifier,
                                    symbol: ImportSymbol::All,
                                },
                                Vec::new(),
                            ));
                            &mut augmentations
                                .last_mut()
                                .expect("an augmentation was just pushed")
                                .1
                        }
                    }
                }
                ContributionTarget::Global => {
                    if let Some(id) = global_type_id_for_type_name(name.text()) {
                        self.bindings[index].ty = TypeReference::Resolved(RawTypeId::Global(id));
                    }
                    &mut globals
                }
            };
            if !interfaces
                .iter()
                .any(|recorded| recorded.type_id == interface.type_id)
            {
                interfaces.push(interface);
            }
        }
        self.contributions = ModuleContributions {
            augmentations: augmentations
                .into_iter()
                .map(|(import, interfaces)| ModuleAugmentation {
                    import,
                    interfaces: interfaces.into_boxed_slice(),
                })
                .collect(),
            globals: globals.into_boxed_slice(),
        };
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

        // Each member of an enum is a binding of its own, inside the enum.
        if let Some(name) = TsLiteralEnumMemberName::cast_ref(node) {
            return self.enum_member_type(&name);
        }

        for ancestor in node.ancestors() {
            if let Some(decl) = AnyJsDeclaration::cast_ref(&ancestor) {
                if let AnyJsDeclaration::TsEnumDeclaration(declaration) = &decl {
                    return self.enum_types(declaration).declaration.clone();
                }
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
            } else if let Some(catch) = JsCatchDeclaration::cast_ref(&ancestor) {
                return self.catch_binding_type(scope_id, &catch, binding_name);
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

    /// Returns the type of the enum member whose name is `name`, the literal
    /// type of its value as [`EnumTypes`] computes it, or Unknown.
    ///
    /// Also gives that type to each read of the member by its name, as `A`
    /// in `B = A` inside the enum. The semantic model resolves such a read to
    /// the member, but a name lookup in the enum's scope, as the collected
    /// type of the read does, doesn't find members.
    fn enum_member_type(&mut self, name: &TsLiteralEnumMemberName) -> TypeReference {
        let Some(declaration) = name
            .parent::<TsEnumMember>()
            .and_then(|member| member.parent::<TsEnumMemberList>())
            .and_then(|members| members.parent::<TsEnumDeclaration>())
        else {
            return TypeReference::unknown();
        };
        let range = name.range();
        let ty = self
            .enum_types(&declaration)
            .members
            .iter()
            .find_map(|(member, ty)| (*member == range).then(|| ty.clone()))
            .unwrap_or_default();
        if let Some(binding) = self.semantic_model.as_binding_by_range(range) {
            let mut reads = binding.all_reads().peekable();
            if reads.peek().is_some() {
                let id = self.raw_resolved_id(&ty);
                for read in reads {
                    let range = read.syntax().text_trimmed_range();
                    if let Some(expression) = self.parsed_expressions.get_mut(&range) {
                        *expression = id;
                    }
                }
            }
        }
        ty
    }

    /// Returns the types of `declaration` and its members, computing them on
    /// first use.
    ///
    /// An enum whose name another declaration of its scope declares too, as a
    /// second declaration of the enum or a namespace, merges with it in
    /// TypeScript. Biome doesn't merge them, so the name and the members of
    /// such an enum have Unknown types.
    fn enum_types(&mut self, declaration: &TsEnumDeclaration) -> &EnumTypes {
        let range = declaration.range();
        if !self.enum_declarations.contains_key(&range) {
            let types = if self.is_merged_enum(declaration) {
                EnumTypes::default()
            } else {
                let scope_id = self.semantic_model.scope(declaration.syntax()).id();
                EnumTypes::from_ts_enum_declaration(self, scope_id, declaration)
            };
            self.enum_declarations.insert(range, types);
        }
        &self.enum_declarations[&range]
    }

    /// Returns whether the scope that declares the name of `declaration`
    /// declares that name more than once. An enum without a name counts as
    /// merged.
    fn is_merged_enum(&self, declaration: &TsEnumDeclaration) -> bool {
        let Ok(id) = declaration.id() else {
            return true;
        };
        let range = id.range();
        let Some(enum_binding) = self.bindings.iter().find(|binding| binding.range == range) else {
            return true;
        };
        let scope_id = self.declaring_scope(enum_binding);
        self.bindings.iter().any(|binding| {
            binding.range != range
                && binding.name == enum_binding.name
                && self.declaring_scope(binding) == scope_id
        })
    }

    /// Returns the scope that declares `binding`: the scope that its
    /// declaration hoists it to, as the scope around an enum, a class, or a
    /// namespace for its name, or the scope around the binding otherwise.
    fn declaring_scope(&self, binding: &JsBindingData) -> ScopeId {
        self.semantic_model
            .as_binding_by_range(binding.range)
            .and_then(|declared| self.semantic_model.scope_hoisted_to(&declared.syntax()))
            .map_or(binding.scope_id, |scope| scope.id())
    }

    /// Type of the variable `binding_name` that the `catch` clause `catch`
    /// declares. The type is the clause's annotation, or the `unknown` keyword
    /// without one, which matches TypeScript with `--strict`
    /// (`useUnknownInCatchVariables`). TypeScript accepts only `unknown` or
    /// `any` as the annotation. A variable in a destructuring pattern, such as
    /// `message` in `catch ({ message })`, is `any` when the clause's type is
    /// `unknown` or `any`, as in TypeScript, which reports an error for each
    /// property or element that it reads from `unknown`. With another
    /// annotation, it has the type of that property.
    fn catch_binding_type(
        &mut self,
        scope_id: ScopeId,
        catch: &JsCatchDeclaration,
        binding_name: &Text,
    ) -> TypeReference {
        let Ok(pattern) = catch.binding() else {
            return TypeReference::unknown();
        };
        let ty = match catch.type_annotation() {
            Some(annotation) => match annotation.ty() {
                Ok(AnyTsType::TsAnyType(_) | AnyTsType::TsUnknownType(_))
                    if !matches!(pattern, AnyJsBindingPattern::AnyJsBinding(_)) =>
                {
                    return self.reference_to_owned_data(TypeData::AnyKeyword);
                }
                Ok(ty) => TypeData::from_any_ts_type(self, scope_id, &ty),
                Err(_) => return TypeReference::unknown(),
            },
            None if !matches!(pattern, AnyJsBindingPattern::AnyJsBinding(_)) => {
                return self.reference_to_owned_data(TypeData::AnyKeyword);
            }
            None => TypeData::UnknownKeyword,
        };
        FunctionParameterBinding::bindings_from_any_js_binding_pattern_of_type(
            self, scope_id, &pattern, &ty,
        )
        .and_then(|bindings| {
            bindings
                .iter()
                .find_map(|binding| (binding.name == *binding_name).then(|| binding.ty.clone()))
        })
        .unwrap_or_default()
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
    /// namespace or module declaration, inserts all direct child-scope bindings
    /// into `exports`.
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

        // Collect bindings from immediate child scopes of the namespace
        // binding's scope.
        for child_binding in &self.bindings {
            if child_binding.name.is_empty() {
                continue;
            }

            let child_scope = &self.semantic_model.scope_from_id(child_binding.scope_id);
            if child_scope
                .parent()
                .is_some_and(|parent| parent.id() == binding.scope_id)
            {
                exports
                    .entry(child_binding.name.clone())
                    .or_insert_with(|| JsExport::Own(JsOwnExport::Binding(child_binding.range)));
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
    fn const_initializer(&self, identifier: &JsIdentifierExpression) -> Option<AnyJsExpression> {
        let binding = self.semantic_model.binding(&identifier.name().ok()?)?;
        let AnyJsBindingDeclaration::JsVariableDeclarator(declarator) =
            binding.tree().declaration()?
        else {
            return None;
        };
        if !matches!(declarator.id(), Ok(AnyJsBindingPattern::AnyJsBinding(_)))
            || declarator.variable_annotation().is_some()
            || declarator.declaration()?.variable_kind().ok()? != JsVariableKind::Const
            || declarator.syntax().text_trimmed_range().end()
                > identifier.syntax().text_trimmed_range().start()
        {
            return None;
        }
        declarator.initializer()?.expression().ok()
    }

    fn scope_for_node(&self, node: &JsSyntaxNode) -> Option<ScopeId> {
        Some(self.semantic_model.scope(node).id())
    }

    fn enclosing_scope_for_node(&self, node: &JsSyntaxNode) -> Option<ScopeId> {
        self.semantic_model
            .scope(node)
            .parent()
            .map(|scope| scope.id())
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
        let contributions = std::mem::take(&mut collector.contributions);
        // A contribution's binding refers to what it merges into, but its
        // own declaration keeps its identity.
        let contributed_type_ids = contributions
            .augmentations
            .iter()
            .flat_map(|augmentation| augmentation.interfaces.iter())
            .chain(contributions.globals.iter())
            .map(|interface| InferredLocalTypeId::new(interface.type_id.index()));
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
            .chain(contributed_type_ids)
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
            contributions,
        }))
    }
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
