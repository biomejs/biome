use biome_db::testing::{assert_function_query_was_not_run, assert_function_query_was_run};
use biome_fs::{BiomePath, MemoryFileSystem};
use biome_module_graph::{
    CssImportNode, ModuleDb, ModuleInfo, ModuleInfoKind, SymbolFromModuleInfo,
    build_import_tree_for_js, css_classes_for_module, is_class_referenced_by_importers,
    resolve_css_module, transitive_importers_of, traverse_import_tree_for_classes,
};
use biome_service::db::WorkspaceDb;
use camino::{Utf8Path, Utf8PathBuf};
use rustc_hash::FxHashSet;

use super::support::{TestFs, add_css_modules, add_js_modules};
use super::{TestModuleDb, build_js_test_module_db, resolve_js_module_kind_for_test};

fn graph(css: &[(&str, &str)], js: &[(&str, &str)]) -> (MemoryFileSystem, WorkspaceDb) {
    let fs = MemoryFileSystem::default();
    for (path, source) in css.iter().chain(js) {
        fs.insert((*path).into(), *source);
    }
    let mut db = WorkspaceDb::new(fs.share());
    add_css_modules(
        &mut db,
        &fs,
        &css.iter()
            .map(|(p, _)| BiomePath::new(*p))
            .collect::<Vec<_>>(),
    );
    add_js_modules(
        &mut db,
        &fs,
        &js.iter()
            .map(|(p, _)| BiomePath::new(*p))
            .collect::<Vec<_>>(),
        false,
    );
    (fs, db)
}

#[test]
fn test_jsx_imports_css_file() {
    let (_, db) = graph(
        &[(
            "/src/styles.css",
            ".button { color: red; }\n.header { font-size: 24px; }",
        )],
        &[(
            "/src/App.jsx",
            "import \"./styles.css\";\n\nexport function App() {\n    return <div className=\"button header\">Hello</div>;\n}",
        )],
    );
    let module = db.module_for_path(Utf8Path::new("/src/App.jsx")).unwrap();
    let kind = module.kind(&db);
    let info = kind.as_js_module_info().unwrap();
    assert!(
        info.import_paths
            .iter()
            .any(|path| path.resolve_js(&db, module).path().as_path()
                == Some(Utf8Path::new("/src/styles.css")))
    );
    assert!(["button", "header"].into_iter().all(|name| {
        info.referenced_classes
            .iter()
            .any(|class| class.matches(name))
    }));
    assert!(
        db.css_module_info_for_path(Utf8Path::new("/src/styles.css"))
            .is_some()
    );
}

#[test]
fn test_css_classes_referenced_by_jsx() {
    let (_, db) = graph(
        &[("/src/styles.css", ".used{} .unused{}")],
        &[(
            "/src/App.jsx",
            "import './styles.css'; export const App=()=> <div className=\"used\"/>;",
        )],
    );
    let module = db
        .module_for_path(Utf8Path::new("/src/styles.css"))
        .unwrap();
    assert!(is_class_referenced_by_importers(
        &db,
        SymbolFromModuleInfo::new(&db, "used", module)
    ));
    assert!(!is_class_referenced_by_importers(
        &db,
        SymbolFromModuleInfo::new(&db, "unused", module)
    ));
}

#[test]
fn test_transitive_css_import_chain() {
    let (_, db) = graph(
        &[
            ("/src/base.css", ".base{} .orphan{}"),
            ("/src/theme.css", "@import './base.css'; .theme{}"),
        ],
        &[(
            "/src/App.jsx",
            "import './theme.css'; export const App=()=> <div className=\"base theme\"/>;",
        )],
    );
    let module = db.module_for_path(Utf8Path::new("/src/base.css")).unwrap();
    assert!(
        transitive_importers_of(&db, module)
            .iter()
            .any(|path| path.as_path() == Utf8Path::new("/src/App.jsx"))
    );
    assert!(is_class_referenced_by_importers(
        &db,
        SymbolFromModuleInfo::new(&db, "base", module)
    ));
    assert!(!is_class_referenced_by_importers(
        &db,
        SymbolFromModuleInfo::new(&db, "orphan", module)
    ));
}

