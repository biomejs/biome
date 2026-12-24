//! Checks that leaving out the rules whose prerequisites a file lacks doesn't
//! change what the analyzer reports.

use biome_analyze::{ActionFilter, AnalysisFilter, AnalyzerOptions, ControlFlow, Never};
use biome_db::{Db, Source};
use biome_js_analyze::JsAnalyzerServices;
use biome_js_parser::{JsParserOptions, parse};
use biome_js_syntax::{AnyJsRoot, JsLanguage};
use biome_languages::{DocumentFileSource, JsFileSource, LanguageDb};
use biome_parser::AnyParse;
use biome_parser::db::{ParseDb, ParseHandle, SourceOutput};
use camino::{Utf8Path, Utf8PathBuf};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

#[salsa::db]
struct TestDb {
    parse: ParseHandle,
    source_type: JsFileSource,
    storage: salsa::Storage<Self>,
}

#[salsa::db]
impl salsa::Database for TestDb {}

#[salsa::db]
impl Db for TestDb {
    fn parsed_source_for_path(&self, _: &Utf8Path) -> Option<Source> {
        None
    }
}

#[salsa::db]
impl ParseDb for TestDb {
    fn parse_source(&self, _: Source) -> SourceOutput {
        SourceOutput {
            parse: self.parse.clone(),
            document_source_index: 0,
            snippets: Vec::new(),
        }
    }
}

#[salsa::db]
impl LanguageDb for TestDb {
    fn source_from_index(&self, _: usize) -> Option<DocumentFileSource> {
        Some(self.source_type.into())
    }
}

/// Runs every rule on `parse` and returns a line for each signal.
///
/// The analyzer leaves out rules only if `parse` has the kinds of its nodes.
fn signals_of_every_rule(
    parse: AnyParse,
    text: &str,
    source_type: JsFileSource,
    path: &Utf8Path,
) -> Vec<String> {
    let root: AnyJsRoot = parse.tree();
    let db = TestDb {
        parse: parse.into(),
        source_type,
        storage: salsa::Storage::default(),
    };
    let source = Source::new(&db, path.to_path_buf(), text.into(), 0);
    let services = JsAnalyzerServices::from(&root)
        .with_source_type(source_type)
        .with_language_db(Rc::new(db))
        .with_parsed_source(source.into());

    let mut signals = Vec::new();
    let (_, errors) = biome_js_analyze::analyze(
        &root,
        AnalysisFilter::default(),
        &AnalyzerOptions::default().with_file_path(path),
        &[],
        services,
        |signal| {
            let actions: Vec<_> = signal
                .actions(ActionFilter::all())
                .map(|action| action.message)
                .collect();
            signals.push(match signal.diagnostic() {
                Some(diagnostic) => format!("{actions:?} {diagnostic:?}"),
                None => format!("{actions:?}"),
            });
            ControlFlow::<Never>::Continue(())
        },
    );
    assert!(errors.is_empty(), "{errors:?}");
    signals
}

fn collect_fixtures(directory: &Path, fixtures: &mut Vec<PathBuf>) {
    for entry in directory.read_dir().unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect_fixtures(&path, fixtures);
        } else {
            fixtures.push(path);
        }
    }
}

/// Returns `false` if the file isn't JavaScript.
fn check_fixture(path: &Path) -> bool {
    // `noDocumentCookie` never returns for `const a = a; a.b = c;`.
    if path.ends_with("noSelfAssign/valid.js") {
        return false;
    }
    let path = Utf8PathBuf::try_from(path.to_path_buf()).unwrap();
    let Ok(source_type) = JsFileSource::try_from(path.as_path()) else {
        return false;
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return false;
    };
    let parse = parse(&text, source_type, JsParserOptions::default());
    let root = parse.syntax();
    let parse = AnyParse::from(parse);

    let kinds = parse.node_kinds::<JsLanguage>().unwrap();
    for node in root.descendants() {
        assert!(kinds.matches(node.kind()), "{:?} in {path}", node.kind());
    }

    let without_kinds = AnyParse::from(root.as_send().unwrap());
    assert!(without_kinds.node_kinds::<JsLanguage>().is_none());
    assert_eq!(
        signals_of_every_rule(parse, &text, source_type, &path),
        signals_of_every_rule(without_kinds, &text, source_type, &path),
        "{path}"
    );
    true
}

#[test]
fn leaving_out_rules_keeps_every_signal() {
    let mut fixtures = Vec::new();
    for directory in [
        "tests/specs",
        "tests/suppression",
        "tests/multiple_rules",
        "../biome_js_parser/tests/js_test_suite",
    ] {
        collect_fixtures(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join(directory),
            &mut fixtures,
        );
    }

    let next = AtomicUsize::new(0);
    let checked = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            // Some fixtures nest deeper than the default stack allows.
            std::thread::Builder::new()
                .stack_size(64 * 1024 * 1024)
                .spawn_scoped(scope, || {
                    while let Some(path) = fixtures.get(next.fetch_add(1, Ordering::Relaxed)) {
                        if check_fixture(path) {
                            checked.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                })
                .unwrap();
        }
    });
    let checked = checked.into_inner();
    assert!(checked > 1000, "only {checked} fixtures were found");
}
