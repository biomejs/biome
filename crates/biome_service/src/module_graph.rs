#[cfg(feature = "module_graph")]
pub use biome_module_graph::SerializedModuleInfo;
#[cfg(all(feature = "module_graph", feature = "lang_css"))]
pub(crate) use biome_module_graph::resolve_css_module;
#[cfg(all(feature = "module_graph", feature = "lang_html"))]
pub(crate) use biome_module_graph::resolve_html_module;
#[cfg(all(feature = "module_graph", feature = "lang_js"))]
pub(crate) use biome_module_graph::resolve_js_module;
#[cfg(feature = "module_graph")]
pub(crate) use biome_module_graph::{
    ModuleDb, ModuleDependencies, ModuleInfo, ModuleInfoKind, module_dependencies,
};

#[cfg(all(feature = "module_graph", feature = "lang_js"))]
use crate::db::WorkspaceDb;
#[cfg(all(feature = "module_graph", feature = "lang_js"))]
use biome_languages::DocumentFileSource;
#[cfg(all(feature = "module_graph", feature = "lang_js"))]
use biome_module_graph::{
    ImportSymbol, JsExport, JsExportedSymbolLookup, JsOwnExport, ResolutionMode,
    SymbolFromModuleInfo, find_js_exported_symbol, resolve_specifier,
};
#[cfg(all(feature = "module_graph", feature = "lang_js"))]
use biome_rowan::TextRange;
#[cfg(all(feature = "module_graph", feature = "lang_js"))]
use camino::Utf8Path;
#[cfg(any(not(feature = "module_graph"), feature = "lang_js"))]
use camino::Utf8PathBuf;
#[cfg(all(feature = "module_graph", feature = "lang_js"))]
use rustc_hash::FxHashSet;

#[cfg(not(feature = "module_graph"))]
pub(crate) type ModuleDependencies = Vec<Utf8PathBuf>;

#[cfg(not(feature = "module_graph"))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SerializedModuleInfo {}

/// Returns the path of the file that `specifier` resolves to, as written in
/// the module at `importer`, whether or not the module graph indexes that
/// file. Returns `None` when the module graph doesn't index `importer` or the
/// specifier doesn't resolve.
///
/// Like the module graph, it prefers type declarations. A specifier that has
/// none resolves to the JavaScript that runs, such as the `main` file of a
/// package without type declarations, which the module graph doesn't
/// resolve.
#[cfg(all(feature = "module_graph", feature = "lang_js"))]
pub(crate) fn resolve_import_path<'db>(
    db: &'db WorkspaceDb,
    importer: &Utf8Path,
    specifier: &str,
) -> Option<&'db Utf8Path> {
    let module = db.module_for_path(importer)?;
    let resolved = match module.kind(db) {
        ModuleInfoKind::Js(module_info) => module_info
            .import_paths
            .get(specifier)?
            .resolve_js(db, module),
        ModuleInfoKind::Html(module_info) => module_info
            .import_paths
            .get(specifier)?
            .resolve_html(db, module),
        ModuleInfoKind::Css(_) => return None,
    };
    resolved
        .path()
        .as_path()
        .or_else(|| resolve_runtime_path(db, importer.parent()?, specifier))
}

/// Returns the path of the file that `specifier` resolves to from
/// `directory` with [ResolutionMode::JavaScriptRuntime], which finds the
/// JavaScript of a package without type declarations.
#[cfg(all(feature = "module_graph", feature = "lang_js"))]
fn resolve_runtime_path<'db>(
    db: &'db WorkspaceDb,
    directory: &Utf8Path,
    specifier: &str,
) -> Option<&'db Utf8Path> {
    resolve_specifier(db, directory, specifier, ResolutionMode::JavaScriptRuntime)
        .path()
        .as_path()
}

/// Where [find_exported_declaration] finds the declaration of an export.
#[cfg(all(feature = "module_graph", feature = "lang_js"))]
#[derive(Debug)]
pub(crate) enum ExportedDeclaration {
    /// The export is declared at this range of this file.
    Found(Utf8PathBuf, TextRange),
    /// The lookup needs the exports of this file of an installed package,
    /// which the module graph doesn't index and
    /// [`Workspace::inspect_dependency`](crate::Workspace::inspect_dependency)
    /// didn't store.
    Uninspected(Utf8PathBuf),
    /// The module doesn't export the name, or the export has no declaration
    /// to select, such as a namespace.
    Missing,
}