#[test]
fn test_single_entry_point_with_nested_css_imports() {
    let (_, db) = graph(
        &[
            ("/src/components.css", ".button{} .card{} .unused{}"),
            ("/src/utils.css", ".flex{} .grid{}"),
            (
                "/src/app.css",
                "@import './components.css'; @import './utils.css';",
            ),
        ],
        &[(
            "/src/App.tsx",
            "import './app.css'; export const App=()=> <div className=\"button card flex\"/>;",
        )],
    );
    for (path, used, unused) in [
        (
            "/src/components.css",
            ["button", "card"].as_slice(),
            "unused",
        ),
        ("/src/utils.css", ["flex"].as_slice(), "grid"),
    ] {
        let module = db.module_for_path(Utf8Path::new(path)).unwrap();
        assert!(used.iter().all(|name| is_class_referenced_by_importers(
            &db,
            SymbolFromModuleInfo::new(&db, *name, module)
        )));
        assert!(!is_class_referenced_by_importers(
            &db,
            SymbolFromModuleInfo::new(&db, unused, module)
        ));
    }
}

#[test]
fn test_multiple_entry_points_sharing_css() {
    let (_, db) = graph(
        &[
            ("/src/components.css", ".button{} .card{} .modal{}"),
            ("/src/app.css", "@import './components.css';"),
        ],
        &[
            (
                "/src/App.tsx",
                "import './app.css'; export const App=()=> <div className=\"button\"/>;",
            ),
            (
                "/src/Dashboard.tsx",
                "import './app.css'; export const Dashboard=()=> <div className=\"card\"/>;",
            ),
        ],
    );
    let module = db
        .module_for_path(Utf8Path::new("/src/components.css"))
        .unwrap();
    assert_eq!(transitive_importers_of(&db, module).len(), 2);
    assert!(
        ["button", "card"]
            .into_iter()
            .all(|name| is_class_referenced_by_importers(
                &db,
                SymbolFromModuleInfo::new(&db, name, module)
            ))
    );
    assert!(!is_class_referenced_by_importers(
        &db,
        SymbolFromModuleInfo::new(&db, "modal", module)
    ));
}

fn available(css: &[(&str, &str)]) -> (usize, FxHashSet<String>) {
    let mut js = String::new();
    for (path, _) in css {
        js.push_str(&format!("import '{path}';"));
    }
    let (_, db) = graph(css, &[("/src/App.jsx", &js)]);
    let traversal = traverse_import_tree_for_classes(
        &db,
        db.module_for_path(Utf8Path::new("/src/App.jsx")).unwrap(),
    );
    let classes = traversal
        .iter()
        .flat_map(|step| step.css_classes.values())
        .map(|class| class.text().to_string())
        .collect();
    (traversal.len(), classes)
}

#[test]
fn test_collect_available_classes_for_js_file() {
    let (len, classes) = available(&[("/src/styles.css", ".button{} .card{}")]);
    assert_eq!(len, 1);
    assert!(classes.contains("button") && classes.contains("card"));
}

#[test]
fn test_collect_available_classes_for_js_file_multiple_css() {
    let (len, classes) = available(&[
        ("/src/buttons.css", ".btn{} .btn-primary{}"),
        ("/src/layout.css", ".container{} .flex{}"),
    ]);
    assert_eq!(len, 2);
    assert!(
        ["btn", "btn-primary", "container", "flex"]
            .into_iter()
            .all(|name| classes.contains(name))
    );
}

#[test]
fn css_class_upward_traversal_does_not_revisit_the_start() {
    let (_, db) = graph(
        &[("/style.css", ".style{}")],
        &[
            ("/a.js", "import './b.js'; import './style.css';"),
            ("/b.js", "import './a.js';"),
        ],
    );
    let steps =
        traverse_import_tree_for_classes(&db, db.module_for_path(Utf8Path::new("/a.js")).unwrap());
    assert_eq!(
        steps
            .iter()
            .filter(|step| step.css_path == Utf8Path::new("/style.css"))
            .count(),
        1
    );
}

/// Builds `module_count` JavaScript modules in which each module imports the
/// previous one, and returns them in chain order.
fn import_chain(module_count: usize) -> (TestModuleDb, Vec<ModuleInfo>) {
    let fs = MemoryFileSystem::default();
    let paths = (0..module_count)
        .map(|index| format!("/c-{index}.js"))
        .collect::<Vec<_>>();
    for (index, path) in paths.iter().enumerate() {
        let source = if index == 0 {
            String::new()
        } else {
            format!("import './c-{}.js';", index - 1)
        };
        fs.insert(path.into(), source);
    }
    let path_refs = paths.iter().map(String::as_str).collect::<Vec<_>>();
    let db = build_js_test_module_db(&fs, &path_refs, false);
    let modules = paths
        .iter()
        .map(|path| db.module_for_path(Utf8Path::new(path)).unwrap())
        .collect();
    (db, modules)
}

