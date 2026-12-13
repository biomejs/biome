#[cfg(feature = "module_graph")]
use crate::db::WorkspaceDb;
use crate::file_handlers::{ResolveBindingParams, ResolveDefinitionParams};
use crate::workspace::{DefinitionReference, GoToDefinitionResult, ImportedSymbol};
use biome_js_semantic::{Binding, js_semantic_model};
use biome_js_syntax::binding_ext::AnyJsIdentifierBinding;
use biome_js_syntax::{
    AnyJsIdentifierReference, AnyJsRoot, AnyJsxAttributeValue, AnyTsType, JsFormalParameter,
    JsImport, JsNamedImportSpecifier, JsReferenceIdentifier, JsRestParameter, JsSyntaxKind,
    JsSyntaxNode, JsVariableDeclarator, JsxAttribute, JsxReferenceIdentifier, JsxString,
    TsReferenceType, TsTypeAliasDeclaration,
};
#[cfg(feature = "module_graph")]
use biome_module_graph::{
    JsExportedSymbolLookup, JsOwnExport, ModuleDb, ModuleInfoKind, SymbolFromModuleInfo,
    find_js_exported_symbol,
};
#[cfg(feature = "module_graph")]
use biome_rowan::TextRange;
use biome_rowan::{AstNode, AstSeparatedList, TextSize, TokenAtOffset, TokenText};
#[cfg(feature = "module_graph")]
use camino::Utf8Path;
use std::ops::Add;

/// Source-side capability: given a cursor position, identify what binding the user clicked on.
pub(crate) fn resolve_binding(params: ResolveBindingParams) -> Option<DefinitionReference> {
    let semantic_model = js_semantic_model(&params.workspace_db, &params.parsed_source);
    let root: AnyJsRoot = params.parsed_source.tree(&params.workspace_db);

    let token = match root.syntax().token_at_offset(params.cursor_offset) {
        TokenAtOffset::Single(token) => token,
        TokenAtOffset::Between(_, right) => right,
        TokenAtOffset::None => return None,
    };

    for ancestor in token.ancestors() {
        if let Some(jsx_attribute) = JsxAttribute::cast_ref(&ancestor) {
            // Check if cursor is inside a JSX className/class attribute string.
            // This doesn't need the semantic model, so try it before the model check.
            if let Some(class_name) =
                extract_css_class_at_offset(jsx_attribute, params.cursor_offset)
            {
                return Some(DefinitionReference::CssClass { class_name });
            }
        }

        if let Some(reference) = JsReferenceIdentifier::cast_ref(&ancestor)
            && let Some(binding) = semantic_model.and_then(|model| model.binding(&reference))
        {
            return Some(definition_of_binding(&binding));
        }

        if let Some(reference) = JsxReferenceIdentifier::cast_ref(&ancestor)
            && let Some(binding) = semantic_model.and_then(|model| model.binding(&reference))
        {
            let binding_syntax = binding.syntax();
            if let Some((specifier, imported)) = static_import_of(&binding_syntax) {
                let name = binding_syntax.text_trimmed().to_string();
                return Some(DefinitionReference::Import {
                    local_name: name,
                    specifier: specifier.to_string(),
                    imported,
                });
            }
            if let Some(result) = retrieve_reference_under_dynamic_import(&binding_syntax) {
                return Some(result);
            }
            return Some(DefinitionReference::Local {
                range: binding_syntax.text_trimmed_range(),
            });
        }

        // Try to resolve when cursor is directly on an import binding name.
        // E.g., cursor on `foo` in `import { foo } from './utils'`
        if let Some(binding_node) = AnyJsIdentifierBinding::cast_ref(&ancestor) {
            let binding_range = binding_node.name_token().ok()?.text_trimmed_range();
            let binding_text = binding_node.name_token().ok()?.text_trimmed().to_string();

            if let Some((specifier, imported)) = static_import_of(binding_node.syntax()) {
                return Some(DefinitionReference::Import {
                    local_name: binding_text,
                    specifier: specifier.to_string(),
                    imported,
                });
            }
            if let Some(result) = retrieve_reference_under_dynamic_import(binding_node.syntax()) {
                return Some(result);
            }

            return Some(DefinitionReference::Local {
                range: binding_range,
            });
        }
    }

    None
}

