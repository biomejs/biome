use crate::css_module_info::CssClassReference;
use biome_js_semantic::ScopeId;
use biome_js_syntax::{
    AnyJsArrayBindingPatternElement, AnyJsBinding, AnyJsBindingPattern, AnyJsDeclarationClause,
    AnyJsExportClause, AnyJsExportDefaultDeclaration, AnyJsExpression, AnyJsImportLike,
    AnyJsModuleItem, AnyJsObjectBindingPatternMember, AnyJsRoot, AnyJsStatement,
    AnyJsxAttributeName, AnyJsxAttributeValue, AnyTsExternalModuleDeclarationBody,
    AnyTsIdentifierBinding, AnyTsModuleName, AnyTsModuleReference, JsExport, JsExportFromClause,
    JsExportNamedFromClause, JsExportNamedSpecifierList, JsIdentifierBinding, JsModuleItemList,
    JsVariableDeclaratorList, JsxAttribute, TsExportAssignmentClause, TsInterfaceDeclaration,
    unescape_js_string,
};
use biome_js_type_info::{ImportSymbol, RawTypeCollector, TypeData, TypeReference};
use biome_languages::JsFileSource;
use biome_rowan::{AstNode, AstNodeList, TokenText, WalkEvent};
use camino::Utf8PathBuf;
use either::Either;

use crate::{
    JsImport, JsImportPhase, JsModuleInfo, JsReexport,
    js_module_info::collector::{ContributionTarget, JsCollectedExport, TypeInferenceMode},
    js_module_info::flow::FlowRootScanner,
};

use super::collector::JsModuleInfoCollector;

pub(crate) struct JsModuleVisitor {
    root: AnyJsRoot,
    file_path: Utf8PathBuf,
    semantic_model: std::sync::Arc<biome_js_semantic::SemanticModel>,
    inference_mode: TypeInferenceMode,
}

impl JsModuleVisitor {
    pub fn new(
        root: AnyJsRoot,
        file_path: Utf8PathBuf,
        semantic_model: std::sync::Arc<biome_js_semantic::SemanticModel>,
        inference_mode: TypeInferenceMode,
    ) -> Self {
        Self {
            root,
            file_path,
            semantic_model,
            inference_mode,
        }
    }

    pub fn collect_info(mut self) -> JsModuleInfo {
        let mut collector = JsModuleInfoCollector::new(self.semantic_model.clone());
        collector.directives = self.collect_directives();
        let mut flow_roots = FlowRootScanner::default();
        // Declaration files contain no code that runs, so no root can need flow.
        let scan_flow_roots = self.inference_mode != TypeInferenceMode::Disabled
            && !JsFileSource::try_from(self.file_path.as_path())
                .is_ok_and(|source| source.language().is_definition_file());

        let kinds = AnyJsImportLike::KIND_SET
            .union(JsExport::KIND_SET)
            .union(JsxAttribute::KIND_SET)
            .union(JsModuleInfoCollector::LEAVE_NODE_KINDS);
        let root = self.root.syntax().clone();
        // The flow root scanner must see every node, not only the kinds that
        // the collector visits.
        let events = if scan_flow_roots {
            Either::Left(root.preorder())
        } else {
            Either::Right(root.preorder_of_kinds(kinds))
        };
        for event in events {
            match event {
                WalkEvent::Enter(node) => {
                    if scan_flow_roots {
                        flow_roots.enter(&node);
                    }
                    if let Some(import) = AnyJsImportLike::cast_ref(&node) {
                        self.visit_import(import, &mut collector);
                    } else if let Some(export) = JsExport::cast_ref(&node) {
                        self.visit_export(export, &mut collector);
                    } else if let Some(attr) = JsxAttribute::cast_ref(&node) {
                        self.visit_jsx_attribute(attr, &mut collector);
                    }
                }
                WalkEvent::Leave(node) => {
                    if scan_flow_roots {
                        flow_roots.leave(&node);
                    }
                    collector.leave_node(&node);
                }
            }
        }
        if self.inference_mode != TypeInferenceMode::Disabled {
            self.visit_contributions(&mut collector);
        }

        JsModuleInfo::new(
            collector,
            self.semantic_model,
            self.inference_mode,
            flow_roots,
        )
    }