#[test]
fn css_class_queries_share_module_enumeration() {
    let (db, modules) = import_chain(16);
    db.take_module_enumeration_count();

    for module in &modules {
        assert!(traverse_import_tree_for_classes(&db, *module).is_empty());
    }
    assert!(build_import_tree_for_js(&db, modules[0]).is_some());

    // The class provider index and the importer index each enumerate once.
    assert_eq!(db.take_module_enumeration_count(), 2);
}

#[test]
fn css_class_traversal_of_every_module_in_a_chain_is_linear() {
    const MODULE_COUNT: usize = 64;

    let (db, modules) = import_chain(MODULE_COUNT);
    db.take_module_lookup_count();

    for module in &modules {
        assert!(traverse_import_tree_for_classes(&db, *module).is_empty());
    }

    // Walking the importers of every module separately looks up each
    // importer's imports again, which takes about MODULE_COUNT² / 2 lookups.
    let lookups = db.take_module_lookup_count();
    assert!(lookups <= 4 * MODULE_COUNT, "{lookups} module lookups");
}

#[test]
fn css_class_traversal_collects_each_reachable_importer_once() {
    let (_, db) = graph(
        &[
            ("/cycle.css", ".cycle{}"),
            ("/lazy.css", ".lazy{}"),
            ("/right.css", ".right{}"),
            ("/top.css", ".top{}"),
            ("/types.css", ".types{}"),
        ],
        &[
            ("/leaf.js", "export const leaf = true;"),
            ("/left.js", "import './leaf.js';"),
            ("/right.js", "import './leaf.js'; import './right.css';"),
            (
                "/top.js",
                "import './left.js'; import './right.js'; import './top.css';",
            ),
            (
                "/lazy.js",
                "import './lazy.css'; export const load = () => import('./leaf.js');",
            ),
            ("/cycle-a.js", "import './leaf.js'; import './cycle-b.js';"),
            (
                "/cycle-b.js",
                "import './cycle-a.js'; import './cycle.css';",
            ),
            (
                "/types.ts",
                "import type { leaf } from './leaf.js'; import './types.css';",
            ),
        ],
    );

    let leaf = db.module_for_path(Utf8Path::new("/leaf.js")).unwrap();
    assert_eq!(
        traverse_import_tree_for_classes(&db, leaf)
            .iter()
            .map(|step| step.css_path.as_path())
            .collect::<Vec<_>>(),
        [
            Utf8Path::new("/cycle.css"),
            Utf8Path::new("/lazy.css"),
            Utf8Path::new("/right.css"),
            Utf8Path::new("/top.css"),
        ]
    );
}

#[test]
fn css_class_traversal_invalidates_importer_index() {
    let fs = MemoryFileSystem::default();
    fs.insert("/style.css".into(), ".available {}");
    fs.insert("/leaf.js".into(), "export const leaf = true;");
    fs.insert(
        "/app.js".into(),
        "import './style.css'; import './leaf.js';",
    );

    let mut db = WorkspaceDb::new(fs.share());
    add_css_modules(&mut db, &fs, &[BiomePath::new("/style.css")]);
    add_js_modules(&mut db, &fs, &[BiomePath::new("/leaf.js")], false);
    let leaf = db.module_for_path(Utf8Path::new("/leaf.js")).unwrap();
    assert!(traverse_import_tree_for_classes(&db, leaf).is_empty());

    add_js_modules(&mut db, &fs, &[BiomePath::new("/app.js")], false);
    assert_eq!(traverse_import_tree_for_classes(&db, leaf).len(), 1);

    fs.insert("/app.js".into(), "import './style.css';");
    add_js_modules(&mut db, &fs, &[BiomePath::new("/app.js")], false);
    assert!(traverse_import_tree_for_classes(&db, leaf).is_empty());
}