/// Looks up the declaration that the module at `path` exports as
/// `export_name`, following re-exports to the module that declares it.
///
/// Re-exports are followed through the module graph and, where it ends,
/// through the files of installed packages that
/// [`Workspace::inspect_dependency`](crate::Workspace::inspect_dependency)
/// stored. Only the `export` syntax of ES modules counts, so a CommonJS file
/// exports nothing. When several `export * from` statements can re-export the
/// name, a declaration that one of them leads to wins over a file that
/// another one needs, and the lookup needs that file only when none of them
/// leads to a declaration.
#[cfg(all(feature = "module_graph", feature = "lang_js"))]
pub(crate) fn find_exported_declaration(
    db: &WorkspaceDb,
    path: &Utf8Path,
    export_name: &str,
) -> ExportedDeclaration {
    let mut pending = vec![(path.to_path_buf(), export_name.to_string())];
    let mut seen = FxHashSet::default();
    let mut uninspected = None;

    while let Some((path, export_name)) = pending.pop() {
        let module = db.module_for_path(&path);
        if let Some(module) = module {
            match find_js_exported_symbol(db, SymbolFromModuleInfo::new(db, &export_name, module)) {
                JsExportedSymbolLookup::Found(JsOwnExport::Binding(range), declaring_module) => {
                    return ExportedDeclaration::Found(
                        declaring_module.path(db).to_path_buf(),
                        *range,
                    );
                }
                // A re-export leads to a file that the module graph doesn't
                // index, such as a file of an installed package.
                JsExportedSymbolLookup::Unknown => {}
                _ => continue,
            }
        }
        if !seen.insert((path.clone(), export_name.clone())) {
            continue;
        }
        let module_info = match module {
            Some(module) => match module.kind(db) {
                ModuleInfoKind::Js(module_info) => module_info.clone(),
                ModuleInfoKind::Css(_) | ModuleInfoKind::Html(_) => continue,
            },
            None if db.biome_path(&path).is_dependency() => match db.get_parsed_source(&path) {
                Some(source) => match inspected_module_info(db, source) {
                    Some(module_info) => module_info.clone(),
                    None => continue,
                },
                // Only a JS or TS file declares exports that the lookup reads.
                None if matches!(
                    DocumentFileSource::from_path(&path, false),
                    DocumentFileSource::Js(_)
                ) =>
                {
                    uninspected.get_or_insert(path);
                    continue;
                }
                None => continue,
            },
            None => continue,
        };
        let (reexports, name) = match module_info.exports.get(export_name.as_str()) {
            Some(JsExport::Own(own_export) | JsExport::OwnType(own_export)) => match own_export {
                JsOwnExport::Binding(range) => {
                    return ExportedDeclaration::Found(path, *range);
                }
                JsOwnExport::Type(_) | JsOwnExport::Namespace(_) => continue,
            },
            Some(JsExport::Reexport(reexport) | JsExport::ReexportType(reexport)) => {
                let name = match &reexport.import.symbol {
                    ImportSymbol::Named(name) => name.text().to_string(),
                    ImportSymbol::Default => "default".to_string(),
                    // `export * as palette from './palette'` exports a namespace,
                    // not a declaration.
                    ImportSymbol::All => continue,
                };
                (std::slice::from_ref(reexport), name)
            }
            // `export * from './palette'` never re-exports the default export.
            None if export_name == "default" => continue,
            None => (module_info.blanket_reexports.as_slice(), export_name),
        };
        let Some(directory) = path.parent() else {
            continue;
        };
        for reexport in reexports.iter().rev() {
            let specifier = reexport.import.specifier.text();
            let target = resolve_specifier(db, directory, specifier, ResolutionMode::JavaScript)
                .path()
                .as_path()
                .or_else(|| resolve_runtime_path(db, directory, specifier));
            if let Some(target) = target {
                pending.push((target.to_path_buf(), name.clone()));
            }
        }
    }

    uninspected.map_or(
        ExportedDeclaration::Missing,
        ExportedDeclaration::Uninspected,
    )
}

/// Returns the module info of `source`, the stored text of a file that the
/// module graph doesn't index, or `None` when it isn't JS or TS. The info
/// lists the exports of the file, without resolving its imports.
///
/// The cache keeps the info of the 64 files read most recently. Reading an
/// evicted one collects it again from the parse.
#[cfg(all(feature = "module_graph", feature = "lang_js"))]
#[salsa::tracked(returns(ref), no_eq, lru = 64)]
fn inspected_module_info(
    db: &dyn biome_languages::LanguageDb,
    source: biome_db::Source,
) -> Option<biome_module_graph::JsModuleInfo> {
    use biome_parser::db::SourceExt;
    let root = source
        .parsed(db)
        .clone()
        .into_language_root::<biome_js_syntax::AnyJsRoot>()?;
    let semantic_model = biome_js_semantic::semantic_model_from_source(db, source);
    Some(biome_module_graph::collect_js_module_info(
        root,
        source.path(db),
        std::sync::Arc::new(semantic_model.clone()),
    ))
}