    fn collect_directives(&self) -> Box<[TokenText]> {
        let directives = match &self.root {
            AnyJsRoot::JsModule(module) => module.directives(),
            AnyJsRoot::JsScript(script) => script.directives(),
            _ => return Box::default(),
        };
        directives
            .iter()
            .filter_map(|directive| directive.inner_string_text().ok())
            .collect()
    }

    /// Registers the interfaces that this module merges into declarations
    /// that it doesn't own.
    ///
    /// In a module, these are the interfaces of each
    /// `declare module "specifier" {}` and `declare global {}` block. In a
    /// declaration file that is a script, they are the top-level interfaces,
    /// because a script's declarations are globals.
    ///
    /// Only the top-level items of the file and the blocks' own items are
    /// read, because TypeScript accepts these blocks only at the top level
    /// of a module. In a script, `declare module "specifier" {}` declares a
    /// module instead of augmenting one, so it adds nothing here. A
    /// TypeScript file that isn't a declaration file and has no import or
    /// export adds nothing either, because such a file is more often a test
    /// fixture than a file of globals.
    fn visit_contributions(&self, collector: &mut JsModuleInfoCollector) {
        let items = match &self.root {
            AnyJsRoot::JsModule(module) => module.items(),
            AnyJsRoot::TsDeclarationModule(module) => module.items(),
            AnyJsRoot::JsScript(_)
            | AnyJsRoot::JsExpressionSnippet(_)
            | AnyJsRoot::JsExpressionTemplateRoot(_)
            | AnyJsRoot::JsSvelteSnippetRoot(_)
            | AnyJsRoot::JsSvelteDeclarationRoot(_)
            | AnyJsRoot::JsSvelteLegacyConstRoot(_)
            | AnyJsRoot::JsVueGenericRoot(_)
            | AnyJsRoot::JsVueSlotPropsRoot(_)
            | AnyJsRoot::JsSvelteEachBindingRoot(_)
            | AnyJsRoot::JsxSingleTagRoot(_) => return,
        };
        let Ok(source) = JsFileSource::try_from(self.file_path.as_path()) else {
            return;
        };
        if !source.is_typescript() {
            return;
        }

        if items.iter().any(|item| is_external_module_indicator(&item)) {
            for item in items {
                match declaration_clause(&item) {
                    Some(AnyJsDeclarationClause::TsExternalModuleDeclaration(declaration)) => {
                        let Some(specifier) = declaration.source().ok().and_then(|source| {
                            source.as_js_module_source()?.inner_string_text().ok()
                        }) else {
                            continue;
                        };
                        let Some(AnyTsExternalModuleDeclarationBody::TsModuleBlock(block)) =
                            declaration.body()
                        else {
                            continue;
                        };
                        for interface in block_interfaces(&block.items()) {
                            collector.register_contribution(
                                ContributionTarget::Module(specifier.clone()),
                                &interface,
                            );
                        }
                    }
                    Some(AnyJsDeclarationClause::TsGlobalDeclaration(declaration)) => {
                        let Ok(block) = declaration.body() else {
                            continue;
                        };
                        for interface in block_interfaces(&block.items()) {
                            collector.register_contribution(ContributionTarget::Global, &interface);
                        }
                    }
                    _ => {}
                }
            }
        } else if source.language().is_definition_file() {
            for interface in block_interfaces(&items) {
                collector.register_contribution(ContributionTarget::Global, &interface);
            }
        }
    }

    /// Collects static CSS class references from JSX `class` and `className`
    /// attributes.
    ///
    /// Only static string literals are collected; dynamic expressions are
    /// skipped to avoid false positives in `noUnusedClasses`.
    fn visit_jsx_attribute(&self, attr: JsxAttribute, collector: &mut JsModuleInfoCollector) {
        if let Some(inner) = self.extract_jsx_class_attribute_inner(&attr) {
            collector
                .referenced_classes
                .push(CssClassReference::new(inner, self.file_path.clone()));
        }
    }

