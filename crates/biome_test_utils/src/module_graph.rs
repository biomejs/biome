use biome_db::Source;
use biome_fs::OsFileSystem;
use biome_json_parser::{JsonParserOptions, parse_json};
use biome_languages::{DocumentFileSource, LanguageDb};
use biome_module_graph::{
    InferredLocalTypeId, InferredModuleKey, ModuleDb, ModuleGraphGeneration, ModuleInfo,
    ModuleInfoKind, TypeDb, module_for_key,
};
use biome_parser::db::{ParseDb, SourceOutput};
use biome_resolver::{ResolverDb, ResolverFsProxy, ResolverPaths};
use biome_rowan::Text;
use camino::{Utf8Path, Utf8PathBuf};
use salsa::{Setter, Storage};
use std::collections::BTreeMap;

#[salsa::db]
pub(crate) struct FixtureModuleDb {
    fs: OsFileSystem,
    files: BTreeMap<Utf8PathBuf, Source>,
    file_sources: Vec<DocumentFileSource>,
    modules: BTreeMap<Utf8PathBuf, ModuleInfo>,
    resolver_paths: ResolverPaths,
    storage: Storage<Self>,
}

impl FixtureModuleDb {
    pub(crate) fn new(directory: Utf8PathBuf) -> Self {
        let db = Self {
            fs: OsFileSystem::new(directory),
            files: BTreeMap::new(),
            file_sources: Vec::new(),
            modules: BTreeMap::new(),
            resolver_paths: ResolverPaths::default(),
            storage: Storage::default(),
        };
        ModuleGraphGeneration::new(&db, 0);
        db
    }

    pub(crate) fn insert_file(
        &mut self,
        path: Utf8PathBuf,
        content: String,
        file_source: DocumentFileSource,
    ) {
        let file_source_index = self.file_sources.len();
        self.file_sources.push(file_source);
        let source = Source::new(self, path.clone(), content.into(), file_source_index);
        self.files.insert(path, source);
    }

    pub(crate) fn insert_module(&mut self, module: ModuleInfo) {
        let path = module.path(self).to_path_buf();
        let generation = ModuleGraphGeneration::get(self);
        let next = generation.value(self) + 1;
        generation.set_value(self).to(next);
        self.modules.insert(path, module);
    }
}

#[salsa::db]
impl salsa::Database for FixtureModuleDb {}

#[salsa::db]
impl biome_db::Db for FixtureModuleDb {
    fn parsed_source_for_path(&self, path: &Utf8Path) -> Option<Source> {
        self.files.get(path).copied()
    }
}

#[salsa::db]
impl LanguageDb for FixtureModuleDb {
    fn source_from_index(&self, index: usize) -> Option<DocumentFileSource> {
        self.file_sources.get(index).copied()
    }
}

#[salsa::db]
impl ParseDb for FixtureModuleDb {
    fn parse_source(&self, source: Source) -> SourceOutput {
        let index = source.file_source_index(self);
        let text = source.text(self);
        let parse = match self.source_from_index(index) {
            Some(DocumentFileSource::Json(file_source)) => parse_json(
                text,
                JsonParserOptions {
                    allow_comments: file_source.allow_comments(),
                    allow_trailing_commas: file_source.allow_trailing_commas(),
                },
            )
            .into(),
            #[cfg(feature = "lang_css")]
            Some(DocumentFileSource::Css(file_source)) => biome_css_parser::parse_css(
                text,
                file_source,
                biome_css_parser::CssParserOptions::default().allow_css_modules(),
            )
            .into(),
            _ => panic!("unsupported module graph fixture: {}", source.path(self)),
        };
        SourceOutput::new(parse, index)
    }
}

#[salsa::db]
impl ResolverDb for FixtureModuleDb {
    fn resolver_fs(&self) -> &dyn ResolverFsProxy {
        &self.fs
    }

    fn resolver_paths(&self) -> &ResolverPaths {
        &self.resolver_paths
    }
}

#[salsa::db]
impl TypeDb for FixtureModuleDb {
    fn local_type_name(
        &self,
        module_key: InferredModuleKey,
        type_id: InferredLocalTypeId,
    ) -> Option<Text> {
        match module_for_key(self, module_key)?.kind(self) {
            ModuleInfoKind::Js(info) => info.local_type_name(type_id),
            _ => None,
        }
    }
}

#[salsa::db]
impl ModuleDb for FixtureModuleDb {
    fn module_graph_generation(&self) -> u64 {
        ModuleGraphGeneration::get(self).value(self)
    }

    fn module_for_path(&self, path: &Utf8Path) -> Option<ModuleInfo> {
        let _ = self.module_graph_generation();
        self.modules.get(path).copied()
    }

    fn for_each_module(&self, f: &mut dyn FnMut(ModuleInfo)) {
        let _ = self.module_graph_generation();
        self.modules.values().copied().for_each(f);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use biome_db::Db;
    use biome_languages::JsonFileSource;

    #[test]
    fn parses_manifest_with_its_file_source() {
        let mut db = FixtureModuleDb::new(".".into());
        let manifest = "{\n// package name\n\"name\": \"fixture\",\n}";
        for (path, file_source, has_errors) in [
            ("strict.json", JsonFileSource::json(), true),
            (
                "package.json",
                JsonFileSource::json()
                    .with_allow_comments()
                    .with_allow_trailing_commas(),
                false,
            ),
        ] {
            db.insert_file(path.into(), manifest.to_owned(), file_source.into());
            let source = db.parsed_source_for_path(Utf8Path::new(path)).unwrap();
            let output = db.parse_source(source);
            assert_eq!(output.parse.has_errors(), has_errors, "{path}");
        }
    }
}
