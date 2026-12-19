#![deny(clippy::use_self)]

mod db;
mod errors;
mod resolver_fs_proxy;
mod runtime_builtins;
mod sass;

use std::{borrow::Cow, cmp::Ordering, collections::HashSet, ops::Deref, sync::Arc};

use biome_fs::normalize_path;
use biome_json_value::{JsonObject, JsonValue};
use biome_package::{PackageJson, TsConfigJson};
use camino::{Utf8Path, Utf8PathBuf};

pub use db::{
    PackageJsonData, ResolvedPackage, ResolverDb, ResolverDbAdapter, ResolverPathChange,
    ResolverPathChanges, ResolverPathData, ResolverPaths, TsConfigJsonData,
    package_json_for_directory, package_json_for_path, package_json_from_source,
    resolver_paths_need_sync, sync_resolver_paths, tsconfig_json_for_path,
    tsconfig_json_from_source,
};
pub use errors::*;
pub use resolver_fs_proxy::*;
pub use runtime_builtins::{is_builtin_bun_module, is_builtin_node_module};
pub use sass::{SassLoadRule, resolve_sass};

/// Resolves the given `specifier` from the given `base_dir`.
///
/// The `base_dir` is used for resolving relative specifiers, such as
/// `"./dep.ts"`, but also for automatic discovery of relevant `package.json`
/// and `tsconfig.json` files.
///
/// For reference, here is an overview of the Node.js resolution algorithm:
///   https://nodejs.org/api/modules.html#all-together
///
/// A more detailed version of the spec can be found here:
///   https://nodejs.org/api/esm.html#resolution-algorithm
///
/// See [`ResolveOptions`] for the options that can be passed to the resolver.
pub fn resolve(
    specifier: &str,
    base_dir: &Utf8Path,
    fs: &dyn ResolverFsProxy,
    options: &ResolveOptions,
) -> Result<Utf8PathBuf, ResolveError> {
    resolve_with_metadata(specifier, base_dir, fs, options).map(Resolution::into_path)
}

/// Resolves the given `specifier` and reports which resolver mechanism succeeded.
pub fn resolve_with_metadata(
    specifier: &str,
    base_dir: &Utf8Path,
    fs: &dyn ResolverFsProxy,
    options: &ResolveOptions,
) -> Result<Resolution, ResolveError> {
    let specifier = strip_query_and_fragment(specifier);

    if options.resolve_node_builtins && is_builtin_node_module(specifier) {
        return Err(ResolveError::NodeBuiltIn);
    }

    if options.resolve_bun_builtins && is_builtin_bun_module(specifier) {
        return Err(ResolveError::BunBuiltIn);
    }

    if specifier.starts_with('/') {
        return resolve_absolute_path_with_extension_aliases(
            Utf8PathBuf::from(specifier),
            fs,
            options,
        )
        .map(Resolution::other);
    }

    if is_relative_specifier(specifier) {
        return resolve_relative_path(specifier, base_dir, fs, options).map(Resolution::other);
    }

    if options.assume_relative {
        match resolve_relative_path(specifier, base_dir, fs, options) {
            Err(ResolveError::NotFound) => { /* continue below */ }
            result => return result.map(Resolution::other),
        }
    }

    resolve_module(specifier, base_dir, fs, options)
}

/// Resolves the root directory of an installed package.
///
/// Unlike [`resolve`], this ignores package entry points and `exports`. The
/// `specifier` must be an unscoped or scoped package name without a subpath.
///
/// # Errors
///
/// Returns an error when the specifier is invalid, the package cannot be
/// found, its symlink is broken, or its `package.json` cannot be loaded.
pub fn resolve_package_root(
    specifier: &str,
    base_dir: &Utf8Path,
    fs: &dyn ResolverFsProxy,
) -> Result<Utf8PathBuf, ResolveError> {
    let package_name = parse_package_name(specifier)?;

    for dir in base_dir.ancestors() {
        let node_modules_path = dir.join("node_modules");
        let node_modules_path = match fs.path_info(&node_modules_path) {
            Ok(PathInfo::Directory) => Cow::Borrowed(&node_modules_path),
            Ok(PathInfo::Symlink {
                canonicalized_target,
            }) => Cow::Owned(canonicalized_target),
            Ok(PathInfo::File) | Err(ResolveError::NotFound) => continue,
            Err(error) => return Err(error),
        };

        let package_path = join_package_name(&node_modules_path, package_name);
        let package_path = match fs.path_info(&package_path) {
            Ok(PathInfo::Directory) => package_path,
            Ok(PathInfo::Symlink {
                canonicalized_target,
            }) => canonicalized_target,
            Ok(PathInfo::File) | Err(ResolveError::NotFound) => continue,
            Err(error) => return Err(error),
        };

        fs.read_package_json_in_directory(&package_path)?;
        return Ok(package_path);
    }

    Err(ResolveError::NotFound)
}

fn join_package_name(base_path: &Utf8Path, package_name: &str) -> Utf8PathBuf {
    let mut path = base_path.to_path_buf();
    for component in package_name.split('/') {
        path.push(component);
    }
    path
}

/// Returns whether an installed package defines an exact or pattern export for `subpath`.
///
/// A matching export is reported even when its target is `null`, invalid, or points to a missing
/// file.
///
/// # Errors
///
/// Returns an error when the package cannot be found or its `package.json` cannot be loaded.
pub fn package_has_exported_subpath(
    package: &str,
    subpath: &str,
    base_dir: &Utf8Path,
    fs: &dyn ResolverFsProxy,
) -> Result<bool, ResolveError> {
    let package_path = resolve_package_root(package, base_dir, fs)?;
    let package_json = fs.read_package_json_in_directory(&package_path)?;
    let Some(JsonValue::Object(exports)) = package_json.exports.as_ref() else {
        return Ok(false);
    };
    Ok(matching_target_mapping(subpath, exports).is_some())
}

/// Returns whether `specifier` is an unscoped or scoped package name without a subpath.
pub fn is_package_name(specifier: &str) -> bool {
    parse_package_name(specifier).is_ok()
}

/// Splits a valid package specifier into its package name and optional subpath.
///
/// # Errors
///
/// Returns an error when the package name or subpath is malformed.
pub fn package_specifier_parts(specifier: &str) -> Result<(&str, &str), ResolveError> {
    let (package_name, subpath) = parse_package_specifier(specifier)?;
    parse_package_name(package_name)?;
    if specifier.ends_with('/')
        || (!subpath.is_empty()
            && subpath.split('/').any(|component| {
                component.is_empty()
                    || matches!(component, "." | "..")
                    || component.contains(['\\', '%'])
            }))
    {
        return Err(ResolveError::InvalidPackageSpecifier);
    }
    Ok((package_name, subpath))
}