    /// Extracts the inner (quote-stripped) text from a JSX `class` or
    /// `className` attribute, if it is a static string literal.
    ///
    /// Returns `None` if the attribute is not a class attribute, is not a
    /// static string, or has malformed structure.
    fn extract_jsx_class_attribute_inner(&self, attr: &JsxAttribute) -> Option<TokenText> {
        let name_node = attr.name().ok()?;
        let name_text = match name_node {
            AnyJsxAttributeName::JsxName(n) => n.value_token().ok()?.token_text_trimmed(),
            AnyJsxAttributeName::JsxNamespaceName(_) => return None,
        };
        if name_text != "class" && name_text != "className" {
            return None;
        }

        let jsx_string = attr
            .initializer()
            .and_then(|init| init.value().ok())
            .and_then(|val| match val {
                AnyJsxAttributeValue::JsxString(s) => Some(s),
                _ => None,
            })?;

        jsx_string.inner_string_text().ok()
    }

    fn visit_import(&mut self, node: AnyJsImportLike, collector: &mut JsModuleInfoCollector) {
        let Some(specifier) = node.inner_string_text() else {
            return;
        };

        match node {
            AnyJsImportLike::JsModuleSource(source) => {
                // TODO: support defer or source imports
                let phase = if source.imports_only_types() {
                    JsImportPhase::Type
                } else {
                    JsImportPhase::Default
                };

                collector.register_static_import_path(specifier, phase);
            }
            AnyJsImportLike::JsCallExpression(_) | AnyJsImportLike::JsImportCallExpression(_) => {
                collector.register_dynamic_import_path(
                    specifier,
                    JsImportPhase::Default, // TODO: support defer or source imports
                );
            }
        }
    }

    fn visit_export(
        &mut self,
        node: JsExport,
        collector: &mut JsModuleInfoCollector,
    ) -> Option<()> {
        match node.export_clause().ok()? {
            AnyJsExportClause::AnyJsDeclarationClause(node) => {
                self.visit_export_declaration_clause(node, collector)
            }
            AnyJsExportClause::JsExportDefaultDeclarationClause(node) => {
                self.visit_export_default_declaration_clause(&node.declaration().ok()?, collector)
            }
            AnyJsExportClause::JsExportDefaultExpressionClause(node) => {
                self.visit_export_default_expression(&node.expression().ok()?, collector)
            }
            AnyJsExportClause::JsExportFromClause(node) => {
                self.visit_export_from_clause(node, collector)
            }
            AnyJsExportClause::JsExportNamedClause(node) => {
                self.visit_export_named_specifiers(node.specifiers(), collector)
            }
            AnyJsExportClause::JsExportNamedFromClause(node) => {
                self.visit_export_named_from_clause(node, collector)
            }
            AnyJsExportClause::TsExportAsNamespaceClause(_node) => {
                // FIXME: We may need to implement this if we want to fully
                //        support global namespace merging.
                None
            }
            AnyJsExportClause::TsExportAssignmentClause(node) => {
                self.visit_export_assignment_clause(node, collector)
            }
            AnyJsExportClause::TsExportDeclareClause(node) => {
                self.visit_export_declaration_clause(node.declaration().ok()?, collector)
            }
        }
    }

    /// Handles `export =` clauses.
    ///
    /// Export assignments create both a `default` export as well as named
    /// exports for any members of the symbol being exported.
    fn visit_export_assignment_clause(
        &self,
        node: TsExportAssignmentClause,
        collector: &mut JsModuleInfoCollector,
    ) -> Option<()> {
        let type_data =
            TypeData::from_any_js_expression(collector, ScopeId::GLOBAL, &node.expression().ok()?);
        let ty = TypeReference::from(collector.register_and_resolve(type_data));
        collector.register_export(JsCollectedExport::ExportDefaultAssignment { ty });

        Some(())
    }