#[test]
fn css_importers_and_parent_nodes_are_sorted_and_deduplicated() {
    let (_, db) = graph(
        &[
            ("/shared.css", ".shared{}"),
            ("/left.css", "@import './shared.css';"),
            ("/right.css", "@import './shared.css';"),
        ],
        &[
            ("/z.js", "import './left.css'; import './right.css';"),
            ("/a.js", "import './left.css'; import './right.css';"),
            ("/leaf.js", "export const leaf = true;"),
            ("/z-parent.js", "import './leaf.js'; import './leaf.js';"),
            ("/a-parent.js", "import './leaf.js';"),
        ],
    );

    let shared = db.module_for_path(Utf8Path::new("/shared.css")).unwrap();
    assert_eq!(
        transitive_importers_of(&db, shared),
        [Utf8PathBuf::from("/a.js"), Utf8PathBuf::from("/z.js")]
    );

    let leaf = db.module_for_path(Utf8Path::new("/leaf.js")).unwrap();
    let tree = build_import_tree_for_js(&db, leaf).as_ref().unwrap();
    assert_eq!(
        tree.parent_components
            .iter()
            .map(|parent| parent.file_path.as_path())
            .collect::<Vec<_>>(),
        [Utf8Path::new("/a-parent.js"), Utf8Path::new("/z-parent.js")]
    );
}

fn resolve_css_module_kind_for_test(fs: &MemoryFileSystem, path: &str) -> ModuleInfoKind {
    let paths = [BiomePath::new(path)];
    let (_, root) = biome_test_utils::get_css_added_paths(fs, &paths)
        .pop()
        .unwrap();
    let (info, _, _) = resolve_css_module(&TestModuleDb::with_fs(fs), root, &paths[0]);
    ModuleInfoKind::Css(info)
}

#[test]
fn css_class_traversal_reuses_unrelated_edits_and_invalidates_importer_edits() {
    let fs = MemoryFileSystem::default();
    fs.insert("/style.css".into(), ".available {}");
    fs.insert("/leaf.js".into(), "export const leaf = true;");
    fs.insert(
        "/app.js".into(),
        "import './style.css'; import './leaf.js';",
    );
    fs.insert("/unrelated.js".into(), "export const unrelated = true;");

    let mut db = build_js_test_module_db(&fs, &["/leaf.js", "/app.js", "/unrelated.js"], false);
    let style = ModuleInfo::new(
        &db,
        Utf8PathBuf::from("/style.css"),
        resolve_css_module_kind_for_test(&fs, "/style.css"),
    );
    db.modules.insert(Utf8PathBuf::from("/style.css"), style);
    let leaf = db.module_for_path(Utf8Path::new("/leaf.js")).unwrap();
    assert_eq!(traverse_import_tree_for_classes(&db, leaf).len(), 1);

    let unrelated = db.module_for_path(Utf8Path::new("/unrelated.js")).unwrap();
    fs.insert("/unrelated.js".into(), "export const unrelated = false;");
    let kind = resolve_js_module_kind_for_test(&fs, "/unrelated.js", false);
    salsa::Setter::to(unrelated.set_kind(&mut db), kind);
    db.clear_salsa_events();
    assert_eq!(traverse_import_tree_for_classes(&db, leaf).len(), 1);
    let events = db.take_salsa_events();
    assert_function_query_was_not_run(&db, traverse_import_tree_for_classes, leaf, &events);

    let app = db.module_for_path(Utf8Path::new("/app.js")).unwrap();
    fs.insert("/app.js".into(), "import './style.css';");
    let kind = resolve_js_module_kind_for_test(&fs, "/app.js", false);
    salsa::Setter::to(app.set_kind(&mut db), kind);
    db.clear_salsa_events();
    assert!(traverse_import_tree_for_classes(&db, leaf).is_empty());
    let events = db.take_salsa_events();
    assert_function_query_was_run(&db, traverse_import_tree_for_classes, leaf, &events);
}