/// Resolves the given absolute `path` with the extension aliases specified in the options.
fn resolve_absolute_path_with_extension_aliases(
    path: Utf8PathBuf,
    fs: &dyn ResolverFsProxy,
    options: &ResolveOptions,
) -> Result<Utf8PathBuf, ResolveError> {
    // Skip if no extension is in the path.
    let Some(extension) = path.extension() else {
        return resolve_absolute_path(path, fs, options);
    };

    // Skip if no extension alias is configured.
    let Some(&(_, aliases)) = options
        .extension_aliases
        .iter()
        .find(|(ext, _)| *ext == extension)
    else {
        return resolve_absolute_path(path, fs, options);
    };

    // Try to resolve the path for each extension alias.
    for alias in aliases {
        match resolve_absolute_path(path.with_extension(alias), fs, options) {
            Ok(path) => return Ok(path),
            Err(ResolveError::NotFound) => { /* continue */ }
            Err(error) => return Err(error),
        }
    }

    Err(ResolveError::NotFound)
}

/// Resolves the given absolute `path`.
///
/// Absolute paths are those starting with `/` or a Windows prefix/root.
fn resolve_absolute_path(
    path: Utf8PathBuf,
    fs: &dyn ResolverFsProxy,
    options: &ResolveOptions,
) -> Result<Utf8PathBuf, ResolveError> {
    let path = normalize_owned_absolute_path(path);

    let try_extensions_with_fallback_error = |error: ResolveError| {
        // Try to reuse a single allocation of `path` for all the extension
        // variants:
        let mut path = path.to_string();
        path.push('.');
        let base_path_len = path.len();

        for extension in options.extensions {
            path.truncate(base_path_len);
            path.push_str(extension);

            match resolve_path_info(Cow::Borrowed(Utf8Path::new(&path)), fs, options) {
                Ok((ResolvedPathInfo::Directory, _)) => {
                    // Adding an extension yielded a directory? No, thanks.
                }
                Ok((ResolvedPathInfo::File, realpath)) => return Ok(realpath),
                Err(ResolveError::NotFound) => { /* continue */ }
                Err(error) => return Err(error),
            }
        }

        Err(error)
    };

    match resolve_path_info(Cow::Borrowed(&path), fs, options) {
        Ok((ResolvedPathInfo::Directory, realpath)) => {
            resolve_directory(&realpath, fs, options).or_else(try_extensions_with_fallback_error)
        }
        Ok((ResolvedPathInfo::File, realpath)) => Ok(realpath),
        Err(ResolveError::NotFound) => try_extensions_with_fallback_error(ResolveError::NotFound),
        Err(other) => Err(other),
    }
}

/// Resolves the given relative `path`.
///
/// `path` may have a `./` or `../` prefix, but this is not required.
fn resolve_relative_path(
    path: &str,
    base_dir: &Utf8Path,
    fs: &dyn ResolverFsProxy,
    options: &ResolveOptions,
) -> Result<Utf8PathBuf, ResolveError> {
    resolve_absolute_path_with_extension_aliases(base_dir.join(path), fs, options)
}

/// Resolve the directory `dir_path`.
///
/// Directories can only be resolved if [`ResolveOptions::default_files`] and
/// [`ResolveOptions::extensions`] are both specified.
fn resolve_directory(
    dir_path: &Utf8Path,
    fs: &dyn ResolverFsProxy,
    options: &ResolveOptions,
) -> Result<Utf8PathBuf, ResolveError> {
    for default_file in options.default_files {
        // Try to reuse a single allocation of `path` for all the extension
        // variants:
        let mut path = dir_path.join(default_file).to_string();
        path.push('.');
        let base_path_len = path.len();

        for extension in options.extensions {
            path.truncate(base_path_len);
            path.push_str(extension);

            match resolve_path_info(Cow::Borrowed(Utf8Path::new(&path)), fs, options) {
                Ok((ResolvedPathInfo::Directory, _)) => {
                    // An index file that's a directory?
                    // Not going to fall for that...
                }
                Ok((ResolvedPathInfo::File, realpath)) => return Ok(realpath),
                Err(_) => { /* try the next one */ }
            }
        }
    }

    Err(ResolveError::DirectoryWithoutDefault)
}

/// Resolve the given module `specifier`.
fn resolve_module(
    specifier: &str,
    base_dir: &Utf8Path,
    fs: &dyn ResolverFsProxy,
    options: &ResolveOptions,
) -> Result<Resolution, ResolveError> {
    match &options.package_json {
        DiscoverableManifest::Auto => match fs.find_package_json(base_dir) {
            Ok((package_path, manifest)) => resolve_module_with_manifests(
                specifier,
                &package_path,
                Some(&manifest),
                fs,
                options,
            ),
            Err(_) if options.tsconfig_path.is_some() => {
                // An explicitly selected TypeScript config can resolve aliases
                // even in a project without a package manifest.
                resolve_module_with_manifests(specifier, base_dir, None, fs, options)
            }
            Err(_) => resolve_dependency(specifier, base_dir, fs, options).map(Resolution::other),
        },
        DiscoverableManifest::Explicit {
            package_path,
            manifest,
        } => resolve_module_with_manifests(specifier, package_path, Some(manifest), fs, options),
        DiscoverableManifest::Off => {
            resolve_dependency(specifier, base_dir, fs, options).map(Resolution::other)
        }
    }
}

