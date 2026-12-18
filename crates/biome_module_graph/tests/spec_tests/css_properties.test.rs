use biome_db::testing::function_query_will_execute_count_by_name;
use biome_db::{Db, Source};
use biome_fs::{BiomePath, MemoryFileSystem};
use biome_languages::DocumentFileSource;
use biome_languages::css::CssFileSource;
use biome_module_graph::{
    CssPropertyDefinition, ModuleDb, ModuleInfo, SymbolFromModuleInfo, css_property_definitions,
    is_css_property_declared,
};
use biome_rowan::TextSize;
use biome_service::db::WorkspaceDb;
use camino::{Utf8Path, Utf8PathBuf};

use super::TestModuleDb;
use super::support::{
    TestFs, add_css_modules, add_js_modules, build_css_db, build_module_db_via_workspace,
};

const PROPERTY: &str =
    "@property --value { syntax: '<color>'; inherits: true; initial-value: red; }";

/// Returns the definitions of `--value` that `module` sees, and checks that
/// [is_css_property_declared] agrees with them.
fn checked_definitions(db: &dyn ModuleDb, module: ModuleInfo) -> &[CssPropertyDefinition] {
    let property = SymbolFromModuleInfo::new(db, "--value", module);
    let definitions = css_property_definitions(db, property);
    assert_eq!(
        is_css_property_declared(db, property),
        !definitions.is_empty(),
        "is_css_property_declared disagrees with the definitions seen by {}",
        module.path(db)
    );
    definitions
}

fn definition_paths(db: &dyn ModuleDb, module: ModuleInfo) -> Vec<String> {
    checked_definitions(db, module)
        .iter()
        .map(|definition| definition.module_path.as_str().replace('\\', "/"))
        .collect()
}

fn definitions(files: &[(&str, &str)], path: &str) -> Vec<String> {
    let (_, db) = build_css_db(files);
    let module = db.module_for_path(Utf8Path::new(path)).unwrap();
    definition_paths(&db, module)
}

fn workspace_definitions(files: &[(&str, &str)], path: &str) -> Vec<String> {
    let db = build_module_db_via_workspace(files);
    let module = db.module_for_path(Utf8Path::new(path)).unwrap();
    definition_paths(&db, module)
}

#[test]
fn css_property_query_uses_last_local_definition() {
    let (_, db) = build_css_db(&[(
        "/value.css",
        &format!(
            "{PROPERTY}\n@property --value {{ syntax: '<length>'; inherits: true; initial-value: 0px; }}"
        ),
    )]);
    let module = db.module_for_path(Utf8Path::new("/value.css")).unwrap();
    assert_eq!(checked_definitions(&db, module).len(), 1);
}

#[test]
fn css_property_query_sees_sibling_imports_regardless_of_order() {
    assert_eq!(
        definitions(
            &[
                ("/theme.css", PROPERTY),
                ("/leaf.css", ".leaf{}"),
                ("/parent.css", "@import 'theme.css'; @import 'leaf.css';")
            ],
            "/leaf.css"
        ),
        ["/theme.css"]
    );
    assert_eq!(
        definitions(
            &[
                ("/theme.css", PROPERTY),
                ("/leaf.css", ".leaf{}"),
                ("/parent.css", "@import 'leaf.css'; @import 'theme.css';")
            ],
            "/leaf.css"
        ),
        ["/theme.css"]
    );
}

#[test]
fn css_property_query_preserves_parent_branches() {
    let mut found = definitions(
        &[
            ("/leaf.css", ".leaf{}"),
            ("/first.css", &format!("@import 'leaf.css';{PROPERTY}")),
            ("/second.css", &format!("@import 'leaf.css';{PROPERTY}")),
        ],
        "/leaf.css",
    );
    found.sort();
    assert_eq!(found, ["/first.css", "/second.css"]);
}

#[test]
fn css_property_query_stops_each_branch_at_nearest_parent() {
    assert_eq!(
        definitions(
            &[
                ("/leaf.css", ".leaf{}"),
                ("/theme.css", &format!("@import 'leaf.css';{PROPERTY}")),
                ("/app.css", &format!("@import 'theme.css';{PROPERTY}"))
            ],
            "/leaf.css"
        ),
        ["/theme.css"]
    );
}