/// Returns the range of the type name written for the name at the cursor, and
/// the declaration of that type for `resolve_definition` to locate. The
/// written type is the annotation of
/// a variable or a parameter, the type that a type name is part of, or the
/// type that a type alias stands for, from the name of the alias. A type
/// alias or an interface named outside a type, such as in
/// `export type { Palette }`, is its own destination.
///
/// Returns `None` when the written type names no declared type, such as
/// `number`, or names several, such as `Light | Dark`.
pub(crate) fn resolve_type_binding(
    params: ResolveBindingParams,
) -> Option<(TextRange, DefinitionReference)> {
    let semantic_model = js_semantic_model(&params.workspace_db, &params.parsed_source)?;
    let root: AnyJsRoot = params.parsed_source.tree(&params.workspace_db);
    let offset = params.cursor_offset;
    let name = root.syntax().token_at_offset(offset).find(|token| {
        token.kind() == JsSyntaxKind::IDENT && token.text_trimmed_range().contains_inclusive(offset)
    })?;
    let parent = name.parent()?;
    // The binding of a use, or `None` for the name of a declaration.
    let binding = match AnyJsIdentifierReference::cast(parent.clone()) {
        Some(reference) => Some(semantic_model.binding(&reference)?),
        None => None,
    };
    // A type name stands for the type it's written in. Any other name stands
    // for its declaration, through the binding of a use.
    let node = match (parent.parent()?, &binding) {
        (reference_type, _) if reference_type.kind() == JsSyntaxKind::TS_REFERENCE_TYPE => {
            reference_type
        }
        (_, Some(binding)) => binding.syntax().parent()?,
        (declaration, None) => declaration,
    };
    let written_type = match node.kind() {
        // `Palette` in `const colors: Palette`.
        JsSyntaxKind::TS_REFERENCE_TYPE => AnyTsType::cast(node)?,
        // `colors` in `const colors: Palette`.
        JsSyntaxKind::JS_VARIABLE_DECLARATOR => JsVariableDeclarator::cast(node)?
            .variable_annotation()?
            .type_annotation()
            .ok()??
            .ty()
            .ok()?,
        // `color` in `function paint(color?: Palette)`.
        JsSyntaxKind::JS_FORMAL_PARAMETER => JsFormalParameter::cast(node)?
            .type_annotation()?
            .ty()
            .ok()?,
        // `colors` in `function paint(...colors: Palette[])`.
        JsSyntaxKind::JS_REST_PARAMETER => {
            JsRestParameter::cast(node)?.type_annotation()?.ty().ok()?
        }
        // `Palette` in `type Palette = Theme`, which stands for `Theme`.
        JsSyntaxKind::TS_TYPE_ALIAS_DECLARATION if binding.is_none() => {
            TsTypeAliasDeclaration::cast(node)?.ty().ok()?
        }
        // `Palette` in `export type { Palette }`, which names the declaration
        // itself. The name in `interface Palette {}` has no destination.
        JsSyntaxKind::TS_TYPE_ALIAS_DECLARATION | JsSyntaxKind::TS_INTERFACE_DECLARATION => {
            return binding
                .as_ref()
                .map(|binding| (parent.text_trimmed_range(), definition_of_binding(binding)));
        }
        _ => return None,
    };
    let names = named_types(written_type);
    // A union such as `Light | Dark` has no single destination.
    let [reference_type] = names.as_slice() else {
        return None;
    };
    let name = reference_type.name().ok()?;
    let reference = name.as_js_reference_identifier()?;
    Some((
        reference.syntax().text_trimmed_range(),
        definition_of_binding(&semantic_model.binding(reference)?),
    ))
}