fn resolve_module_with_manifests(
    specifier: &str,
    package_path: &Utf8Path,
    package_json: Option<&PackageJson>,
    fs: &dyn ResolverFsProxy,
    options: &ResolveOptions,
) -> Result<Resolution, ResolveError> {
    let (tsconfig_path, tsconfig) = match (&options.tsconfig, options.tsconfig_path) {
        (DiscoverableManifest::Auto, Some(selection)) => {
            let path = normalize_path(&selection.directory.join(&selection.path));
            let mut tsconfig = fs.read_tsconfig_json(&path);
            if let Ok(tsconfig) = &mut tsconfig
                && let Some(directory) = path.parent()
                && let Some(type_roots) = &mut tsconfig.compiler_options.type_roots
            {
                for root in type_roots {
                    *root = normalize_path(&directory.join(root.as_str())).into_string();
                }
            }
            (Cow::Owned(path), tsconfig.map(Cow::Owned))
        }
        (DiscoverableManifest::Auto, None) => (
            Cow::Owned(package_path.join("tsconfig.json")),
            fs.read_tsconfig_json_in_directory(package_path)
                .map(Cow::Owned),
        ),
        (
            DiscoverableManifest::Explicit {
                package_path,
                manifest,
            },
            _,
        ) => (
            Cow::Borrowed(package_path.as_path()),
            Ok(Cow::Borrowed(*manifest)),
        ),
        (DiscoverableManifest::Off, _) => (
            Cow::Borrowed(Utf8Path::new("")),
            Err(ResolveError::NotFound),
        ),
    };
    if let Some(resolution) = tsconfig.as_ref().ok().and_then(|tsconfig| {
        resolve_tsconfig_paths_mapping(specifier, tsconfig, &tsconfig_path, fs, options).ok()
    }) {
        return Ok(Resolution::tsconfig_path_mapping(
            resolution.path,
            resolution.can_add_extension,
        ));
    }

    // Initialise `type_roots` from the `tsconfig.json` if we have one.
    let initialise_type_roots = options.resolve_types && options.type_roots.is_auto();
    let options = match initialise_type_roots {
        true => &options.with_type_roots_and_without_manifests(TypeRoots::from_optional_slice(
            tsconfig
                .as_ref()
                .ok()
                .and_then(|tsconfig| tsconfig.compiler_options.type_roots.as_deref()),
        )),
        false => options,
    };

    if let Some(package_json) = package_json {
        if specifier.starts_with('#') {
            return resolve_import_alias(specifier, package_path, package_json, fs, options)
                .map(Resolution::other);
        }

        // A package may only reference itself by name when its `package.json` has
        // an `exports` field (`PACKAGE_SELF_RESOLVE` step 4 in the Node.js
        // resolution algorithm). Without one, the specifier falls through to the
        // regular `node_modules` lookup below, which finds the package on disk.
        if let Some(package_name) = &package_json.name
            && package_json.exports.is_some()
            && specifier.starts_with(package_name.as_ref())
            && specifier
                .as_bytes()
                .get(package_name.len())
                .is_some_and(|c| *c == b'/')
        {
            return resolve_export(
                &specifier[package_name.len() + 1..],
                package_path,
                package_json,
                fs,
                options,
            )
            .map(Resolution::other);
        }
    }

    if let Some(base_url) = tsconfig
        .as_ref()
        .ok()
        .and_then(|tsconfig| tsconfig.compiler_options.base_url.as_ref())
    {
        match resolve_relative_path(specifier, base_url, fs, options) {
            Err(ResolveError::NotFound) => { /* continue below */ }
            result => return result.map(Resolution::other),
        }
    }

    resolve_dependency(specifier, package_path, fs, options).map(Resolution::other)
}

/// Resolves the given alias `specifier`.
///
/// The `specifier` must start with `#`.
fn resolve_import_alias(
    specifier: &str,
    package_path: &Utf8Path,
    package_json: &PackageJson,
    fs: &dyn ResolverFsProxy,
    options: &ResolveOptions,
) -> Result<Utf8PathBuf, ResolveError> {
    let imports = package_json
        .imports
        .as_ref()
        .ok_or(ResolveError::NotFound)?;
    let imports = imports
        .as_object()
        .ok_or(ResolveError::InvalidMappingTarget)?;

    resolve_target_mapping(
        specifier,
        imports,
        MappingField::Imports,
        package_path,
        fs,
        options,
    )
}

/// Resolves the given `subpath` inside the given `package_path` using the
/// `exports` from the given `package_json`.
fn resolve_export(
    subpath: &str,
    package_path: &Utf8Path,
    package_json: &PackageJson,
    fs: &dyn ResolverFsProxy,
    options: &ResolveOptions,
) -> Result<Utf8PathBuf, ResolveError> {
    let exports = &package_json.exports.clone().ok_or(ResolveError::NotFound)?;

    match exports {
        JsonValue::Object(mapping) => {
            resolve_target_mapping(
                subpath,
                mapping,
                MappingField::Exports,
                package_path,
                fs,
                options,
            )
            .or_else(|err| match err {
                ResolveError::NotFound => {
                    // exports can match directly on conditions too:
                    resolve_target_value(
                        exports,
                        None,
                        MappingField::Exports,
                        package_path,
                        fs,
                        options,
                    )
                }
                err => Err(err),
            })
        }
        JsonValue::String(target) => resolve_target_string(
            target.as_str(),
            MappingField::Exports,
            package_path,
            fs,
            options,
        ),
        _ => Err(ResolveError::InvalidMappingTarget),
    }
}

/// Resolves the given `subpath` inside the given `package_path` by looking it
/// up in the given `mapping`.
///
/// `mapping` must be taken from either `imports` or `exports` key in a
/// `package.json` file.
///
/// This function implements the `PACKAGE_IMPORTS_EXPORTS_RESOLVE` algorithm
/// from the Node.js spec:
///
/// 1. Exact matches (keys without `*`) are checked first.
/// 2. Pattern keys (containing a single `*`) are sorted by
///    [`pattern_key_compare()`] (descending specificity) and tried in order.
///
/// This function only implements the functionality that is common between
/// `imports` or `exports`. [`resolve_export()`] contains additional logic that
/// is specific to the `exports` map.
fn resolve_target_mapping(
    subpath: &str,
    mapping: &JsonObject,
    field: MappingField,
    package_path: &Utf8Path,
    fs: &dyn ResolverFsProxy,
    options: &ResolveOptions,
) -> Result<Utf8PathBuf, ResolveError> {
    let (target, glob_replacement) =
        matching_target_mapping(subpath, mapping).ok_or(ResolveError::NotFound)?;
    resolve_target_value(target, glob_replacement, field, package_path, fs, options)
}

fn matching_target_mapping<'a>(
    subpath: &'a str,
    mapping: &'a JsonObject,
) -> Option<(&'a JsonValue, Option<&'a str>)> {
    let subpath = normalize_subpath(subpath);

    // Step 1: Try exact matches first (keys without '*').
    for (key, target) in mapping.iter() {
        let key = normalize_subpath(key.as_str());
        if !key.contains('*') && key == subpath {
            return Some((target, None));
        }
    }

    // Step 2: Collect pattern keys (containing a single '*') and sort them
    // by PATTERN_KEY_COMPARE (longer prefix first, then longer suffix).
    let mut pattern_keys: Vec<_> = mapping
        .iter()
        .filter(|(key, _)| key.as_str().contains('*'))
        .collect();
    pattern_keys.sort_by(|(a, _), (b, _)| {
        pattern_key_compare(normalize_subpath(a.as_str()), normalize_subpath(b.as_str()))
    });

    // Step 3: Try pattern matches in sorted order.
    for (key, target) in pattern_keys {
        let key = normalize_subpath(key.as_str());
        if let Some(glob_replacement) = match_pattern_key(key, subpath) {
            return Some((target, Some(glob_replacement)));
        }
    }

    None
}

/// Returns the characters that the `*` of the pattern key `key` matches in
/// `subpath`, or `None` when `key` has no `*` or doesn't match `subpath`.
///
/// Like in Node.js, the `*` matches at least one character, except when the
/// key ends with it, as in `./features/*`.
pub fn match_pattern_key<'a>(key: &str, subpath: &'a str) -> Option<&'a str> {
    let (pattern_base, pattern_trailer) = key.split_once('*')?;
    let matches = subpath.starts_with(pattern_base)
        && subpath != pattern_base
        && (pattern_trailer.is_empty()
            || (subpath.ends_with(pattern_trailer) && subpath.len() >= key.len()));
    matches.then(|| &subpath[pattern_base.len()..subpath.len() - pattern_trailer.len()])
}