    fn visit_export_declaration_clause(
        &self,
        node: AnyJsDeclarationClause,
        collector: &mut JsModuleInfoCollector,
    ) -> Option<()> {
        let name = match &node {
            AnyJsDeclarationClause::JsClassDeclaration(node) => {
                node.id().ok().and_then(get_name)?
            }
            AnyJsDeclarationClause::JsFunctionDeclaration(node) => {
                node.id().ok().and_then(get_name)?
            }
            AnyJsDeclarationClause::JsVariableDeclarationClause(node) => {
                return self.visit_export_variable_declarations(
                    node.declaration().ok()?.declarators(),
                    collector,
                );
            }
            AnyJsDeclarationClause::TsDeclareFunctionDeclaration(node) => {
                node.id().ok().and_then(get_name)?
            }
            AnyJsDeclarationClause::TsEnumDeclaration(node) => node.id().ok().and_then(get_name)?,
            AnyJsDeclarationClause::TsExternalModuleDeclaration(_)
            | AnyJsDeclarationClause::TsGlobalDeclaration(_)
            | AnyJsDeclarationClause::TsImportEqualsDeclaration(_) => return None,
            AnyJsDeclarationClause::TsInterfaceDeclaration(node) => {
                node.id().ok().and_then(get_ts_name)?
            }
            AnyJsDeclarationClause::TsModuleDeclaration(node) => match node.name().ok()? {
                AnyTsModuleName::AnyTsIdentifierBinding(node) => get_ts_name(node)?,
                AnyTsModuleName::TsQualifiedModuleName(_) => return None,
            },
            AnyJsDeclarationClause::TsTypeAliasDeclaration(node) => {
                node.binding_identifier().ok().and_then(get_ts_name)?
            }
        };

        collector.register_export_with_name(name.clone(), name);
        Some(())
    }

    fn visit_export_default_declaration_clause(
        &self,
        node: &AnyJsExportDefaultDeclaration,
        collector: &mut JsModuleInfoCollector,
    ) -> Option<()> {
        let name = match node {
            AnyJsExportDefaultDeclaration::JsClassExportDefaultDeclaration(node) => {
                node.id().and_then(get_name)
            }
            AnyJsExportDefaultDeclaration::JsFunctionExportDefaultDeclaration(node) => {
                node.id().and_then(get_name)
            }
            AnyJsExportDefaultDeclaration::TsDeclareFunctionExportDefaultDeclaration(node) => {
                node.id().and_then(get_name)
            }
            AnyJsExportDefaultDeclaration::TsInterfaceDeclaration(node) => {
                node.id().ok().and_then(get_ts_name)
            }
        };

        if let Some(name) = name {
            collector.register_export_with_name("default", name);
        } else if matches!(
            node,
            AnyJsExportDefaultDeclaration::JsClassExportDefaultDeclaration(_)
                | AnyJsExportDefaultDeclaration::JsFunctionExportDefaultDeclaration(_)
                | AnyJsExportDefaultDeclaration::TsDeclareFunctionExportDefaultDeclaration(_)
        ) {
            collector.register_default_export_declaration(node);
        } else {
            return None;
        }

        Some(())
    }

    fn visit_export_default_expression(
        &self,
        node: &AnyJsExpression,
        collector: &mut JsModuleInfoCollector,
    ) -> Option<()> {
        match node {
            AnyJsExpression::JsIdentifierExpression(ident) => {
                let local_name = ident.name().ok()?.name().ok()?;
                collector.register_export(JsCollectedExport::ExportNamedDefault { local_name });
            }
            _ => {
                let type_data = TypeData::from_any_js_expression(collector, ScopeId::GLOBAL, node);
                let ty = TypeReference::from(collector.register_and_resolve(type_data));
                collector.register_export(JsCollectedExport::ExportDefault { ty });
            }
        }

        Some(())
    }