#[test]
fn css_property_query_continues_through_empty_parents() {
    assert_eq!(
        definitions(
            &[
                ("/leaf.css", ".leaf{}"),
                ("/theme.css", "@import 'leaf.css';"),
                ("/app.css", &format!("@import 'theme.css';{PROPERTY}"))
            ],
            "/leaf.css"
        ),
        ["/app.css"]
    );
}

#[test]
fn css_property_query_sees_declarations_through_any_root_of_a_shared_chain() {
    let files = [
        ("/first.css", "@import 'theme.css'; @import 'chain-0.css';"),
        ("/second.css", "@import 'chain-0.css';"),
        ("/theme.css", PROPERTY),
        ("/chain-0.css", "@import 'chain-1.css';"),
        ("/chain-1.css", "@import 'chain-2.css';"),
        ("/chain-2.css", ".leaf{}"),
        ("/unrelated.css", "@import 'unrelated-leaf.css';"),
        ("/unrelated-leaf.css", ".leaf{}"),
    ];
    assert_eq!(definitions(&files, "/chain-2.css"), ["/theme.css"]);
    assert!(definitions(&files, "/unrelated-leaf.css").is_empty());
}

#[test]
fn css_property_query_deduplicates_diamonds_and_stops_cycles() {
    assert_eq!(
        definitions(
            &[
                ("/leaf.css", ".leaf{}"),
                ("/left.css", "@import 'leaf.css';"),
                ("/right.css", "@import 'leaf.css';"),
                (
                    "/root.css",
                    &format!("@import 'left.css';@import 'right.css';{PROPERTY}")
                )
            ],
            "/leaf.css"
        ),
        ["/root.css"]
    );
    assert!(
        definitions(
            &[
                ("/leaf.css", ".leaf{}"),
                ("/left.css", "@import 'leaf.css';@import 'right.css';"),
                ("/right.css", "@import 'left.css';")
            ],
            "/leaf.css"
        )
        .is_empty()
    );
}

#[test]
fn css_property_query_does_not_cache_branch_specific_empty_results() {
    assert_eq!(
        definitions(
            &[
                ("/leaf.css", ".leaf{}"),
                ("/definition.css", PROPERTY),
                ("/right.css", "@import 'leaf.css';"),
                ("/left.css", "@import 'leaf.css';@import 'definition.css';"),
                ("/join.css", "@import 'right.css';@import 'left.css';"),
                ("/root.css", "@import 'left.css';@import 'join.css';")
            ],
            "/leaf.css"
        ),
        ["/definition.css"]
    );
}

#[test]
fn css_property_query_preserves_branch_specific_continuations() {
    assert_eq!(
        definitions(
            &[
                ("/leaf.css", ".leaf{}"),
                ("/definition.css", PROPERTY),
                ("/b.css", "@import 'leaf.css';"),
                (
                    "/a.css",
                    "@import 'leaf.css';@import 'definition.css';@import 'y.css';"
                ),
                ("/x.css", "@import 'b.css';@import 'a.css';"),
                ("/y.css", "@import 'x.css';")
            ],
            "/leaf.css"
        ),
        ["/definition.css"]
    );
}

#[test]
fn css_property_query_reaches_html_importer_through_global_import_after_scoped_import() {
    // `Parent.vue` imports one stylesheet into scoped styles and links the
    // other, and swapping them makes the result independent of their order.
    for (scoped, global) in [("a.css", "b.css"), ("b.css", "a.css")] {
        let parent = format!(
            "<style>{PROPERTY}</style><style scoped>@import './{scoped}';</style><link rel='stylesheet' href='./{global}'>"
        );
        assert_eq!(
            workspace_definitions(
                &[
                    ("/leaf.css", ".leaf{}"),
                    ("/a.css", "@import 'leaf.css';"),
                    ("/b.css", "@import 'leaf.css';"),
                    ("/Parent.vue", &parent),
                ],
                "/leaf.css"
            ),
            ["/Parent.vue"],
            "{scoped} is imported into scoped styles"
        );
    }
}

#[test]
fn css_property_query_reads_stylesheets_imported_into_scoped_styles() {
    let files = [
        (
            "/Parent.vue",
            "<script>import Child from './Child.vue';</script><style scoped>@import './a.css';</style><Child />",
        ),
        ("/Child.vue", "<div></div>"),
        ("/a.css", "@import 'theme.css';"),
        ("/theme.css", PROPERTY),
    ];
    assert_eq!(workspace_definitions(&files, "/Parent.vue"), ["/theme.css"]);
    assert!(workspace_definitions(&files, "/Child.vue").is_empty());
}

