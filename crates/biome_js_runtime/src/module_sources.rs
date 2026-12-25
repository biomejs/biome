use std::sync::Arc;

use biome_fs::normalize_path;
use biome_package::{PackageJson, TsConfigJson};
use biome_resolver::{
    FsWithResolverProxy, PathInfo, ResolveError, ResolveOptions, ResolverFsProxy, resolve,
    strip_query_and_fragment,
};
use boa_engine::JsResult;
use camino::{Utf8Path, Utf8PathBuf};
use parking_lot::Mutex;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::source::read_module_source;

/// Caches the resolved paths and sources of a plugin's modules.
///
/// Each thread evaluates the plugin in its own [`JsExecContext`](crate::JsExecContext). Sharing
/// this cache makes them all run the same code, even if the files change in between.
pub struct JsModuleSources {
    fs: Arc<dyn FsWithResolverProxy>,
    sources: Mutex<FxHashMap<Utf8PathBuf, Arc<str>>>,
    /// Maps each base directory and import specifier to the path of the module.
    resolutions: Mutex<FxHashMap<(Utf8PathBuf, String), Utf8PathBuf>>,
    /// Paths of the relative and absolute imports that don't resolve to a file.
    missing_paths: Mutex<FxHashSet<Utf8PathBuf>>,
    /// Paths of the `package.json` and `tsconfig.json` files that affect how imports resolve.
    manifest_paths: Mutex<FxHashSet<Utf8PathBuf>>,
}

impl JsModuleSources {
    pub fn new(fs: Arc<dyn FsWithResolverProxy>) -> Self {
        Self {
            fs,
            sources: Default::default(),
            resolutions: Default::default(),
            missing_paths: Default::default(),
            manifest_paths: Default::default(),
        }
    }

    pub(crate) fn working_directory(&self) -> Option<Utf8PathBuf> {
        self.fs.working_directory()
    }

    /// Returns the paths of the modules imported so far, including those that failed to load, and
    /// of the `package.json` and `tsconfig.json` files that affect how they resolve.
    ///
    /// Missing modules are included when they are imported by path. A missing package has no known
    /// path, so it isn't included.
    pub fn imported_paths(&self) -> Vec<Utf8PathBuf> {
        let mut paths: Vec<_> = self.resolutions.lock().values().cloned().collect();
        paths.extend(self.missing_paths.lock().iter().cloned());
        paths.extend(self.manifest_paths.lock().iter().cloned());
        paths
    }

    /// Returns the ECMAScript source of the module at `path`.
    pub(crate) fn read(&self, path: &Utf8Path) -> JsResult<Arc<str>> {
        if let Some(source) = self.sources.lock().get(path) {
            return Ok(source.clone());
        }

        let source = read_module_source(&self.fs, path)?;

        // Another thread may have read the module in the meantime. Its version wins, so that
        // every context gets the same one.
        Ok(self
            .sources
            .lock()
            .entry(path.to_path_buf())
            .or_insert_with(|| source.into())
            .clone())
    }

    /// Resolves the import `specifier` of a module located in `base_dir`.
    pub(crate) fn resolve(
        &self,
        specifier: &str,
        base_dir: &Utf8Path,
    ) -> Result<Utf8PathBuf, ResolveError> {
        let key = (base_dir.to_path_buf(), specifier.to_string());
        if let Some(path) = self.resolutions.lock().get(&key) {
            return Ok(path.clone());
        }

        let path = resolve(
            specifier,
            base_dir,
            &ManifestRecorder(self),
            &ResolveOptions::default(),
        )
        .inspect_err(|_| {
            if specifier.starts_with(['.', '/']) {
                let path = base_dir.join(strip_query_and_fragment(specifier));
                self.missing_paths.lock().insert(normalize_path(&path));
            }
        })?;

        Ok(self.resolutions.lock().entry(key).or_insert(path).clone())
    }
}

/// Records the manifests that the resolver looks up, including those that are missing or malformed.
struct ManifestRecorder<'a>(&'a JsModuleSources);

impl ResolverFsProxy for ManifestRecorder<'_> {
    fn find_package_json(
        &self,
        search_dir: &Utf8Path,
    ) -> Result<(Utf8PathBuf, PackageJson), ResolveError> {
        let directory = self
            .0
            .fs
            .auto_search_files(search_dir, &["package.json"])
            .ok_or(ResolveError::NotFound)?
            .directory_path;

        // A manifest created in a closer directory takes precedence over the one that was found.
        self.0.manifest_paths.lock().extend(
            search_dir
                .ancestors()
                .take_while(|closer_directory| *closer_directory != directory)
                .map(|closer_directory| closer_directory.join("package.json")),
        );

        let manifest = self.read_package_json_in_directory(&directory)?;

        Ok((directory, manifest))
    }

    fn path_info(&self, path: &Utf8Path) -> Result<PathInfo, ResolveError> {
        self.0.fs.path_info(path)
    }

    fn read_package_json_in_directory(
        &self,
        dir_path: &Utf8Path,
    ) -> Result<PackageJson, ResolveError> {
        let path = dir_path.join("package.json");
        self.0.manifest_paths.lock().insert(path);
        self.0.fs.read_package_json_in_directory(dir_path)
    }

    fn read_tsconfig_json(&self, path: &Utf8Path) -> Result<TsConfigJson, ResolveError> {
        self.0.manifest_paths.lock().insert(path.to_path_buf());
        self.0.fs.read_tsconfig_json(path)
    }
}