    fn visit_export_from_clause(
        &mut self,
        node: JsExportFromClause,
        collector: &mut JsModuleInfoCollector,
    ) -> Option<()> {
        let module_source = node.source().ok()?;
        let specifier = module_source
            .as_js_module_source()?
            .inner_string_text()
            .ok()?;
        let import = JsImport {
            specifier: specifier.into(),
            symbol: ImportSymbol::All,
        };

        let export_range = node.syntax().parent().map(|p| p.text_trimmed_range());
        if let Some(export_as) = node.export_as() {
            let export_name = export_as
                .exported_name()
                .and_then(|name| name.inner_string_text())
                .map(unescape_js_string)
                .ok()?;
            collector.register_export(JsCollectedExport::Reexport {
                export_name,
                reexport: JsReexport {
                    import,
                    export_range,
                },
            });
        } else {
            collector.register_blanket_reexport(JsReexport {
                import,
                export_range,
            });
        }

        Some(())
    }

    fn visit_export_named_from_clause(
        &mut self,
        node: JsExportNamedFromClause,
        collector: &mut JsModuleInfoCollector,
    ) -> Option<()> {
        let module_source = node.source().ok()?;
        let import_specifier = module_source
            .as_js_module_source()?
            .inner_string_text()
            .ok()?;
        for specifier in node.specifiers() {
            let Ok(specifier) = specifier else {
                continue;
            };

            let imported_name = specifier
                .source_name()
                .ok()
                .and_then(|name| name.inner_string_text().ok())
                .map(unescape_js_string)?;
            let export_name = specifier
                .export_as()
                .and_then(|export_as| export_as.exported_name().ok())
                .and_then(|name| name.inner_string_text().ok())
                .map_or_else(|| imported_name.clone(), unescape_js_string);
            collector.register_export(JsCollectedExport::Reexport {
                export_name,
                reexport: JsReexport {
                    import: JsImport {
                        specifier: import_specifier.clone().into(),
                        symbol: ImportSymbol::Named(imported_name),
                    },
                    export_range: None,
                },
            });
        }

        Some(())
    }

    fn visit_export_named_specifiers(
        &self,
        specifiers: JsExportNamedSpecifierList,
        collector: &mut JsModuleInfoCollector,
    ) -> Option<()> {
        for specifier in specifiers {
            let Ok(specifier) = specifier else {
                continue;
            };
            if let Ok(export_name) = specifier.exported_name() {
                let local_name = specifier
                    .local_name()
                    .ok()
                    .and_then(|name| name.value_token().ok())
                    .map(|name_token| name_token.token_text_trimmed());
                if let Some(local_name) = local_name {
                    collector.register_export_with_name(export_name, local_name);
                }
            }
        }

        Some(())
    }

    fn visit_export_variable_declarations(
        &self,
        declarators: JsVariableDeclaratorList,
        collector: &mut JsModuleInfoCollector,
    ) -> Option<()> {
        for declarator in declarators.into_iter().flatten() {
            if let Ok(binding) = declarator.id() {
                self.visit_binding_pattern(binding, collector);
            }
        }

        Some(())
    }

    fn visit_binding_pattern(
        &self,
        binding: AnyJsBindingPattern,
        collector: &mut JsModuleInfoCollector,
    ) -> Option<()> {
        match binding {
            AnyJsBindingPattern::AnyJsBinding(node) => {
                if let Some(binding) = node.as_js_identifier_binding() {
                    self.visit_identifier_binding(binding, collector)?;
                }
            }
            AnyJsBindingPattern::JsArrayBindingPattern(node) => {
                for element in node.elements().into_iter().flatten() {
                    match element {
                        AnyJsArrayBindingPatternElement::JsArrayBindingPatternElement(node) => {
                            if let Ok(binding) = node.pattern() {
                                self.visit_binding_pattern(binding, collector);
                            }
                        }
                        AnyJsArrayBindingPatternElement::JsArrayBindingPatternRestElement(node) => {
                            if let Ok(binding) = node.pattern() {
                                self.visit_binding_pattern(binding, collector);
                            }
                        }
                        AnyJsArrayBindingPatternElement::JsArrayHole(_) => {}
                    }
                }
            }
            AnyJsBindingPattern::JsObjectBindingPattern(node) => {
                for property in node.properties().into_iter().flatten() {
                    match property {
                        AnyJsObjectBindingPatternMember::JsObjectBindingPatternProperty(node) => {
                            if let Ok(binding) = node.pattern() {
                                self.visit_binding_pattern(
                                    binding,
                                    collector,
                                );
                            }
                        }
                        AnyJsObjectBindingPatternMember::JsObjectBindingPatternRest(node) => {
                            if let Ok(binding) = node.binding()
                                && let Some(binding) = binding.as_js_identifier_binding() {
                                    self.visit_identifier_binding(
                                        binding,
                                        collector,
                                    );
                                }
                        }
                        AnyJsObjectBindingPatternMember::JsObjectBindingPatternShorthandProperty(
                            node,
                        ) => {
                            if let Ok(binding) = node.identifier()
                                && let Some(binding) = binding.as_js_identifier_binding() {
                                    self.visit_identifier_binding(
                                        binding,
                                        collector,
                                    );
                                }
                        }
                        AnyJsObjectBindingPatternMember::JsBogusBinding(_)
                        | AnyJsObjectBindingPatternMember::JsMetavariable(_) => {}
                    }
                }
            }
        }

        Some(())
    }