/// Returns the range of the name at the cursor and the import that the name
/// stands for: either name in an `import` statement, such as `Palette` and `P`
/// in `import { Palette as P } from './theme'`, or a use of the binding that an
/// import declares.
///
/// Returns `None` for any other name, and for a namespace import such as
/// `import * as theme from './theme'`, which stands for a whole module rather
/// than one of its declarations.
pub(crate) fn resolve_import(
    params: ResolveBindingParams,
) -> Option<(TextRange, DefinitionReference)> {
    let semantic_model = js_semantic_model(&params.workspace_db, &params.parsed_source)?;
    let root: AnyJsRoot = params.parsed_source.tree(&params.workspace_db);
    let offset = params.cursor_offset;
    let name = root.syntax().token_at_offset(offset).find(|token| {
        token.kind() == JsSyntaxKind::IDENT && token.text_trimmed_range().contains_inclusive(offset)
    })?;
    let parent = name.parent()?;
    let binding = match AnyJsIdentifierReference::cast(parent.clone()) {
        // `draw` in `draw('red')`, through its binding.
        Some(reference) => semantic_model.binding(&reference)?.syntax(),
        None => match JsNamedImportSpecifier::cast(parent.parent()?) {
            // `paint` in `import { paint as draw } from './ui'`, through `draw`.
            Some(specifier) if parent.kind() == JsSyntaxKind::JS_LITERAL_EXPORT_NAME => {
                specifier.local_name().ok()?.into_syntax()
            }
            // `draw` in `import { paint as draw } from './ui'`.
            _ => parent,
        },
    };
    let import = match static_import_of(&binding) {
        Some((specifier, imported)) => DefinitionReference::Import {
            local_name: binding.text_trimmed().to_string(),
            specifier: specifier.to_string(),
            imported,
        },
        None => retrieve_reference_under_dynamic_import(&binding)?,
    };
    match import {
        DefinitionReference::Import {
            imported: ImportedSymbol::Namespace,
            ..
        } => None,
        import => Some((name.text_trimmed_range(), import)),
    }
}

/// Returns where the declaration of `binding` is: the export of the module
/// that an import or an awaited dynamic import of `binding` names, or
/// `binding` itself.
fn definition_of_binding(binding: &Binding) -> DefinitionReference {
    let binding_syntax = binding.syntax();
    if let Some((specifier, imported)) = static_import_of(&binding_syntax) {
        return DefinitionReference::Import {
            local_name: binding_syntax.text_trimmed().to_string(),
            specifier: specifier.to_string(),
            imported,
        };
    }
    if let Some(result) = retrieve_reference_under_dynamic_import(&binding_syntax) {
        return result;
    }
    DefinitionReference::Local {
        range: binding.range(),
    }
}

/// Returns the type names written in `ty`: `ty` itself when it's a name such
/// as `Palette` or `Array<Palette>`, the names among the members of a union
/// such as `Palette | null`, or the names inside an array type, a `readonly`
/// type, or parentheses. Keywords and literals such as `null` and `'none'`
/// name no declaration.
fn named_types(ty: AnyTsType) -> Vec<TsReferenceType> {
    match ty {
        AnyTsType::TsReferenceType(reference_type) => vec![reference_type],
        AnyTsType::TsUnionType(union) => union
            .types()
            .iter()
            .filter_map(Result::ok)
            .flat_map(named_types)
            .collect(),
        AnyTsType::TsArrayType(array) => array
            .element_type()
            .into_iter()
            .flat_map(named_types)
            .collect(),
        AnyTsType::TsParenthesizedType(parenthesized) => parenthesized
            .ty()
            .into_iter()
            .flat_map(named_types)
            .collect(),
        // `readonly Palette[]`, but not `keyof Palette`, which is another
        // type.
        AnyTsType::TsTypeOperatorType(operator)
            if operator
                .operator_token()
                .is_ok_and(|token| token.kind() == JsSyntaxKind::READONLY_KW) =>
        {
            operator.ty().into_iter().flat_map(named_types).collect()
        }
        _ => Vec::new(),
    }
}

/// Returns the module specifier of the `import` statement that declares the
/// binding `node`, and what the import binds `node` to.
fn static_import_of(node: &JsSyntaxNode) -> Option<(TokenText, ImportedSymbol)> {
    if !node.ancestors().skip(1).any(|ancestor| {
        matches!(
            ancestor.kind(),
            JsSyntaxKind::JS_IMPORT_NAMED_CLAUSE
                | JsSyntaxKind::JS_IMPORT_DEFAULT_CLAUSE
                | JsSyntaxKind::JS_IMPORT_NAMESPACE_CLAUSE
                | JsSyntaxKind::JS_IMPORT_COMBINED_CLAUSE
        )
    }) {
        return None;
    }

    let js_import = node.ancestors().skip(1).find_map(JsImport::cast)?;
    let specifier = node.parent()?;
    let imported = match specifier.kind() {
        // `paint` in `import paint from './ui'` and `import paint, { … } from './ui'`.
        JsSyntaxKind::JS_DEFAULT_IMPORT_SPECIFIER => ImportedSymbol::Default,
        // `ui` in `import * as ui from './ui'`.
        JsSyntaxKind::JS_NAMESPACE_IMPORT_SPECIFIER => ImportedSymbol::Namespace,
        // `draw` in `import { paint as draw } from './ui'`, which imports
        // `paint`.
        JsSyntaxKind::JS_NAMED_IMPORT_SPECIFIER => ImportedSymbol::Named(
            JsNamedImportSpecifier::cast(specifier)?
                .name()
                .ok()?
                .as_js_literal_export_name()?
                .inner_string_text()
                .ok()?
                .to_string(),
        ),
        // `paint` in `import { paint } from './ui'`.
        _ => ImportedSymbol::Named(node.text_trimmed().to_string()),
    };

    Some((js_import.source_text().ok()?, imported))
}

