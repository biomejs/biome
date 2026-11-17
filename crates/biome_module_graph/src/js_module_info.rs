mod binding;
mod collector;
mod diagnostics;
pub(crate) mod flow;
mod scope;
pub(crate) use scope::TsBindingReferenceExt;
mod utils;
mod visitor;

use crate::css_module_info::CssClassReference;
use crate::{ImportPathMap, ModuleDb, ModuleInfo, ResolutionMode, resolve_module_import};
use biome_js_semantic::JsDeclarationKind;
use biome_js_syntax::AnyJsImportLike;
use biome_js_type_info::{
    ImportSymbol, RawTypeData, RawTypeId, TypeId, TypeReference, resolved::InferredLocalTypeId,
};
use biome_resolver::ResolvedSpecifier;
use biome_rowan::{Text, TextRange, TokenText};
use indexmap::IndexMap;
use rustc_hash::FxHashMap;
use std::collections::BTreeSet;
use std::{collections::BTreeMap, ops::Deref, sync::Arc};

use scope::JsScope;

use crate::diagnostics::ModuleDiagnostic;
pub(super) use binding::JsBindingData;
pub use collector::TypeInferenceMode;
pub use diagnostics::JsModuleInfoDiagnostic;
pub(crate) use visitor::JsModuleVisitor;

/// Information restricted to a single JS/TS module.
#[derive(Clone, Debug)]
pub struct JsModuleInfo(pub(super) Arc<JsModuleInfoInner>);

impl Deref for JsModuleInfo {
    type Target = JsModuleInfoInner;

    fn deref(&self) -> &Self::Target {
        self.0.as_ref()
    }
}

impl JsModuleInfo {
    /// Returns an iterator over all the static and dynamic imports in this
    /// module.
    pub fn all_import_paths(&self) -> impl Iterator<Item = JsImportPath> + use<> {
        ImportPathIterator {
            module_info: self.clone(),
            index: 0,
        }
    }

    pub(crate) fn type_inference_dependencies(&self) -> impl Iterator<Item = &JsImport> {
        self.static_imports
            .values()
            .chain(
                self.blanket_reexports
                    .iter()
                    .map(|reexport| &reexport.import),
            )
            .chain(self.exports.values().filter_map(|export| match export {
                JsExport::Reexport(reexport) | JsExport::ReexportType(reexport) => {
                    Some(&reexport.import)
                }
                JsExport::Own(JsOwnExport::Namespace(reexport))
                | JsExport::OwnType(JsOwnExport::Namespace(reexport)) => Some(&reexport.import),
                JsExport::Own(_) | JsExport::OwnType(_) => None,
            }))
            .chain(
                self.contributions
                    .augmentations
                    .iter()
                    .map(|augmentation| &augmentation.import),
            )
    }

    pub fn diagnostics(&self) -> &[ModuleDiagnostic] {
        self.diagnostics.as_slice()
    }

    /// Returns the module's global scope.
    pub fn global_scope(&self) -> JsScope {
        JsScope {
            info: self.0.clone(),
            scope: self.0.semantic_model.global_scope(),
        }
    }

    /// Returns the scope to be used for the given `range`.
    ///
    /// This finds the most specific scope that covers the given text range.
    /// If the range is empty, returns the global scope.
    pub fn scope_for_range(&self, range: TextRange) -> JsScope {
        // Guard against empty ranges - semantic_model.scope_for_range debug-asserts on empty ranges
        if range.len() == 0.into() {
            return self.global_scope();
        }

        JsScope {
            info: self.0.clone(),
            scope: self.0.semantic_model.scope_for_range(range),
        }
    }

    /// Returns a serializable representation of this module.
    pub fn dump(&self, db: &dyn ModuleDb, module: ModuleInfo) -> SerializedJsModuleInfo {
        SerializedJsModuleInfo {
            static_imports: self
                .static_imports
                .iter()
                .map(|(text, static_import)| {
                    (text.to_string(), static_import.specifier.to_string())
                })
                .collect(),

            static_import_paths: self
                .import_paths
                .named_iter()
                .filter(|(_, import)| import.kind.is_static())
                .map(|(specifier, import)| {
                    (
                        specifier.to_string(),
                        import
                            .resolve_js(db, module)
                            .path()
                            .dump()
                            .unwrap_or_else(|| specifier.to_string()),
                    )
                })
                .collect(),

            exports: self
                .exports
                .iter()
                .map(|(text, _)| text.to_string())
                .collect::<BTreeSet<_>>(),

            dynamic_imports: self
                .import_paths
                .named_iter()
                .filter(|(_, import)| import.kind.is_dynamic())
                .map(|(text, _)| text.to_string())
                .collect::<BTreeSet<_>>(),

            referenced_classes: self
                .referenced_classes
                .iter()
                .flat_map(|r| {
                    r.token
                        .text()
                        .split_ascii_whitespace()
                        .map(|s| s.to_string())
                })
                .collect::<BTreeSet<_>>(),
        }
    }

