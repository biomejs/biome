use crate::{ModuleDb, ModuleInfo, SUPPORTED_EXTENSIONS};
use biome_resolver::{
    ConfiguredTsConfig, ResolutionKind, ResolveError, ResolveOptions, ResolvedPath,
    ResolvedSpecifier, ResolverDb, ResolverDbAdapter, ResolverPathData, SassLoadRule,
    is_relative_specifier, resolve_sass, resolve_with_metadata,
};
use camino::Utf8Path;

const JAVASCRIPT_EXTENSION_ALIASES: &[(&str, &[&str])] = &[
    ("js", &["ts", "tsx", "d.ts", "js", "jsx"]),
    ("mjs", &["mts", "d.mts", "mjs"]),
    ("cjs", &["cts", "d.cts", "cjs"]),
];

const HTML_SCRIPT_EXTENSIONS: &[&str] = &[
    "ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs", "json", "node", "vue", "astro", "svelte",
];

/// The resolution rules that apply to an import, which depend on the kind of
/// document that contains it.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum ResolutionMode {
    /// Rules for imports of JavaScript and TypeScript modules.
    ///
    /// Resolution follows Node.js and TypeScript: the `exports` and `imports`
    /// of `package.json` with the `types`, `import` and `default` conditions,
    /// the path mappings of `tsconfig.json`, `index` files, and the
    /// extensions in [SUPPORTED_EXTENSIONS]. An import of a `.js` file may
    /// resolve to the matching `.ts` file. Built-in Node.js and Bun modules
    /// resolve to a [ResolveError::NodeBuiltIn] or
    /// [ResolveError::BunBuiltIn] error.
    ///
    /// [ResolveError::NodeBuiltIn]: biome_resolver::ResolveError::NodeBuiltIn
    /// [ResolveError::BunBuiltIn]: biome_resolver::ResolveError::BunBuiltIn
    JavaScript,

    /// Rules for stylesheet imports: `@import` rules of CSS files, and
    /// `<link rel="stylesheet">` elements and `<style>` blocks of HTML-like
    /// documents.
    ///
    /// Like in browsers, a specifier without a leading `./`, such as
    /// `theme.css`, is first resolved relative to the importing file, and only
    /// then as a package. Package exports use the `style` and `default`
    /// conditions. Only `.css` extensions are inferred.
    Css,

    /// Rules for imports made by `<script>` blocks of HTML-like documents,
    /// such as HTML, Vue, Svelte and Astro files.
    ///
    /// These are the [ResolutionMode::JavaScript] rules, extended with the
    /// `.vue`, `.svelte` and `.astro` component extensions.
    HtmlScript,

    /// Rules for stylesheets loaded by the Sass `@use`, `@forward` and
    /// `@import` rules of SCSS files.
    ///
    /// Resolution follows Sass: the extensions `.sass`, `.scss` and `.css`,
    /// partials with a leading `_`, `index` files, and import-only files for
    /// `@import`. See [resolve_sass] for the rules that apply. Biome doesn't
    /// analyze `.sass` files, but resolving them keeps a load from selecting
    /// a `.css` file that Sass wouldn't load.
    Sass(SassLoadRule),
}

/// Identifies one module-resolution query.
#[salsa::interned]
#[derive(Debug)]
pub struct ResolutionRequest<'db> {
    #[returns(copy)]
    pub base_directory: ResolverPathData,
    pub specifier: String,
    #[returns(copy)]
    pub mode: ResolutionMode,
    /// Part of the request identity so replacing project settings in Shared mode
    /// selects a new cached resolution.
    pub tsconfig_path: Option<ConfiguredTsConfig>,
}