#[test]
fn css_property_queries_agree_for_every_name_and_module() {
    let files = [
        ("/main.js", "import './App.vue'; import './tokens.css';"),
        (
            "/tokens.css",
            "@import 'colors.css'; :root { --spacing: 1px; --\\61 ccent: red; }",
        ),
        (
            "/colors.css",
            "@property --color { syntax: '*'; inherits: true; }",
        ),
        (
            "/App.vue",
            "<script>import Card from './Card.vue';</script><style>:root { --app: red; }</style><style scoped>.local { --scoped: red; }</style><Card />",
        ),
        (
            "/Card.vue",
            "<script>import './card.css';</script><style scoped>@import './scoped.css';</style><div></div>",
        ),
        ("/card.css", ".card { color: var(--color); }"),
        ("/scoped.css", ":root { --only-in-card: red; }"),
        (
            "/Island.astro",
            "<style is:global define:vars={{ ...dynamic }}></style><link rel='stylesheet' href='./island.css'>",
        ),
        ("/island.css", ".island {}"),
        ("/unrelated.css", ":root { --unrelated: red; }"),
    ];
    let db = build_module_db_via_workspace(&files);
    let names = [
        "--spacing",
        "--accent",
        "--\\61 ccent",
        "--color",
        "--app",
        "--scoped",
        "--only-in-card",
        "--unrelated",
        "--anything",
        "accent",
    ];
    let mut declared = Vec::new();
    for (path, _) in files {
        let module = db.module_for_path(Utf8Path::new(path)).unwrap();
        let mut declared_names = Vec::new();
        for name in names {
            let property = SymbolFromModuleInfo::new(&db, name, module);
            let is_declared = is_css_property_declared(&db, property);
            assert_eq!(
                is_declared,
                !css_property_definitions(&db, property).is_empty(),
                "{name} in {path}"
            );
            if is_declared {
                declared_names.push(name);
            }
        }
        declared.push(format!("{path}: {}", declared_names.join(" ")));
    }
    assert_eq!(
        declared,
        [
            r"/main.js: --spacing --accent --\61 ccent --color --app",
            r"/tokens.css: --spacing --accent --\61 ccent --color --app",
            r"/colors.css: --spacing --accent --\61 ccent --color --app",
            r"/App.vue: --spacing --accent --\61 ccent --color --app --scoped",
            r"/Card.vue: --spacing --accent --\61 ccent --color --app --only-in-card",
            r"/card.css: --spacing --accent --\61 ccent --color --app",
            r"/scoped.css: --only-in-card",
            r"/Island.astro: --spacing --accent --\61 ccent --color --app --scoped --only-in-card --unrelated --anything",
            r"/island.css: --spacing --accent --\61 ccent --color --app --scoped --only-in-card --unrelated --anything",
            r"/unrelated.css: --unrelated",
        ]
    );
}

/// Builds `layers` layers of `width` stylesheets between `/leaf.css` and
/// `/app.css`, which declares `--value`. Each stylesheet imports every
/// stylesheet of the layer below, so `width ^ layers` chains lead to the leaf.
fn layered_stylesheets(layers: usize, width: usize) -> (TestModuleDb, Vec<ModuleInfo>) {
    let fs = MemoryFileSystem::default();
    fs.insert("/leaf.css".into(), ".leaf{}");
    let mut paths = vec!["/leaf.css".to_string()];
    let mut imports = "@import './leaf.css';".to_string();
    for layer in 0..layers {
        let layer_paths: Vec<_> = (0..width)
            .map(|index| format!("/layer-{layer}-{index}.css"))
            .collect();
        for path in &layer_paths {
            fs.insert(path.as_str().into(), imports.as_str());
        }
        imports = layer_paths
            .iter()
            .map(|path| format!("@import '.{path}';"))
            .collect();
        paths.extend(layer_paths);
    }
    fs.insert("/app.css".into(), format!("{imports}{PROPERTY}"));
    paths.push("/app.css".to_string());

    let mut db = TestModuleDb::with_fs(&fs);
    for path in &paths {
        db.insert_css_module(path);
    }
    let modules = paths
        .iter()
        .map(|path| db.module_for_path(Utf8Path::new(path)).unwrap())
        .collect();
    (db, modules)
}