fn retrieve_reference_under_dynamic_import(
    identifier: &JsSyntaxNode,
) -> Option<DefinitionReference> {
    let declarator = identifier
        .ancestors()
        .skip(1)
        .find_map(JsVariableDeclarator::cast)?;

    let initializer_is_dynamic_import = declarator
        .initializer()
        .and_then(|initializer| initializer.expression().ok())
        .and_then(|expr| expr.as_js_await_expression().cloned())
        .and_then(|expr| expr.argument().ok())
        .and_then(|expr| expr.as_js_import_call_expression().cloned())?;

    let argument = initializer_is_dynamic_import
        .arguments()
        .iter()
        .next()?
        .args()
        .iter()
        .next()?
        .ok()?;
    let argument = argument
        .as_any_js_expression()?
        .as_any_js_literal_expression()?
        .as_js_string_literal_expression()?;

    // `const ui = await import('./ui')` binds the whole module, and
    // `const { paint } = await import('./ui')` binds one of its exports.
    let imported = if identifier.parent().as_ref() == Some(declarator.syntax()) {
        ImportedSymbol::Namespace
    } else {
        ImportedSymbol::Named(identifier.text_trimmed().to_string())
    };
    Some(DefinitionReference::Import {
        local_name: identifier.text_trimmed().to_string(),
        specifier: argument.inner_string_text().ok()?.to_string(),
        imported,
    })
}

/// Destination-side capability: given a binding reference, resolve the definition location.
pub(crate) fn resolve_definition(params: ResolveDefinitionParams) -> Option<GoToDefinitionResult> {
    let mut result = GoToDefinitionResult::default();
    match params.definition_ref {
        DefinitionReference::Local { range } => {
            result.store(params.path.clone(), *range);
        }
        #[cfg(feature = "module_graph")]
        DefinitionReference::Import {
            local_name,
            specifier,
            imported,
        } => {
            resolve_import_definition(
                local_name,
                imported,
                specifier,
                params.path.as_path(),
                &params.workspace_db,
                &mut result,
            );
        }
        #[cfg(not(feature = "module_graph"))]
        DefinitionReference::Import { .. } => return None,
        #[cfg(feature = "module_graph")]
        DefinitionReference::HtmlComponent { local_name, source } => {
            // A component tag names the default export of its module.
            resolve_import_definition(
                local_name,
                &ImportedSymbol::Default,
                source,
                params.path.as_path(),
                &params.workspace_db,
                &mut result,
            );
        }
        #[cfg(not(feature = "module_graph"))]
        DefinitionReference::HtmlComponent { .. } => return None,
        DefinitionReference::LocalEmbedded { range, .. } => {
            let offset = params.parsed_source.diagnostic_offset();
            if let Some(offset) = offset {
                result.store(params.path.clone(), range.add(offset))
            }
        }
        // CssClass is routed to the CSS handler by the orchestrator
        _ => return None,
    };

    Some(result)
}