/// Compares two pattern keys for sorting in descending order of specificity.
///
/// Implements the `PATTERN_KEY_COMPARE` algorithm from the Node.js ESM
/// resolver specification. Keys with longer prefixes (before `*`) are
/// considered more specific. If prefixes have equal length, keys with longer
/// suffixes (after `*`) take priority.
pub fn pattern_key_compare(key_a: &str, key_b: &str) -> Ordering {
    let base_length_a = key_a.find('*').unwrap_or(key_a.len());
    let base_length_b = key_b.find('*').unwrap_or(key_b.len());

    if base_length_a > base_length_b {
        return Ordering::Less;
    }
    if base_length_b > base_length_a {
        return Ordering::Greater;
    }

    // Equal base lengths: longer suffix (trailer) wins.
    if key_a.len() > key_b.len() {
        return Ordering::Less;
    }
    if key_b.len() > key_a.len() {
        return Ordering::Greater;
    }

    Ordering::Equal
}

/// Resolves the given module `specifier` inside the given `package_path` by
/// looking it up in the `compilerOptions.paths` mapping inside the given
/// `tsconfig_json`.
///
/// The resolution process is similar to that of [`resolve_target_mapping()`],
/// except that path aliases in the `tsconfig.json` file have arrays as values,
/// and the value of `compilerOptions.baseUrl` is also taken into account.
fn resolve_paths_mapping(
    specifier: &str,
    tsconfig_json: &TsConfigJson,
    fs: &dyn ResolverFsProxy,
    options: &ResolveOptions,
) -> Result<TsConfigPathResolution, ResolveError> {
    let paths = tsconfig_json
        .compiler_options
        .paths
        .as_ref()
        .ok_or(ResolveError::NotFound)?;

    let resolve_specifier = |specifier: &str| {
        resolve_relative_path(
            specifier,
            &tsconfig_json.compiler_options.paths_base,
            fs,
            options,
        )
    };

    let resolve_target = |target: &str, glob_replacement: Option<&str>| match glob_replacement {
        Some(glob_replacement) => resolve_specifier(&target.replace('*', glob_replacement)),
        None => resolve_specifier(target),
    };

    let resolve_targets =
        |targets: &[String], glob_replacement: Option<&str>, key_can_add_extension: bool| {
            for target in targets {
                match resolve_target(target, glob_replacement) {
                    Ok(path) => {
                        return Ok(TsConfigPathResolution {
                            path,
                            can_add_extension: key_can_add_extension
                                && target.ends_with('*')
                                && target.bytes().filter(|byte| *byte == b'*').count() == 1,
                        });
                    }
                    Err(ResolveError::NotFound) => { /* continue */ }
                    Err(error) => return Err(error),
                }
            }

            Err(ResolveError::NotFound)
        };

    for (key, targets) in paths {
        if let Some((start, end)) = key.split_once('*') {
            if specifier.starts_with(start)
                && specifier.ends_with(end)
                && specifier.len() >= start.len() + end.len()
            {
                let glob_replacement = &specifier[start.len()..specifier.len() - end.len()];
                return resolve_targets(
                    targets,
                    Some(glob_replacement),
                    end.is_empty() && key.bytes().filter(|byte| *byte == b'*').count() == 1,
                );
            }
        } else if key == specifier {
            return resolve_targets(targets, None, false);
        }
    }

    Err(ResolveError::NotFound)
}

struct TsConfigPathResolution {
    path: Utf8PathBuf,
    can_add_extension: bool,
}

/// Resolves `specifier` against `root_config` and its project references.
///
/// The root config is checked first, followed by a depth-first traversal of
/// references in declaration order. Each mapping is resolved relative to the
/// config that declares it. Unreadable references are skipped, duplicate and
/// cyclic references are visited once.
fn resolve_tsconfig_paths_mapping(
    specifier: &str,
    root_config: &TsConfigJson,
    root_config_path: &Utf8Path,
    fs: &dyn ResolverFsProxy,
    options: &ResolveOptions,
) -> Result<TsConfigPathResolution, ResolveError> {
    if let Ok(path) = resolve_paths_mapping(specifier, root_config, fs, options) {
        return Ok(path);
    }

    let Some(root_directory) = root_config_path.parent() else {
        return Err(ResolveError::NotFound);
    };
    let mut pending = root_config
        .references
        .iter()
        .rev()
        .map(|reference| normalize_path(&root_directory.join(&reference.path)))
        .collect::<Vec<_>>();
    let mut visited = HashSet::from([tsconfig_cycle_key(fs, root_config_path)]);

    while let Some(reference_path) = pending.pop() {
        let Ok(config) = fs
            .read_tsconfig_json(&reference_path)
            .or_else(|_| fs.read_tsconfig_json(&reference_path.join("tsconfig.json")))
        else {
            continue;
        };
        let config_path = normalize_path(&config.path);
        if !visited.insert(tsconfig_cycle_key(fs, &config_path)) {
            continue;
        }

        if let Ok(path) = resolve_paths_mapping(specifier, &config, fs, options) {
            return Ok(path);
        }

        if let Some(config_directory) = config_path.parent() {
            pending.extend(
                config
                    .references
                    .iter()
                    .rev()
                    .map(|reference| normalize_path(&config_directory.join(&reference.path))),
            );
        }
    }

    Err(ResolveError::NotFound)
}

/// Returns the normalized path used to detect repeated configuration files.
/// Direct symlinks use their canonical target so aliases do not evade cycle detection.
fn tsconfig_cycle_key(fs: &dyn ResolverFsProxy, path: &Utf8Path) -> Utf8PathBuf {
    let path = normalize_path(path);
    match fs.path_info(&path) {
        Ok(PathInfo::Symlink {
            canonicalized_target,
        }) => canonicalized_target,
        _ => path,
    }
}

/// The `package.json` field a target mapping comes from.
#[derive(Clone, Copy, Eq, PartialEq)]
enum MappingField {
    Imports,
    Exports,
}

/// Resolves the given `target` string from a target mapping.
///
/// A target is a path relative to `package_path`, which must start with `./`.
/// A target in `imports` can also name a dependency, but one in `exports`
/// can't, which also keeps a package from exporting itself in a cycle.
fn resolve_target_string(
    target: &str,
    field: MappingField,
    package_path: &Utf8Path,
    fs: &dyn ResolverFsProxy,
    options: &ResolveOptions,
) -> Result<Utf8PathBuf, ResolveError> {
    if target.starts_with("./") {
        let options = options.without_extensions_or_manifests();
        resolve_relative_path(target, package_path, fs, &options)
    } else if field == MappingField::Exports {
        Err(ResolveError::InvalidMappingTarget)
    } else {
        resolve_dependency(target, package_path, fs, options)
    }
}