/// Resolves one interned module request using the path info in the database.
///
/// A script specifier that doesn't resolve to a file, except a runtime
/// built-in, resolves to the module that a framework declares for it. See
/// [ResolverDb::framework_module_path].
#[salsa::tracked]
pub fn resolve_module_request<'db>(
    db: &'db dyn ResolverDb,
    request: ResolutionRequest<'db>,
) -> ResolvedSpecifier {
    let mode = request.mode(db);
    let options = resolve_options(mode);
    let proxy = ResolverDbAdapter::new(db);
    let specifier = request.specifier(db);
    let base_directory = request.base_directory(db).path(db);
    match mode {
        ResolutionMode::Sass(rule) => {
            let resolved = resolve_sass(specifier, base_directory, &proxy, rule, &options);
            ResolvedSpecifier::new(ResolvedPath::new(resolved), ResolutionKind::Other)
        }
        ResolutionMode::JavaScript | ResolutionMode::HtmlScript => {
            let options = ResolveOptions {
                tsconfig_path: request.tsconfig_path(db).as_ref(),
                ..options
            };
            match resolve_with_metadata(specifier, base_directory, &proxy, &options) {
                Err(error)
                    if !matches!(error, ResolveError::NodeBuiltIn | ResolveError::BunBuiltIn) =>
                {
                    match db.framework_module_path(base_directory, specifier) {
                        Some(path) => ResolvedSpecifier::new(
                            ResolvedPath::from_path(path),
                            ResolutionKind::FrameworkModule,
                        ),
                        None => error.into(),
                    }
                }
                result => result.into(),
            }
        }
        ResolutionMode::Css => {
            resolve_with_metadata(specifier, base_directory, &proxy, &options).into()
        }
    }
}

/// Resolves `specifier` relative to `base_directory`.
///
/// Every module-graph consumer resolves through this function, so indexing,
/// lint rules and type inference share the same memoized results.
pub fn resolve_specifier<'db>(
    db: &'db dyn ResolverDb,
    base_directory: &Utf8Path,
    specifier: &str,
    mode: ResolutionMode,
) -> &'db ResolvedSpecifier {
    resolve_specifier_with_tsconfig(db, base_directory, specifier, mode, || {
        db.tsconfig_path_for_directory(base_directory)
    })
}

pub(crate) fn resolve_specifier_with_tsconfig<'db>(
    db: &'db dyn ResolverDb,
    base_directory: &Utf8Path,
    specifier: &str,
    mode: ResolutionMode,
    tsconfig_path: impl FnOnce() -> Option<ConfiguredTsConfig>,
) -> &'db ResolvedSpecifier {
    let tsconfig_path = if matches!(
        mode,
        ResolutionMode::JavaScript | ResolutionMode::HtmlScript
    ) && !is_relative_specifier(specifier)
        && !specifier.starts_with('/')
    {
        tsconfig_path()
    } else {
        None
    };
    let base_directory = db.resolver_paths().get_or_create(db, base_directory);
    let request = ResolutionRequest::new(
        db,
        base_directory,
        specifier.to_string(),
        mode,
        tsconfig_path,
    );
    resolve_module_request(db, request)
}

/// Resolves `specifier` as imported by `module`.
pub fn resolve_module_import<'db>(
    db: &'db dyn ModuleDb,
    module: ModuleInfo,
    specifier: &str,
    mode: ResolutionMode,
) -> &'db ResolvedSpecifier {
    let module_path = module.path(db);
    let base_directory = module_path.parent().unwrap_or(module_path);
    resolve_specifier(db, base_directory, specifier, mode)
}

fn resolve_options(mode: ResolutionMode) -> ResolveOptions<'static> {
    match mode {
        ResolutionMode::JavaScript => ResolveOptions {
            condition_names: &["types", "import", "default"],
            default_files: &["index"],
            extensions: SUPPORTED_EXTENSIONS,
            extension_aliases: JAVASCRIPT_EXTENSION_ALIASES,
            resolve_node_builtins: true,
            resolve_bun_builtins: true,
            resolve_types: true,
            ..Default::default()
        },
        ResolutionMode::Css => ResolveOptions {
            assume_relative: true,
            condition_names: &["style", "default"],
            extensions: &["css"],
            ..Default::default()
        },
        ResolutionMode::HtmlScript => ResolveOptions {
            condition_names: &["types", "import", "default"],
            default_files: &["index"],
            extensions: HTML_SCRIPT_EXTENSIONS,
            extension_aliases: JAVASCRIPT_EXTENSION_ALIASES,
            resolve_node_builtins: true,
            resolve_bun_builtins: true,
            resolve_types: true,
            ..Default::default()
        },
        ResolutionMode::Sass(_) => ResolveOptions {
            assume_relative: true,
            condition_names: &["sass", "style", "default"],
            default_files: &["index"],
            extensions: &["sass", "scss", "css"],
            ..Default::default()
        },
    }
}