/// Resolves an imported symbol to its definition in the target module.
#[cfg(feature = "module_graph")]
fn resolve_import_definition(
    local_name: &str,
    imported: &ImportedSymbol,
    specifier: &str,
    current_path: &Utf8Path,
    module_db: &WorkspaceDb,
    result: &mut GoToDefinitionResult,
) -> Option<()> {
    let source_module = module_db.module_for_path(current_path)?;
    match source_module.kind(module_db) {
        ModuleInfoKind::Js(module_info) => {
            let import_path = module_info.import_paths.get(specifier)?;
            let resolved = import_path.resolve_js(module_db, source_module);
            let target_path = resolved.path().as_path()?;

            // Skip files not in the module graph
            if !module_db.contains(target_path) {
                return None;
            }

            let target_module = module_db.module_for_path(target_path)?;

            let export_name = match imported {
                ImportedSymbol::Named(name) => name.as_str(),
                ImportedSymbol::Default => "default",
                // The whole module is the file, selected at its start.
                ImportedSymbol::Namespace => {
                    result.store(module_db.biome_path(target_path), TextRange::default());
                    return Some(());
                }
            };
            match find_js_exported_symbol(
                module_db,
                SymbolFromModuleInfo::new(module_db, export_name, target_module),
            ) {
                // An export that the module doesn't have has no declaration to
                // select.
                JsExportedSymbolLookup::Missing | JsExportedSymbolLookup::Unknown => {}
                // A re-exported symbol is declared in the module that the
                // lookup ends in, not in the module the import names.
                JsExportedSymbolLookup::Found(own_export, declaring_module) => match own_export {
                    JsOwnExport::Binding(range) => result.store(
                        module_db.biome_path(declaring_module.path(module_db)),
                        *range,
                    ),
                    JsOwnExport::Type(_) | JsOwnExport::Namespace(_) => {}
                },
            }
        }
        ModuleInfoKind::Css(_) => {}
        ModuleInfoKind::Html(module_info) => {
            let html_import = module_info.import_paths.get(specifier)?;
            let resolved = html_import.resolve_html(module_db, source_module);
            let target_path = resolved.path().as_path()?;

            // Skip files not in the module graph
            if !module_db.contains(target_path) {
                return None;
            }

            // Check if we need to resolve from a JS file
            if let Some(module) = module_db.module_for_path(target_path) {
                match find_js_exported_symbol(
                    module_db,
                    SymbolFromModuleInfo::new(module_db, local_name, module),
                ) {
                    JsExportedSymbolLookup::Missing | JsExportedSymbolLookup::Unknown => {
                        result.store(
                            module_db.biome_path(target_path),
                            TextRange::new(TextSize::from(0), TextSize::from(0)),
                        );
                    }
                    JsExportedSymbolLookup::Found(own_export, _) => match own_export {
                        JsOwnExport::Binding(range) => {
                            result.store(module_db.biome_path(target_path), *range)
                        }
                        JsOwnExport::Type(_) | JsOwnExport::Namespace(_) => {}
                    },
                }
            }
            // if not, it's the whole file as a component
            else {
                result.store(
                    module_db.biome_path(target_path),
                    TextRange::new(TextSize::from(0), TextSize::from(0)),
                );
            }
        }
    };

    Some(())
}

/// Extracts the CSS class name at the given cursor offset from a JSX
/// `className` or `class` attribute string value.
///
/// Given `<div className="foo bar baz">` with cursor on `bar`, returns
/// `Some("bar")`.
fn extract_css_class_at_offset(
    jsx_attribute: JsxAttribute,
    cursor_offset: TextSize,
) -> Option<String> {
    let name_token = jsx_attribute.name_value_token().ok()?;
    let name_text = name_token.text_trimmed();

    if name_text != "className" && name_text != "class" {
        return None;
    }

    let initializer = jsx_attribute.initializer()?;
    let value = initializer.value().ok()?;

    let string_literal: JsxString = match value {
        AnyJsxAttributeValue::JsxString(s) => s,
        _ => return None,
    };

    let value_token = string_literal.value_token().ok()?;
    let inner_text = string_literal.inner_string_text().ok()?;
    let inner_source_range = inner_text.source_range(value_token.text_trimmed_range());

    let relative_offset = cursor_offset.checked_sub(inner_source_range.start())?;
    let relative_offset: usize = relative_offset.into();

    let text = inner_text.text();
    if relative_offset > text.len() {
        return None;
    }

    // Find which whitespace-separated class name the cursor falls within
    let mut pos = 0usize;
    for class_name in text.split_ascii_whitespace() {
        // Find actual start (skip whitespace)
        let start = text[pos..].find(class_name).map(|i| i + pos)?;
        let end = start + class_name.len();

        if relative_offset >= start && relative_offset < end {
            return Some(class_name.to_string());
        }

        pos = end;
    }

    None
}