#[test]
fn css_classes_query_reuses_unrelated_edits_and_invalidates_dependency_edits() {
    let fs = MemoryFileSystem::default();
    fs.insert("/app.js".into(), "import './theme.css';");
    fs.insert("/theme.css".into(), ".theme{}");
    fs.insert("/unrelated.css".into(), ".unrelated{}");

    let mut db = TestModuleDb::with_fs(&fs);
    for path in ["/theme.css", "/unrelated.css"] {
        let kind = resolve_css_module_kind_for_test(&fs, path);
        let module = ModuleInfo::new(&db, Utf8PathBuf::from(path), kind);
        db.modules.insert(Utf8PathBuf::from(path), module);
    }
    let kind = resolve_js_module_kind_for_test(&fs, "/app.js", false);
    let app = ModuleInfo::new(&db, Utf8PathBuf::from("/app.js"), kind);
    db.modules.insert(Utf8PathBuf::from("/app.js"), app);

    assert_eq!(css_classes_for_module(&db, app).len(), 1);

    let unrelated = db.module_for_path(Utf8Path::new("/unrelated.css")).unwrap();
    fs.insert("/unrelated.css".into(), ".changed{}");
    let kind = resolve_css_module_kind_for_test(&fs, "/unrelated.css");
    salsa::Setter::to(unrelated.set_kind(&mut db), kind);
    db.clear_salsa_events();
    assert_eq!(css_classes_for_module(&db, app).len(), 1);
    let events = db.take_salsa_events();
    assert_function_query_was_not_run(&db, css_classes_for_module, app, &events);

    let theme = db.module_for_path(Utf8Path::new("/theme.css")).unwrap();
    fs.insert("/theme.css".into(), ".changed{}");
    let kind = resolve_css_module_kind_for_test(&fs, "/theme.css");
    salsa::Setter::to(theme.set_kind(&mut db), kind);
    db.clear_salsa_events();
    assert_eq!(
        css_classes_for_module(&db, app)[0]
            .css_classes
            .values()
            .next()
            .unwrap()
            .text(),
        "changed"
    );
    let events = db.take_salsa_events();
    assert_function_query_was_run(&db, css_classes_for_module, app, &events);
}

fn css_import_node(path: &str, imports: Vec<CssImportNode>) -> CssImportNode {
    CssImportNode {
        path: Utf8PathBuf::from(path),
        imports,
    }
}

fn set_css_source(db: &mut TestModuleDb, fs: &MemoryFileSystem, path: &str, source: &str) {
    let module = db.module_for_path(Utf8Path::new(path)).unwrap();
    fs.insert(path.into(), source);
    let kind = resolve_css_module_kind_for_test(fs, path);
    salsa::Setter::to(module.set_kind(db), kind);
}

/// Builds `/leaf.js` imported by `/app.js`, which imports `/styles.css`, which
/// `@import`s `/other.css`. `/deep.css` and `/unrelated.css` aren't imported.
fn transitive_css_db(fs: &MemoryFileSystem) -> TestModuleDb {
    fs.insert("/leaf.js".into(), "export const leaf = true;");
    fs.insert(
        "/app.js".into(),
        "import './styles.css'; import './leaf.js';",
    );
    fs.insert("/styles.css".into(), "@import './other.css';\n.styles{}");
    fs.insert("/other.css".into(), ".other{}");
    fs.insert("/deep.css".into(), ".deep{}");
    fs.insert("/unrelated.css".into(), ".unrelated{}");

    let mut db = build_js_test_module_db(fs, &["/leaf.js", "/app.js"], false);
    for path in ["/styles.css", "/other.css", "/deep.css", "/unrelated.css"] {
        let kind = resolve_css_module_kind_for_test(fs, path);
        let module = ModuleInfo::new(&db, Utf8PathBuf::from(path), kind);
        db.modules.insert(Utf8PathBuf::from(path), module);
    }
    db
}

fn class_names(steps: &[biome_module_graph::CssClassStep]) -> Vec<(&str, Vec<&str>)> {
    steps
        .iter()
        .map(|step| {
            (
                step.css_path.as_str(),
                step.css_classes.values().map(|name| name.text()).collect(),
            )
        })
        .collect()
}

