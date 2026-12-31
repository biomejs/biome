use biome_css_semantic::db::css_semantic_model;
use biome_db::Db;
use biome_fs::BiomePath;
use biome_module_graph::{
    ModuleDb, SymbolFromModuleInfo, is_class_referenced_by_importers, may_load_scss_function,
    module_dependencies,
};
use biome_parser::db::AnalyzedSource;
use biome_service::db::WorkspaceDb;
use camino::{Utf8Path, Utf8PathBuf};

use super::support::{add_js_modules, build_css_db};

fn dependencies(db: &WorkspaceDb, path: &str) -> Vec<Utf8PathBuf> {
    let module = db.module_for_path(Utf8Path::new(path)).unwrap();
    let mut dependencies: Vec<_> = module_dependencies(db, module).iter().cloned().collect();
    dependencies.sort();
    dependencies
}

#[test]
fn test_scss_loads_resolve_to_partials() {
    let (_, db) = build_css_db(&[
        (
            "/src/main.scss",
            r#"@use "sass:math";
@use "tokens" as t;
@forward "mixins";
@import "frames", "theme.css", "components", url("print.css"), "screen" screen;
.a { width: math.div(1px, 2); }
"#,
        ),
        ("/src/_tokens.scss", "$x: 1px;\n"),
        ("/src/_mixins.scss", "@mixin m {}\n"),
        ("/src/_frames.scss", ".frames {}\n"),
        ("/src/frames.css", ".unused {}\n"),
        ("/src/theme.css", ".theme {}\n"),
        ("/src/components/_index.scss", ".card {}\n"),
        ("/src/print.css", ".print {}\n"),
        ("/src/screen.css", ".screen {}\n"),
        ("/src/_screen.scss", ".unused {}\n"),
    ]);
    assert_eq!(
        dependencies(&db, "/src/main.scss"),
        [
            "/src/_frames.scss",
            "/src/_mixins.scss",
            "/src/_tokens.scss",
            "/src/components/_index.scss",
            "/src/print.css",
            "/src/screen.css",
            "/src/theme.css",
        ]
        .map(Utf8PathBuf::from)
    );
}

#[test]
fn test_scss_import_prefers_import_only_files() {
    let (_, db) = build_css_db(&[
        ("/src/legacy.scss", "@import \"theme\";\n"),
        ("/src/modern.scss", "@use \"theme\";\n"),
        ("/src/_theme.scss", ".theme {}\n"),
        ("/src/_theme.import.scss", "@forward \"theme\";\n"),
    ]);
    assert_eq!(
        dependencies(&db, "/src/legacy.scss"),
        [Utf8PathBuf::from("/src/_theme.import.scss")]
    );
    assert_eq!(
        dependencies(&db, "/src/modern.scss"),
        [Utf8PathBuf::from("/src/_theme.scss")]
    );
}

#[test]
fn test_ambiguous_scss_load_has_no_dependency() {
    let (_, db) = build_css_db(&[
        ("/src/main.scss", "@use \"theme\";\n"),
        ("/src/theme.scss", ".a {}\n"),
        ("/src/_theme.scss", ".b {}\n"),
    ]);
    assert!(dependencies(&db, "/src/main.scss").is_empty());
}

#[test]
fn test_scss_load_prefers_sass_file_over_css() {
    let (_, db) = build_css_db(&[
        ("/src/main.scss", "@use \"theme\";\n"),
        ("/src/_theme.sass", ".a\n  color: red\n"),
        ("/src/_theme.css", ".b {}\n"),
    ]);
    assert_eq!(
        dependencies(&db, "/src/main.scss"),
        [Utf8PathBuf::from("/src/_theme.sass")]
    );
}

#[test]
fn test_classes_in_scss_partials_are_referenced_through_loads() {
    let (fs, mut db) = build_css_db(&[
        ("/src/styles.scss", "@use \"card\";\n.page {}\n"),
        ("/src/_card.scss", ".card {} .orphan {}\n"),
    ]);
    fs.insert(
        "/src/App.jsx".into(),
        "import './styles.scss'; export const App = () => <div className=\"page card\" />;",
    );
    add_js_modules(&mut db, &fs, &[BiomePath::new("/src/App.jsx")], false);
    let partial = db
        .module_for_path(Utf8Path::new("/src/_card.scss"))
        .unwrap();
    assert!(is_class_referenced_by_importers(
        &db,
        SymbolFromModuleInfo::new(&db, "card", partial)
    ));
    assert!(!is_class_referenced_by_importers(
        &db,
        SymbolFromModuleInfo::new(&db, "orphan", partial)
    ));
}

#[test]
fn test_bare_scss_load_falls_back_to_packages() {
    let (_, db) = build_css_db(&[
        ("/src/main.scss", "@import \"normalize.css/normalize\";\n"),
        ("/package.json", "{}"),
        (
            "/node_modules/normalize.css/package.json",
            "{\"name\":\"normalize.css\"}",
        ),
        ("/node_modules/normalize.css/normalize.css", "html {}\n"),
    ]);
    assert_eq!(
        dependencies(&db, "/src/main.scss"),
        [Utf8PathBuf::from(
            "/node_modules/normalize.css/normalize.css"
        )]
    );
}

const SCSS_FUNCTIONS: &str =
    "@function to-px($n) { @return $n * 1px; }\n@function -private($n) { @return $n; }\n";

