use super::{
    eslint,
    eslint_scope::{SourceIncludes, included_by_eslint_config},
};
use crate::CliDiagnostic;
use crate::diagnostics::MigrationDiagnostic;
use crate::runner::diagnostics::ContentDiffAdvice;
use crate::runner::handler::TRAVERSAL_IGNORE_ENTRIES;
use biome_console::{Console, ConsoleExt, markup};
use biome_diagnostics::{Diagnostic, Error, PrintDescription, PrintDiagnostic, Severity};
use biome_fs::{BiomePath, FileSystem, OpenOptions, PathInterner, PathKind, TraversalContext};
use biome_js_parser::{JsParserOptions, parse};
use biome_languages::JsFileSource;
use biome_languages::javascript::LanguageVariant;
use biome_service::Workspace;
use biome_service::projects::ProjectKey;
use biome_service::workspace::{FeaturesBuilder, IgnoreKind, PathIsIgnoredParams};
use camino::{Utf8Path, Utf8PathBuf};
use papaya::{HashSet, HashSetRef, LocalGuard};
use rustc_hash::FxHashMap;
use std::hash::RandomState;
use std::sync::Mutex;

pub(super) fn migrate(
    workspace: &dyn Workspace,
    project_key: ProjectKey,
    console: &mut dyn Console,
    write: bool,
    include_nursery: bool,
    source_includes: Option<&SourceIncludes>,
) -> Result<(), CliDiagnostic> {
    let Some(source_includes) = source_includes else {
        console.log(markup! { "Skipped ESLint suppression migration because the ignore settings could not be read or represented." });
        return Ok(());
    };
    let fs = workspace.fs();
    let (interner, _receiver) = PathInterner::new();
    let root = fs.working_directory().unwrap_or_default();
    let context = SourceFiles {
        workspace,
        project_key,
        source_includes,
        root: &root,
        interner,
        paths: HashSet::default(),
        diagnostics: Mutex::new(Vec::new()),
        nested_configs: Mutex::new(FxHashMap::default()),
    };
    fs.traversal(Box::new(|scope| scope.evaluate(&context, root.clone())));
    for diagnostic in context.diagnostics.lock().unwrap().drain(..) {
        if diagnostic.severity() >= Severity::Error {
            return Err(CliDiagnostic::MigrateError(MigrationDiagnostic {
                reason: PrintDescription(&diagnostic).to_string(),
            }));
        }
        console.error(markup! {{PrintDiagnostic::simple(&diagnostic)}});
    }
    let mut paths: Vec<_> = context.evaluated_paths().iter().cloned().collect();
    paths.sort_unstable();
    for path in paths {
        let Some(source_type) = source_type(path.as_path()) else {
            continue;
        };
        let mut file = fs.open_with_options(path.as_path(), OpenOptions::default().read(true))?;
        let mut source = String::new();
        file.read_to_string(&mut source)?;
        let Some(updated) = migrate_source(&source, source_type, include_nursery) else {
            continue;
        };
        if write {
            drop(file);
            fs.open_with_options(path.as_path(), OpenOptions::default().write(true))?
                .set_content(updated.as_bytes())?;
            console.log(markup! { "Migrated ESLint suppressions in "{path.as_str()}"." });
        } else {
            let diagnostic = SuppressionDiff {
                file_name: path.to_string(),
                diff: ContentDiffAdvice {
                    old: source,
                    new: updated,
                },
            };
            console.log(markup! {{PrintDiagnostic::simple(&diagnostic)}});
        }
    }
    Ok(())
}

#[derive(Debug, Diagnostic)]
#[diagnostic(category = "migrate", severity = Information, message = "ESLint suppressions can be migrated. Use --write to apply the changes.")]
struct SuppressionDiff {
    #[location(resource)]
    file_name: String,
    #[advice]
    diff: ContentDiffAdvice,
}

struct SourceFiles<'a> {
    workspace: &'a dyn Workspace,
    project_key: ProjectKey,
    source_includes: &'a SourceIncludes,
    root: &'a Utf8Path,
    interner: PathInterner,
    paths: HashSet<BiomePath>,
    diagnostics: Mutex<Vec<Error>>,
    nested_configs: Mutex<FxHashMap<Utf8PathBuf, bool>>,
}