#[test]
fn css_property_declarations_are_indexed_once_for_every_name_and_module() {
    let (db, modules) = layered_stylesheets(6, 3);
    db.take_module_enumeration_count();
    db.take_module_lookup_count();

    for name in ["--value", "--missing", "--other"] {
        for module in &modules {
            assert_eq!(
                is_css_property_declared(&db, SymbolFromModuleInfo::new(&db, name, *module)),
                name == "--value",
                "{name} in {}",
                module.path(&db)
            );
        }
    }

    // Both indexes read one enumeration of the modules, and no query looks a
    // module up by its path.
    assert_eq!(db.take_module_lookup_count(), 0);
    assert_eq!(db.take_module_enumeration_count(), 1);
}

#[test]
fn css_property_index_is_recomputed_only_for_import_edits() {
    let fs = MemoryFileSystem::default();
    fs.insert("/theme.css".into(), ":root { --value: red; }");
    fs.insert("/leaf.css".into(), ".leaf{}");
    fs.insert(
        "/app.css".into(),
        "@import './theme.css'; @import './leaf.css';",
    );
    let mut db = TestModuleDb::with_fs(&fs);
    for path in ["/theme.css", "/leaf.css", "/app.css"] {
        db.insert_css_module(path);
    }
    let leaf = db.module_for_path(Utf8Path::new("/leaf.css")).unwrap();
    let is_declared = |db: &TestModuleDb| {
        is_css_property_declared(db, SymbolFromModuleInfo::new(db, "--value", leaf))
    };
    // Returns how many times the import index and the declarer index ran.
    let execution_counts = |db: &TestModuleDb| {
        let events = db.take_salsa_events();
        (
            function_query_will_execute_count_by_name(db, "css_property_index", &events),
            function_query_will_execute_count_by_name(db, "css_property_declarers", &events),
        )
    };
    // Edits a file the way the workspace does: it publishes the text, then
    // sets the module kind again, even when the kind is equal.
    let edit = |db: &mut TestModuleDb, path: &str, text: &str| {
        db.fs.insert(path.into(), text);
        let source = db.files[Utf8Path::new(path)];
        salsa::Setter::to(source.set_text(db), text.into());
        let module = db.module_for_path(Utf8Path::new(path)).unwrap();
        let kind = super::resolve_css_module_kind_for_test(&db.fs, path);
        salsa::Setter::to(module.set_kind(db), kind);
    };
    assert!(is_declared(&db));

    edit(&mut db, "/theme.css", ":root { --value: blue; }");
    db.clear_salsa_events();
    assert!(is_declared(&db));
    assert_eq!(execution_counts(&db), (0, 0), "edit of a declared value");

    edit(&mut db, "/theme.css", ":root { --other: blue; }");
    db.clear_salsa_events();
    assert!(!is_declared(&db));
    assert_eq!(execution_counts(&db), (0, 1), "edit of a declared name");

    edit(&mut db, "/theme.css", ":root { --value: blue; }");
    assert!(is_declared(&db));
    edit(&mut db, "/app.css", "@import './leaf.css';");
    db.clear_salsa_events();
    assert!(!is_declared(&db));
    assert_eq!(execution_counts(&db), (1, 0), "edit of an import");
}

#[test]
fn css_property_queries_read_sources_published_after_their_modules() {
    let fs = MemoryFileSystem::default();
    let files = [
        ("/theme.css", ":root { --value: red; }"),
        ("/leaf.css", ".leaf{}"),
        ("/app.css", "@import './theme.css'; @import './leaf.css';"),
        ("/other.css", ".other{}"),
    ];
    for (path, text) in files {
        fs.insert(path.into(), text);
    }
    let mut db = WorkspaceDb::new(fs.share());
    let paths = ["/theme.css", "/leaf.css", "/app.css"].map(BiomePath::new);
    add_css_modules(&mut db, &fs, &paths);
    let source_index = db.insert_source(DocumentFileSource::Css(CssFileSource::css()));
    let publish = |db: &mut WorkspaceDb, (path, text): (&str, &str)| {
        let source = Source::new(&*db, Utf8PathBuf::from(path), text.into(), source_index);
        db.insert_file(Utf8Path::new(path), source);
    };
    publish(&mut db, files[1]);
    publish(&mut db, files[2]);
    let leaf = db.module_for_path(Utf8Path::new("/leaf.css")).unwrap();
    assert!(checked_definitions(&db, leaf).is_empty());

    // Publishing a source doesn't change the modules, but adding a module
    // does.
    publish(&mut db, files[0]);
    add_css_modules(&mut db, &fs, &[BiomePath::new("/other.css")]);
    assert!(!checked_definitions(&db, leaf).is_empty());
}