/// Returns whether the file at `path` may load the function `name` from another file.
fn may_load(db: &WorkspaceDb, path: &str, name: &str) -> bool {
    let path = Utf8Path::new(path);
    let source = db.parsed_source_for_path(path).unwrap();
    let model = css_semantic_model(db, &AnalyzedSource::Source(source)).unwrap();
    may_load_scss_function(db, path, model, name)
}

#[test]
fn test_scss_function_through_another_file() {
    for (load, middle, name, expected) in [
        ("@use", "@forward 'functions';", "to-px", true),
        ("@use", "@forward 'functions';", "-private", false),
        ("@use", "@forward 'functions' as x-*;", "x-to-px", true),
        ("@use", "@forward 'functions' as x-*;", "to-px", false),
        ("@use", "@forward 'functions' show to_px;", "to-px", true),
        ("@use", "@forward 'functions' show other;", "to-px", false),
        ("@use", "@forward 'functions' hide to_px;", "to-px", false),
        // `show` and `hide` list the names with the prefix.
        (
            "@use",
            "@forward 'functions' as x-* show x-to-px;",
            "x-to-px",
            true,
        ),
        (
            "@use",
            "@forward 'functions' as x-* show to-px;",
            "x-to-px",
            false,
        ),
        (
            "@use",
            "@forward 'functions' as x-* hide x-to-px;",
            "x-to-px",
            false,
        ),
        (
            "@use",
            "@forward 'functions' show \\74 o-px;",
            "to-px",
            true,
        ),
        (
            "@use",
            "@forward 'functions' hide \\74 o-px;",
            "to-px",
            false,
        ),
        ("@use", "@forward 'functions' as \\78-*;", "x-to-px", true),
        ("@use", "@forward 'sass:math' as math-*;", "math-div", true),
        ("@use", "@forward 'sass:math' as math-*;", "math-dvi", false),
        ("@use", "@use 'functions' as *;", "to-px", false),
        ("@use", "@import 'functions';", "to-px", true),
        ("@use", "@import 'functions';", "-private", false),
        ("@import", "@forward 'functions' as x-*;", "x-to-px", true),
        ("@import", "@use 'functions' as *;", "to-px", false),
        ("@import", "@import 'functions';", "-private", true),
    ] {
        let main = match load {
            "@use" => "@use 'middle' as *;",
            _ => "@import 'middle';",
        };
        let (_, db) = build_css_db(&[
            ("/src/main.scss", main),
            ("/src/_middle.scss", middle),
            ("/src/_functions.scss", SCSS_FUNCTIONS),
        ]);
        assert_eq!(
            may_load(&db, "/src/main.scss", name),
            expected,
            "{name} with {main} and {middle}"
        );
    }
}

#[test]
fn test_scss_file_does_not_use_functions_it_only_forwards() {
    let (_, db) = build_css_db(&[
        ("/src/main.scss", "@forward 'functions';"),
        ("/src/_functions.scss", SCSS_FUNCTIONS),
    ]);
    assert!(!may_load(&db, "/src/main.scss", "to-px"));
}

#[test]
fn test_scss_import_only_file_applies_to_import() {
    let (_, db) = build_css_db(&[
        ("/src/import.scss", "@import 'functions';"),
        ("/src/use.scss", "@use 'functions' as *;"),
        ("/src/_functions.scss", SCSS_FUNCTIONS),
        (
            "/src/_functions.import.scss",
            "@forward 'functions' as old-*;",
        ),
    ]);
    assert!(may_load(&db, "/src/import.scss", "old-to-px"));
    assert!(!may_load(&db, "/src/use.scss", "old-to-px"));
}

#[test]
fn test_scss_file_may_use_functions_of_its_importer() {
    for (load, expected) in [("@import 'partial';", true), ("@use 'partial';", false)] {
        let (_, db) = build_css_db(&[
            ("/src/main.scss", load),
            ("/src/_partial.scss", ".a { width: from-importer(1); }"),
        ]);
        assert_eq!(
            may_load(&db, "/src/_partial.scss", "from-importer"),
            expected,
            "{load}"
        );
    }
}

#[test]
fn test_missing_or_unindexed_scss_load_may_contain_any_function() {
    let (fs, db) = build_css_db(&[
        ("/src/unindexed.scss", "@use 'functions' as *;"),
        ("/src/unresolved.scss", "@use 'missing' as *;"),
    ]);
    fs.insert("/src/_functions.scss".into(), SCSS_FUNCTIONS);
    for path in ["/src/unindexed.scss", "/src/unresolved.scss"] {
        assert!(may_load(&db, path, "anything"), "{path}");
        assert!(!may_load(&db, path, "-private"), "{path}");
    }
}

#[test]
fn test_scss_function_lookup_ends_on_load_cycles() {
    let (_, db) = build_css_db(&[
        ("/src/main.scss", "@use 'a' as *;"),
        ("/src/_a.scss", "@forward 'b';"),
        (
            "/src/_b.scss",
            "@forward 'a'; @function found() { @return 1; }",
        ),
    ]);
    assert!(may_load(&db, "/src/main.scss", "found"));
    assert!(!may_load(&db, "/src/main.scss", "missing"));
}

#[test]
fn test_scss_built_in_module_functions() {
    let (_, db) = build_css_db(&[("/src/main.scss", "@use 'sass:map' as *;")]);
    assert!(may_load(&db, "/src/main.scss", "deep_merge"));
    assert!(!may_load(&db, "/src/main.scss", "div"));
}