impl TraversalContext for SourceFiles<'_> {
    fn interner(&self) -> &PathInterner {
        &self.interner
    }

    fn push_diagnostic(&self, error: Error) {
        self.diagnostics.lock().unwrap().push(error);
    }

    fn can_handle_with_kind(
        &self,
        path: &BiomePath,
        kind: PathKind,
        ancestors_checked: bool,
    ) -> bool {
        if kind.is_symlink()
            || path
                .as_path()
                .components()
                .any(|component| TRAVERSAL_IGNORE_ENTRIES.contains(&component.as_str().as_bytes()))
            || (kind.is_file() && source_type(path.as_path()).is_none())
        {
            return false;
        }
        if !included_by_eslint_config(
            self.root,
            path.as_path(),
            kind.is_dir(),
            self.source_includes,
        ) {
            return false;
        }
        let directory = if kind.is_dir() {
            Some(path.as_path())
        } else if !ancestors_checked {
            path.parent()
        } else {
            None
        };
        if let Some(directory) = directory
            && is_nested_eslint_path(
                self.workspace.fs(),
                self.root,
                directory,
                ancestors_checked,
                &mut self.nested_configs.lock().unwrap(),
            )
        {
            return false;
        }
        match self.workspace.is_path_ignored(PathIsIgnoredParams {
            project_key: self.project_key,
            path: path.clone(),
            is_dir: kind.is_dir(),
            features: FeaturesBuilder::new().with_linter().build(),
            ignore_kind: if ancestors_checked {
                IgnoreKind::Path
            } else {
                IgnoreKind::Ancestors
            },
        }) {
            Ok(ignored) => !ignored,
            Err(error) => {
                self.push_diagnostic(Error::from(error));
                false
            }
        }
    }

    fn handle_path(&self, path: BiomePath) {
        self.store_path(path);
    }

    fn store_path(&self, path: BiomePath) {
        self.paths.pin().insert(path);
    }

    fn evaluated_paths(&self) -> HashSetRef<'_, BiomePath, RandomState, LocalGuard<'_>> {
        self.paths.pin()
    }
}

fn is_nested_eslint_path(
    fs: &dyn FileSystem,
    root: &Utf8Path,
    directory: &Utf8Path,
    ancestors_checked: bool,
    nested_configs: &mut FxHashMap<Utf8PathBuf, bool>,
) -> bool {
    directory
        .ancestors()
        .take_while(|ancestor| *ancestor != root)
        .take(if ancestors_checked { 1 } else { usize::MAX })
        .any(|directory| {
            *nested_configs
                .entry(directory.to_path_buf())
                .or_insert_with(|| eslint::has_nested_config(fs, directory))
        })
}

fn source_type(path: &Utf8Path) -> Option<JsFileSource> {
    let source = JsFileSource::try_from(path).ok()?;
    (!source.is_embedded()).then_some(source)
}

fn migrate_source(
    source: &str,
    source_type: JsFileSource,
    include_nursery: bool,
) -> Option<String> {
    let parsed = parse(source, source_type, JsParserOptions::default());
    let parsed = if parsed.has_errors() && !source_type.is_typescript() && !source_type.is_jsx() {
        parse(
            source,
            source_type.with_variant(LanguageVariant::Jsx),
            JsParserOptions::default(),
        )
    } else {
        parsed
    };
    if parsed.has_errors() {
        return None;
    }
    biome_migrate::migrate_js_suppressions(&parsed.tree(), include_nursery)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_eslint_configs_are_pruned_before_traversal() {
        let fs = biome_fs::MemoryFileSystem::default();
        let root = Utf8Path::new("/project");
        fs.insert(root.join("nested/.eslintrc.json"), b"{}");
        let mut cache = FxHashMap::default();
        assert!(!is_nested_eslint_path(&fs, root, root, false, &mut cache));
        assert!(is_nested_eslint_path(
            &fs,
            root,
            &root.join("nested"),
            true,
            &mut cache
        ));
        assert!(is_nested_eslint_path(
            &fs,
            root,
            &root.join("nested/private"),
            false,
            &mut cache
        ));
        assert!(!is_nested_eslint_path(
            &fs,
            root,
            &root.join("src"),
            true,
            &mut cache
        ));
    }
}