/// Resolves the given `target` value.
///
/// Target values can be either a string to resolve, or an object with condition
/// names that need to be matched against the
/// [`ResolveOptions::condition_names`]. Matches values are resolved recursively
/// to allow nested condition objects.
///
/// If a `glob_replacement` is given, it is used as a replacement for the `*`
/// character in a string target.
fn resolve_target_value(
    target: &JsonValue,
    glob_replacement: Option<&str>,
    field: MappingField,
    package_path: &Utf8Path,
    fs: &dyn ResolverFsProxy,
    options: &ResolveOptions,
) -> Result<Utf8PathBuf, ResolveError> {
    let resolve_string = |target| resolve_target_string(target, field, package_path, fs, options);

    match target {
        JsonValue::Object(targets) => {
            for (condition, target) in targets.iter() {
                if options.condition_names.contains(&condition.as_str()) {
                    return resolve_target_value(
                        target,
                        glob_replacement,
                        field,
                        package_path,
                        fs,
                        options,
                    );
                }
            }

            Err(ResolveError::NotFound)
        }
        JsonValue::String(target) => match glob_replacement {
            Some(glob_replacement) => {
                resolve_string(&target.as_str().replace('*', glob_replacement))
            }
            None => resolve_string(target.as_str()),
        },
        JsonValue::Array(targets) => {
            let mut last_error = ResolveError::NotFound;
            for target in targets.iter() {
                match resolve_target_value(
                    target,
                    glob_replacement,
                    field,
                    package_path,
                    fs,
                    options,
                ) {
                    Ok(path) => return Ok(path),
                    Err(error) => last_error = error,
                }
            }
            Err(last_error)
        }
        // A `null` target explicitly excludes the subpath from resolution.
        JsonValue::Null => Err(ResolveError::NotFound),
        _ => Err(ResolveError::InvalidMappingTarget),
    }
}

/// Resolves a dependency `specifier` by searching for `node_modules/`
/// directories from `base_dir` upwards.
///
/// If the `resolve_types` option is set, `type_roots` are searched as well.
fn resolve_dependency(
    specifier: &str,
    base_dir: &Utf8Path,
    fs: &dyn ResolverFsProxy,
    options: &ResolveOptions,
) -> Result<Utf8PathBuf, ResolveError> {
    let (package_name, subpath) = parse_package_specifier(specifier)?;

    for type_root in options.type_roots.explicit_roots() {
        let package_path = join_package_name(&base_dir.join(type_root), package_name);
        match resolve_package_path(&package_path, subpath, fs, options) {
            Ok(path) => return Ok(path),
            Err(ResolveError::NotFound) => { /* continue */ }
            Err(error) => return Err(error),
        }

        // FIXME: This is an incomplete approximation of how resolving inside
        //        custom `typeRoots` should work. Besides packages, type roots
        //        may contain individual `d.ts` files. Such files don't even
        //        need to match the name of the package, because they can do
        //        things such as `declare module "whatever_package_name"`. But
        //        to get these things to work reliably, we need to track
        //        **global** type definitions first, so for now we'll assume a
        //        correlation between package name and module name.
        for extension in options.extensions {
            if let Some(extension) = definition_extension_for_js_extension(extension) {
                let path = package_path.with_extension(extension);
                match fs.path_info(&path) {
                    Ok(PathInfo::File) => return Ok(normalize_path(&path)),
                    Ok(PathInfo::Symlink {
                        canonicalized_target,
                    }) => return Ok(canonicalized_target),
                    _ => { /* continue */ }
                };
            }
        }
    }

    for dir in base_dir.ancestors() {
        let node_module_path = dir.join("node_modules");
        let node_module_path = match fs.path_info(&node_module_path) {
            Ok(PathInfo::Directory) => Cow::Borrowed(&node_module_path),
            Ok(PathInfo::Symlink {
                canonicalized_target,
            }) => Cow::Owned(canonicalized_target),
            _ => continue,
        };

        if options.resolve_types_in_node_modules() {
            let package_path = join_package_name(&node_module_path.join("@types"), package_name);

            match resolve_package_path(&package_path, subpath, fs, options) {
                Ok(path) => return Ok(path),
                Err(ResolveError::NotFound) => { /* continue */ }
                Err(error) => return Err(error),
            }
        }

        let package_path = join_package_name(&node_module_path, package_name);
        match resolve_package_path(&package_path, subpath, fs, options) {
            Ok(path) => return Ok(path),
            Err(ResolveError::NotFound) => { /* continue */ }
            Err(error) => return Err(error),
        }
    }

    Err(ResolveError::NotFound)
}

/// Resolves a dependency by its `package_path` and a `subpath`, by checking
/// whether `package_path` exists, and resolving `subpath` inside it if it does.
///
/// If `package.json` exists inside `package_path`, its `exports`, `types`,
/// and `main` fields can be used for further resolution. Without a
/// `package.json` file, only the `subpath` can be used for resolution.
fn resolve_package_path(
    package_path: &Utf8Path,
    subpath: &str,
    fs: &dyn ResolverFsProxy,
    options: &ResolveOptions,
) -> Result<Utf8PathBuf, ResolveError> {
    let package_path = match fs.path_info(package_path) {
        Ok(PathInfo::Directory) => Cow::Borrowed(package_path),
        Ok(PathInfo::Symlink {
            canonicalized_target,
        }) => Cow::Owned(canonicalized_target),
        _ => return Err(ResolveError::NotFound),
    };

    if let Ok(package_json) = fs.read_package_json_in_directory(&package_path) {
        if package_json.exports.is_some() {
            return resolve_export(subpath, &package_path, &package_json, fs, options);
        }

        if subpath.is_empty() {
            if options.resolve_types {
                if let Some(target) = &package_json.types {
                    let options = options.without_extensions_or_manifests();
                    return resolve_relative_path(target, &package_path, fs, &options);
                }

                if let Some(target) = &package_json.main {
                    let options = options.without_extensions_or_manifests();
                    // In type-resolution mode, `main` is only useful if it
                    // points at TypeScript source or lets us discover a
                    // declaration file. Avoid returning untyped runtime
                    // JavaScript when no type entrypoint exists.
                    match resolve_relative_path(target, &package_path, fs, &options) {
                        Ok(path) if is_type_resolution_path(&path) => return Ok(path),
                        Ok(_) | Err(ResolveError::NotFound) => { /* fall through */ }
                        Err(error) => return Err(error),
                    }
                }
            } else if let Some(target) = &package_json.main {
                let options = options.without_extensions_or_manifests();
                return resolve_relative_path(target, &package_path, fs, &options);
            }
        }
    }

    resolve_relative_path(subpath, &package_path, fs, options)
}

enum ResolvedPathInfo {
    Directory,
    File,
}

