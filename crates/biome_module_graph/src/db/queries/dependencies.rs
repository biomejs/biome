//! Queries over the resolved dependencies of modules.

use crate::css_module_info::CssModuleInfo;
use crate::html_module_info::HtmlModuleInfo;
use crate::resolution::resolve_specifier_with_tsconfig;
use crate::{
    JsModuleInfo, ModuleDb, ModuleDependencies, ModuleGraphGeneration, ModuleInfo, ModuleInfoKind,
    ResolutionMode,
};
use biome_resolver::{ConfiguredTsConfig, ResolutionKind, ResolverDb};
use camino::{Utf8Path, Utf8PathBuf};
use rustc_hash::FxHashMap;

/// Returns the resolved dependencies of `module`.
pub fn module_dependencies(db: &dyn ModuleDb, module: ModuleInfo) -> &ModuleDependencies {
    let path = module.path(db);
    let tsconfig_path = match module.kind(db) {
        ModuleInfoKind::Js(_) | ModuleInfoKind::Html(_) => {
            db.tsconfig_path_for_directory(path.parent().unwrap_or(path))
        }
        ModuleInfoKind::Css(_) => None,
    };
    // Shared storage can replace settings without advancing the Salsa revision.
    let request = ModuleDependenciesRequest::new(db, module, tsconfig_path);
    module_dependencies_for_config(db, request)
}

#[salsa::interned]
struct ModuleDependenciesRequest<'db> {
    #[returns(copy)]
    module: ModuleInfo,
    tsconfig_path: Option<ConfiguredTsConfig>,
}

#[salsa::tracked]
fn module_dependencies_for_config<'db>(
    db: &'db dyn ModuleDb,
    request: ModuleDependenciesRequest<'db>,
) -> ModuleDependencies {
    let module = request.module(db);
    let path = module.path(db);
    let tsconfig_path = request.tsconfig_path(db).as_ref();
    match module.kind(db) {
        ModuleInfoKind::Js(info) => js_dependencies(db, path, info, tsconfig_path),
        ModuleInfoKind::Css(info) => css_dependencies(db, path, info),
        ModuleInfoKind::Html(info) => html_dependencies(db, path, info, tsconfig_path),
    }
}

#[derive(Debug, Default, Eq, PartialEq)]
pub(crate) struct ModuleImporters(FxHashMap<Utf8PathBuf, Vec<ModuleInfo>>);

impl ModuleImporters {
    pub(crate) fn for_path(&self, path: &Utf8Path) -> &[ModuleInfo] {
        self.0.get(path).map_or(&[], Vec::as_slice)
    }
}

/// Returns an index from resolved dependency paths to their direct importers.
#[salsa::tracked]
pub(crate) fn module_importers(
    db: &dyn ModuleDb,
    generation: ModuleGraphGeneration,
) -> ModuleImporters {
    let _ = generation.value(db);
    let mut importers = ModuleImporters::default();
    db.for_each_module(&mut |module| {
        for dependency in module_dependencies(db, module).iter() {
            importers
                .0
                .entry(dependency.clone())
                .or_default()
                .push(module);
        }
    });
    for direct_importers in importers.0.values_mut() {
        direct_importers.sort_unstable_by(|left, right| left.path(db).cmp(right.path(db)));
    }
    importers
}

pub(crate) fn js_dependencies(
    db: &dyn ResolverDb,
    path: &Utf8Path,
    info: &JsModuleInfo,
    tsconfig_path: Option<&ConfiguredTsConfig>,
) -> ModuleDependencies {
    let mut dependencies = DependencyCollector::new(db, path, tsconfig_path);
    for import in info.all_import_paths() {
        dependencies.resolve(&import.specifier, ResolutionMode::JavaScript);
    }
    dependencies.finish()
}

pub(crate) fn css_dependencies(
    db: &dyn ResolverDb,
    path: &Utf8Path,
    info: &CssModuleInfo,
) -> ModuleDependencies {
    let mut dependencies = DependencyCollector::new(db, path, None);
    for import in info.imports.iter() {
        dependencies.resolve(&import.specifier, import.mode);
    }
    dependencies.finish()
}

pub(crate) fn html_dependencies(
    db: &dyn ResolverDb,
    path: &Utf8Path,
    info: &HtmlModuleInfo,
    tsconfig_path: Option<&ConfiguredTsConfig>,
) -> ModuleDependencies {
    let mut dependencies = DependencyCollector::new(db, path, tsconfig_path);
    for import in &info.imported_stylesheets {
        dependencies.resolve(&import.specifier, ResolutionMode::Css);
    }
    for import in info.import_paths.iter() {
        dependencies.resolve(&import.specifier, ResolutionMode::HtmlScript);
    }
    dependencies.finish()
}

/// Collects the resolved paths of the imports of one module.
struct DependencyCollector<'a> {
    db: &'a dyn ResolverDb,
    directory: &'a Utf8Path,
    tsconfig_path: Option<&'a ConfiguredTsConfig>,
    dependencies: ModuleDependencies,
}

impl<'a> DependencyCollector<'a> {
    fn new(
        db: &'a dyn ResolverDb,
        module_path: &'a Utf8Path,
        tsconfig_path: Option<&'a ConfiguredTsConfig>,
    ) -> Self {
        Self {
            db,
            directory: module_path.parent().unwrap_or(module_path),
            tsconfig_path,
            dependencies: ModuleDependencies::default(),
        }
    }

    fn resolve(&mut self, specifier: &str, mode: ResolutionMode) {
        let resolved =
            resolve_specifier_with_tsconfig(self.db, self.directory, specifier, mode, || {
                self.tsconfig_path.cloned()
            });
        // No file exists at the path of a module that a framework declares.
        // The workspace indexes the files that declare these modules.
        if resolved.kind() == ResolutionKind::FrameworkModule {
            return;
        }
        if let Some(path) = resolved.path().as_path() {
            self.dependencies.insert(path.to_path_buf());
        }
    }

    fn finish(self) -> ModuleDependencies {
        self.dependencies
    }
}
