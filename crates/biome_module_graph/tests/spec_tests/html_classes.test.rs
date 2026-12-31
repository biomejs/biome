use biome_fs::{BiomePath, MemoryFileSystem};
use biome_languages::HtmlFileSource;
use biome_languages::css::EmbeddingStyleApplicability;
use biome_module_graph::{
    CssImportNode, ModuleDb, build_import_tree_for_html, traverse_import_tree_for_html_classes,
};
use biome_service::db::WorkspaceDb;
use camino::{Utf8Path, Utf8PathBuf};

use super::support::{add_css_modules, build_html_db};

/// Returns the classes of the import tree of a document made of a `div` and
/// the `styles` elements.
fn classes(path: &str, source: HtmlFileSource, styles: &[&str]) -> (WorkspaceDb, Vec<String>) {
    let text = format!("<div class=\"card\"></div>{}", styles.concat());
    let fs = MemoryFileSystem::default();
    fs.insert(path.into(), text.as_str());
    let db = build_html_db(&fs, &[(path, &text, source)]);
    let module = db.module_for_path(Utf8Path::new(path)).unwrap();
    let classes = traverse_import_tree_for_html_classes(&db, module)
        .iter()
        .flat_map(|step| step.css_classes.values())
        .map(|class| class.text().to_string())
        .collect();
    (db, classes)
}

#[test]
fn test_html_inline_style_classes_are_global() {
    let (db, classes) = classes(
        "/src/index.html",
        HtmlFileSource::html(),
        &["<style>.card{}</style>"],
    );
    let info = db
        .html_module_info_for_path(Utf8Path::new("/src/index.html"))
        .unwrap();
    assert_eq!(
        info.style_classes[0].applicability,
        EmbeddingStyleApplicability::Global
    );
    assert!(classes.contains(&"card".into()));
}

#[test]
fn test_html_self_closing_element_class_references_are_collected() {
    let source = "<img class=\"hero\"/><input class=\"field\"/><br class=\"spacer\"/>";
    let fs = MemoryFileSystem::default();
    fs.insert("/src/index.html".into(), source);
    let db = build_html_db(&fs, &[("/src/index.html", source, HtmlFileSource::html())]);
    let info = db
        .html_module_info_for_path(Utf8Path::new("/src/index.html"))
        .unwrap();
    assert!(["hero", "field", "spacer"].into_iter().all(|name| {
        info.referenced_classes
            .iter()
            .any(|class| class.matches(name))
    }));
}

#[test]
fn test_vue_unscoped_style_classes_are_global() {
    let (db, classes) = classes(
        "/src/Comp.vue",
        HtmlFileSource::vue(),
        &["<style>.card{}</style>"],
    );
    assert_eq!(
        db.html_module_info_for_path(Utf8Path::new("/src/Comp.vue"))
            .unwrap()
            .style_classes[0]
            .applicability,
        EmbeddingStyleApplicability::Global
    );
    assert!(classes.contains(&"card".into()));
}

#[test]
fn test_vue_scoped_style_classes_are_local_and_hidden() {
    let (db, classes) = classes(
        "/src/Scoped.vue",
        HtmlFileSource::vue(),
        &["<style scoped>.alpha{}</style>"],
    );
    assert_eq!(
        db.html_module_info_for_path(Utf8Path::new("/src/Scoped.vue"))
            .unwrap()
            .style_classes[0]
            .applicability,
        EmbeddingStyleApplicability::Local
    );
    assert!(classes.contains(&"alpha".into()));
}

#[test]
fn test_vue_mixed_scoped_and_unscoped() {
    let (_, classes) = classes(
        "/src/Mixed.vue",
        HtmlFileSource::vue(),
        &[
            "<style>.global-btn{}</style>",
            "<style scoped>.scoped-card{}</style>",
        ],
    );
    assert!(
        ["global-btn", "scoped-card"]
            .into_iter()
            .all(|name| classes.contains(&name.into()))
    );
}

#[test]
fn test_astro_local_style_classes_are_hidden() {
    let (db, classes) = classes(
        "/src/Page.astro",
        HtmlFileSource::astro(),
        &["<style>.hero{}</style>"],
    );
    assert_eq!(
        db.html_module_info_for_path(Utf8Path::new("/src/Page.astro"))
            .unwrap()
            .style_classes[0]
            .applicability,
        EmbeddingStyleApplicability::Local
    );
    assert!(classes.contains(&"hero".into()));
}

#[test]
fn test_astro_global_style_classes_are_visible() {
    let (_, classes) = classes(
        "/src/Layout.astro",
        HtmlFileSource::astro(),
        &["<style is:global>.wrapper{}</style>"],
    );
    assert!(classes.contains(&"wrapper".into()));
}

#[test]
fn test_svelte_local_style_classes_are_hidden() {
    let (db, classes) = classes(
        "/src/Button.svelte",
        HtmlFileSource::svelte(),
        &["<style>.btn{}</style>"],
    );
    assert_eq!(
        db.html_module_info_for_path(Utf8Path::new("/src/Button.svelte"))
            .unwrap()
            .style_classes[0]
            .applicability,
        EmbeddingStyleApplicability::Local
    );
    assert!(classes.contains(&"btn".into()));
}

#[test]
fn test_svelte_global_pseudo_class_is_visible() {
    let (db, classes) = classes(
        "/src/Global.svelte",
        HtmlFileSource::svelte(),
        &["<style>:global(.prose){}</style>"],
    );
    assert_eq!(
        db.html_module_info_for_path(Utf8Path::new("/src/Global.svelte"))
            .unwrap()
            .style_classes
            .iter()
            .find(|class| class.name.text() == "prose")
            .unwrap()
            .applicability,
        EmbeddingStyleApplicability::Global
    );
    assert!(classes.contains(&"prose".into()));
}

#[test]
fn test_html_import_tree_nests_imported_stylesheets() {
    let fs = MemoryFileSystem::default();
    fs.insert("/src/styles.css".into(), "@import './other.css';");
    fs.insert("/src/other.css".into(), ".other {}");
    let mut db = build_html_db(
        &fs,
        &[(
            "/src/index.html",
            "<link rel=\"stylesheet\" href=\"./styles.css\" />",
            HtmlFileSource::html(),
        )],
    );
    add_css_modules(
        &mut db,
        &fs,
        &[
            BiomePath::new("/src/styles.css"),
            BiomePath::new("/src/other.css"),
        ],
    );

    let module = db
        .module_for_path(Utf8Path::new("/src/index.html"))
        .unwrap();
    let tree = build_import_tree_for_html(&db, module).as_ref().unwrap();
    assert_eq!(
        tree.css_imports,
        [CssImportNode {
            path: Utf8PathBuf::from("/src/styles.css"),
            imports: vec![CssImportNode {
                path: Utf8PathBuf::from("/src/other.css"),
                imports: Vec::new(),
            }],
        }]
    );
}
