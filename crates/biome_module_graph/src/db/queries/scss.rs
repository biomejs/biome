use super::module_importers;
use crate::{ModuleDb, ModuleGraphGeneration, ModuleInfoKind, ResolutionMode, resolve_specifier};
use biome_css_semantic::db::css_semantic_model;
use biome_css_semantic::model::{SemanticModel, compare_scss_function_names};
use biome_css_semantic::scss_load::ScssLoadKind;
use biome_css_syntax::keywords::sass_module_functions;
use biome_parser::db::AnalyzedSource;
use biome_resolver::SassLoadRule;
use camino::{Utf8Path, Utf8PathBuf};
use rustc_hash::FxHashSet;
use std::cmp::Ordering;

/// Returns `false` if the SCSS file at `path`, whose semantic model is `model`, can't get a
/// function that it calls as `name` from another file.
///
/// Returns `true` if it loads the function, and also if that can't be determined: a file it loads
/// isn't found or isn't indexed, or another file loads `path` with `@import` and so shares its own
/// functions with it.
pub fn may_load_scss_function(
    db: &dyn ModuleDb,
    path: &Utf8Path,
    model: &SemanticModel,
    name: &str,
) -> bool {
    let mut lookup = ScssFunctionLookup::default();
    for load in model.scss_loads() {
        match load.kind() {
            ScssLoadKind::Use => lookup.add_public(db, path, load.url(), name),
            ScssLoadKind::Import => lookup.add(db, path, load.url(), name, SassLoadRule::Import),
            ScssLoadKind::Forward(_) => {}
        }
    }
    lookup.may_find(db) || is_loaded_with_sass_import(db, path)
}

/// The files left to search for a function.
#[derive(Default)]
struct ScssFunctionLookup<'a> {
    pending: Vec<(Utf8PathBuf, &'a str)>,
    seen: FxHashSet<(Utf8PathBuf, &'a str)>,
    /// Whether a built-in module has the function, or a file to search couldn't be found.
    may_find: bool,
}

impl<'a> ScssFunctionLookup<'a> {
    fn add(
        &mut self,
        db: &dyn ModuleDb,
        from: &Utf8Path,
        url: &str,
        name: &'a str,
        rule: SassLoadRule,
    ) {
        if let Some(functions) = sass_module_functions(url) {
            self.may_find |= functions
                .iter()
                .any(|function| compare_scss_function_names(function, name) == Ordering::Equal);
            return;
        }
        let directory = from.parent().unwrap_or(from);
        let resolved = resolve_specifier(db, directory, url, ResolutionMode::Sass(rule));
        match resolved.path().as_path() {
            Some(path) => {
                let file = (path.to_path_buf(), name);
                if self.seen.insert(file.clone()) {
                    self.pending.push(file);
                }
            }
            None => self.may_find = true,
        }
    }

    /// Adds a file loaded as a module, which hides the functions whose names start with `-` or `_`.
    fn add_public(&mut self, db: &dyn ModuleDb, from: &Utf8Path, url: &str, name: &'a str) {
        if !name.starts_with(['-', '_']) {
            self.add(db, from, url, name, SassLoadRule::Module);
        }
    }

    fn may_find(mut self, db: &dyn ModuleDb) -> bool {
        while !self.may_find
            && let Some((path, name)) = self.pending.pop()
        {
            // The database can hold the source of an open file that isn't indexed. Requiring the
            // module keeps the result independent of which files are open.
            let Some(model) = db
                .module_for_path(&path)
                .and_then(|_| db.parsed_source_for_path(&path))
                .and_then(|source| css_semantic_model(db, &AnalyzedSource::Source(source)))
            else {
                return true;
            };
            if model.has_scss_function(name) {
                return true;
            }
            for load in model.scss_loads() {
                match load.kind() {
                    ScssLoadKind::Import => {
                        self.add(db, &path, load.url(), name, SassLoadRule::Import);
                    }
                    ScssLoadKind::Forward(forward) => {
                        if let Some(name) = forward.original_name(name) {
                            self.add_public(db, &path, load.url(), name);
                        }
                    }
                    ScssLoadKind::Use => {}
                }
            }
        }
        self.may_find
    }
}

fn is_loaded_with_sass_import(db: &dyn ModuleDb, path: &Utf8Path) -> bool {
    module_importers(db, ModuleGraphGeneration::get(db))
        .for_path(path)
        .iter()
        .any(|importer| {
            let ModuleInfoKind::Css(info) = importer.kind(db) else {
                return false;
            };
            info.imports.iter().any(|import| {
                import.mode == ResolutionMode::Sass(SassLoadRule::Import)
                    && import.resolve_css(db, *importer).path().as_path() == Some(path)
            })
        })
}