    pub fn local_type_name(&self, type_id: InferredLocalTypeId) -> Option<Text> {
        if self.named_type_ids.binary_search(&type_id).is_err() {
            return None;
        }

        self.raw_binding_types
            .iter()
            .filter_map(|(range, reference)| {
                let TypeReference::Resolved(RawTypeId::Local(resolved_id)) = reference else {
                    return None;
                };
                if resolved_id.index() != type_id.index() {
                    return None;
                }

                let binding = self.semantic_model.as_binding_by_range(*range)?;
                if !is_named_type_declaration(binding.declaration_kind()) {
                    return None;
                }

                Some((*range, binding.syntax().text_trimmed().into_text()))
            })
            .min_by_key(|(range, _)| *range)
            .map(|(_, name)| name)
    }

    pub(crate) fn is_named_type(&self, type_id: TypeId) -> bool {
        self.named_type_ids
            .binary_search(&InferredLocalTypeId::new(type_id.index()))
            .is_ok()
    }
}

/// Orders the call signatures of a method that several merged declarations
/// declare in the order that TypeScript tries them for a call to the method.
///
/// `declarations` gives each declaration's signatures in declaration order,
/// each with whether it is specialized: whether one of its parameters has a
/// literal type, such as `"a"` or `1`. Each declaration's signatures keep
/// their order, and go before those of the declarations before it, so a
/// later declaration's overloads are tried first. Specialized signatures go
/// before all the others, in declaration order.
///
/// For example, with `interface O { f(x: string): 1 }` followed by
/// `interface O { f(x: "a"): 2; f(x: number): 3 }`, the order is
/// `f(x: "a")`, `f(x: number)`, `f(x: string)`.
pub(crate) fn order_merged_overloads<T>(
    declarations: impl IntoIterator<Item = Vec<(T, bool)>>,
) -> Vec<T> {
    let mut ordered = Vec::new();
    // Specialized signatures occupy the first `cutoff` positions.
    let mut cutoff = 0;
    for signatures in declarations {
        let start = cutoff;
        for (offset, (signature, is_specialized)) in signatures.into_iter().enumerate() {
            let position = if is_specialized {
                cutoff += 1;
                cutoff - 1
            } else {
                start + offset
            };
            ordered.insert(position.min(ordered.len()), signature);
        }
    }
    ordered
}

/// Returns whether the raw type of a binding of `declaration_kind` names a
/// type, which resolution keeps as a handle to the declaration.
///
/// Enums don't count. Their members are bindings of the same kind, typed by
/// literal types that collection shares with every equal literal of the
/// module. The enum's name holds a merged reference, and a type annotation
/// selects its type from the resolved data, which a handle would hide.
pub(crate) fn is_named_type_declaration(declaration_kind: JsDeclarationKind) -> bool {
    matches!(
        declaration_kind,
        JsDeclarationKind::Class
            | JsDeclarationKind::Interface
            | JsDeclarationKind::Module
            | JsDeclarationKind::Namespace
            | JsDeclarationKind::Type
    )
}

#[derive(Debug)]
pub struct JsModuleInfoInner {
    /// Map of all static imports found in the module.
    ///
    /// Maps each local imported name to a [JsImport]. Resolve its specifier with
    /// [JsImport::resolve_js] using the owning [ModuleInfo].
    ///
    /// Note that re-exports may introduce additional dependencies, because they
    /// import another module and immediately re-export from that module.
    /// Re-exports are tracked as part of [Self::exports] and
    /// [Self::blanket_reexports].
    pub static_imports: Imports,

    /// Static and dynamic import paths in source order.
    ///
    /// Dynamic imports for which the specifier cannot be statically determined
    /// (for instance, because a template string with variables is used) will be
    /// omitted.
    ///
    /// Paths found in `require()` expressions in CommonJS sources are also
    /// included as dynamic imports.
    pub import_paths: ImportPathMap<JsImportPath>,