/// Resolves the given `path` to a tuple of [`ResolvedPathInfo`] and the real
/// path being pointed to.
fn resolve_path_info(
    path: Cow<Utf8Path>,
    fs: &dyn ResolverFsProxy,
    options: &ResolveOptions,
) -> Result<(ResolvedPathInfo, Utf8PathBuf), ResolveError> {
    if options.resolve_types
        && let Some(definition_ext) = path
            .extension()
            .and_then(definition_extension_for_js_extension)
    {
        // Try the type definition path first:
        let definition_result =
            resolve_path_info(Cow::Owned(path.with_extension(definition_ext)), fs, options);
        if definition_result.is_ok() {
            return definition_result;
        }
    }

    match fs.path_info(&path)? {
        PathInfo::Directory => Ok((ResolvedPathInfo::Directory, path.into_owned())),
        PathInfo::File => Ok((ResolvedPathInfo::File, path.into_owned())),
        PathInfo::Symlink {
            canonicalized_target: normalized_target,
        } => match fs.path_info(&normalized_target)? {
            PathInfo::Directory => Ok((ResolvedPathInfo::Directory, normalized_target)),
            PathInfo::File => Ok((ResolvedPathInfo::File, normalized_target)),
            PathInfo::Symlink { .. } => Err(ResolveError::BrokenSymlink),
        },
    }
}

fn definition_extension_for_js_extension(extension: &str) -> Option<&'static str> {
    match extension {
        "js" | "jsx" => Some("d.ts"),
        "cjs" => Some("d.cts"),
        "mjs" => Some("d.mts"),
        _ => None,
    }
}

fn is_type_resolution_path(path: &Utf8Path) -> bool {
    // `Utf8Path::extension()` returns the substring after the last dot, so
    // declaration files such as `index.d.ts` match through `ts`.
    matches!(path.extension(), Some("ts" | "tsx" | "cts" | "mts"))
}

pub fn is_relative_specifier(specifier: &str) -> bool {
    specifier == "." || specifier.starts_with("./") || specifier.starts_with("../")
}

fn normalize_owned_absolute_path(path: Utf8PathBuf) -> Utf8PathBuf {
    let string = path.as_str();
    if string.len() < 3 {
        return path; // An absolute path this short cannot be normalized anyway.
    }

    let mut prev = string.chars().next().unwrap(); // SAFETY: We check the length above.
    for byte in string.chars().skip(1) {
        if byte == '.' && (prev == '.' || prev == std::path::MAIN_SEPARATOR) {
            return normalize_path(&path);
        }

        prev = byte;
    }

    path
}

fn normalize_subpath(subpath: &str) -> &str {
    let bytes = subpath.as_bytes();
    if bytes == b"." {
        return "";
    }

    if bytes.starts_with(b"./") {
        return &subpath[2..];
    }

    subpath
}

/// Takes a `specifier` and splits it into a `(package_name, subpath)` tuple.
///
/// Based on:
///   https://github.com/nodejs/node/blob/8f0f17e1e3b6c4e58ce748e06343c5304062c491/lib/internal/modules/esm/resolve.js#L688
fn parse_package_specifier(specifier: &str) -> Result<(&str, &str), ResolveError> {
    let bytes = specifier.as_bytes();
    let mut separator_index = bytes.iter().position(|b| *b == b'/');
    if let Some(index) = &separator_index
        && bytes[0] == b'@'
    {
        separator_index = bytes[*index + 1..]
            .iter()
            .position(|b| *b == b'/')
            .map(|i| i + *index + 1);
    }

    let package_name =
        separator_index.map_or(specifier, |separator_index| &specifier[..separator_index]);

    // Package name cannot have leading . and cannot have percent-encoding or
    // backslash separators.
    let bytes = package_name.as_bytes();
    if bytes.is_empty() || bytes[0] == b'.' || bytes.iter().any(|b| *b == b'\\' || *b == b'%') {
        return Err(ResolveError::InvalidPackageSpecifier);
    }

    let package_subpath =
        separator_index.map_or("", |separator_index| &specifier[separator_index + 1..]);
    Ok((package_name, package_subpath))
}

fn parse_package_name(specifier: &str) -> Result<&str, ResolveError> {
    let (package_name, subpath) = parse_package_specifier(specifier)?;
    if !subpath.is_empty()
        || specifier.ends_with('/')
        || package_name
            .strip_prefix('@')
            .is_some_and(|name| !name.contains('/') || name.starts_with('/'))
        || package_name
            .split('/')
            .any(|component| matches!(component, "." | ".."))
    {
        return Err(ResolveError::InvalidPackageSpecifier);
    }
    Ok(package_name)
}

fn strip_query_and_fragment(specifier: &str) -> &str {
    let index = specifier
        .as_bytes()
        .iter()
        .skip(1)
        .position(|b| *b == b'?' || *b == b'#');
    match index {
        Some(index) => &specifier[..index + 1],
        None => specifier,
    }
}

/// Identifies the mechanism that produced a resolved path.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ResolutionKind {
    /// The path was resolved without a TypeScript `paths` mapping.
    Other,
    /// The path was resolved through a TypeScript `paths` mapping.
    TsConfigPathMapping {
        /// Whether appending to the wildcard preserves the resolved target.
        can_add_extension: bool,
    },
    /// The path is the module that a framework declares for the specifier.
    /// No file exists at the path. See [`ResolverDb::framework_module_path`].
    FrameworkModule,
}

/// A resolved path and the mechanism that produced it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Resolution {
    path: Utf8PathBuf,
    kind: ResolutionKind,
}

impl Resolution {
    fn other(path: Utf8PathBuf) -> Self {
        Self {
            path,
            kind: ResolutionKind::Other,
        }
    }

    fn tsconfig_path_mapping(path: Utf8PathBuf, can_add_extension: bool) -> Self {
        Self {
            path,
            kind: ResolutionKind::TsConfigPathMapping { can_add_extension },
        }
    }

    /// Returns the mechanism that produced the resolved path.
    pub const fn kind(&self) -> ResolutionKind {
        self.kind
    }

    /// Returns the resolved path.
    pub fn into_path(self) -> Utf8PathBuf {
        self.path
    }
}

/// The outcome of resolving a module specifier.
///
/// [`Self::path`] contains either the resolved path or the resolution error.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ResolvedSpecifier {
    path: ResolvedPath,
    kind: ResolutionKind,
}

impl ResolvedSpecifier {
    /// Creates a resolution outcome from its path and mechanism.
    pub fn new(path: ResolvedPath, kind: ResolutionKind) -> Self {
        Self { path, kind }
    }

    /// Returns the resolved path or resolution error.
    pub const fn path(&self) -> &ResolvedPath {
        &self.path
    }

    /// Returns the mechanism that produced the resolved path.
    pub const fn kind(&self) -> ResolutionKind {
        self.kind
    }
}

impl From<Resolution> for ResolvedSpecifier {
    fn from(resolution: Resolution) -> Self {
        let kind = resolution.kind();
        Self::new(resolution.into_path().into(), kind)
    }
}

impl From<ResolveError> for ResolvedSpecifier {
    fn from(error: ResolveError) -> Self {
        Self::new(error.into(), ResolutionKind::Other)
    }
}

impl From<Result<Resolution, ResolveError>> for ResolvedSpecifier {
    fn from(result: Result<Resolution, ResolveError>) -> Self {
        match result {
            Ok(resolution) => resolution.into(),
            Err(error) => error.into(),
        }
    }
}