#[test]
fn css_property_query_reads_the_current_semantic_model() {
    let (_, mut db) = build_css_db(&[("/value.css", PROPERTY)]);
    let module = db.module_for_path(Utf8Path::new("/value.css")).unwrap();
    assert!(!checked_definitions(&db, module).is_empty());
    let parsed = db
        .parsed_source_for_path(Utf8Path::new("/value.css"))
        .unwrap();
    salsa::Setter::to(parsed.set_text(&mut db), ".value{}".into());
    assert!(checked_definitions(&db, module).is_empty());
}

fn js_definitions(js: &str, target: &str) -> Vec<String> {
    let (fs, mut db) = build_css_db(&[("/theme.css", PROPERTY)]);
    let app_path =
        if js.contains("import type") || js.contains("export type") || js.contains("{ type") {
            "/app.ts"
        } else {
            "/app.js"
        };
    fs.insert(app_path.into(), js);
    fs.insert("/component.js".into(), "export const component=true;");
    add_js_modules(
        &mut db,
        &fs,
        &[BiomePath::new(app_path), BiomePath::new("/component.js")],
        false,
    );
    let target = if target == "/app.js" {
        app_path
    } else {
        target
    };
    let module = db.module_for_path(Utf8Path::new(target)).unwrap();
    definition_paths(&db, module)
}

#[test]
fn css_property_query_skips_non_css_sibling_imports() {
    assert!(js_definitions("import './component.js';", "/component.js").is_empty());
}
#[test]
fn css_property_query_reads_stylesheets_imported_by_js() {
    assert_eq!(
        js_definitions("import './theme.css';", "/app.js"),
        ["/theme.css"]
    );
    assert_eq!(
        js_definitions("import('./theme.css');", "/app.js"),
        ["/theme.css"]
    );
}
#[test]
fn css_property_query_preserves_js_import_order() {
    assert_eq!(
        js_definitions(
            "import './theme.css'; import './component.js';",
            "/component.js"
        ),
        ["/theme.css"]
    );
}
#[test]
fn css_property_query_ignores_type_only_js_imports() {
    assert!(js_definitions("import type { Theme } from './theme.css';", "/app.js").is_empty());
}
#[test]
fn css_property_query_traverses_js_importers() {
    assert_eq!(
        js_definitions(
            "import './theme.css'; import './component.js';",
            "/component.js"
        ),
        ["/theme.css"]
    );
    assert_eq!(
        js_definitions(
            "import './component.js'; import './theme.css';",
            "/component.js"
        ),
        ["/theme.css"]
    );
}

#[test]
fn css_property_query_reads_html_like_embedded_styles() {
    for path in [
        "/index.html",
        "/Component.vue",
        "/Component.svelte",
        "/Component.astro",
    ] {
        assert_eq!(
            workspace_definitions(&[(path, &format!("<style>{PROPERTY}</style>"))], path),
            [path]
        );
    }
}

#[test]
fn css_property_query_does_not_treat_html_style_attributes_as_module_definitions() {
    assert!(
        workspace_definitions(
            &[("/index.html", "<div style='--value: red'></div>")],
            "/index.html"
        )
        .is_empty()
    );
}