    /// Map of exports from the module.
    ///
    /// The keys are the names of the exports, where "default" is used for the
    /// default export. See [JsExport] for information tracked per export.
    ///
    /// Re-exports are tracked in this map as well. The exception is "blanket"
    /// re-exports, such as `export * from "other-module"`. Those are tracked in
    /// [Self::forwarding_exports] instead.
    /// Type IDs in this map index [Self::raw_types].
    pub exports: Exports,

    /// Re-exports that apply to all symbols from another module, without
    /// assigning a name to them.
    pub blanket_reexports: Vec<JsReexport>,

    /// Semantic model provided by the workspace service.
    ///
    /// Contains scope and binding information. This replaces the previous
    /// duplicated scope/binding tracking that was built from semantic events.
    pub semantic_model: std::sync::Arc<biome_js_semantic::SemanticModel>,

    /// Raw local type table collected before module-level resolution and flattening.
    pub raw_types: Vec<RawTypeData>,

    /// Raw expression references collected before module-level resolution and flattening.
    pub raw_expressions: FxHashMap<TextRange, TypeReference>,

    /// Raw binding references collected before module-level resolution and flattening.
    pub raw_binding_types: FxHashMap<TextRange, TypeReference>,

    /// Sorted local IDs for declarations that retain their symbolic identity.
    pub(crate) named_type_ids: Box<[InferredLocalTypeId]>,

    /// Bindings declared inside each `namespace` or `module` declaration,
    /// keyed by the raw type ID of that declaration.
    ///
    /// Merged declarations of the same namespace contribute their members in
    /// source order. Namespace types without members have no entry.
    pub(crate) namespace_members: FxHashMap<TypeId, Box<[NamespaceMember]>>,

    /// Diagnostics emitted during the resolution of the module
    pub(crate) diagnostics: Vec<ModuleDiagnostic>,

    /// Whether type inference was enabled when this module info was created
    pub(crate) infer_types: bool,

    /// Syntax-only flow facts used to refine reads after runtime tests.
    ///
    /// Empty when type inference is disabled or no test can refine a read.
    pub(crate) flow: flow::ModuleFlow,

    /// CSS class references from JSX `className` or `class` attributes.
    ///
    /// Each entry represents one attribute occurrence (e.g., `className="foo bar"`),
    /// which may contain multiple space-separated class names.
    /// Only static string literals are collected; dynamic values are excluded.
    pub referenced_classes: Vec<CssClassReference>,

    /// Values of the directives at the start of the module, without quotes,
    /// in source order.
    ///
    /// For example, a module that starts with `"use client";` has the
    /// directive `use client`.
    pub directives: Box<[TokenText]>,
    /// The interfaces that this module merges into declarations that it
    /// doesn't own. Empty when type inference is disabled.
    pub(crate) contributions: ModuleContributions,
}

/// The interfaces that a module merges, as TypeScript merges them, into
/// declarations of other modules and into the globals.
///
/// In this example, the first interface contributes `extra` to the `X` that
/// `./shapes` exports, and the second contributes `format` to the global
/// `String`:
///
/// ```ts
/// declare module "./shapes" {
///     interface X { extra: 1 }
/// }
/// declare global {
///     interface String { format(): string }
/// }
/// ```
///
/// TypeScript applies these merges to the whole program, so the queries in
/// `db/queries/type_inference/augmentations.rs` index them across every
/// module.
#[derive(Debug, Default)]
pub(crate) struct ModuleContributions {
    /// The interfaces of the module's `declare module "specifier" {}`
    /// blocks, grouped by specifier in source order.
    pub(crate) augmentations: Box<[ModuleAugmentation]>,
    /// The interfaces of the module's `declare global {}` blocks, or the
    /// top-level interfaces of a declaration file that is a script, in
    /// source order.
    pub(crate) globals: Box<[ContributedInterface]>,
}

/// The interfaces that `declare module "specifier" {}` blocks of a module
/// add to the module that `specifier` names.
#[derive(Debug)]
pub(crate) struct ModuleAugmentation {
    /// The augmented module, as the specifier of a namespace import.
    pub(crate) import: JsImport,
    /// The interfaces of the blocks, in source order.
    pub(crate) interfaces: Box<[ContributedInterface]>,
}

/// An interface that one module merges into a declaration that it doesn't
/// own.
#[derive(Debug)]
pub(crate) struct ContributedInterface {
    pub(crate) name: Text,
    /// The interface's declaration in the module's raw types. Interfaces of
    /// one name in one block share one, because the collector merges them.
    pub(crate) type_id: TypeId,
}