/// Options to pass to the resolver.
#[derive(Clone)]
pub struct ResolveOptions<'a> {
    /// If `true`, specifiers are assumed to be relative paths. Resolving them
    /// as a package will still be attempted if resolving as a relative path
    /// fails.
    ///
    /// For example, this makes `foo` resolve to `./foo.js` (assuming the `js`
    /// extension is also specified). Biome uses this in the `extends` field of
    /// its configuration file to allow the prefix to be optional.
    pub assume_relative: bool,

    /// Condition names to accept for the `exports` and `imports` fields.
    ///
    /// Both `exports` and `imports` support conditional mapping, where the
    /// values they map to are an object with keys that represent conditions.
    /// This option defines which keys of such objects are accepted.
    ///
    /// Note that the order in this slice doesn't matter; it is the order of the
    /// keys in the `exports` and `imports` themselves that determines which
    /// condition may be matched first.
    ///
    /// See: https://nodejs.org/api/packages.html#conditional-exports
    pub condition_names: &'a [&'a str],

    /// Default files to look for in a directory.
    ///
    /// Should be provided without extensions, as the extensions from
    /// [`Self::extensions`] will be automatically added.
    pub default_files: &'a [&'a str],

    /// List of extensions to search for in relative paths.
    ///
    /// Extensions are checked in the order given, meaning the first extension
    /// in the list has the highest priority.
    ///
    /// Extensions should be provided without a leading dot.
    pub extensions: &'a [&'a str],

    /// List of extension aliases to search for in absolute or relative paths.
    /// Typically used to resolve `.ts` files by `.js` extension.
    /// Same behavior as the `extensionAlias` option in [enhanced-resolve](https://github.com/webpack/enhanced-resolve?tab=readme-ov-file#resolver-options).
    ///
    /// Extensions should be provided without a leading dot.
    pub extension_aliases: &'a [(&'a str, &'a [&'a str])],

    /// Defines which `package.json` file should be used.
    ///
    /// See [`DiscoverableManifest`] for more details.
    pub package_json: DiscoverableManifest<&'a PackageJson>,

    /// Whether Node.js builtin modules should be resolved.
    ///
    /// Note that this setting primarily influences the kind of error returned
    /// when attempting to resolve a Node.js built-in. Built-ins cannot be
    /// resolved to a path, so if this setting is `true`, any attempt to do so
    /// will return an error of kind [`ResolveError::NodeBuiltIn`]. If `false`,
    /// the resolver may try to resolve the built-in as an ordinary dependency,
    /// which will likely fail too, but will result in a different error.
    pub resolve_node_builtins: bool,

    /// Whether Bun builtin modules should be resolved.
    ///
    /// Note that this setting primarily influences the kind of error returned
    /// when attempting to resolve a Bun built-in. Built-ins cannot be
    /// resolved to a path, so if this setting is `true`, any attempt to do so
    /// will return an error of kind [`ResolveError::BunBuiltIn`]. If `false`,
    /// the resolver may try to resolve the built-in as an ordinary dependency,
    /// which will likely fail too, but will result in a different error.
    pub resolve_bun_builtins: bool,

    /// If `true`, the resolver will attempt to resolve to a type definition
    /// (usually a `.d.ts` file) instead of a source path.
    ///
    /// This option combines a few effects that are necessary for emulating
    /// TypeScript-like type resolution:
    /// - If no `"types"` export is found in a package, the `package.json`'s
    ///   `types` field  is used as a fallback.
    /// - If the `package.json`'s `types` field is not configured, the `main`
    ///   field is used as a fallback only when it resolves to TypeScript source
    ///   or a declaration file. Untyped runtime JavaScript is intentionally
    ///   rejected.
    /// - Directories configured in [`Self::type_roots`] will be checked before
    ///   looking for dependencies in `node_modules/`.
    /// - For any import to a **JavaScript** file where an explicit extension is
    ///   given in the import specifier, the corresponding definition extension
    ///   is tried first (`.d.ts` for `.js`, `.d.mts` for `.mjs`, and so on).
    ///
    /// In addition, you should set other options as follows:
    /// - [`Self::condition_names`] should include `"types"`, `"import"`, and
    ///   `"default"` (in that order).
    /// - [`Self::extensions`] must include extensions for JavaScript files as
    ///   well as extensions for TypeScript files. You should _not_ include the
    ///   extensions for definition files yourself. These extensions will be
    ///   tried automatically with a priority that is higher than the
    ///   corresponding JavaScript extension, but lower than the extension that
    ///   precedes it.
    pub resolve_types: bool,

    /// Defines which `tsconfig.json` file should be used.
    ///
    /// See [`DiscoverableManifest`] for more details.
    pub tsconfig: DiscoverableManifest<&'a TsConfigJson>,

    /// Reads this file instead of discovering tsconfig.json when [Self::tsconfig] is automatic.
    pub tsconfig_path: Option<&'a ConfiguredTsConfig>,

    /// Directories to check for type definitions.
    ///
    /// If `None`, this field is automatically initialised from
    /// `tsconfig.json`'s `typeRoots` field. If that field is not set, it will
    /// default to `["node_modules/@types"]`.
    ///
    /// Only used when [`Self::resolve_types`] is `true`.
    pub type_roots: TypeRoots<'a>,
}