#[test]
fn css_property_query_ignores_type_only_component_imports() {
    assert!(
        workspace_definitions(
            &[
                (
                    "/Parent.vue",
                    "<script setup lang='ts'>import './theme.css'; import { type Child } from './Child.vue';</script>"
                ),
                ("/Child.vue", "<div></div>"),
                ("/theme.css", PROPERTY),
            ],
            "/Child.vue"
        )
        .is_empty()
    );
    for export in [
        "export type { Child } from './Child.vue';",
        "export { type Child } from './Child.vue';",
        "export type * from './Child.vue';",
    ] {
        let parent = format!("<script setup lang='ts'>import './theme.css'; {export}</script>");
        assert!(
            workspace_definitions(
                &[
                    ("/Parent.vue", &parent),
                    ("/Child.vue", "<div></div>"),
                    ("/theme.css", PROPERTY),
                ],
                "/Child.vue"
            )
            .is_empty()
        );
    }
    assert_eq!(
        workspace_definitions(
            &[
                (
                    "/Parent.vue",
                    "<script setup lang='ts'>import './theme.css'; export { type Props, Child } from './Child.vue';</script>"
                ),
                ("/Child.vue", "<div></div>"),
                ("/theme.css", PROPERTY),
            ],
            "/Child.vue"
        ),
        ["/theme.css"]
    );
}

#[test]
fn css_property_query_ignores_type_only_js_reexports() {
    for export in [
        "export type { component } from './component.js';",
        "export { type component } from './component.js';",
        "export type * from './component.js';",
    ] {
        assert!(
            js_definitions(&format!("import './theme.css'; {export}"), "/component.js").is_empty()
        );
    }
    assert_eq!(
        js_definitions(
            "import './theme.css'; export { type Props, component } from './component.js';",
            "/component.js"
        ),
        ["/theme.css"]
    );
}

#[test]
fn css_property_query_exposes_property_registrations_from_scoped_styles() {
    assert_eq!(
        workspace_definitions(
            &[
                (
                    "/Parent.svelte",
                    &format!(
                        "<script>import Child from './Child.svelte';</script><style>{PROPERTY}</style><Child />"
                    )
                ),
                ("/Child.svelte", "<div></div>"),
            ],
            "/Child.svelte"
        ),
        ["/Parent.svelte"]
    );
}

#[test]
fn css_property_query_reads_global_styles_from_imported_components() {
    assert_eq!(
        workspace_definitions(
            &[
                (
                    "/Parent.vue",
                    "<script>import Child from './Child.vue';</script><Child />"
                ),
                (
                    "/Child.vue",
                    "<style>:root { --value: red; }</style><template><div /></template>"
                ),
            ],
            "/Parent.vue"
        ),
        ["/Child.vue"]
    );
}

#[test]
fn css_property_query_does_not_expose_mixed_global_selectors() {
    assert!(
        workspace_definitions(
            &[
                (
                    "/Parent.svelte",
                    "<script>import Child from './Child.svelte';</script><style>:global(.theme) .local { --value: red; }</style><Child />"
                ),
                ("/Child.svelte", "<div></div>"),
            ],
            "/Child.svelte"
        )
        .is_empty()
    );
    assert!(
        workspace_definitions(
            &[
                (
                    "/Parent.svelte",
                    "<script>import Child from './Child.svelte';</script><style>.local { :global(:root) { --value: red; } }</style><Child />"
                ),
                ("/Child.svelte", "<div></div>"),
            ],
            "/Child.svelte"
        )
        .is_empty()
    );
    assert!(
        workspace_definitions(
            &[
                (
                    "/Parent.svelte",
                    "<script>import Child from './Child.svelte';</script><style>:not(:global(.theme)) { --value: red; }</style><Child />"
                ),
                ("/Child.svelte", "<div></div>"),
            ],
            "/Child.svelte"
        )
        .is_empty()
    );
}
#[test]
fn css_property_query_tracks_html_style_offsets() {
    assert_eq!(
        workspace_definitions(
            &[("/index.html", &format!("<style>{PROPERTY}</style>"))],
            "/index.html"
        ),
        ["/index.html"]
    );
}
#[test]
fn css_property_query_ignores_html_script_snippets() {
    assert_eq!(
        workspace_definitions(
            &[(
                "/index.html",
                &format!("<style>{PROPERTY}</style><script>const x=1;</script>")
            )],
            "/index.html"
        ),
        ["/index.html"]
    );
}
#[test]
fn css_property_query_tracks_html_style_parse_changes() {
    assert!(
        workspace_definitions(&[("/index.html", "<style>.value{}</style>")], "/index.html")
            .is_empty()
    );
}
#[test]
fn css_property_query_uses_last_html_style_definition() {
    assert_eq!(
        workspace_definitions(
            &[(
                "/index.html",
                &format!("<style>{PROPERTY}</style><style>{PROPERTY}</style>")
            )],
            "/index.html"
        ),
        ["/index.html"]
    );
}