/// A binding declared directly inside a `namespace` or `module` declaration.
#[derive(Debug)]
pub(crate) struct NamespaceMember {
    pub(crate) name: Text,
    /// Declaration range, which keys [`JsModuleInfoInner::raw_binding_types`].
    pub(crate) range: TextRange,
}

#[derive(Debug, Default)]
pub struct Exports(pub(crate) IndexMap<Text, JsExport>);

impl Deref for Exports {
    type Target = IndexMap<Text, JsExport>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

#[derive(Debug, Default)]
pub struct Imports(pub(crate) IndexMap<Text, JsImport>);

impl Deref for Imports {
    type Target = IndexMap<Text, JsImport>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

#[derive(Copy, Clone, Debug, Default, Eq, PartialEq)]
pub enum JsImportPhase {
    #[default]
    Default,
    /// https://tc39.es/proposal-defer-import-eval/
    Defer,
    /// https://tc39.es/proposal-source-phase-imports/
    Source,
    /// Technically this is not an import phase defined in ECMAScript, but type-only imports in
    /// TypeScript cannot be imported in other phases.
    Type,
}

#[derive(Copy, Clone, Debug, Default, Eq, PartialEq)]
pub enum JsImportKind {
    #[default]
    Static,
    Dynamic,
    StaticAndDynamic,
}

impl JsImportKind {
    pub const fn is_static(self) -> bool {
        matches!(self, Self::Static | Self::StaticAndDynamic)
    }

    pub const fn is_dynamic(self) -> bool {
        matches!(self, Self::Dynamic | Self::StaticAndDynamic)
    }

    fn union(self, other: Self) -> Self {
        if self == other {
            self
        } else {
            Self::StaticAndDynamic
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct JsImportPath {
    pub specifier: Text,
    pub phase: JsImportPhase,
    pub kind: JsImportKind,
}

impl JsImportPath {
    /// Resolves this import of the JavaScript or TypeScript `module`.
    ///
    /// See [ResolutionMode::JavaScript] for the resolution rules.
    pub fn resolve_js<'db>(
        &self,
        db: &'db dyn ModuleDb,
        module: ModuleInfo,
    ) -> &'db ResolvedSpecifier {
        resolve_module_import(db, module, &self.specifier, ResolutionMode::JavaScript)
    }
}

static_assertions::assert_impl_all!(JsModuleInfo: Send, Sync);

impl JsModuleInfoInner {
    /// Returns the information about a given import by its syntax node.
    pub fn get_import_path_by_js_node(&self, node: &AnyJsImportLike) -> Option<&JsImportPath> {
        let specifier_text = node.inner_string_text()?;
        self.import_paths.get(specifier_text.text())
    }
}

/// Information tracked for every export.
///
/// Exports come in three varieties: "own" exports that are defined in the
/// module itself, re-exports for named exports, and re-exports that apply to
/// all symbols from another module.
#[derive(Clone, Debug, PartialEq, Hash)]
pub enum JsExport {
    /// An export that is defined in this module.
    Own(JsOwnExport),

    /// An exported type that is defined in this module.
    OwnType(JsOwnExport),

    /// An export that is re-exported by this module, but which is defined
    /// within another module.
    ///
    /// E.g. `export { someSymbol } from "other-module"`.
    Reexport(JsReexport),

    /// A type that is re-exported by this module, but which is defined
    /// within another module.
    ///
    /// E.g. `export type { someSymbol } from "other-module"`.
    ReexportType(JsReexport),
}

impl JsExport {
    pub fn as_own_export(&self) -> Option<&JsOwnExport> {
        match self {
            Self::Own(own_export) | Self::OwnType(own_export) => Some(own_export),
            Self::Reexport(_) | Self::ReexportType(_) => None,
        }
    }

    pub fn as_own_export_mut(&mut self) -> Option<&mut JsOwnExport> {
        match self {
            Self::Own(own_export) | Self::OwnType(own_export) => Some(own_export),
            Self::Reexport(_) | Self::ReexportType(_) => None,
        }
    }
}

/// Represents an import to one or more symbols from an external path.
///
/// It could point to any kind of resource, such as JavaScript files, CSS files,
/// images, and so on.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct JsImport {
    /// The specifier for the imported as it appeared in the source text.
    pub specifier: Text,