impl Default for ResolveOptions<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> ResolveOptions<'a> {
    /// Returns a new instance with default settings.
    pub const fn new() -> Self {
        Self {
            assume_relative: false,
            condition_names: &[],
            default_files: &[],
            extensions: &[],
            extension_aliases: &[],
            package_json: DiscoverableManifest::Auto,
            resolve_node_builtins: false,
            resolve_bun_builtins: false,
            resolve_types: false,
            tsconfig: DiscoverableManifest::Auto,
            tsconfig_path: None,
            type_roots: TypeRoots::Auto,
        }
    }

    /// Returns whether the resolver should resolve types inside `node_modules`
    /// based on these options.
    const fn resolve_types_in_node_modules(&self) -> bool {
        self.resolve_types && matches!(self.type_roots, TypeRoots::TypesInNodeModules)
    }

    /// Sets [`Self::assume_relative`] to `true` and returns this instance.
    pub const fn with_assume_relative(mut self) -> Self {
        self.assume_relative = true;
        self
    }

    /// Sets [`Self::condition_names`] and returns this instance.
    pub const fn with_condition_names(mut self, condition_names: &'a [&'a str]) -> Self {
        self.condition_names = condition_names;
        self
    }

    /// Sets [`Self::default_files`] and returns this instance.
    pub const fn with_default_files(mut self, default_files: &'a [&'a str]) -> Self {
        self.default_files = default_files;
        self
    }

    /// Sets [`Self::extensions`] and returns this instance.
    pub const fn with_extensions(mut self, extensions: &'a [&'a str]) -> Self {
        self.extensions = extensions;
        self
    }

    /// Sets [`Self::extension_aliases`] and returns this instance.
    pub const fn with_extension_aliases(
        mut self,
        extension_aliases: &'a [(&'a str, &'a [&'a str])],
    ) -> Self {
        self.extension_aliases = extension_aliases;
        self
    }

    /// Sets [`Self::package_json`] and returns this instance.
    pub fn with_package_json(
        mut self,
        package_json: DiscoverableManifest<&'a PackageJson>,
    ) -> Self {
        self.package_json = package_json;
        self
    }

    /// Sets [`Self::resolve_node_builtins`] to `true` and returns this instance.
    pub const fn with_resolve_node_builtins(mut self) -> Self {
        self.resolve_node_builtins = true;
        self
    }

    /// Sets [`Self::resolve_bun_builtins`] to `true` and returns this instance.
    pub const fn with_resolve_bun_builtins(mut self) -> Self {
        self.resolve_bun_builtins = true;
        self
    }

    /// Sets [`Self::resolve_types`] to `true` and returns this instance.
    pub const fn with_resolve_types(mut self) -> Self {
        self.resolve_types = true;
        self
    }

    /// Sets [`Self::tsconfig`] and returns this instance.
    pub fn with_tsconfig(mut self, tsconfig: DiscoverableManifest<&'a TsConfigJson>) -> Self {
        self.tsconfig = tsconfig;
        self
    }

    /// Sets [`Self::type_roots`] and returns this instance.
    pub const fn with_type_roots(mut self, type_roots: TypeRoots<'a>) -> Self {
        self.type_roots = type_roots;
        self
    }

    fn with_type_roots_and_without_manifests(&self, type_roots: TypeRoots<'a>) -> Self {
        Self {
            assume_relative: self.assume_relative,
            condition_names: self.condition_names,
            default_files: self.default_files,
            extensions: self.extensions,
            extension_aliases: self.extension_aliases,
            package_json: DiscoverableManifest::Off,
            resolve_node_builtins: self.resolve_node_builtins,
            resolve_bun_builtins: self.resolve_bun_builtins,
            resolve_types: self.resolve_types,
            tsconfig: DiscoverableManifest::Off,
            tsconfig_path: None,
            type_roots,
        }
    }

    fn without_extensions_or_manifests(&self) -> Self {
        Self {
            assume_relative: self.assume_relative,
            condition_names: self.condition_names,
            default_files: self.default_files,
            extensions: &[],
            extension_aliases: &[],
            package_json: DiscoverableManifest::Off,
            resolve_node_builtins: self.resolve_node_builtins,
            resolve_bun_builtins: self.resolve_bun_builtins,
            resolve_types: self.resolve_types,
            tsconfig: DiscoverableManifest::Off,
            tsconfig_path: None,
            type_roots: self.type_roots,
        }
    }
}

/// Wrapper for controlling how discoverable manifests should be treated.
///
/// By default, discoverable manifests such as `package.json` and
/// `tsconfig.json` will be automatically discovered, but this enum allows to
/// turn them off completely, or to provide an explicit manifest to be used
/// instead.
#[derive(Clone, Debug, Default)]
pub enum DiscoverableManifest<T> {
    #[default]
    Auto,
    Explicit {
        package_path: Utf8PathBuf,
        manifest: T,
    },
    Off,
}

/// An explicit TypeScript configuration path and its declaring directory.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct ConfiguredTsConfig {
    pub directory: Utf8PathBuf,
    pub path: Utf8PathBuf,
}

/// Different behaviours for the [`ResolveOptions::type_roots`] setting.
#[derive(Clone, Copy, Debug, Default)]
pub enum TypeRoots<'a> {
    /// The default setting.
    ///
    /// Will automatically use one of the other variants, depending on the
    /// actual value of the `compilerOptions.typeRoots` field in the relevant
    /// `tsconfig.json`.
    #[default]
    Auto,

    /// Explicit list of directories to search.
    ///
    /// Relative paths are resolved from the package path.
    Explicit(&'a [&'a str]),

    /// Explicit list of directories to search.
    ///
    /// Same as [`TypeRoots::Explicit`] except it references a slice of owned
    /// strings.
    ExplicitOwned(&'a [String]),

    /// The default value to use if no `compilerOptions.typeRoots` field can be
    /// found in the `tsconfig.json`.
    ///
    /// With this variant, `node_modules/@types` directories are searched from
    /// _every_ ancestor directory of the file we are resolving from.
    TypesInNodeModules,
}

impl<'a> TypeRoots<'a> {
    const fn from_optional_slice(type_roots: Option<&'a [String]>) -> Self {
        match type_roots {
            Some(type_roots) => Self::ExplicitOwned(type_roots),
            None => Self::TypesInNodeModules,
        }
    }

    fn explicit_roots(&self) -> impl Iterator<Item = &str> {
        ExplicitTypeRootIterator {
            type_roots: self,
            index: 0,
        }
    }

    const fn is_auto(self) -> bool {
        matches!(self, Self::Auto)
    }
}

struct ExplicitTypeRootIterator<'a> {
    type_roots: &'a TypeRoots<'a>,
    index: usize,
}

impl<'a> Iterator for ExplicitTypeRootIterator<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<Self::Item> {
        match self.type_roots {
            TypeRoots::Auto => None,
            TypeRoots::Explicit(items) => items.get(self.index).map(|root| {
                self.index += 1;
                *root
            }),
            TypeRoots::ExplicitOwned(items) => items.get(self.index).map(|root| {
                self.index += 1;
                root.as_str()
            }),
            TypeRoots::TypesInNodeModules => None,
        }
    }
}

/// Reference-counted resolved path wrapped in a [Result] that may contain an
/// error if the resolution failed.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ResolvedPath(Arc<Result<Utf8PathBuf, ResolveError>>);

impl Deref for ResolvedPath {
    type Target = Result<Utf8PathBuf, ResolveError>;

    fn deref(&self) -> &Self::Target {
        self.0.as_ref()
    }
}

impl From<Utf8PathBuf> for ResolvedPath {
    fn from(path: Utf8PathBuf) -> Self {
        Self::new(Ok(path))
    }
}

impl From<ResolveError> for ResolvedPath {
    fn from(error: ResolveError) -> Self {
        Self::new(Err(error))
    }
}

impl From<Result<Utf8PathBuf, ResolveError>> for ResolvedPath {
    fn from(result: Result<Utf8PathBuf, ResolveError>) -> Self {
        Self::new(result)
    }
}

impl ResolvedPath {
    pub fn new(resolved_path: Result<Utf8PathBuf, ResolveError>) -> Self {
        Self(Arc::new(resolved_path))
    }

    pub fn as_path(&self) -> Option<&Utf8Path> {
        self.as_deref().ok()
    }

    pub fn error(&self) -> Option<&ResolveError> {
        self.as_deref().err()
    }

    pub fn from_path(path: impl Into<Utf8PathBuf>) -> Self {
        Self::new(Ok(path.into()))
    }

    pub fn dump(&self) -> Option<String> {
        self.as_path().map(|p| p.as_str().replace('\\', "/"))
    }
}