#[test]
fn css_property_query_uses_last_definition_from_imported_html_like_module() {
    let child = format!("<style>{PROPERTY}</style><style>{PROPERTY}</style>");
    let db = build_module_db_via_workspace(&[
        (
            "/Parent.vue",
            "<script>import Child from './Child.vue';</script><Child />",
        ),
        ("/Child.vue", &child),
    ]);
    let module = db.module_for_path(Utf8Path::new("/Parent.vue")).unwrap();
    let definitions = checked_definitions(&db, module);

    assert_eq!(definitions.len(), 1);
    assert_eq!(definitions[0].module_path, Utf8Path::new("/Child.vue"));
    assert_eq!(
        definitions[0].range.start(),
        TextSize::from((child.rfind(PROPERTY).unwrap() + 1) as u32)
    );
}
#[test]
fn css_property_query_only_exposes_global_html_importer_styles() {
    assert_eq!(
        workspace_definitions(
            &[
                (
                    "/Global.vue",
                    &format!("<style>{PROPERTY}</style><link rel='stylesheet' href='./leaf.css'>")
                ),
                ("/leaf.css", ".leaf{}")
            ],
            "/leaf.css"
        ),
        ["/Global.vue"]
    );
    assert!(
        workspace_definitions(
            &[
                (
                    "/Local.vue",
                    "<style scoped>:root { --value: red; }</style><link rel='stylesheet' href='./leaf.css'>"
                ),
                ("/leaf.css", ".leaf{}")
            ],
            "/leaf.css"
        )
        .is_empty()
    );
}

#[test]
fn css_property_query_treats_open_astro_define_vars_as_definitions() {
    assert_eq!(
        workspace_definitions(
            &[(
                "/Component.astro",
                "<style define:vars={{ ...dynamic }}></style><style>.card {}</style>"
            )],
            "/Component.astro"
        ),
        ["/Component.astro"]
    );
    assert!(
        workspace_definitions(
            &[(
                "/Component.astro",
                "<style define:vars={{ foreground }}></style><style>.card {}</style>"
            )],
            "/Component.astro"
        )
        .is_empty()
    );
    assert_eq!(
        workspace_definitions(
            &[
                (
                    "/Global.astro",
                    "<style is:global define:vars={{ ...dynamic }}></style><link rel='stylesheet' href='./leaf.css'>"
                ),
                ("/leaf.css", ".leaf{}")
            ],
            "/leaf.css"
        ),
        ["/Global.astro"]
    );
    assert!(
        workspace_definitions(
            &[
                (
                    "/Local.astro",
                    "<style define:vars={{ ...dynamic }}></style><link rel='stylesheet' href='./leaf.css'>"
                ),
                ("/leaf.css", ".leaf{}")
            ],
            "/leaf.css"
        )
        .is_empty()
    );
}

#[test]
fn css_property_query_follows_stylesheets_linked_from_html() {
    assert_eq!(
        workspace_definitions(
            &[
                ("/index.html", "<link rel='stylesheet' href='./theme.css'>"),
                ("/theme.css", PROPERTY)
            ],
            "/index.html"
        ),
        ["/theme.css"]
    );
}
#[test]
fn css_property_query_follows_stylesheets_imported_from_html_scripts() {
    assert_eq!(
        workspace_definitions(
            &[
                ("/index.html", "<script>import './theme.css';</script>"),
                ("/theme.css", PROPERTY)
            ],
            "/index.html"
        ),
        ["/theme.css"]
    );
}
#[test]
fn css_property_query_preserves_html_script_import_order() {
    assert_eq!(
        workspace_definitions(
            &[
                (
                    "/index.html",
                    "<script>import './first.css'; import './second.css';</script>"
                ),
                ("/first.css", PROPERTY),
                ("/second.css", PROPERTY)
            ],
            "/index.html"
        ),
        ["/second.css"]
    );
}

#[test]
fn css_imports_preserve_duplicate_occurrences() {
    let (_, db) = build_css_db(&[
        ("/theme.css", ""),
        ("/leaf.css", ""),
        (
            "/parent.css",
            "@import 'theme.css';@import 'leaf.css';@import 'theme.css';",
        ),
    ]);
    assert_eq!(
        db.css_module_info_for_path(Utf8Path::new("/parent.css"))
            .unwrap()
            .imports
            .len(),
        3
    );
}