    /// The symbol(s) being imported.
    pub symbol: ImportSymbol,
}

impl JsImport {
    /// Resolves this import of the JavaScript or TypeScript `module`.
    ///
    /// See [ResolutionMode::JavaScript] for the resolution rules.
    pub fn resolve_js<'db>(
        &self,
        db: &'db dyn ModuleDb,
        module: ModuleInfo,
    ) -> &'db ResolvedSpecifier {
        resolve_module_import(db, module, &self.specifier, ResolutionMode::JavaScript)
    }
}

/// Information tracked for every "own" export.
///
/// Exports can reference bindings, types of expressions or other references for
/// which no binding exists, or namespaces defined by exports of another module.
#[derive(Clone, Debug, PartialEq, Hash)]
pub enum JsOwnExport {
    /// An export that references a binding by its text range.
    /// The range can be used to look up type augmentation data.
    Binding(TextRange),
    /// An export that directly references a resolved type.
    Type(TypeId),
    /// A namespace export created by `export * as Name from "..."`.
    ///
    /// The entire module namespace of the target is re-exported under `Name`,
    /// making `Name` an own export of this module (it is a namespace object
    /// created here, not forwarded from the target).
    ///
    /// Stores the same [`JsReexport`] information as other reexport kinds so
    /// that the JSDoc comment on the export statement and the target module
    /// specifier are both preserved for documentation and type inference.
    Namespace(JsReexport),
}

/// Result of looking up an exported symbol by name, following re-exports.
#[derive(Clone, Debug, PartialEq, Hash)]
pub enum JsExportedSymbolLookup {
    /// The symbol is exported by the module.
    ///
    /// The [ModuleInfo] is the module that defines the export, which differs
    /// from the module the lookup started in when the symbol is re-exported.
    Found(JsOwnExport, ModuleInfo),
    /// Every re-export could be followed and the symbol is not there.
    Missing,
    /// A re-export target could not be resolved, so the symbol may still
    /// exist. Callers must not treat this as proof the export is missing.
    Unknown,
}

/// Information about an export statement that re-exports all symbols from
/// another module.
#[derive(Clone, Debug, PartialEq, Hash)]
pub struct JsReexport {
    /// Where this export statement is located.
    pub export_range: Option<TextRange>,

    /// Import from which the symbols are being re-exported.
    pub import: JsImport,
}

struct ImportPathIterator {
    module_info: JsModuleInfo,
    index: usize,
}

impl Iterator for ImportPathIterator {
    type Item = JsImportPath;

    fn next(&mut self) -> Option<Self::Item> {
        let path = self.module_info.import_paths.get_index(self.index)?.clone();
        self.index += 1;
        Some(path)
    }
}

#[derive(Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SerializedJsModuleInfo {
    /// Map of all static imports found in the module.
    ///
    /// Maps each local imported name to its source module specifier.
    pub static_imports: BTreeMap<String, String>,

    /// Map of all the paths from static imports in the module.
    ///
    /// Maps from the source specifier name to the absolute path it resolves to.
    /// Specifiers that could not be resolved to an absolute will map to the
    /// specifier itself.
    ///
    /// ## Example
    ///
    /// ```json
    /// {
    ///   "./foo": "/absolute/path/to/foo.js",
    ///   "react": "react"
    /// }
    /// ```
    pub static_import_paths: BTreeMap<String, String>,

    /// Dynamic imports.
    pub dynamic_imports: BTreeSet<String>,

    /// Exported symbols.
    pub exports: BTreeSet<String>,

    /// CSS class names referenced in JSX `className` or `class` attributes.
    pub referenced_classes: BTreeSet<String>,
}

#[cfg(test)]
mod tests {
    use super::order_merged_overloads;

    #[test]
    fn merged_overloads_put_later_declarations_and_specialized_signatures_first() {
        // `interface O { f(): 1; f(): 2 }`, `interface O { f(): 3 }`.
        assert_eq!(
            order_merged_overloads([vec![(1, false), (2, false)], vec![(3, false)]]),
            [3, 1, 2]
        );
        // `interface O { f(x: string): 1; f(x: "a"): 2; f(x: number): 3 }`,
        // `interface O { f(x: boolean): 4 }`.
        assert_eq!(
            order_merged_overloads([vec![(1, false), (2, true), (3, false)], vec![(4, false)]]),
            [2, 4, 1, 3]
        );
        // `interface O { f(x: string): 1 }`,
        // `interface O { f(x: "a"): 2; f(x: number): 3 }`.
        assert_eq!(
            order_merged_overloads([vec![(1, false)], vec![(2, true), (3, false)]]),
            [2, 3, 1]
        );
    }
}