    fn visit_identifier_binding(
        &self,
        binding: &JsIdentifierBinding,
        collector: &mut JsModuleInfoCollector,
    ) -> Option<()> {
        let name = binding.name_token().ok()?.token_text_trimmed();
        collector.register_export_with_name(name.clone(), name);
        Some(())
    }
}

fn get_name(binding_result: AnyJsBinding) -> Option<TokenText> {
    let name = binding_result
        .as_js_identifier_binding()?
        .name_token()
        .ok()?
        .token_text_trimmed();
    Some(name)
}

fn get_ts_name(binding_result: AnyTsIdentifierBinding) -> Option<TokenText> {
    let name = binding_result
        .as_ts_identifier_binding()?
        .name_token()
        .ok()?
        .token_text_trimmed();
    Some(name)
}

/// Returns whether `item` is an import or export declaration, or
/// `import x = require("...")`. TypeScript treats a file that has such an
/// item as a module.
fn is_external_module_indicator(item: &AnyJsModuleItem) -> bool {
    match item {
        AnyJsModuleItem::JsImport(_) | AnyJsModuleItem::JsExport(_) => true,
        AnyJsModuleItem::AnyJsStatement(AnyJsStatement::TsImportEqualsDeclaration(declaration)) => {
            matches!(
                declaration.module_reference(),
                Ok(AnyTsModuleReference::TsExternalModuleReference(_))
            )
        }
        AnyJsModuleItem::AnyJsStatement(_) => false,
    }
}

/// Returns the declaration that `item` makes, with or without `declare` or
/// `export`, as `interface X {}`, `declare global {}`, or
/// `export interface X {}`.
fn declaration_clause(item: &AnyJsModuleItem) -> Option<AnyJsDeclarationClause> {
    match item {
        AnyJsModuleItem::AnyJsStatement(statement) => match statement {
            AnyJsStatement::TsDeclareStatement(statement) => statement.declaration().ok(),
            AnyJsStatement::TsInterfaceDeclaration(declaration) => Some(declaration.clone().into()),
            AnyJsStatement::TsExternalModuleDeclaration(declaration) => {
                Some(declaration.clone().into())
            }
            AnyJsStatement::TsGlobalDeclaration(declaration) => Some(declaration.clone().into()),
            _ => None,
        },
        AnyJsModuleItem::JsExport(export) => match export.export_clause().ok()? {
            AnyJsExportClause::AnyJsDeclarationClause(clause) => Some(clause),
            AnyJsExportClause::TsExportDeclareClause(clause) => clause.declaration().ok(),
            _ => None,
        },
        AnyJsModuleItem::JsImport(_) => None,
    }
}

/// Returns the interfaces that the items of a block or a file declare
/// directly, in source order.
fn block_interfaces(
    items: &JsModuleItemList,
) -> impl Iterator<Item = TsInterfaceDeclaration> + use<> {
    items
        .iter()
        .filter_map(|item| match declaration_clause(&item) {
            Some(AnyJsDeclarationClause::TsInterfaceDeclaration(interface)) => Some(interface),
            _ => None,
        })
}
