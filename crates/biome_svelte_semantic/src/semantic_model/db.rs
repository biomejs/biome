use super::{
    SvelteSemanticModel, SvelteSemanticModelOptions, SvelteSnippet, svelte_model_with_options,
};
use biome_db::Source;
use biome_html_syntax::HtmlRoot;
use biome_js_semantic::semantic_model_from_snippet;
use biome_js_syntax::AnyJsRoot;
use biome_languages::{DocumentFileSource, LanguageDb};
use biome_parser::db::SourceExt;

/// Builds the Svelte semantics of a parsed workspace source.
#[salsa::tracked]
pub fn svelte_model_from_source(db: &dyn LanguageDb, file: Source) -> SvelteSemanticModel {
    svelte_model_from_source_with_options(db, file, SvelteSemanticModelOptions::default())
}

/// Builds the Svelte semantics of a parsed workspace source with configured
/// globals.
///
/// The analyzer asks for the model once per embedded snippet, so the model is
/// cached per source and set of globals.
///
/// Returns an empty model unless `file` is a Svelte component.
pub fn svelte_model_from_source_with_options(
    db: &dyn LanguageDb,
    file: Source,
    options: SvelteSemanticModelOptions,
) -> SvelteSemanticModel {
    svelte_model_from_input(db, SvelteModelInput::new(db, file, options.globals)).clone()
}

#[salsa::interned]
#[derive(Debug)]
struct SvelteModelInput {
    #[returns(copy)]
    source: Source,
    #[returns(ref)]
    globals: Vec<Box<str>>,
}

#[salsa::tracked]
fn svelte_model_from_input(
    db: &dyn LanguageDb,
    input: SvelteModelInput<'_>,
) -> SvelteSemanticModel {
    let file = input.source(db);
    let options = SvelteSemanticModelOptions {
        globals: input.globals(db).clone(),
    };
    let source = db.source_from_index(file.document_source_index(db));
    let Some(DocumentFileSource::Html(html)) = source else {
        return SvelteSemanticModel::default();
    };
    if !html.is_svelte() {
        return SvelteSemanticModel::default();
    }

    let host: HtmlRoot = file.parsed(db).tree();
    let roots: Vec<_> = file
        .snippets(db)
        .iter()
        .filter_map(|snippet| {
            let source = db
                .source_from_index(snippet.document_source_index(db))?
                .to_js_file_source()?;
            let root: AnyJsRoot = snippet.parsed(db).tree();
            Some((snippet, root, source))
        })
        .collect();
    let snippets: Vec<_> = roots
        .iter()
        .map(|(snippet, root, source)| SvelteSnippet {
            root,
            js: semantic_model_from_snippet(db, **snippet),
            source: *source,
            content_range: snippet.content_range(db),
            content_offset: snippet.content_offset(db),
            has_errors: snippet.parsed(db).has_errors(),
        })
        .collect();
    svelte_model_with_options(&host, &snippets, options)
}

#[cfg(test)]
mod tests {
    use super::svelte_model_from_source_with_options;
    use crate::SvelteSemanticModelOptions;
    use biome_db::Source;
    use biome_html_parser::{HtmlParserOptions, parse_html};
    use biome_js_parser::{JsParserOptions, parse_js_with_offset};
    use biome_languages::javascript::{JsEmbeddingKind, SvelteEmbeddingKind, SvelteFileKind};
    use biome_languages::{DocumentFileSource, HtmlFileSource, JsFileSource, LanguageDb};
    use biome_parser::db::{ParseDb, SnippetOutput, SourceOutput};
    use biome_rowan::{TextRange, TextSize};
    use camino::{Utf8Path, Utf8PathBuf};
    use salsa::Storage;
    use std::sync::Arc;

    const SVELTE_SOURCE: usize = 0;
    const SCRIPT_SOURCE: usize = 1;
    const EXPRESSION_SOURCE: usize = 2;

    /// A database holding one Svelte component, whose snippets are the given
    /// texts with the index of their file source.
    #[salsa::db]
    struct TestDb {
        document: Option<Source>,
        snippets: Vec<(&'static str, usize)>,
        storage: Storage<Self>,
    }

    #[salsa::db]
    impl salsa::Database for TestDb {}

    #[salsa::db]
    impl biome_db::Db for TestDb {
        fn parsed_source_for_path(&self, _path: &Utf8Path) -> Option<Source> {
            self.document
        }
    }

    #[salsa::db]
    impl LanguageDb for TestDb {
        fn source_from_index(&self, index: usize) -> Option<DocumentFileSource> {
            let svelte = |embedding_kind| {
                JsFileSource::js_module().with_embedding_kind(JsEmbeddingKind::Svelte {
                    embedding_kind,
                    is_module_script: false,
                    is_class_attribute: false,
                    file_kind: SvelteFileKind::Component,
                })
            };
            Some(match index {
                SVELTE_SOURCE => DocumentFileSource::Html(HtmlFileSource::svelte()),
                SCRIPT_SOURCE => DocumentFileSource::Js(svelte(SvelteEmbeddingKind::Source)),
                EXPRESSION_SOURCE => {
                    DocumentFileSource::Js(svelte(SvelteEmbeddingKind::TextInterpolation))
                }
                _ => return None,
            })
        }
    }

    #[salsa::db]
    impl ParseDb for TestDb {
        fn parse_source(&self, source: Source) -> SourceOutput {
            let text = source.text(self);
            let parse = parse_html(text, HtmlParserOptions::from(&HtmlFileSource::svelte()));
            let snippets = self
                .snippets
                .iter()
                .filter_map(|(snippet, index)| {
                    let start = TextSize::from(text.find(snippet)? as u32);
                    let range = TextRange::at(start, TextSize::of(*snippet));
                    let source = self.source_from_index(*index)?.to_js_file_source()?;
                    let parsed =
                        parse_js_with_offset(snippet, start, source, JsParserOptions::default());
                    Some(SnippetOutput::new(
                        parsed.into(),
                        range,
                        range,
                        start,
                        *index,
                    ))
                })
                .collect();
            SourceOutput::new(parse.into(), SVELTE_SOURCE).with_snippets(snippets)
        }
    }

    #[test]
    fn model_with_options_is_built_once_per_source_and_globals() {
        const SCRIPT: &str = "let count = 0;";
        const EXPRESSION: &str = "count";
        let mut db = TestDb {
            document: None,
            snippets: vec![(SCRIPT, SCRIPT_SOURCE), (EXPRESSION, EXPRESSION_SOURCE)],
            storage: Storage::default(),
        };
        let document = Source::new(
            &db,
            Utf8PathBuf::from("src/Counter.svelte"),
            format!("<script>{SCRIPT}</script>\n<p>{{{EXPRESSION}}}</p>\n").into(),
            SVELTE_SOURCE,
        );
        db.document = Some(document);
        let options = || SvelteSemanticModelOptions {
            globals: vec!["console".into()],
        };

        let first = svelte_model_from_source_with_options(&db, document, options());
        let second = svelte_model_from_source_with_options(&db, document, options());
        let other_globals = svelte_model_from_source_with_options(
            &db,
            document,
            SvelteSemanticModelOptions::default(),
        );

        assert_eq!(first.snippets().count(), 2);
        assert!(Arc::ptr_eq(&first.data, &second.data));
        assert!(!Arc::ptr_eq(&first.data, &other_globals.data));
    }
}