#[test]
fn root_queries_recompute_after_transitive_stylesheet_edits() {
    let fs = MemoryFileSystem::default();
    let mut db = transitive_css_db(&fs);
    let app = db.module_for_path(Utf8Path::new("/app.js")).unwrap();

    let tree = build_import_tree_for_js(&db, app).as_ref().unwrap();
    assert_eq!(
        tree.css_imports,
        [css_import_node(
            "/styles.css",
            vec![css_import_node("/other.css", Vec::new())]
        )]
    );
    assert_eq!(
        class_names(traverse_import_tree_for_classes(&db, app)),
        [
            ("/styles.css", vec!["styles"]),
            ("/other.css", vec!["other"])
        ]
    );

    db.clear_salsa_events();
    assert!(build_import_tree_for_js(&db, app).is_some());
    assert_eq!(traverse_import_tree_for_classes(&db, app).len(), 2);
    let events = db.take_salsa_events();
    assert_function_query_was_not_run(&db, build_import_tree_for_js, app, &events);
    assert_function_query_was_not_run(&db, traverse_import_tree_for_classes, app, &events);

    set_css_source(&mut db, &fs, "/unrelated.css", ".changed{}");
    db.clear_salsa_events();
    assert!(build_import_tree_for_js(&db, app).is_some());
    assert_eq!(traverse_import_tree_for_classes(&db, app).len(), 2);
    let events = db.take_salsa_events();
    assert_function_query_was_not_run(&db, build_import_tree_for_js, app, &events);
    assert_function_query_was_not_run(&db, traverse_import_tree_for_classes, app, &events);

    set_css_source(
        &mut db,
        &fs,
        "/other.css",
        "@import './deep.css';\n.changed{}",
    );
    db.clear_salsa_events();
    let tree = build_import_tree_for_js(&db, app).as_ref().unwrap();
    assert_eq!(
        tree.css_imports,
        [css_import_node(
            "/styles.css",
            vec![css_import_node(
                "/other.css",
                vec![css_import_node("/deep.css", Vec::new())]
            )]
        )]
    );
    assert_eq!(
        class_names(traverse_import_tree_for_classes(&db, app)),
        [
            ("/styles.css", vec!["styles"]),
            ("/other.css", vec!["changed"]),
            ("/deep.css", vec!["deep"]),
        ]
    );
    let events = db.take_salsa_events();
    assert_function_query_was_run(&db, build_import_tree_for_js, app, &events);
    assert_function_query_was_run(&db, traverse_import_tree_for_classes, app, &events);
}

#[test]
fn inherited_queries_recompute_after_transitive_stylesheet_edits() {
    let fs = MemoryFileSystem::default();
    let mut db = transitive_css_db(&fs);
    let leaf = db.module_for_path(Utf8Path::new("/leaf.js")).unwrap();

    let tree = build_import_tree_for_js(&db, leaf).as_ref().unwrap();
    assert!(tree.css_imports.is_empty());
    assert_eq!(tree.parent_components.len(), 1);
    assert_eq!(
        tree.parent_components[0].css_imports,
        [css_import_node(
            "/styles.css",
            vec![css_import_node("/other.css", Vec::new())]
        )]
    );
    assert_eq!(traverse_import_tree_for_classes(&db, leaf).len(), 2);

    db.clear_salsa_events();
    assert!(build_import_tree_for_js(&db, leaf).is_some());
    assert_eq!(traverse_import_tree_for_classes(&db, leaf).len(), 2);
    let events = db.take_salsa_events();
    assert_function_query_was_not_run(&db, build_import_tree_for_js, leaf, &events);
    assert_function_query_was_not_run(&db, traverse_import_tree_for_classes, leaf, &events);

    set_css_source(&mut db, &fs, "/unrelated.css", ".changed{}");
    db.clear_salsa_events();
    assert!(build_import_tree_for_js(&db, leaf).is_some());
    assert_eq!(traverse_import_tree_for_classes(&db, leaf).len(), 2);
    let events = db.take_salsa_events();
    assert_function_query_was_not_run(&db, build_import_tree_for_js, leaf, &events);
    assert_function_query_was_not_run(&db, traverse_import_tree_for_classes, leaf, &events);

    set_css_source(
        &mut db,
        &fs,
        "/other.css",
        "@import './deep.css';\n.changed{}",
    );
    db.clear_salsa_events();
    let tree = build_import_tree_for_js(&db, leaf).as_ref().unwrap();
    assert_eq!(
        tree.parent_components[0].css_imports,
        [css_import_node(
            "/styles.css",
            vec![css_import_node(
                "/other.css",
                vec![css_import_node("/deep.css", Vec::new())]
            )]
        )]
    );
    assert_eq!(
        class_names(traverse_import_tree_for_classes(&db, leaf)),
        [
            ("/styles.css", vec!["styles"]),
            ("/other.css", vec!["changed"]),
            ("/deep.css", vec!["deep"]),
        ]
    );
    let events = db.take_salsa_events();
    assert_function_query_was_run(&db, build_import_tree_for_js, leaf, &events);
    assert_function_query_was_run(&db, traverse_import_tree_for_classes, leaf, &events);
}
