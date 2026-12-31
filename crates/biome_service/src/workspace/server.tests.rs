use super::*;
use crate::db::FileViews;
#[cfg(feature = "module_graph")]
use crate::module_graph::ModuleInfo;
use crate::projects::ProjectInput;
#[cfg(feature = "module_graph")]
use crate::scanner::WorkspaceWatcherBridge;
use crate::test_utils::setup_workspace_and_open_project;
use biome_analyze::RuleCategoriesBuilder;
use biome_configuration::{
    FilesConfiguration, FormatterConfiguration, HtmlConfiguration, JsConfiguration,
    OverrideFilesConfiguration, OverrideFormatterConfiguration, OverrideGlobs, OverridePattern,
    Overrides,
    analyzer::AnalyzerSelector,
    javascript::{JsFormatterConfiguration, JsParserConfiguration, JsResolverConfiguration},
    json::{JsonConfiguration, JsonFormatterConfiguration},
    max_size::MaxSize,
    vcs::{VcsClientKind, VcsConfiguration},
};
use biome_css_syntax::CssLanguage;
use biome_formatter::{IndentStyle, IndentWidth, LineWidth, QuoteStyle};
use biome_fs::MemoryFileSystem;
use biome_js_syntax::{JsLanguage, JsSyntaxNode};
use biome_json_formatter::context::TrailingCommas;
use biome_languages::css::CssEmbeddingKind;
use biome_rowan::{TextRange, TextSize};
use camino::Utf8Path;
use salsa::plumbing::{AsId, ZalsaDatabase};
use std::num::NonZeroU64;
use std::panic::AssertUnwindSafe;
use std::str::FromStr;
use std::time::{Duration, Instant};

fn wait_until(timeout: Duration, mut predicate: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + timeout;
    while !predicate() {
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::yield_now();
    }
    true
}

/// Returns the bridge through which the watcher reports filesystem changes.
#[cfg(feature = "module_graph")]
fn watcher(workspace: &LocalWorkspace) -> ScannerWatcherBridge<'_, LocalWorkspace> {
    ScannerWatcherBridge::new((&workspace.server.scanner, workspace))
}

#[cfg(feature = "module_graph")]
#[test]
fn tsconfig_change_reresolves_existing_importers() {
    let fs = Arc::new(MemoryFileSystem::default());
    fs.insert("/project/package.json".into(), br#"{"name":"project"}"#);
    fs.insert(
        "/project/tsconfig.json".into(),
        br#"{"references":[{"path":"../shared/base.json"}]}"#,
    );
    fs.insert(
        "/shared/base.json".into(),
        br#"{"compilerOptions":{"paths":{"@dep":["../project/src/first"]}}}"#,
    );
    fs.insert(
        "/project/src/index.ts".into(),
        b"import { value } from '@dep';",
    );
    fs.insert("/project/src/first.ts".into(), b"export const value = 1;");
    fs.insert("/project/src/second.ts".into(), b"export const value = 2;");
    let (watcher_tx, _) = crossbeam::channel::unbounded();
    let (service_tx, _) = tokio::sync::watch::channel(ServiceNotification::IndexUpdated);
    let mut workspace = LocalWorkspace::new(
        fs.clone(),
        watcher_tx,
        service_tx,
        Arc::new(NoopQueryProvider {}),
        None,
    );
    workspace.db_state = DbState::lsp(workspace.server.fs.clone());
    let OpenProjectResult { project_key } = workspace
        .open_project(OpenProjectParams {
            path: BiomePath::new("/project"),
            open_uninitialized: true,
        })
        .unwrap();
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::TypeAware,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::default())),
            inline_configuration: None,
        })
        .unwrap();
    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new("/shared/base.json"),
            content: FileContent::FromClient {
                content: r#"{"compilerOptions":{"paths":{"@dep":["../project/src/first"]}}}"#
                    .into(),
                version: 1,
            },
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();
    let resolved_import = |db: &WorkspaceDb| {
        let module = db.module_for_path(Utf8Path::new("/project/src/index.ts"))?;
        let ModuleInfoKind::Js(info) = module.kind(db) else {
            return None;
        };
        info.import_paths
            .get("@dep")?
            .resolve_js(db, module)
            .path()
            .as_path()
            .map(Utf8Path::to_path_buf)
    };
    assert_eq!(
        resolved_import(&workspace.get_db()),
        Some(Utf8PathBuf::from("/project/src/first.ts"))
    );

    workspace
        .change_file(ChangeFileParams {
            project_key,
            path: BiomePath::new("/shared/base.json"),
            content: r#"{"compilerOptions":{"paths":{"@dep":["../project/src/second"]}}}"#.into(),
            version: 2,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    assert_eq!(
        resolved_import(&workspace.get_db()),
        Some(Utf8PathBuf::from("/project/src/second.ts"))
    );

    workspace
        .close_file(CloseFileParams {
            project_key,
            path: BiomePath::new("/shared/base.json"),
        })
        .unwrap();

    assert_eq!(
        resolved_import(&workspace.get_db()),
        Some(Utf8PathBuf::from("/project/src/first.ts"))
    );

    fs.insert(
        "/project/tsconfig.json".into(),
        br#"{"compilerOptions":{"paths":{"@dep":["./src/second"]}}}"#,
    );
    watcher(&workspace)
        .index_file(project_key, BiomePath::new("/project/tsconfig.json"))
        .unwrap();

    assert_eq!(
        resolved_import(&workspace.get_db()),
        Some(Utf8PathBuf::from("/project/src/second.ts"))
    );

    fs.remove(Utf8Path::new("/project/tsconfig.json"));
    watcher(&workspace)
        .unload_file(Utf8Path::new("/project/tsconfig.json"), project_key)
        .unwrap();

    assert_eq!(resolved_import(&workspace.get_db()), None);
}

/// Creates an Owned-mode workspace for `project_path` and scans it.
#[cfg(feature = "module_graph")]
fn scanned_lsp_workspace(
    fs: &Arc<MemoryFileSystem>,
    project_path: &str,
) -> (LocalWorkspace, ProjectKey) {
    let (watcher_tx, _) = crossbeam::channel::unbounded();
    let (service_tx, _) = tokio::sync::watch::channel(ServiceNotification::IndexUpdated);
    let mut workspace = LocalWorkspace::new(
        fs.clone(),
        watcher_tx,
        service_tx,
        Arc::new(NoopQueryProvider {}),
        None,
    );
    workspace.db_state = DbState::lsp(workspace.server.fs.clone());
    let OpenProjectResult { project_key } = workspace
        .open_project(OpenProjectParams {
            path: BiomePath::new(project_path),
            open_uninitialized: true,
        })
        .unwrap();
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::TypeAware,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::default())),
            inline_configuration: None,
        })
        .unwrap();
    (workspace, project_key)
}

/// Returns the path `specifier` resolves to when imported by `importer`.
#[cfg(feature = "module_graph")]
fn resolved_import(
    workspace: &LocalWorkspace,
    importer: &str,
    specifier: &str,
) -> Option<Utf8PathBuf> {
    let db = workspace.get_db();
    let module = db.module_for_path(Utf8Path::new(importer))?;
    let ModuleInfoKind::Js(info) = module.kind(&db) else {
        return None;
    };
    info.import_paths
        .get(specifier)?
        .resolve_js(&db, module)
        .path()
        .as_path()
        .map(Utf8Path::to_path_buf)
}

/// Indexes the content on disk of a file that a client has open, and checks
/// that the content of the client stays the content of the file until the
/// client closes it.
#[cfg(feature = "module_graph")]
fn assert_index_keeps_the_open_content(db_state: impl FnOnce(&LocalWorkspace) -> DbState) {
    const PATH: &str = "/project/a.js";
    const DISK_CONTENT: &str = "import 'foo';";
    const CLIENT_CONTENT: &str = "import 'bar';";

    let fs = Arc::new(MemoryFileSystem::default());
    fs.insert(PATH.into(), DISK_CONTENT);
    let (watcher_tx, _) = crossbeam::channel::unbounded();
    let (service_tx, _) = tokio::sync::watch::channel(ServiceNotification::IndexUpdated);
    let mut workspace = LocalWorkspace::new(
        fs,
        watcher_tx,
        service_tx,
        Arc::new(NoopQueryProvider {}),
        None,
    );
    workspace.db_state = db_state(&workspace);
    let OpenProjectResult { project_key } = workspace
        .open_project(OpenProjectParams {
            path: BiomePath::new("/project"),
            open_uninitialized: true,
        })
        .unwrap();
    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(PATH),
            content: FileContent::FromClient {
                content: CLIENT_CONTENT.into(),
                version: 1,
            },
            document_file_source: None,
            persist_node_cache: true,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    watcher(&workspace)
        .index_file(project_key, BiomePath::new(PATH))
        .unwrap();

    let content = || {
        workspace.get_file_content(GetFileContentParams {
            project_key,
            path: BiomePath::new(PATH),
        })
    };
    let parsed_text = || {
        let db = workspace.get_db();
        let parse = workspace.get_parse(Utf8Path::new(PATH)).unwrap();
        parse
            .parsed(&db)
            .syntax::<JsLanguage>()
            .text_with_trivia()
            .to_string()
    };
    let imports = || {
        workspace
            .get_module_graph(GetModuleGraphParams {})
            .unwrap()
            .data
            .get(PATH)
            .and_then(|module| module.as_js_module_info())
            .map(|module| {
                module
                    .static_import_paths
                    .keys()
                    .cloned()
                    .collect::<Vec<_>>()
            })
    };
    assert_eq!(content().unwrap(), CLIENT_CONTENT);
    assert_eq!(parsed_text(), CLIENT_CONTENT);
    assert_eq!(imports(), Some(vec!["bar".to_string()]));

    workspace
        .close_file(CloseFileParams {
            project_key,
            path: BiomePath::new(PATH),
        })
        .unwrap();

    assert_eq!(content().unwrap(), DISK_CONTENT);
    assert_eq!(parsed_text(), DISK_CONTENT);
}

/// Creates an Owned-mode workspace for the project at `/project`, with the
/// given files on disk.
#[cfg(feature = "module_graph")]
fn lsp_workspace(files: &[(&str, &str)]) -> (LocalWorkspace, ProjectKey, Arc<MemoryFileSystem>) {
    let fs = Arc::new(MemoryFileSystem::default());
    for (path, content) in files {
        fs.insert((*path).into(), *content);
    }
    let (watcher_tx, _) = crossbeam::channel::unbounded();
    let (service_tx, _) = tokio::sync::watch::channel(ServiceNotification::IndexUpdated);
    let mut workspace = LocalWorkspace::new(
        fs.clone(),
        watcher_tx,
        service_tx,
        Arc::new(NoopQueryProvider {}),
        None,
    );
    workspace.db_state = DbState::lsp(workspace.server.fs.clone());
    let OpenProjectResult { project_key } = workspace
        .open_project(OpenProjectParams {
            path: BiomePath::new("/project"),
            open_uninitialized: true,
        })
        .unwrap();
    (workspace, project_key, fs)
}

/// Returns the text of the current parse of `path`.
#[cfg(feature = "module_graph")]
fn parsed_text(workspace: &LocalWorkspace, path: &str) -> String {
    let db = workspace.get_db();
    let parse = workspace.get_parse(Utf8Path::new(path)).unwrap();
    parse
        .parsed(&db)
        .syntax::<JsLanguage>()
        .text_with_trivia()
        .to_string()
}

/// Returns the workspace that serves the requests of the client `id`.
#[cfg(feature = "module_graph")]
fn client(workspace: &LocalWorkspace, id: u64) -> WorkspaceServerWithDb<'_> {
    workspace
        .server
        .with_client(&workspace.db_state, ClientId::new(id))
}

/// Opens `path` in `client` with `content`.
#[cfg(feature = "module_graph")]
fn open_in(client: &WorkspaceServerWithDb, project_key: ProjectKey, path: &str, content: &str) {
    client
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(path),
            content: FileContent::FromClient {
                content: content.into(),
                version: 1,
            },
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();
}

/// Returns the content of `path` that `client` reads.
#[cfg(feature = "module_graph")]
fn content_in(client: &WorkspaceServerWithDb, project_key: ProjectKey, path: &str) -> String {
    client
        .get_file_content(GetFileContentParams {
            project_key,
            path: BiomePath::new(path),
        })
        .unwrap()
}

/// Returns the paths that the module of `path` imports.
#[cfg(feature = "module_graph")]
fn imports_of(workspace: &LocalWorkspace, path: &str) -> Option<Vec<String>> {
    workspace
        .get_module_graph(GetModuleGraphParams {})
        .unwrap()
        .data
        .get(path)
        .and_then(|module| module.as_js_module_info())
        .map(|module| module.static_import_paths.keys().cloned().collect())
}

/// Each client reads its own content. The module graph reads the content of
/// the client that opened the file first, until that client closes the file.
#[cfg(feature = "module_graph")]
#[test]
fn clients_keep_their_own_content() {
    const PATH: &str = "/project/a.js";

    let (workspace, project_key, _) = lsp_workspace(&[(PATH, "import 'disk';")]);
    watcher(&workspace)
        .index_file(project_key, BiomePath::new(PATH))
        .unwrap();
    let (first, second) = (client(&workspace, 1), client(&workspace, 2));
    open_in(&first, project_key, PATH, "import 'first';");
    open_in(&second, project_key, PATH, "import 'second';");

    assert_eq!(content_in(&first, project_key, PATH), "import 'first';");
    assert_eq!(content_in(&second, project_key, PATH), "import 'second';");
    assert_eq!(
        imports_of(&workspace, PATH),
        Some(vec!["first".to_string()])
    );

    first
        .close_file(CloseFileParams {
            project_key,
            path: BiomePath::new(PATH),
        })
        .unwrap();
    assert_eq!(content_in(&first, project_key, PATH), "import 'disk';");
    assert_eq!(content_in(&second, project_key, PATH), "import 'second';");
    // Closing the file asks the scanner to index it again.
    watcher(&workspace)
        .index_file(project_key, BiomePath::new(PATH))
        .unwrap();
    assert_eq!(
        imports_of(&workspace, PATH),
        Some(vec!["second".to_string()])
    );

    second
        .close_file(CloseFileParams {
            project_key,
            path: BiomePath::new(PATH),
        })
        .unwrap();
    assert_eq!(content_in(&second, project_key, PATH), "import 'disk';");
}

/// A client that didn't open a file, like the CLI attached to the daemon of an
/// editor, reads the content on disk, and doesn't see the files that only
/// other clients opened.
#[cfg(feature = "module_graph")]
#[test]
fn clients_that_did_not_open_a_file_read_the_disk() {
    const INDEXED: &str = "/project/indexed.js";
    const UNSAVED: &str = "/project/unsaved.js";

    let (workspace, project_key, _) = lsp_workspace(&[(INDEXED, "import 'disk';")]);
    watcher(&workspace)
        .index_file(project_key, BiomePath::new(INDEXED))
        .unwrap();
    let (editor, cli) = (client(&workspace, 1), client(&workspace, 2));
    open_in(&editor, project_key, INDEXED, "import 'editor';");
    open_in(&editor, project_key, UNSAVED, "import 'editor';");

    assert_eq!(content_in(&cli, project_key, INDEXED), "import 'disk';");
    let db = workspace.get_db();
    let parse = cli.get_parse(&BiomePath::new(INDEXED)).unwrap();
    let parsed_text = parse
        .parsed(&db)
        .syntax::<JsLanguage>()
        .text_with_trivia()
        .to_string();
    assert_eq!(parsed_text, "import 'disk';");
    let exists = |client: &WorkspaceServerWithDb, path: &str| {
        client
            .file_exists(FileExistsParams {
                file_path: BiomePath::new(path),
            })
            .unwrap()
    };
    assert!(exists(&cli, INDEXED));
    assert!(!exists(&cli, UNSAVED));
    assert!(exists(&editor, UNSAVED));
}

/// A change from a client that didn't open a file records the content on
/// disk, and leaves the content of the client that has the file open
/// untouched. The CLI attached to a daemon sends such a change after it writes
/// fixes.
#[cfg(feature = "module_graph")]
#[test]
fn change_from_another_client_records_the_disk_content() {
    const PATH: &str = "/project/a.js";

    let (workspace, project_key, _) = lsp_workspace(&[(PATH, "import 'disk';")]);
    watcher(&workspace)
        .index_file(project_key, BiomePath::new(PATH))
        .unwrap();
    let (editor, cli) = (client(&workspace, 1), client(&workspace, 2));
    open_in(&editor, project_key, PATH, "import 'editor';");

    cli.change_file(ChangeFileParams {
        project_key,
        path: BiomePath::new(PATH),
        content: "import 'written';".into(),
        version: 5,
        inline_config: None,
        editor_features: None,
    })
    .unwrap();

    assert_eq!(content_in(&editor, project_key, PATH), "import 'editor';");
    assert_eq!(content_in(&cli, project_key, PATH), "import 'written';");
    assert_eq!(
        imports_of(&workspace, PATH),
        Some(vec!["editor".to_string()])
    );
    // The editor keeps its own version.
    editor
        .change_file(ChangeFileParams {
            project_key,
            path: BiomePath::new(PATH),
            content: "import 'changed';".into(),
            version: 2,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();
    assert_eq!(content_in(&editor, project_key, PATH), "import 'changed';");
}

/// Closing the files of a client also closes the dependencies it opened,
/// which the workspace keeps in the database only.
#[cfg(feature = "module_graph")]
#[test]
fn closing_the_files_of_a_client_closes_its_dependencies() {
    const PATH: &str = "/project/node_modules/dependency/index.d.ts";

    let (workspace, project_key, _) = lsp_workspace(&[]);
    let editor = client(&workspace, 1);
    open_in(
        &editor,
        project_key,
        PATH,
        "export declare const value: number;",
    );
    assert!(
        workspace
            .get_db()
            .get_parsed_source(Utf8Path::new(PATH))
            .is_some()
    );

    editor.close_client_files().unwrap();
    assert!(
        workspace
            .get_db()
            .get_parsed_source(Utf8Path::new(PATH))
            .is_none()
    );
}

/// The analysis of a script reads the embedded content, such as the template
/// of a Vue file, from the view that the client reads.
#[cfg(feature = "module_graph")]
#[test]
fn embedded_content_follows_the_view_of_the_client() {
    const PATH: &str = "/project/App.vue";
    const DISK: &str = "\
<script setup>
import Card from './Card.vue';
</script>
<template><Card /></template>
";
    const EDITOR: &str = "\
<script setup>
import Card from './Card.vue';
</script>
<template><div /></template>
";

    let (workspace, project_key, _) = lsp_workspace(&[(PATH, DISK)]);
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                html: Some(HtmlConfiguration {
                    experimental_full_support_enabled: Some(true.into()),
                    ..Default::default()
                }),
                ..Default::default()
            }))),
            inline_configuration: None,
        })
        .unwrap();
    watcher(&workspace)
        .index_file(project_key, BiomePath::new(PATH))
        .unwrap();
    let (editor, cli) = (client(&workspace, 1), client(&workspace, 2));
    open_in(&editor, project_key, PATH, EDITOR);

    let unused_imports = |client: &WorkspaceServerWithDb| {
        let no_unused_imports =
            AnalyzerSelector::from_str("lint/correctness/noUnusedImports").unwrap();
        client
            .pull_diagnostics(PullDiagnosticsParams {
                project_key,
                path: BiomePath::new(PATH),
                categories: RuleCategoriesBuilder::default().with_lint().build(),
                only: vec![no_unused_imports],
                skip: vec![],
                enabled_rules: vec![no_unused_imports],
                include_code_fix: false,
                inline_config: None,
                max_diagnostics: None,
                diagnostic_level: Severity::Hint,
                enforce_assist: false,
            })
            .unwrap()
            .diagnostics
            .len()
    };
    assert_eq!(unused_imports(&editor), 1);
    assert_eq!(unused_imports(&cli), 0);
}

/// Forgetting a closed client removes the record of its close, so the files
/// that a client with the same identifier opens are kept.
#[cfg(feature = "module_graph")]
#[test]
fn forgotten_clients_keep_the_files_they_open() {
    const PATH: &str = "/project/a.js";

    let (workspace, project_key, _) = lsp_workspace(&[]);
    let editor = client(&workspace, 1);
    editor.close_client_files().unwrap();
    workspace.server.forget_closed_client(ClientId::new(1));
    open_in(&editor, project_key, PATH, "let a = 1;");

    let exists = editor
        .file_exists(FileExistsParams {
            file_path: BiomePath::new(PATH),
        })
        .unwrap();
    assert!(exists);
}

/// A change that a client sent before its files were closed, and that
/// publishes its content after the close, doesn't leave the file open.
#[cfg(feature = "module_graph")]
#[test]
fn change_published_after_the_close_of_its_client_is_closed() {
    const PATH: &str = "/project/a.js";

    let (workspace, project_key, _) = lsp_workspace(&[]);
    let editor = client(&workspace, 1);
    open_in(&editor, project_key, PATH, "let a = 1;");
    workspace
        .server
        .close_client_files_before_change_publish
        .store(true, Ordering::Release);

    let changed = editor.change_file(ChangeFileParams {
        project_key,
        path: BiomePath::new(PATH),
        content: "let a = 2;".into(),
        version: 2,
        inline_config: None,
        editor_features: None,
    });

    assert!(changed.is_err());
    assert_eq!(
        workspace.get_db().get_parsed_source(Utf8Path::new(PATH)),
        None
    );
}

/// Closing a dependency, which the workspace keeps in the database only,
/// keeps the views of the other clients that have it open.
#[cfg(feature = "module_graph")]
#[test]
fn closing_a_dependency_keeps_the_views_of_other_clients() {
    const PATH: &str = "/project/node_modules/dependency/index.d.ts";

    let (workspace, project_key, _) = lsp_workspace(&[]);
    let (first, second) = (client(&workspace, 1), client(&workspace, 2));
    open_in(
        &first,
        project_key,
        PATH,
        "export declare const first: number;",
    );
    open_in(
        &second,
        project_key,
        PATH,
        "export declare const second: number;",
    );

    first
        .close_file(CloseFileParams {
            project_key,
            path: BiomePath::new(PATH),
        })
        .unwrap();

    let db = workspace.get_db();
    let path = Utf8Path::new(PATH);
    assert_eq!(db.get_client_parsed_source(path, ClientId::new(1)), None);
    let parsed_text = db
        .get_client_parsed_source(path, ClientId::new(2))
        .expect("the second client keeps its view")
        .parsed(&db)
        .syntax::<JsLanguage>()
        .text_with_trivia()
        .to_string();
    assert_eq!(parsed_text, "export declare const second: number;");
}

/// The requests that a client sent before its files were closed, such as the
/// ones still running when it disconnects, don't keep the files they open or
/// change.
#[cfg(feature = "module_graph")]
#[test]
fn closed_clients_do_not_keep_the_files_they_open_or_change() {
    const OPENED: &str = "/project/opened.js";
    const INDEXED: &str = "/project/indexed.js";

    let (workspace, project_key, _) = lsp_workspace(&[(INDEXED, "import 'disk';")]);
    watcher(&workspace)
        .index_file(project_key, BiomePath::new(INDEXED))
        .unwrap();
    let (editor, cli) = (client(&workspace, 1), client(&workspace, 2));
    open_in(&editor, project_key, INDEXED, "import 'editor';");
    editor.close_client_files().unwrap();

    open_in(&editor, project_key, OPENED, "import 'late';");
    editor
        .change_file(ChangeFileParams {
            project_key,
            path: BiomePath::new(INDEXED),
            content: "import 'late';".into(),
            version: 2,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let exists = editor
        .file_exists(FileExistsParams {
            file_path: BiomePath::new(OPENED),
        })
        .unwrap();
    assert!(!exists);
    assert_eq!(
        workspace.get_db().get_parsed_source(Utf8Path::new(OPENED)),
        None
    );
    assert_eq!(content_in(&cli, project_key, INDEXED), "import 'disk';");
}

/// Closing the files of a client while another write is pending waits for the
/// write instead of failing.
#[cfg(feature = "module_graph")]
#[test]
fn closing_the_files_of_a_client_retries_when_a_write_is_pending() {
    const TIMEOUT: Duration = Duration::from_secs(5);
    const PATH: &str = "/project/a.js";

    let (workspace, project_key, _) = lsp_workspace(&[]);
    open_in(&client(&workspace, 1), project_key, PATH, "let a = 1;");

    // The retained read keeps the setter pending, so closing the files must
    // read the database while a write is waiting.
    let retained_db = workspace.get_db();
    let closed = std::thread::scope(|scope| {
        let update = scope.spawn(|| {
            workspace
                .db_state
                .insert_root_settings(project_key, Settings::default());
        });
        assert!(wait_until(TIMEOUT, || workspace.db_state.pending_setters() == 1));

        let close = scope.spawn(|| client(&workspace, 1).close_client_files());
        std::thread::sleep(Duration::from_millis(50));
        drop(retained_db);

        update.join().expect("the setter completes");
        close.join()
    });

    assert!(
        closed.expect("closing the files must not unwind").is_ok(),
        "closing the files succeeds after the write completes"
    );
    let exists = client(&workspace, 1)
        .file_exists(FileExistsParams {
            file_path: BiomePath::new(PATH),
        })
        .unwrap();
    assert!(!exists);
}

/// A change to a file that no client opened doesn't stop the workspace from
/// following the file on disk. The CLI sends such a change after it writes
/// fixes to a file that the daemon indexes.
#[cfg(feature = "module_graph")]
#[test]
fn change_of_an_unopened_file_follows_the_disk() {
    const PATH: &str = "/project/a.js";

    let (workspace, project_key, fs) = lsp_workspace(&[(PATH, "import 'foo';")]);
    watcher(&workspace)
        .index_file(project_key, BiomePath::new(PATH))
        .unwrap();
    workspace
        .change_file(ChangeFileParams {
            project_key,
            path: BiomePath::new(PATH),
            content: "import 'bar';".into(),
            version: 1,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    fs.insert(PATH.into(), "import 'baz';");
    watcher(&workspace)
        .index_file(project_key, BiomePath::new(PATH))
        .unwrap();

    let content = workspace
        .get_file_content(GetFileContentParams {
            project_key,
            path: BiomePath::new(PATH),
        })
        .unwrap();
    assert_eq!(content, "import 'baz';");
    assert_eq!(parsed_text(&workspace, PATH), "import 'baz';");
}

/// Removing the folder of a file that a client has open keeps the content of
/// the client, also after the file is indexed again from disk.
#[cfg(feature = "module_graph")]
#[test]
fn unload_of_a_folder_keeps_the_open_content() {
    const PATH: &str = "/project/src/a.js";
    const CLIENT_CONTENT: &str = "import 'bar';";

    let (workspace, project_key, fs) = lsp_workspace(&[(PATH, "import 'foo';")]);
    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(PATH),
            content: FileContent::FromClient {
                content: CLIENT_CONTENT.into(),
                version: 1,
            },
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();
    watcher(&workspace)
        .index_file(project_key, BiomePath::new(PATH))
        .unwrap();

    watcher(&workspace)
        .unload_path(Utf8Path::new("/project/src"), project_key)
        .unwrap();
    assert_eq!(parsed_text(&workspace, PATH), CLIENT_CONTENT);

    fs.insert(PATH.into(), "import 'baz';");
    watcher(&workspace)
        .index_file(project_key, BiomePath::new(PATH))
        .unwrap();
    let content = workspace
        .get_file_content(GetFileContentParams {
            project_key,
            path: BiomePath::new(PATH),
        })
        .unwrap();
    assert_eq!(content, CLIENT_CONTENT);
    assert_eq!(parsed_text(&workspace, PATH), CLIENT_CONTENT);
}

#[cfg(feature = "module_graph")]
#[test]
fn index_keeps_the_open_content() {
    assert_index_keeps_the_open_content(|workspace| DbState::new(workspace.server.fs.clone()));
}

#[cfg(feature = "module_graph")]
#[test]
fn index_keeps_the_open_content_of_the_lsp() {
    assert_index_keeps_the_open_content(|workspace| DbState::lsp(workspace.server.fs.clone()));
}

#[cfg(feature = "module_graph")]
#[test]
fn watcher_updates_retry_when_a_write_is_pending() {
    const TIMEOUT: Duration = Duration::from_secs(5);
    const DEPENDENCY: &str = "/project/node_modules/dependency/index.ts";

    let fs = Arc::new(MemoryFileSystem::default());
    fs.insert("/project/package.json".into(), br#"{"name":"project"}"#);
    fs.insert(
        "/project/src/index.ts".into(),
        b"import { value } from 'dependency';",
    );
    let (workspace, project_key) = scanned_lsp_workspace(&fs, "/project");
    fs.insert(DEPENDENCY.into(), b"export const value = 1;");

    // The retained read keeps the setter pending, so the watcher update must
    // read the database while a write is waiting.
    let retained_db = workspace.get_db();
    let watcher_result = std::thread::scope(|scope| {
        let update = scope.spawn(|| {
            workspace
                .db_state
                .insert_root_settings(project_key, Settings::default());
        });
        assert!(wait_until(TIMEOUT, || workspace.db_state.pending_setters() == 1));

        let watcher_update =
            scope.spawn(|| watcher(&workspace).index_file(project_key, BiomePath::new(DEPENDENCY)));
        std::thread::sleep(Duration::from_millis(50));
        drop(retained_db);

        update.join().expect("the setter completes");
        watcher_update.join()
    });

    assert!(
        watcher_result
            .expect("the watcher update must not unwind")
            .is_ok(),
        "the watcher update succeeds after the write completes"
    );
    assert_eq!(
        resolved_import(&workspace, "/project/src/index.ts", "dependency"),
        Some(Utf8PathBuf::from(DEPENDENCY))
    );
}

#[cfg(feature = "module_graph")]
#[test]
fn renaming_a_manifest_indexes_newly_reachable_dependencies() {
    const INDEX: &str = "/project/src/index.ts";
    const DECLARATION: &str = "/project/node_modules/dependency/index.d.ts";

    let fs = Arc::new(MemoryFileSystem::default());
    fs.insert("/project/package.json".into(), br#"{"name":"project"}"#);
    fs.insert(
        "/project/tsconfig.json".into(),
        br#"{"compilerOptions":{"paths":{"dependency":["./stub.d.ts"]}}}"#,
    );
    fs.insert(
        "/project/stub.d.ts".into(),
        b"export declare const value: number;",
    );
    fs.insert(
        "/project/node_modules/dependency/package.json".into(),
        br#"{"name":"dependency","types":"index.d.ts"}"#,
    );
    fs.insert(DECLARATION.into(), b"export declare const value: string;");
    fs.insert(INDEX.into(), b"import { value } from 'dependency';");
    let (workspace, project_key) = scanned_lsp_workspace(&fs, "/project");
    assert_eq!(
        resolved_import(&workspace, INDEX, "dependency"),
        Some(Utf8PathBuf::from("/project/stub.d.ts"))
    );
    assert!(
        workspace
            .get_db()
            .module_for_path(Utf8Path::new(DECLARATION))
            .is_none()
    );

    // The watcher reports the source of a rename, and paths that no longer
    // exist, through `unload_path`.
    fs.remove(Utf8Path::new("/project/tsconfig.json"));
    watcher(&workspace)
        .unload_path(Utf8Path::new("/project/tsconfig.json"), project_key)
        .unwrap();

    assert_eq!(
        resolved_import(&workspace, INDEX, "dependency"),
        Some(Utf8PathBuf::from(DECLARATION))
    );
    assert!(
        workspace
            .get_db()
            .module_for_path(Utf8Path::new(DECLARATION))
            .is_some(),
        "the newly reachable declaration file is indexed"
    );
}

#[cfg(feature = "module_graph")]
#[test]
fn only_the_watcher_refreshes_resolver_path_info() {
    let fs = Arc::new(MemoryFileSystem::default());
    fs.insert("/project/package.json".into(), br#"{"name":"project"}"#);
    fs.insert(
        "/project/src/index.ts".into(),
        b"import { value } from 'dependency';",
    );
    let (workspace, project_key) = scanned_lsp_workspace(&fs, "/project");
    const INDEX: &str = "/project/src/index.ts";
    assert_eq!(resolved_import(&workspace, INDEX, "dependency"), None);

    fs.insert(
        "/project/node_modules/dependency/index.ts".into(),
        b"export const value = 1;",
    );
    // Dependency indexing uses the same trigger as watcher updates, but it
    // must not refresh the path info the scanner already published.
    workspace
        .open_file_internal(
            OpenFileReason::Index(IndexTrigger::Update),
            OpenFileParams {
                project_key,
                path: BiomePath::new("/project/node_modules/dependency/index.ts"),
                content: FileContent::FromServer,
                document_file_source: None,
                persist_node_cache: false,
                inline_config: None,
                editor_features: None,
            },
        )
        .unwrap();
    assert_eq!(resolved_import(&workspace, INDEX, "dependency"), None);

    watcher(&workspace)
        .index_file(
            project_key,
            BiomePath::new("/project/node_modules/dependency/index.ts"),
        )
        .unwrap();
    assert_eq!(
        resolved_import(&workspace, INDEX, "dependency"),
        Some(Utf8PathBuf::from(
            "/project/node_modules/dependency/index.ts"
        ))
    );
}

#[cfg(feature = "module_graph")]
#[test]
fn workspace_manifest_update_refreshes_hoisted_dependencies() {
    let fs = Arc::new(MemoryFileSystem::default());
    fs.insert(
        "/repo/package.json".into(),
        br#"{"name":"repo","workspaces":["packages/*"]}"#,
    );
    fs.insert("/repo/packages/a/package.json".into(), br#"{"name":"a"}"#);
    fs.insert(
        "/repo/packages/a/src/index.ts".into(),
        b"import { value } from 'foo';",
    );
    let (workspace, project_key) = scanned_lsp_workspace(&fs, "/repo");
    const INDEX: &str = "/repo/packages/a/src/index.ts";
    assert_eq!(resolved_import(&workspace, INDEX, "foo"), None);

    // `npm install foo -w packages/a` hoists the package to the root and
    // only produces watcher events for the manifest.
    fs.insert(
        "/repo/node_modules/foo/package.json".into(),
        br#"{"name":"foo"}"#,
    );
    fs.insert(
        "/repo/node_modules/foo/index.ts".into(),
        b"export const value = 1;",
    );
    fs.insert(
        "/repo/packages/a/package.json".into(),
        br#"{"name":"a","dependencies":{"foo":"1.0.0"}}"#,
    );
    watcher(&workspace)
        .index_file(project_key, BiomePath::new("/repo/packages/a/package.json"))
        .unwrap();

    assert_eq!(
        resolved_import(&workspace, INDEX, "foo"),
        Some(Utf8PathBuf::from("/repo/node_modules/foo/index.ts"))
    );
}

#[cfg(feature = "module_graph")]
#[test]
fn imported_json_documents_are_not_resolver_manifests() {
    let fs = Arc::new(MemoryFileSystem::default());
    fs.insert("/project/package.json".into(), br#"{"name":"project"}"#);
    fs.insert("/project/src/data.json".into(), br#"{"value":1}"#);
    fs.insert(
        "/project/src/index.ts".into(),
        // The bare specifier makes the resolver read the package manifest.
        b"import data from './data.json'; import 'dependency';",
    );
    let (workspace, _) = scanned_lsp_workspace(&fs, "/project");

    assert_eq!(
        resolved_import(&workspace, "/project/src/index.ts", "./data.json"),
        Some(Utf8PathBuf::from("/project/src/data.json"))
    );
    assert!(
        workspace
            .db_state
            .is_resolver_manifest(Utf8Path::new("/project/package.json"))
    );
    assert!(
        !workspace
            .db_state
            .is_resolver_manifest(Utf8Path::new("/project/src/data.json"))
    );
}

#[cfg(feature = "module_graph")]
#[test]
fn added_dependency_directory_reresolves_existing_importers() {
    let fs = Arc::new(MemoryFileSystem::default());
    fs.insert("/project/package.json".into(), br#"{"name":"project"}"#);
    fs.insert(
        "/project/src/index.ts".into(),
        b"import { value } from 'dependency'; import addon from 'dependency/native.node';",
    );
    let (watcher_tx, _) = crossbeam::channel::unbounded();
    let (service_tx, _) = tokio::sync::watch::channel(ServiceNotification::IndexUpdated);
    let mut workspace = LocalWorkspace::new(
        fs.clone(),
        watcher_tx,
        service_tx,
        Arc::new(NoopQueryProvider {}),
        None,
    );
    workspace.db_state = DbState::lsp(workspace.server.fs.clone());
    let OpenProjectResult { project_key } = workspace
        .open_project(OpenProjectParams {
            path: BiomePath::new("/project"),
            open_uninitialized: true,
        })
        .unwrap();
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::TypeAware,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::default())),
            inline_configuration: None,
        })
        .unwrap();

    let resolved_import = |db: &WorkspaceDb, specifier: &str| {
        let module = db.module_for_path(Utf8Path::new("/project/src/index.ts"))?;
        let ModuleInfoKind::Js(info) = module.kind(db) else {
            return None;
        };
        info.import_paths
            .get(specifier)?
            .resolve_js(db, module)
            .path()
            .as_path()
            .map(Utf8Path::to_path_buf)
    };
    assert_eq!(resolved_import(&workspace.get_db(), "dependency"), None);
    assert_eq!(
        resolved_import(&workspace.get_db(), "dependency/native.node"),
        None
    );

    fs.insert(
        "/project/node_modules/dependency/index.ts".into(),
        b"export const value = 1;",
    );
    watcher(&workspace)
        .index_file(
            project_key,
            BiomePath::new("/project/node_modules/dependency/index.ts"),
        )
        .unwrap();

    assert_eq!(
        resolved_import(&workspace.get_db(), "dependency"),
        Some(Utf8PathBuf::from(
            "/project/node_modules/dependency/index.ts"
        ))
    );
    assert_eq!(
        resolved_import(&workspace.get_db(), "dependency/native.node"),
        None
    );

    fs.insert(
        "/project/node_modules/dependency/native.node".into(),
        b"native",
    );
    watcher(&workspace)
        .index_file(
            project_key,
            BiomePath::new("/project/node_modules/dependency/native.node"),
        )
        .unwrap();

    assert_eq!(
        resolved_import(&workspace.get_db(), "dependency/native.node"),
        Some(Utf8PathBuf::from(
            "/project/node_modules/dependency/native.node"
        ))
    );
}

#[cfg(feature = "module_graph")]
#[test]
fn package_types_change_discovers_unrecorded_target() {
    let fs = Arc::new(MemoryFileSystem::default());
    fs.insert("/project/package.json".into(), br#"{"name":"project"}"#);
    fs.insert(
        "/project/src/index.ts".into(),
        b"import type { Value } from 'dependency';",
    );
    fs.insert(
        "/project/node_modules/dependency/package.json".into(),
        br#"{"types":"a.d.ts"}"#,
    );
    fs.insert(
        "/project/node_modules/dependency/a.d.ts".into(),
        b"export type Value = string;",
    );
    fs.insert(
        "/project/node_modules/dependency/b.d.ts".into(),
        b"export type Value = number;",
    );
    let (watcher_tx, _) = crossbeam::channel::unbounded();
    let (service_tx, _) = tokio::sync::watch::channel(ServiceNotification::IndexUpdated);
    let mut workspace = LocalWorkspace::new(
        fs.clone(),
        watcher_tx,
        service_tx,
        Arc::new(NoopQueryProvider {}),
        None,
    );
    workspace.db_state = DbState::lsp(workspace.server.fs.clone());
    let project_key = workspace
        .open_project(OpenProjectParams {
            path: BiomePath::new("/project"),
            open_uninitialized: true,
        })
        .unwrap()
        .project_key;
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::TypeAware,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::default())),
            inline_configuration: None,
        })
        .unwrap();

    let resolved_import = |db: &WorkspaceDb| {
        let module = db.module_for_path(Utf8Path::new("/project/src/index.ts"))?;
        let ModuleInfoKind::Js(info) = module.kind(db) else {
            return None;
        };
        info.import_paths
            .get("dependency")?
            .resolve_js(db, module)
            .path()
            .as_path()
            .map(Utf8Path::to_path_buf)
    };
    assert_eq!(
        resolved_import(&workspace.get_db()),
        Some(Utf8PathBuf::from("/project/node_modules/dependency/a.d.ts"))
    );

    fs.insert(
        "/project/node_modules/dependency/package.json".into(),
        br#"{"types":"b.d.ts"}"#,
    );
    watcher(&workspace)
        .index_file(
            project_key,
            BiomePath::new("/project/node_modules/dependency/package.json"),
        )
        .unwrap();

    assert_eq!(
        resolved_import(&workspace.get_db()),
        Some(Utf8PathBuf::from("/project/node_modules/dependency/b.d.ts"))
    );
    assert!(
        workspace
            .get_db()
            .module_for_path(Utf8Path::new("/project/node_modules/dependency/b.d.ts"))
            .is_some()
    );
}

#[cfg(feature = "module_graph")]
#[test]
fn shared_manifest_refresh_preserves_project_settings_and_dependency_ownership() {
    let fs = Arc::new(MemoryFileSystem::default());
    fs.insert("/first/package.json".into(), br#"{"name":"first"}"#);
    fs.insert("/first/index.ts".into(), b"export const first = 1;");
    fs.insert("/second/package.json".into(), br#"{"name":"second"}"#);
    fs.insert(
        "/second/tsconfig.json".into(),
        br#"{"references":[{"path":"../shared/base.json"}]}"#,
    );
    fs.insert(
        "/shared/base.json".into(),
        br#"{"compilerOptions":{"paths":{"@dep":["../second/current"]}}}"#,
    );
    fs.insert("/second/current.ts".into(), b"export const value = 1;");
    fs.insert(
        "/second/index.ts".into(),
        b"import { value } from '@dep'; export async function second(): Promise<void> { console.log(value); }",
    );
    let (watcher_tx, _) = crossbeam::channel::unbounded();
    let (service_tx, _) = tokio::sync::watch::channel(ServiceNotification::IndexUpdated);
    let mut workspace = LocalWorkspace::new(
        fs.clone(),
        watcher_tx,
        service_tx,
        Arc::new(NoopQueryProvider {}),
        None,
    );
    workspace.db_state = DbState::lsp(workspace.server.fs.clone());
    let first_project = workspace
        .open_project(OpenProjectParams {
            path: BiomePath::new("/first"),
            open_uninitialized: true,
        })
        .unwrap()
        .project_key;
    let second_project = workspace
        .open_project(OpenProjectParams {
            path: BiomePath::new("/second"),
            open_uninitialized: true,
        })
        .unwrap()
        .project_key;
    // A project scan resolves the module graph without types.
    for (project_key, scan_kind) in [
        (first_project, ScanKind::Project),
        (second_project, ScanKind::TypeAware),
    ] {
        workspace
            .scan_project(ScanProjectParams {
                project_key,
                watch: false,
                force: false,
                scan_kind,
                verbose: false,
                load_configuration_only: false,
                configuration: Some(ProjectConfiguration::Inline(Box::default())),
                inline_configuration: None,
            })
            .unwrap();
    }

    workspace
        .open_file(OpenFileParams {
            project_key: first_project,
            path: BiomePath::new("/shared/base.json"),
            content: FileContent::FromClient {
                content: r#"{"compilerOptions":{"paths":{"@dep":["../second/current"]}}}"#.into(),
                version: 1,
            },
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();
    workspace
        .open_file(
            OpenFileParams {
            project_key: second_project,
            path: BiomePath::new("/second/index.ts"),
            content: FileContent::FromClient {
                content: "import { value } from '@dep'; export async function second(): Promise<void> { console.log(value); }".into(),
                version: 1,
            },
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let second_raw_types = |db: &WorkspaceDb| {
        let module = db
            .module_for_path(Utf8Path::new("/second/index.ts"))
            .expect("the second module must be indexed");
        let ModuleInfoKind::Js(module) = module.kind(db) else {
            panic!("the second module must be JavaScript");
        };
        format!("{:?}", module.raw_types)
    };
    let before = second_raw_types(&workspace.get_db());
    assert!(before.contains("Promise"));

    fs.insert("/second/generated.ts".into(), b"export const value = 2;");
    workspace
        .change_file(ChangeFileParams {
            project_key: first_project,
            path: BiomePath::new("/shared/base.json"),
            content: r#"{"compilerOptions":{"paths":{"@dep":["../second/generated"]}}}"#.into(),
            version: 2,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    assert_eq!(second_raw_types(&workspace.get_db()), before);
    let db = workspace.get_db();
    let module = db
        .module_for_path(Utf8Path::new("/second/index.ts"))
        .expect("the second module must be indexed");
    let ModuleInfoKind::Js(info) = module.kind(&db) else {
        panic!("the second module must be JavaScript");
    };
    let resolved_path = info.import_paths.get("@dep").and_then(|import| {
        import
            .resolve_js(&db, module)
            .path()
            .as_path()
            .map(Utf8Path::to_path_buf)
    });
    assert_eq!(
        resolved_path,
        Some(Utf8PathBuf::from("/second/generated.ts"))
    );
    assert!(
        db.module_for_path(Utf8Path::new("/second/generated.ts"))
            .is_some()
    );
}

#[cfg(feature = "plugins")]
#[test]
fn close_project_removes_descendant_plugin_caches() {
    let (workspace, project_key) =
        setup_workspace_and_open_project(MemoryFileSystem::default(), "/project");
    let plugin_caches = workspace.server.plugin_caches.pin();
    plugin_caches.insert(Utf8PathBuf::from("/project"), PluginCache::default());
    plugin_caches.insert(
        Utf8PathBuf::from("/project/packages/nested"),
        PluginCache::default(),
    );
    plugin_caches.insert(
        Utf8PathBuf::from("/project-sibling"),
        PluginCache::default(),
    );
    drop(plugin_caches);

    workspace
        .close_project(CloseProjectParams { project_key })
        .unwrap();

    let plugin_caches = workspace.server.plugin_caches.pin();
    assert!(!plugin_caches.contains_key(Utf8Path::new("/project")));
    assert!(!plugin_caches.contains_key(Utf8Path::new("/project/packages/nested")));
    assert!(plugin_caches.contains_key(Utf8Path::new("/project-sibling")));
}

fn assert_settings_query_routes(db_state: fn(Arc<dyn FsWithResolverProxy>) -> DbState) {
    const PATH: &str = "/project/file.js";
    const SOURCE: &str = "knownGlobal; const value={foo:\"bar\"};";

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from(PATH), SOURCE.as_bytes());
    let (watcher_tx, _) = crossbeam::channel::unbounded();
    let (service_tx, _) = tokio::sync::watch::channel(ServiceNotification::IndexUpdated);
    let mut workspace = LocalWorkspace::new(
        Arc::new(fs),
        watcher_tx,
        service_tx,
        Arc::new(NoopQueryProvider {}),
        None,
    );
    workspace.db_state = db_state(workspace.server.fs.clone());
    let project_key = workspace
        .open_project(OpenProjectParams {
            path: BiomePath::new("/project"),
            open_uninitialized: true,
        })
        .unwrap()
        .project_key;
    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(PATH),
            content: FileContent::from_client(SOURCE),
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let formatted = workspace
        .format_file(FormatFileParams {
            project_key,
            path: BiomePath::new(PATH),
            inline_config: None,
        })
        .unwrap();
    assert!(formatted.as_code().contains("\"bar\""));

    let range = TextRange::new(TextSize::from(0), TextSize::from(SOURCE.len() as u32));
    workspace
        .format_range(FormatRangeParams {
            project_key,
            path: BiomePath::new(PATH),
            range,
            inline_config: None,
        })
        .unwrap();
    let object_end = TextSize::from((SOURCE.find('}').unwrap() + 1) as u32);
    workspace
        .format_on_type(FormatOnTypeParams {
            project_key,
            path: BiomePath::new(PATH),
            offset: object_end,
            inline_config: None,
        })
        .unwrap();

    let no_undeclared =
        AnalyzerSelector::from_str("lint/correctness/noUndeclaredVariables").unwrap();
    let diagnostics = workspace
        .pull_diagnostics(PullDiagnosticsParams {
            project_key,
            path: BiomePath::new(PATH),
            categories: RuleCategoriesBuilder::default().with_lint().build(),
            only: vec![no_undeclared],
            skip: vec![],
            enabled_rules: vec![no_undeclared],
            include_code_fix: false,
            inline_config: None,
            max_diagnostics: None,
            diagnostic_level: Severity::Hint,
            enforce_assist: false,
        })
        .unwrap();
    assert_eq!(diagnostics.diagnostics.len(), 1);

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                javascript: Some(JsConfiguration {
                    formatter: Some(JsFormatterConfiguration {
                        quote_style: Some(QuoteStyle::Single),
                        ..Default::default()
                    }),
                    globals: Some(["knownGlobal".into()].into_iter().collect()),
                    ..Default::default()
                }),
                ..Default::default()
            }))),
            inline_configuration: None,
        })
        .unwrap();

    let formatted = workspace
        .format_file(FormatFileParams {
            project_key,
            path: BiomePath::new(PATH),
            inline_config: None,
        })
        .unwrap();
    assert!(formatted.as_code().contains("'bar'"));
    let diagnostics = workspace
        .pull_diagnostics(PullDiagnosticsParams {
            project_key,
            path: BiomePath::new(PATH),
            categories: RuleCategoriesBuilder::default().with_lint().build(),
            only: vec![no_undeclared],
            skip: vec![],
            enabled_rules: vec![no_undeclared],
            include_code_fix: false,
            inline_config: None,
            max_diagnostics: None,
            diagnostic_level: Severity::Hint,
            enforce_assist: false,
        })
        .unwrap();
    assert!(diagnostics.diagnostics.is_empty());

    let inline_configuration = biome_deserialize::json::deserialize_from_json_str::<Configuration>(
        r#"{
                "javascript": { "formatter": { "quoteStyle": "single" } },
                "overrides": [{
                    "includes": ["**/*.js"],
                    "javascript": { "formatter": { "quoteStyle": "double" } }
                }]
            }"#,
        biome_json_parser::JsonParserOptions::default(),
        "",
    )
    .into_deserialized()
    .unwrap();
    let inline = workspace
        .format_file(FormatFileParams {
            project_key,
            path: BiomePath::new(PATH),
            inline_config: Some(Box::new(inline_configuration)),
        })
        .unwrap();
    assert!(inline.as_code().contains("\"bar\""));
    let persistent = workspace
        .format_file(FormatFileParams {
            project_key,
            path: BiomePath::new(PATH),
            inline_config: None,
        })
        .unwrap();
    assert!(persistent.as_code().contains("'bar'"));
}

#[test]
fn settings_query_routes_in_shared_and_owned_modes() {
    assert_settings_query_routes(DbState::new);
    assert_settings_query_routes(DbState::lsp);
}

#[test]
fn json_language_hint_preserves_path_specific_sources() {
    const BIOME_JSON: &str = r#"{"formatter": {}}"#;
    const BIOME_JSONC: &str = "{\n// comment\n\"formatter\": {},\n}";
    const PACKAGE_JSON: &str = r#"{"name":"example"}"#;

    let fs = MemoryFileSystem::default();
    fs.insert(
        Utf8PathBuf::from("/project/biome.json"),
        BIOME_JSON.as_bytes(),
    );
    fs.insert(
        Utf8PathBuf::from("/project/.biome.jsonc"),
        BIOME_JSONC.as_bytes(),
    );
    fs.insert(
        Utf8PathBuf::from("/project/package.json"),
        PACKAGE_JSON.as_bytes(),
    );
    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                json: Some(JsonConfiguration {
                    formatter: Some(JsonFormatterConfiguration {
                        trailing_commas: Some(TrailingCommas::All),
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            }))),
            inline_configuration: None,
        })
        .unwrap();

    for path in [
        "/project/biome.json",
        "/project/.biome.jsonc",
        "/project/package.json",
    ] {
        workspace
            .open_file(OpenFileParams {
                project_key,
                path: BiomePath::new(path),
                content: FileContent::FromServer,
                document_file_source: Some(JsonFileSource::json().into()),
                persist_node_cache: false,
                inline_config: None,
                editor_features: None,
            })
            .unwrap();
    }

    let source = workspace
        .get_file_source(Utf8Path::new("/project/biome.json"), false)
        .to_json_file_source()
        .unwrap();
    assert!(source.kind().is_biome_json());
    assert!(!source.allow_trailing_commas());

    let source = workspace
        .get_file_source(Utf8Path::new("/project/.biome.jsonc"), false)
        .to_json_file_source()
        .unwrap();
    assert!(source.kind().is_biome_json());
    assert!(source.allow_comments());
    assert!(source.allow_trailing_commas());

    let source = workspace
        .get_file_source(Utf8Path::new("/project/package.json"), false)
        .to_json_file_source()
        .unwrap();
    assert!(source.kind().is_package_json());

    let formatted = workspace
        .format_file(FormatFileParams {
            project_key,
            path: BiomePath::new("/project/biome.json"),
            inline_config: None,
        })
        .unwrap();
    assert!(!formatted.as_code().contains("\"formatter\": {},"));

    let formatted = workspace
        .format_file(FormatFileParams {
            project_key,
            path: BiomePath::new("/project/.biome.jsonc"),
            inline_config: None,
        })
        .unwrap();
    assert!(formatted.as_code().contains("\"formatter\": {},"));
}

#[test]
fn settings_query_preserves_sequential_analyzer_rule_options() {
    const PATH: &str = "/project/file.js";
    const SOURCE: &str = "console.log('allowed');";

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from(PATH), SOURCE.as_bytes());
    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/project");
    let configuration = biome_deserialize::json::deserialize_from_json_str::<Configuration>(
        r#"{
            "linter": {
                "rules": {
                    "suspicious": {
                        "noConsole": {
                            "level": "error",
                            "options": { "allow": ["log"] }
                        }
                    }
                }
            },
            "overrides": [{
                "includes": ["**/*.js"],
                "linter": { "rules": { "suspicious": "on" } }
            }]
        }"#,
        biome_json_parser::JsonParserOptions::default(),
        "",
    )
    .into_deserialized()
    .unwrap();
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(configuration))),
            inline_configuration: None,
        })
        .unwrap();
    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(PATH),
            content: FileContent::from_client(SOURCE),
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let no_console = AnalyzerSelector::from_str("lint/suspicious/noConsole").unwrap();
    for inline_config in [None, Some(Box::default())] {
        let diagnostics = workspace
            .pull_diagnostics(PullDiagnosticsParams {
                project_key,
                path: BiomePath::new(PATH),
                categories: RuleCategoriesBuilder::default().with_lint().build(),
                only: vec![no_console],
                skip: Vec::new(),
                enabled_rules: vec![no_console],
                include_code_fix: false,
                inline_config,
                max_diagnostics: None,
                diagnostic_level: Severity::Hint,
                enforce_assist: false,
            })
            .unwrap();
        assert!(diagnostics.diagnostics.is_empty());
    }
}

#[test]
fn settings_query_uses_inline_analyzer_override_indices() {
    const PATH: &str = "/project/src/file.js";
    const SOURCE: &str = "debugger;\nconsole.log('value');";

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from(PATH), SOURCE.as_bytes());
    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/project");
    let project_configuration =
        biome_deserialize::json::deserialize_from_json_str::<Configuration>(
            r#"{
                "linter": {
                    "enabled": true,
                    "rules": {
                        "recommended": false,
                        "suspicious": { "noConsole": "warn" }
                    }
                },
                "overrides": [{
                    "includes": ["**/tests/*.js"],
                    "linter": {
                        "rules": { "suspicious": { "noDebugger": "error" } }
                    }
                }]
            }"#,
            biome_json_parser::JsonParserOptions::default(),
            "",
        )
        .into_deserialized()
        .unwrap();
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(
                project_configuration,
            ))),
            inline_configuration: None,
        })
        .unwrap();
    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(PATH),
            content: FileContent::from_client(SOURCE),
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let inline_configuration = biome_deserialize::json::deserialize_from_json_str::<Configuration>(
        r#"{
                "overrides": [{
                    "includes": ["**/src/*.js"],
                    "linter": {
                        "rules": { "suspicious": { "noConsole": "error" } }
                    }
                }]
            }"#,
        biome_json_parser::JsonParserOptions::default(),
        "",
    )
    .into_deserialized()
    .unwrap();
    let diagnostics = workspace
        .pull_diagnostics(PullDiagnosticsParams {
            project_key,
            path: BiomePath::new(PATH),
            categories: RuleCategoriesBuilder::default().with_lint().build(),
            only: Vec::new(),
            skip: Vec::new(),
            enabled_rules: Vec::new(),
            include_code_fix: false,
            inline_config: Some(Box::new(inline_configuration)),
            max_diagnostics: None,
            diagnostic_level: Severity::Hint,
            enforce_assist: false,
        })
        .unwrap();

    assert_eq!(diagnostics.diagnostics.len(), 1);
    assert_eq!(diagnostics.diagnostics[0].severity(), Severity::Error);
}

#[test]
fn process_file_is_stateless_and_reports_diagnostics_for_final_output() {
    const PATH: &str = "/project/file.js";
    const SOURCE: &str = "debugger;\nundeclared()";

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from(PATH), SOURCE.as_bytes());
    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/project");
    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(PATH),
            content: FileContent::from_client(SOURCE),
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let no_debugger = AnalyzerSelector::from_str("lint/suspicious/noDebugger").unwrap();
    let no_undeclared =
        AnalyzerSelector::from_str("lint/correctness/noUndeclaredVariables").unwrap();
    let result = workspace
        .process_file(ProcessFileParams {
            project_key,
            path: BiomePath::new(PATH),
            content: FileContent::FromServer,
            categories: RuleCategoriesBuilder::default()
                .with_syntax()
                .with_lint()
                .build(),
            only: vec![no_debugger, no_undeclared],
            skip: vec![],
            enabled_rules: vec![no_debugger, no_undeclared],
            fix_file_mode: Some(FixFileMode::SafeAndUnsafeFixes),
            suppression_reason: None,
            format: true,
            write: true,
            include_code_fix: true,
            max_diagnostics: None,
            diagnostic_level: Severity::Hint,
            enforce_assist: false,
            skip_parse_errors: false,
        })
        .unwrap();

    let output = result.output.unwrap();
    assert_eq!(output, "undeclared();\n");
    assert_eq!(result.applied_fixes, 1);
    assert_eq!(result.diagnostics.len(), 1);
    let span = result.diagnostics[0].location().span.unwrap();
    assert_eq!(&output[span], "undeclared");
    assert_eq!(
        workspace
            .get_file_content(GetFileContentParams {
                project_key,
                path: BiomePath::new(PATH),
            })
            .unwrap(),
        SOURCE
    );
}

/// Changing the parser options of a project parses its open documents again,
/// without a change from the client.
#[test]
fn parser_options_change_parses_open_documents_again() {
    const PATH: &str = "/project/data.json";

    let (watcher_tx, _) = crossbeam::channel::unbounded();
    let (service_tx, _) = tokio::sync::watch::channel(ServiceNotification::IndexUpdated);
    let mut workspace = LocalWorkspace::new(
        Arc::new(MemoryFileSystem::default()),
        watcher_tx,
        service_tx,
        Arc::new(NoopQueryProvider {}),
        None,
    );
    workspace.db_state = DbState::lsp(workspace.server.fs.clone());
    let OpenProjectResult { project_key } = workspace
        .open_project(OpenProjectParams {
            path: BiomePath::new("/project"),
            open_uninitialized: true,
        })
        .unwrap();
    let allow_comments = |allow_comments: bool| {
        workspace
            .scan_project(ScanProjectParams {
                project_key,
                watch: false,
                force: false,
                scan_kind: ScanKind::NoScanner,
                verbose: false,
                load_configuration_only: false,
                configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                    json: Some(JsonConfiguration {
                        parser: Some(biome_configuration::json::JsonParserConfiguration {
                            allow_comments: Some(allow_comments.into()),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }),
                    ..Default::default()
                }))),
                inline_configuration: None,
            })
            .unwrap();
    };

    allow_comments(false);
    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(PATH),
            content: FileContent::FromClient {
                content: "// comment\n{}".into(),
                version: 1,
            },
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();
    assert!(
        !workspace
            .db_get_parse_diagnostics(Utf8Path::new(PATH))
            .is_empty()
    );

    allow_comments(true);
    assert!(
        workspace
            .db_get_parse_diagnostics(Utf8Path::new(PATH))
            .is_empty()
    );
}

/// Returns a configuration that sets whether JSON files allow comments.
fn json_allow_comments(allow_comments: bool) -> Configuration {
    Configuration {
        json: Some(JsonConfiguration {
            parser: Some(biome_configuration::json::JsonParserConfiguration {
                allow_comments: Some(allow_comments.into()),
                ..Default::default()
            }),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// Replaces the configuration of the project.
fn update_configuration(
    workspace: &LocalWorkspace,
    project_key: ProjectKey,
    configuration: Configuration,
) {
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(configuration))),
            inline_configuration: None,
        })
        .unwrap();
}

/// Settings that a scan applies parse open documents again, even though the
/// scan replaces the project instead of updating it.
#[cfg(feature = "module_graph")]
#[test]
fn parser_options_change_in_a_scan_parses_open_documents_again() {
    const PATH: &str = "/project/data.json";

    let (workspace, project_key, _) = lsp_workspace(&[]);
    update_configuration(&workspace, project_key, json_allow_comments(false));
    let editor = client(&workspace, 1);
    open_in(&editor, project_key, PATH, "// comment\n{}");
    assert!(
        !editor
            .db_get_parse_diagnostics(Utf8Path::new(PATH))
            .is_empty()
    );

    let mut settings = Settings::default();
    settings
        .merge_with_configuration(json_allow_comments(true), None, vec![])
        .unwrap();
    {
        let session = workspace.db_state.scan_session();
        session.view().insert_root_settings(project_key, settings);
    }

    assert!(
        editor
            .db_get_parse_diagnostics(Utf8Path::new(PATH))
            .is_empty()
    );
}

/// Parser options that select a variant of the file source, such as
/// `javascript.parser.jsxEverywhere`, apply to open documents when they
/// change.
#[cfg(feature = "module_graph")]
#[test]
fn jsx_everywhere_change_parses_open_documents_again() {
    const PATH: &str = "/project/component.js";

    let (workspace, project_key, _) = lsp_workspace(&[]);
    let jsx_everywhere = |jsx_everywhere: bool| Configuration {
        javascript: Some(JsConfiguration {
            parser: Some(JsParserConfiguration {
                jsx_everywhere: Some(jsx_everywhere.into()),
                ..Default::default()
            }),
            ..Default::default()
        }),
        ..Default::default()
    };
    update_configuration(&workspace, project_key, jsx_everywhere(false));
    let editor = client(&workspace, 1);
    open_in(&editor, project_key, PATH, "const a = <div />;");
    assert!(
        !editor
            .db_get_parse_diagnostics(Utf8Path::new(PATH))
            .is_empty()
    );

    update_configuration(&workspace, project_key, jsx_everywhere(true));
    assert!(
        editor
            .db_get_parse_diagnostics(Utf8Path::new(PATH))
            .is_empty()
    );
}

/// `markdown.parser.cjkFriendlyEmphasis`, which only the file source carries
/// to the Markdown parser, applies to open documents when it changes.
#[cfg(all(feature = "module_graph", feature = "lang_md"))]
#[test]
fn cjk_friendly_emphasis_change_parses_open_documents_again() {
    use biome_configuration::markdown::{MarkdownConfiguration, MarkdownParserConfiguration};
    use biome_markdown_syntax::{MarkdownLanguage, MarkdownSyntaxKind};

    const PATH: &str = "/project/notes.md";

    let (workspace, project_key, _) = lsp_workspace(&[]);
    let cjk_friendly_emphasis = |enabled: bool| Configuration {
        markdown: Some(MarkdownConfiguration {
            parser: Some(MarkdownParserConfiguration {
                cjk_friendly_emphasis: Some(enabled.into()),
                ..Default::default()
            }),
            ..Default::default()
        }),
        ..Default::default()
    };
    let has_emphasis = |editor: &WorkspaceServerWithDb| {
        let db = workspace.get_db();
        editor
            .get_parse(&BiomePath::new(PATH))
            .unwrap()
            .parsed(&db)
            .syntax::<MarkdownLanguage>()
            .descendants()
            .any(|node| node.kind() == MarkdownSyntaxKind::MD_INLINE_EMPHASIS)
    };
    update_configuration(&workspace, project_key, cjk_friendly_emphasis(false));
    let editor = client(&workspace, 1);
    open_in(
        &editor,
        project_key,
        PATH,
        "これは**私のやりたかったこと。**だからするの。",
    );
    assert!(!has_emphasis(&editor));

    update_configuration(&workspace, project_key, cjk_friendly_emphasis(true));
    assert!(has_emphasis(&editor));
}

/// The parser options of the inline configuration of a client apply to the
/// files it opens, and not to the ones of other clients.
#[cfg(feature = "module_graph")]
#[test]
fn inline_configuration_applies_to_the_parse_of_its_client() {
    const PATH: &str = "/project/data.json";
    const CONTENT: &str = "// comment\n{}";

    let (workspace, project_key, _) = lsp_workspace(&[(PATH, CONTENT)]);
    update_configuration(&workspace, project_key, json_allow_comments(false));
    let (inline, other) = (client(&workspace, 1), client(&workspace, 2));
    inline
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(PATH),
            content: FileContent::FromClient {
                content: CONTENT.into(),
                version: 1,
            },
            document_file_source: None,
            persist_node_cache: false,
            inline_config: Some(Box::new(json_allow_comments(true))),
            editor_features: None,
        })
        .unwrap();
    open_in(&other, project_key, PATH, CONTENT);

    assert!(
        inline
            .db_get_parse_diagnostics(Utf8Path::new(PATH))
            .is_empty()
    );
    assert!(
        !other
            .db_get_parse_diagnostics(Utf8Path::new(PATH))
            .is_empty()
    );
}

/// A node cache is kept only for the documents opened with
/// `persist_node_cache`, across their changes, until the document or its
/// project is closed.
#[test]
fn node_caches_live_while_their_documents_are_open() {
    const KEPT: &str = "/project/kept.js";
    const OTHER: &str = "/project/other.js";
    const NESTED: &str = "/project/nested/kept.js";

    let (workspace, project_key) =
        setup_workspace_and_open_project(MemoryFileSystem::default(), "/project");
    let open = |path: &str, persist_node_cache| {
        workspace
            .open_file(OpenFileParams {
                project_key,
                path: BiomePath::new(path),
                content: FileContent::from_client("let a = 1;"),
                document_file_source: None,
                persist_node_cache,
                inline_config: None,
                editor_features: None,
            })
            .unwrap();
    };
    open(KEPT, true);
    open(OTHER, false);
    open(NESTED, true);
    let has_node_cache = |path: &str| workspace.db_state.has_node_cache(Utf8Path::new(path));
    assert!(has_node_cache(KEPT));
    assert!(!has_node_cache(OTHER));

    workspace
        .change_file(ChangeFileParams {
            project_key,
            path: BiomePath::new(KEPT),
            content: "let b = 2;".into(),
            version: 1,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();
    assert!(has_node_cache(KEPT));

    workspace
        .close_file(CloseFileParams {
            project_key,
            path: BiomePath::new(KEPT),
        })
        .unwrap();
    assert!(!has_node_cache(KEPT));
    assert!(has_node_cache(NESTED));

    workspace
        .close_project(CloseProjectParams { project_key })
        .unwrap();
    assert!(!has_node_cache(NESTED));
}

/// Closing a file evicts its own cached parsed source through
/// `DbState::remove_editor_view`, and closing a project evicts the cached parsed
/// sources of the files still open under its root through
/// `DbState::unload_path`. Neither operation touches parsed sources that
/// belong to a different project.
#[test]
fn close_file_and_close_project_evict_cached_parsed_sources() {
    const PATH_A: &str = "/project/file_a.js";
    const PATH_B: &str = "/project/nested/file_b.js";
    const OTHER_PATH: &str = "/other/file_c.js";
    const SOURCE: &str = "let a = 1;";

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from(PATH_A), SOURCE.as_bytes());
    fs.insert(Utf8PathBuf::from(PATH_B), SOURCE.as_bytes());
    fs.insert(Utf8PathBuf::from(OTHER_PATH), SOURCE.as_bytes());
    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/project");
    let other_project_key = workspace
        .open_project(OpenProjectParams {
            path: BiomePath::new("/other"),
            open_uninitialized: true,
        })
        .unwrap()
        .project_key;

    for (key, path) in [
        (project_key, PATH_A),
        (project_key, PATH_B),
        (other_project_key, OTHER_PATH),
    ] {
        workspace
            .open_file(OpenFileParams {
                project_key: key,
                path: BiomePath::new(path),
                content: FileContent::from_client(SOURCE),
                document_file_source: None,
                persist_node_cache: false,
                inline_config: None,
                editor_features: None,
            })
            .unwrap();
    }

    assert_eq!(
        workspace.get_db().parsed_sources_len(),
        3,
        "opening all three files must add three entries to the parsed source cache"
    );

    workspace
        .close_file(CloseFileParams {
            project_key,
            path: BiomePath::new(PATH_A),
        })
        .unwrap();

    assert!(
        workspace
            .get_db()
            .get_parsed_source(Utf8Path::new(PATH_A))
            .is_none(),
        "closing a file must evict its cached parsed source"
    );
    assert!(
        workspace
            .get_db()
            .get_parsed_source(Utf8Path::new(PATH_B))
            .is_some(),
        "closing a file must not evict the cached parsed source of a file that is still open"
    );
    assert_eq!(
        workspace.get_db().parsed_sources_len(),
        2,
        "closing a file must remove only its own entry from the parsed source cache"
    );

    workspace
        .close_project(CloseProjectParams { project_key })
        .unwrap();

    assert!(
        workspace
            .get_db()
            .get_parsed_source(Utf8Path::new(PATH_B))
            .is_none(),
        "closing a project must evict cached parsed sources still open under its root"
    );
    assert!(
        workspace
            .get_db()
            .get_parsed_source(Utf8Path::new(OTHER_PATH))
            .is_some(),
        "closing a project must not evict cached parsed sources outside its root"
    );
    assert_eq!(
        workspace.get_db().parsed_sources_len(),
        1,
        "closing a project must remove only the entries under its root from the parsed source cache"
    );
}

#[test]
fn process_file_preserves_embedded_content_after_formatting() {
    const PATH: &str = "/project/file.html";
    const SOURCE: &str = "<style>#id{color:red}</style><div></div>";

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from(PATH), SOURCE.as_bytes());
    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/project");
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                html: Some(HtmlConfiguration {
                    experimental_full_support_enabled: Some(true.into()),
                    ..Default::default()
                }),
                ..Default::default()
            }))),
            inline_configuration: None,
        })
        .unwrap();
    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(PATH),
            content: FileContent::from_client(SOURCE),
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let result = workspace
        .process_file(ProcessFileParams {
            project_key,
            path: BiomePath::new(PATH),
            content: FileContent::FromServer,
            categories: RuleCategoriesBuilder::default().with_syntax().build(),
            only: vec![],
            skip: vec![],
            enabled_rules: vec![],
            fix_file_mode: Some(FixFileMode::SafeFixes),
            suppression_reason: None,
            format: true,
            write: true,
            include_code_fix: false,
            max_diagnostics: None,
            diagnostic_level: Severity::Hint,
            enforce_assist: false,
            skip_parse_errors: false,
        })
        .unwrap();

    let output = result.output.unwrap();
    assert!(output.contains("#id"));
    assert!(output.contains("color: red"));
    assert!(!output.contains("<style></style>"));
    assert_eq!(
        workspace
            .get_file_content(GetFileContentParams {
                project_key,
                path: BiomePath::new(PATH),
            })
            .unwrap(),
        SOURCE
    );
}

#[test]
fn process_file_reports_syntax_errors_for_formatted_output() {
    const PATH: &str = "/project/file.js";
    const SOURCE: &str = "let    a    =    1;\nlet b = ;\nlet c = 3;\n";

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from(PATH), SOURCE.as_bytes());
    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/project");
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                formatter: Some(FormatterConfiguration {
                    format_with_errors: Some(true.into()),
                    ..Default::default()
                }),
                ..Default::default()
            }))),
            inline_configuration: None,
        })
        .unwrap();
    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(PATH),
            content: FileContent::from_client(SOURCE),
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let result = workspace
        .process_file(ProcessFileParams {
            project_key,
            path: BiomePath::new(PATH),
            content: FileContent::FromServer,
            categories: RuleCategoriesBuilder::default().with_syntax().build(),
            only: vec![],
            skip: vec![],
            enabled_rules: vec![],
            fix_file_mode: None,
            suppression_reason: None,
            format: true,
            write: true,
            include_code_fix: false,
            max_diagnostics: None,
            diagnostic_level: Severity::Hint,
            enforce_assist: false,
            skip_parse_errors: false,
        })
        .unwrap();

    let output = result.output.unwrap();
    assert_eq!(output, "let a = 1;\nlet b = ;\nlet c = 3;\n");
    assert_eq!(result.parse_errors, 1);
    assert_eq!(result.diagnostics.len(), 1);
    let span = result.diagnostics[0].location().span.unwrap();
    assert_eq!(span.start(), TextSize::from(19));
    assert_eq!(&output[span], ";");
}

#[test]
fn process_file_reports_syntax_errors_added_by_formatting() {
    const PATH: &str = "/project/file.json";
    const SOURCE: &str = "{\n\"a\": 1\n}\n";

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from(PATH), SOURCE.as_bytes());
    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/project");
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                json: Some(JsonConfiguration {
                    formatter: Some(JsonFormatterConfiguration {
                        trailing_commas: Some(TrailingCommas::All),
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            }))),
            inline_configuration: None,
        })
        .unwrap();
    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(PATH),
            content: FileContent::from_client(SOURCE),
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let result = workspace
        .process_file(ProcessFileParams {
            project_key,
            path: BiomePath::new(PATH),
            content: FileContent::FromServer,
            categories: RuleCategoriesBuilder::default().with_syntax().build(),
            only: vec![],
            skip: vec![],
            enabled_rules: vec![],
            fix_file_mode: None,
            suppression_reason: None,
            format: true,
            write: true,
            include_code_fix: false,
            max_diagnostics: None,
            diagnostic_level: Severity::Hint,
            enforce_assist: false,
            skip_parse_errors: false,
        })
        .unwrap();

    let output = result.output.unwrap();
    assert_eq!(output, "{\n\t\"a\": 1,\n}\n");
    assert_eq!(result.parse_errors, 1);
    assert_eq!(result.diagnostics.len(), 1);
    let span = result.diagnostics[0].location().span.unwrap();
    assert_eq!(&output[span], "}");
}

/// Formats and writes an HTML document with full HTML support enabled,
/// requesting only syntax diagnostics.
fn process_html_file_with_syntax_category(
    source: &str,
    configuration: Configuration,
) -> ProcessFileResult {
    const PATH: &str = "/project/file.html";

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from(PATH), source.as_bytes());
    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/project");
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                html: Some(HtmlConfiguration {
                    experimental_full_support_enabled: Some(true.into()),
                    ..Default::default()
                }),
                ..configuration
            }))),
            inline_configuration: None,
        })
        .unwrap();
    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(PATH),
            content: FileContent::from_client(source),
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    workspace
        .process_file(ProcessFileParams {
            project_key,
            path: BiomePath::new(PATH),
            content: FileContent::FromServer,
            categories: RuleCategoriesBuilder::default().with_syntax().build(),
            only: vec![],
            skip: vec![],
            enabled_rules: vec![],
            fix_file_mode: None,
            suppression_reason: None,
            format: true,
            write: true,
            include_code_fix: false,
            max_diagnostics: None,
            diagnostic_level: Severity::Hint,
            enforce_assist: false,
            skip_parse_errors: false,
        })
        .unwrap()
}

#[test]
fn process_file_reports_snippet_syntax_errors_for_formatted_output() {
    let result = process_html_file_with_syntax_category(
        "<div>\n\n\n</div>\n<script>let b = ;</script>\n",
        Configuration {
            formatter: Some(FormatterConfiguration {
                format_with_errors: Some(true.into()),
                ..Default::default()
            }),
            ..Default::default()
        },
    );

    let output = result.output.unwrap();
    assert_eq!(output, "<div></div>\n<script>\nlet b = ;\n</script>\n");
    assert_eq!(result.parse_errors, 1);
    assert_eq!(result.diagnostics.len(), 1);
    let span = result.diagnostics[0].location().span.unwrap();
    assert_eq!(span.start(), TextSize::from(29));
    assert_eq!(&output[span], ";");
}

#[test]
fn process_file_reports_snippet_syntax_errors_added_by_formatting() {
    let result = process_html_file_with_syntax_category(
        "<script type=\"application/json\">{\n\"a\": 1\n}</script>\n",
        Configuration {
            json: Some(JsonConfiguration {
                formatter: Some(JsonFormatterConfiguration {
                    trailing_commas: Some(TrailingCommas::All),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        },
    );

    let output = result.output.unwrap();
    assert_eq!(
        output,
        "<script type=\"application/json\">\n{\n\t\"a\": 1,\n}\n</script>\n"
    );
    assert_eq!(result.parse_errors, 1);
    assert_eq!(result.diagnostics.len(), 1);
    let span = result.diagnostics[0].location().span.unwrap();
    assert_eq!(&output[span], "}");
}

#[test]
fn change_file_resumes_module_update_after_cancellation() {
    const BASE_PATH: &str = "/project/base.ts";
    const INDEX_PATH: &str = "/project/index.ts";
    const OLD_BASE: &str = "export function task(): void {}";
    const NEW_BASE: &str = "export async function task(): Promise<void> {}";

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from(BASE_PATH), OLD_BASE.as_bytes());
    fs.insert(
        Utf8PathBuf::from(INDEX_PATH),
        b"import { task } from './base';\ntask();",
    );
    let (watcher_tx, _) = crossbeam::channel::unbounded();
    let (service_tx, _) = tokio::sync::watch::channel(ServiceNotification::IndexUpdated);
    let mut workspace = LocalWorkspace::new(
        Arc::new(fs),
        watcher_tx,
        service_tx,
        Arc::new(NoopQueryProvider {}),
        None,
    );
    workspace.db_state = DbState::lsp(workspace.server.fs.clone());
    let OpenProjectResult { project_key } = workspace
        .open_project(OpenProjectParams {
            path: BiomePath::new("/project"),
            open_uninitialized: true,
        })
        .unwrap();

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::TypeAware,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::default())),
            inline_configuration: None,
        })
        .unwrap();
    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(BASE_PATH),
            content: FileContent::FromClient {
                content: OLD_BASE.into(),
                version: 1,
            },
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let initial_diagnostics = workspace
        .pull_diagnostics(PullDiagnosticsParams {
            path: BiomePath::new(INDEX_PATH),
            only: vec![AnalyzerSelector::from_str("lint/nursery/noFloatingPromises").unwrap()],
            skip: vec![],
            enabled_rules: vec![],
            project_key,
            categories: Default::default(),
            include_code_fix: false,
            inline_config: None,
            max_diagnostics: None,
            diagnostic_level: Severity::Hint,
            enforce_assist: false,
        })
        .unwrap();
    assert!(initial_diagnostics.diagnostics.is_empty());

    let params = ChangeFileParams {
        project_key,
        path: BiomePath::new(BASE_PATH),
        content: NEW_BASE.into(),
        version: 2,
        inline_config: None,
        editor_features: None,
    };
    workspace
        .server
        .cancel_change_file_after_document_update
        .store(true, Ordering::Release);

    let cancelled = salsa::Cancelled::catch(AssertUnwindSafe(|| {
        workspace.as_workspace().change_file(params.clone())
    }));
    assert!(matches!(cancelled, Err(salsa::Cancelled::PendingWrite)));

    let db = workspace.get_db();
    let module = db
        .module_for_path(Utf8Path::new(BASE_PATH))
        .expect("base module must remain registered");
    let ModuleInfoKind::Js(js_info) = module.kind(&db) else {
        panic!("base module must be JavaScript");
    };
    assert!(!format!("{:?}", js_info.raw_types).contains("Promise"));
    drop(db);

    workspace.change_file(params).unwrap();

    let db = workspace.get_db();
    let module = db
        .module_for_path(Utf8Path::new(BASE_PATH))
        .expect("base module must remain registered");
    let ModuleInfoKind::Js(js_info) = module.kind(&db) else {
        panic!("base module must be JavaScript");
    };
    assert!(format!("{:?}", js_info.raw_types).contains("Promise"));
    drop(db);

    let diagnostics = workspace
        .pull_diagnostics(PullDiagnosticsParams {
            path: BiomePath::new(INDEX_PATH),
            only: vec![AnalyzerSelector::from_str("lint/nursery/noFloatingPromises").unwrap()],
            skip: vec![],
            enabled_rules: vec![],
            project_key,
            categories: Default::default(),
            include_code_fix: false,
            inline_config: None,
            max_diagnostics: None,
            diagnostic_level: Severity::Hint,
            enforce_assist: false,
        })
        .unwrap();
    assert_eq!(diagnostics.diagnostics.len(), 1);
}

/// Creates an Owned-mode workspace, which is the mode of the daemon, with a
/// project at `/project` that has the default configuration and isn't
/// scanned.
fn lsp_workspace_with_project(fs: &Arc<MemoryFileSystem>) -> (LocalWorkspace, ProjectKey) {
    let (watcher_tx, _) = crossbeam::channel::unbounded();
    let (service_tx, _) = tokio::sync::watch::channel(ServiceNotification::IndexUpdated);
    let mut workspace = LocalWorkspace::new(
        fs.clone(),
        watcher_tx,
        service_tx,
        Arc::new(NoopQueryProvider {}),
        None,
    );
    workspace.db_state = DbState::lsp(workspace.server.fs.clone());
    let OpenProjectResult { project_key } = workspace
        .open_project(OpenProjectParams {
            path: BiomePath::new("/project"),
            open_uninitialized: true,
        })
        .unwrap();
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::default())),
            inline_configuration: None,
        })
        .unwrap();
    (workspace, project_key)
}

/// Scans the whole project without watching it, as each
/// `biome check --use-server` run does.
fn scan_without_watching(workspace: &LocalWorkspace, project_key: ProjectKey) {
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: true,
            scan_kind: ScanKind::Project,
            verbose: false,
            load_configuration_only: false,
            configuration: None,
            inline_configuration: None,
        })
        .unwrap();
}

/// Opens `path` from the filesystem, reads its syntax tree, and closes it, as
/// one `biome check --use-server` run does with a file. Returns the source
/// that the file was opened as, and the root of its syntax tree.
fn check_file(
    workspace: &LocalWorkspace,
    project_key: ProjectKey,
    path: &str,
) -> (Source, JsSyntaxNode) {
    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(path),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();
    let db = workspace.get_db();
    let source = db.get_parsed_source(Utf8Path::new(path)).unwrap();
    let root = source.parsed(&db).syntax::<JsLanguage>();
    drop(db);
    workspace
        .close_file(CloseFileParams {
            project_key,
            path: BiomePath::new(path),
        })
        .unwrap();
    (source, root)
}

/// Returns how many [Source] and [FileViews] inputs Salsa allocated.
fn allocated_file_inputs(workspace: &LocalWorkspace) -> (usize, usize) {
    let db = workspace.get_db();
    (
        Source::ingredient(&db).entries(db.zalsa()).count(),
        FileViews::ingredient(&db).entries(db.zalsa()).count(),
    )
}

/// Returns whether the JavaScript module at `path` exports `name`.
#[cfg(feature = "module_graph")]
fn module_exports(workspace: &LocalWorkspace, path: &str, name: &str) -> bool {
    let db = workspace.get_db();
    let Some(module) = db.module_for_path(Utf8Path::new(path)) else {
        return false;
    };
    let ModuleInfoKind::Js(info) = module.kind(&db) else {
        return false;
    };
    info.exports.get(name).is_some()
}

/// Scanning a project again updates the inputs that the previous scan
/// published for its files, instead of allocating new ones, and the updated
/// inputs hold the content that the latest scan read.
#[test]
fn owned_rescan_updates_existing_inputs() {
    const PATH: &str = "/project/index.js";
    const UPDATED: &str = "export const other = 2;";

    let fs = Arc::new(MemoryFileSystem::default());
    fs.insert(Utf8PathBuf::from(PATH), b"export const value = 1;");
    let (workspace, project_key) = lsp_workspace_with_project(&fs);

    scan_without_watching(&workspace, project_key);
    let db = workspace.get_db();
    let first = db.get_parsed_source(Utf8Path::new(PATH)).unwrap();
    #[cfg(feature = "module_graph")]
    let first_module = db.module_for_path(Utf8Path::new(PATH)).unwrap();
    drop(db);

    // The first rescan reads changed content, and the second one unchanged
    // content.
    fs.insert(Utf8PathBuf::from(PATH), UPDATED.as_bytes());
    for _ in 0..2 {
        scan_without_watching(&workspace, project_key);

        let db = workspace.get_db();
        let rescanned = db.get_parsed_source(Utf8Path::new(PATH)).unwrap();
        assert_eq!(first.as_id(), rescanned.as_id());
        assert_eq!(&**rescanned.text(&db), UPDATED);
        #[cfg(feature = "module_graph")]
        {
            let module = db.module_for_path(Utf8Path::new(PATH)).unwrap();
            assert_eq!(first_module.as_id(), module.as_id());
            assert_eq!(ModuleInfo::ingredient(&db).entries(db.zalsa()).count(), 1);
            drop(db);
            assert!(module_exports(&workspace, PATH, "other"));
            assert!(!module_exports(&workspace, PATH, "value"));
        }
        assert_eq!(allocated_file_inputs(&workspace), (1, 1));
    }
}

/// A rescan updates the nested settings of a project on its existing project
/// input, instead of allocating a new input.
#[test]
fn owned_rescan_updates_existing_project_input() {
    const NESTED_CONFIG: &str = "/project/packages/a/biome.json";

    let fs = Arc::new(MemoryFileSystem::default());
    fs.insert(Utf8PathBuf::from(NESTED_CONFIG), br#"{ "root": false }"#);
    fs.insert(
        Utf8PathBuf::from("/project/packages/a/index.js"),
        b"export const value = 1;",
    );
    let (workspace, project_key) = lsp_workspace_with_project(&fs);
    let project_inputs = || {
        let db = workspace.get_db();
        ProjectInput::ingredient(&db).entries(db.zalsa()).count()
    };
    let nested_settings = || {
        let db = workspace.get_db();
        db.get_project(&project_key)
            .map(|project| project.nested_settings(&db).len())
    };

    scan_without_watching(&workspace, project_key);
    let project_input_count = project_inputs();
    assert_eq!(nested_settings(), Some(1));

    scan_without_watching(&workspace, project_key);
    assert_eq!(project_inputs(), project_input_count);
    assert_eq!(nested_settings(), Some(1));
}

#[test]
fn owned_scan_loads_hidden_nested_configuration() {
    let fs = Arc::new(MemoryFileSystem::default());
    fs.insert(
        Utf8PathBuf::from("/project/packages/a/.biome.json"),
        br#"{ "root": false }"#,
    );
    fs.insert(
        Utf8PathBuf::from("/project/packages/a/index.js"),
        b"export const value = 1;",
    );
    let (workspace, project_key) = lsp_workspace_with_project(&fs);

    scan_without_watching(&workspace, project_key);

    let db = workspace.get_db();
    assert_eq!(
        db.get_project(&project_key)
            .map(|project| project.nested_settings(&db).len()),
        Some(1)
    );
}

/// A scan resolves pnpm catalog versions for a package when its nested
/// configuration file enables catalogs, even though the scan reads that file
/// after the package manifest.
#[test]
fn owned_scan_applies_catalogs_of_nested_settings() {
    const PACKAGE: &str = "/project/packages/app";

    let fs = Arc::new(MemoryFileSystem::default());
    fs.insert(
        Utf8PathBuf::from("/project/pnpm-workspace.yaml"),
        b"catalogs:\n  react19:\n    react: 19.0.0\n",
    );
    fs.insert(
        Utf8PathBuf::from("/project/packages/app/package.json"),
        br#"{ "name": "app", "dependencies": { "react": "catalog:react19" } }"#,
    );
    fs.insert(
        Utf8PathBuf::from("/project/packages/app/biome.json"),
        br#"{ "root": false, "javascript": { "resolver": { "experimentalPnpmCatalogs": true } } }"#,
    );
    let (workspace, project_key) = lsp_workspace_with_project(&fs);

    scan_without_watching(&workspace, project_key);

    let manifest = workspace
        .project_layout
        .get_node_manifest_for_package(Utf8Path::new(PACKAGE))
        .expect("package manifest should be indexed");
    let react = manifest
        .catalog
        .as_ref()
        .and_then(|catalogs| catalogs.named.get("react19"))
        .and_then(|dependencies| dependencies.get("react"));
    assert_eq!(react, Some("19.0.0"));
}

/// When a manifest changed since the previous scan, a rescan applies it
/// before it indexes the files that depend on it.
#[test]
fn owned_rescan_applies_changed_manifest_first() {
    const MANIFEST: &str = "/project/package.json";
    const PATH: &str = "/project/index.js";

    let fs = Arc::new(MemoryFileSystem::default());
    fs.insert(Utf8PathBuf::from(MANIFEST), br#"{ "type": "module" }"#);
    fs.insert(Utf8PathBuf::from(PATH), b"export const value = 1;");
    let (workspace, project_key) = lsp_workspace_with_project(&fs);
    let is_script = || {
        let db = workspace.get_db();
        let source = db.get_parsed_source(Utf8Path::new(PATH)).unwrap();
        matches!(
            db.source_from_index(source.file_source_index(&db)),
            Some(DocumentFileSource::Js(js)) if js.is_script()
        )
    };

    scan_without_watching(&workspace, project_key);
    assert!(!is_script());

    fs.insert(Utf8PathBuf::from(MANIFEST), br#"{ "type": "commonjs" }"#);
    scan_without_watching(&workspace, project_key);
    assert!(is_script());
}

/// A rescan updates the inputs of the manifests and configuration files that
/// changed since the previous scan, instead of allocating new ones.
#[test]
fn owned_rescan_updates_inputs_of_changed_manifests() {
    const CONFIGURATION: &str = "/project/biome.json";
    const MANIFEST: &str = "/project/package.json";
    const PATH: &str = "/project/index.js";

    let fs = Arc::new(MemoryFileSystem::default());
    fs.insert(Utf8PathBuf::from(CONFIGURATION), b"{}");
    fs.insert(Utf8PathBuf::from(MANIFEST), br#"{ "name": "first" }"#);
    fs.insert(Utf8PathBuf::from(PATH), b"export const value = 1;");
    let (workspace, project_key) = lsp_workspace_with_project(&fs);
    let parsed_source = |path: &str| {
        workspace
            .get_db()
            .get_parsed_source(Utf8Path::new(path))
            .unwrap()
    };

    scan_without_watching(&workspace, project_key);
    let configuration = parsed_source(CONFIGURATION);
    let manifest = parsed_source(MANIFEST);
    let allocated = allocated_file_inputs(&workspace);

    fs.insert(
        Utf8PathBuf::from(CONFIGURATION),
        br#"{ "formatter": { "enabled": true } }"#,
    );
    fs.insert(Utf8PathBuf::from(MANIFEST), br#"{ "name": "second" }"#);
    scan_without_watching(&workspace, project_key);

    assert_eq!(configuration.as_id(), parsed_source(CONFIGURATION).as_id());
    assert_eq!(manifest.as_id(), parsed_source(MANIFEST).as_id());
    assert_eq!(allocated_file_inputs(&workspace), allocated);
    let package = workspace
        .project_layout
        .get_node_manifest_for_package(Utf8Path::new("/project"))
        .unwrap();
    assert_eq!(package.name.as_deref(), Some("second"));
}

/// A scan without a scanner indexes only the root manifest. It updates the
/// inputs of the manifest when the manifest changed since the previous scan,
/// instead of allocating new ones.
#[test]
fn owned_manifest_rescan_updates_inputs_of_changed_manifest() {
    const MANIFEST: &str = "/project/package.json";

    let fs = Arc::new(MemoryFileSystem::default());
    fs.insert(Utf8PathBuf::from(MANIFEST), br#"{ "name": "first" }"#);
    let (workspace, project_key) = lsp_workspace_with_project(&fs);
    let scan = || {
        workspace
            .scan_project(ScanProjectParams {
                project_key,
                watch: false,
                force: true,
                scan_kind: ScanKind::NoScanner,
                verbose: false,
                load_configuration_only: false,
                configuration: None,
                inline_configuration: None,
            })
            .unwrap();
    };

    scan();
    let manifest = workspace
        .get_db()
        .get_parsed_source(Utf8Path::new(MANIFEST))
        .unwrap();

    fs.insert(Utf8PathBuf::from(MANIFEST), br#"{ "name": "second" }"#);
    scan();

    let rescanned = workspace
        .get_db()
        .get_parsed_source(Utf8Path::new(MANIFEST))
        .unwrap();
    assert_eq!(manifest.as_id(), rescanned.as_id());
    assert_eq!(allocated_file_inputs(&workspace), (1, 1));
    let package = workspace
        .project_layout
        .get_node_manifest_for_package(Utf8Path::new("/project"))
        .unwrap();
    assert_eq!(package.name.as_deref(), Some("second"));
}

/// A file that no client has open and that the scanner doesn't index keeps
/// its inputs after its last client closes it. Opening the file again updates
/// those inputs instead of allocating new ones. Opening it sets its text again,
/// so reading the file after it's opened again parses its text again.
#[test]
fn owned_reopened_file_reuses_its_inputs() {
    const PATH: &str = "/project/index.js";
    const UPDATED: &str = "export const value = 2;";

    let fs = Arc::new(MemoryFileSystem::default());
    fs.insert(Utf8PathBuf::from(PATH), b"export const value = 1;");
    let (workspace, project_key) = lsp_workspace_with_project(&fs);

    let (first, first_root) = check_file(&workspace, project_key, PATH);
    let (second, second_root) = check_file(&workspace, project_key, PATH);
    assert_eq!(first.as_id(), second.as_id());
    // The key of a node identifies the allocation of its tree. The first tree
    // is still alive, so a new parse can't reuse its allocation.
    assert!(first_root.key() != second_root.key());

    fs.insert(Utf8PathBuf::from(PATH), UPDATED.as_bytes());
    let (third, _) = check_file(&workspace, project_key, PATH);
    assert_eq!(first.as_id(), third.as_id());
    assert_eq!(&**third.text(&workspace.get_db()), UPDATED);
    assert_eq!(allocated_file_inputs(&workspace), (1, 1));
}

/// Each `biome check --use-server` run connects as a new client, and opens the
/// files that the scanner doesn't index with the content it read. The inputs
/// that a file kept after the previous client closed it are reused by the next
/// client, and by a scan that publishes the content on disk instead.
#[cfg(feature = "module_graph")]
#[test]
fn owned_new_clients_reuse_inputs_of_closed_file() {
    const PATH: &str = "/project/index.js";
    const UPDATED: &str = "export const value = 2;";

    let fs = Arc::new(MemoryFileSystem::default());
    fs.insert(Utf8PathBuf::from(PATH), b"export const value = 1;");
    let (workspace, project_key) = lsp_workspace_with_project(&fs);

    for (id, content) in [(1, "export const value = 1;"), (2, UPDATED)] {
        let client = client(&workspace, id);
        open_in(&client, project_key, PATH, content);
        client
            .close_file(CloseFileParams {
                project_key,
                path: BiomePath::new(PATH),
            })
            .unwrap();
    }
    assert_eq!(allocated_file_inputs(&workspace), (1, 1));

    fs.insert(Utf8PathBuf::from(PATH), UPDATED.as_bytes());
    scan_without_watching(&workspace, project_key);
    let db = workspace.get_db();
    let scanned = db.get_parsed_source(Utf8Path::new(PATH)).unwrap();
    assert_eq!(&**scanned.text(&db), UPDATED);
    drop(db);
    assert_eq!(allocated_file_inputs(&workspace), (1, 1));
}

/// A scan publishes again the inputs that a file kept after its last client
/// closed it, instead of allocating new ones, whether or not the file changed
/// meanwhile.
#[test]
fn owned_scan_reuses_inputs_of_closed_files() {
    const UNCHANGED_PATH: &str = "/project/unchanged.js";
    const CHANGED_PATH: &str = "/project/changed.js";
    const UPDATED: &str = "export const value = 2;";

    let fs = Arc::new(MemoryFileSystem::default());
    fs.insert(
        Utf8PathBuf::from(UNCHANGED_PATH),
        b"export const value = 1;",
    );
    fs.insert(Utf8PathBuf::from(CHANGED_PATH), b"export const value = 1;");
    let (workspace, project_key) = lsp_workspace_with_project(&fs);

    let (unchanged, _) = check_file(&workspace, project_key, UNCHANGED_PATH);
    let (changed, _) = check_file(&workspace, project_key, CHANGED_PATH);
    fs.insert(Utf8PathBuf::from(CHANGED_PATH), UPDATED.as_bytes());
    scan_without_watching(&workspace, project_key);

    let db = workspace.get_db();
    let scanned_unchanged = db.get_parsed_source(Utf8Path::new(UNCHANGED_PATH)).unwrap();
    let scanned_changed = db.get_parsed_source(Utf8Path::new(CHANGED_PATH)).unwrap();
    assert_eq!(unchanged.as_id(), scanned_unchanged.as_id());
    assert_eq!(changed.as_id(), scanned_changed.as_id());
    assert_eq!(&**scanned_changed.text(&db), UPDATED);
    drop(db);
    assert_eq!(allocated_file_inputs(&workspace), (2, 2));
}

/// Clears a pause flag when dropped.
///
/// A panicking assertion inside [std::thread::scope] would otherwise leave the paused thread
/// spinning, and the scope would wait for it forever instead of reporting the failure.
struct ClearOnDrop<'a>(&'a AtomicBool);

impl Drop for ClearOnDrop<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

#[test]
fn vcs_ignore_refresh_keeps_concurrent_settings_updates() {
    const TIMEOUT: Duration = Duration::from_secs(5);

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from("/project/.gitignore"), "ignored.js\n");
    let (watcher_tx, _) = crossbeam::channel::unbounded();
    let (service_tx, _) = tokio::sync::watch::channel(ServiceNotification::IndexUpdated);
    let mut workspace = LocalWorkspace::new(
        Arc::new(fs),
        watcher_tx,
        service_tx,
        Arc::new(NoopQueryProvider {}),
        None,
    );
    workspace.db_state = DbState::lsp(workspace.server.fs.clone());
    let OpenProjectResult { project_key } = workspace
        .open_project(OpenProjectParams {
            path: BiomePath::new("/project"),
            open_uninitialized: true,
        })
        .unwrap();
    let update_settings = |formatter_enabled: bool| {
        workspace
            .scan_project(ScanProjectParams {
                project_key,
                watch: false,
                force: false,
                scan_kind: ScanKind::NoScanner,
                verbose: false,
                load_configuration_only: false,
                configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                    vcs: Some(VcsConfiguration {
                        enabled: Some(true.into()),
                        client_kind: Some(VcsClientKind::Git),
                        use_ignore_file: Some(true.into()),
                        ..Default::default()
                    }),
                    formatter: Some(FormatterConfiguration {
                        enabled: Some(formatter_enabled.into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                }))),
                inline_configuration: None,
            })
            .unwrap();
    };
    update_settings(true);

    let test_state = &workspace.server.scanner_test_state;
    test_state
        .pause_vcs_ignore_publish
        .store(true, Ordering::Release);
    let (refresh_paused, refresh_result) = std::thread::scope(|scope| {
        let resume_refresh = ClearOnDrop(&test_state.pause_vcs_ignore_publish);
        let refresh_workspace = &workspace;
        let refresh = scope.spawn(move || {
            refresh_workspace
                .as_workspace()
                .refresh_project_vcs_ignore_settings(project_key)
        });
        let refresh_paused = wait_until(TIMEOUT, || {
            test_state
                .vcs_ignore_publish_attempts
                .load(Ordering::Acquire)
                >= 1
        });
        if refresh_paused {
            update_settings(false);
        }
        drop(resume_refresh);
        (refresh_paused, refresh.join().unwrap())
    });

    assert!(refresh_paused, "the refresh did not read the ignore files");
    refresh_result.unwrap();
    let settings = workspace
        .as_workspace()
        .project_get_root_settings(project_key)
        .unwrap();
    assert_eq!(settings.formatter.enabled, Some(false.into()));
    assert!(settings.vcs_settings.is_ignored(
        &BiomePath::new("/project/ignored.js"),
        false,
        IgnoreKind::Ancestors
    ));
}

#[test]
fn scanner_epoch_queues_setters_without_cancelling_scan() {
    const PATH: &str = "/project/package.json";
    const TIMEOUT: Duration = Duration::from_secs(5);

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from(PATH), b"{}");
    let (watcher_tx, _) = crossbeam::channel::unbounded();
    let (service_tx, _) = tokio::sync::watch::channel(ServiceNotification::IndexUpdated);
    let mut workspace = LocalWorkspace::new(
        Arc::new(fs),
        watcher_tx,
        service_tx,
        Arc::new(NoopQueryProvider {}),
        None,
    );
    workspace.db_state = DbState::lsp(workspace.server.fs.clone());
    let OpenProjectResult { project_key } = workspace
        .open_project(OpenProjectParams {
            path: BiomePath::new("/project"),
            open_uninitialized: true,
        })
        .unwrap();
    // The settings are set without `scan_project`, so that the scan below
    // doesn't apply them again before it reads them.
    let update = workspace
        .as_workspace()
        .update_settings(UpdateSettingsParams {
            project_key,
            workspace_directory: Some(BiomePath::new("/project")),
            configuration: Configuration::default(),
            extended_configurations: vec![],
            module_graph_resolution_kind: ModuleGraphResolutionKind::None,
            configuration_without_inline: None,
        })
        .unwrap();
    assert!(update.diagnostics.is_empty());

    let test_state = &workspace.server.scanner_test_state;
    test_state
        .pause_file_settings_read
        .store(true, Ordering::Release);
    let initial_setter_attempts = workspace.db_state.setter_gate_attempts();

    let (scan_paused, setter_queued, pending_setters, scan_result, update_result) =
        std::thread::scope(|scope| {
            let scan_workspace = &workspace;
            let scan = scope.spawn(move || {
                scan_workspace
                    .as_workspace()
                    .scan_project(ScanProjectParams {
                        project_key,
                        watch: false,
                        force: true,
                        scan_kind: ScanKind::Project,
                        verbose: false,
                        load_configuration_only: false,
                        configuration: None,
                        inline_configuration: None,
                    })
            });
            let scan_paused = wait_until(TIMEOUT, || {
                test_state
                    .file_settings_read_attempts
                    .load(Ordering::Acquire)
                    >= 1
            });

            let update = scan_paused.then(|| {
                let update_workspace = &workspace;
                scope.spawn(move || {
                    update_workspace
                        .as_workspace()
                        .update_settings(UpdateSettingsParams {
                            project_key,
                            workspace_directory: Some(BiomePath::new("/project")),
                            configuration: Configuration::default(),
                            extended_configurations: vec![],
                            module_graph_resolution_kind: ModuleGraphResolutionKind::None,
                            configuration_without_inline: None,
                        })
                })
            });
            let setter_queued = update.as_ref().is_some_and(|_| {
                wait_until(TIMEOUT, || {
                    workspace.db_state.setter_gate_attempts() > initial_setter_attempts
                })
            });
            let pending_setters = workspace.db_state.pending_setters();

            test_state
                .pause_file_settings_read
                .store(false, Ordering::Release);
            let scan_result = scan.join().unwrap();
            let update_result = update.map(|update| update.join().unwrap());

            (
                scan_paused,
                setter_queued,
                pending_setters,
                scan_result,
                update_result,
            )
        });

    assert!(scan_paused, "the scanner did not reach the settings read");
    assert!(
        setter_queued,
        "the settings update did not reach the setter gate"
    );
    assert_eq!(
        pending_setters, 0,
        "a setter queued behind the scanner epoch must not cancel reads"
    );
    assert!(scan_result.is_ok());
    assert!(
        update_result
            .is_some_and(|result| result.is_ok_and(|update| update.diagnostics.is_empty()))
    );
    assert_eq!(
        test_state.project_scan_attempts.load(Ordering::Acquire),
        1,
        "the project scan should not restart"
    );
    assert_eq!(
        test_state.file_index_attempts.load(Ordering::Acquire),
        1,
        "the file indexing operation should not restart"
    );
    assert_eq!(
        test_state.file_commit_attempts.load(Ordering::Acquire),
        1,
        "the parsed file should be committed once"
    );
}

#[test]
fn incremental_index_retries_pending_write() {
    const PATH: &str = "/project/package.json";
    const TIMEOUT: Duration = Duration::from_secs(5);

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from(PATH), b"{}");
    let (watcher_tx, _) = crossbeam::channel::unbounded();
    let (service_tx, _) = tokio::sync::watch::channel(ServiceNotification::IndexUpdated);
    let mut workspace = LocalWorkspace::new(
        Arc::new(fs),
        watcher_tx,
        service_tx,
        Arc::new(NoopQueryProvider {}),
        None,
    );
    workspace.db_state = DbState::lsp(workspace.server.fs.clone());
    let OpenProjectResult { project_key } = workspace
        .open_project(OpenProjectParams {
            path: BiomePath::new("/project"),
            open_uninitialized: true,
        })
        .unwrap();
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::default())),
            inline_configuration: None,
        })
        .unwrap();

    let retained_db = workspace.get_db();
    let test_state = &workspace.server.scanner_test_state;
    test_state
        .pause_file_settings_read
        .store(true, Ordering::Release);
    let initial_index_attempts = test_state.file_index_attempts.load(Ordering::Acquire);
    let initial_settings_read_attempts = test_state
        .file_settings_read_attempts
        .load(Ordering::Acquire);

    let (setter_pending, first_attempt_paused, retry_observed, update_result, index_result) =
        std::thread::scope(|scope| {
            let update_workspace = &workspace;
            let update = scope.spawn(move || {
                update_workspace
                    .as_workspace()
                    .scan_project(ScanProjectParams {
                        project_key,
                        watch: false,
                        force: false,
                        scan_kind: ScanKind::NoScanner,
                        verbose: false,
                        load_configuration_only: false,
                        configuration: Some(ProjectConfiguration::Inline(Box::default())),
                        inline_configuration: None,
                    })
            });
            let setter_pending = wait_until(TIMEOUT, || workspace.db_state.pending_setters() == 1);

            let index = setter_pending.then(|| {
                let index_workspace = workspace.as_workspace();
                scope.spawn(move || {
                    WorkspaceScannerBridge::index_file(
                        &index_workspace,
                        project_key,
                        BiomePath::new(PATH),
                        IndexTrigger::Update,
                    )
                })
            });
            let first_attempt_paused = index.as_ref().is_some_and(|_| {
                wait_until(TIMEOUT, || {
                    test_state
                        .file_settings_read_attempts
                        .load(Ordering::Acquire)
                        > initial_settings_read_attempts
                })
            });
            test_state
                .pause_file_settings_read
                .store(false, Ordering::Release);
            let retry_observed = first_attempt_paused
                && wait_until(TIMEOUT, || {
                    test_state.file_index_attempts.load(Ordering::Acquire)
                        >= initial_index_attempts + 2
                });

            drop(retained_db);
            let update_result = update.join();
            let index_result = index.map(|index| index.join());

            (
                setter_pending,
                first_attempt_paused,
                retry_observed,
                update_result,
                index_result,
            )
        });

    assert!(setter_pending, "the settings update did not become pending");
    assert!(first_attempt_paused, "incremental indexing did not start");
    assert!(retry_observed, "incremental indexing was not retried");
    assert!(matches!(update_result, Ok(Ok(_))));
    assert!(matches!(index_result, Some(Ok(Ok(_)))));
    assert!(
        workspace
            .get_db()
            .get_parsed_source(Utf8Path::new(PATH))
            .is_some()
    );
}

#[test]
fn retrying_workspace_does_not_retry_project_scan() {
    let fs = MemoryFileSystem::default();
    let (watcher_tx, _) = crossbeam::channel::unbounded();
    let (service_tx, _) = tokio::sync::watch::channel(ServiceNotification::IndexUpdated);
    let mut workspace = LocalWorkspace::new(
        Arc::new(fs),
        watcher_tx,
        service_tx,
        Arc::new(NoopQueryProvider {}),
        None,
    );
    workspace.db_state = DbState::lsp(workspace.server.fs.clone());
    let OpenProjectResult { project_key } = workspace
        .open_project(OpenProjectParams {
            path: BiomePath::new("/project"),
            open_uninitialized: true,
        })
        .unwrap();
    workspace
        .server
        .scanner_test_state
        .cancel_first_scan_attempt
        .store(true, Ordering::Release);

    let result = salsa::Cancelled::catch(AssertUnwindSafe(|| {
        crate::workspace::RetryingWorkspace::new(workspace.as_workspace()).scan_project(
            ScanProjectParams {
                project_key,
                watch: false,
                force: true,
                scan_kind: ScanKind::Project,
                verbose: false,
                load_configuration_only: false,
                configuration: None,
                inline_configuration: None,
            },
        )
    }));

    assert!(matches!(result, Err(salsa::Cancelled::PendingWrite)));
    assert_eq!(
        workspace
            .server
            .scanner_test_state
            .project_scan_attempts
            .load(Ordering::Acquire),
        1,
        "a project scan must not be retried from the beginning"
    );
}

#[test]
fn commonjs_file_rejects_import_statement() {
    const FILE_CONTENT: &[u8] = b"import 'foo';";
    const MANIFEST_CONTENT: &[u8] = b"{ \"type\": \"commonjs\" }";

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from("/project/a.js"), FILE_CONTENT);
    fs.insert(Utf8PathBuf::from("/project/package.json"), MANIFEST_CONTENT);

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: false,
            load_configuration_only: false,
            configuration: None,
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new("/project/a.js"),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    match workspace.get_parse("/project/a.js".into()) {
        Ok(parse) => {
            insta::assert_debug_snapshot!(parse.parse_diagnostics(&workspace.get_db()), @r#"
            [
                ParseDiagnostic {
                    span: Some(
                        0..13,
                    ),
                    message: Illegal use of an import declaration outside of a module,
                    advice: ParserAdvice {
                        advice_list: [
                            Hint(
                                "not allowed inside scripts",
                            ),
                        ],
                    },
                    advice_offset: None,
                },
            ]
            "#);
        }
        Err(error) => panic!("File not available: {error}"),
    }
}

#[test]
fn pnpm_workspace_update_reapplies_catalogs() {
    const PACKAGE_JSON: &[u8] = br#"{
  "name": "app",
  "dependencies": {
    "react": "catalog:react19"
  }
}"#;
    const WORKSPACE_V1: &[u8] = br#"catalogs:
  react19:
    react: 19.0.0
"#;
    const WORKSPACE_V2: &[u8] = br#"catalogs:
  react19:
    react: 18.3.1
"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from("/project/package.json"), PACKAGE_JSON);
    fs.insert(
        Utf8PathBuf::from("/project/pnpm-workspace.yaml"),
        WORKSPACE_V1,
    );

    let fs_for_updates = MemoryFileSystem::from_files(fs.files.0.clone());
    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                javascript: Some(JsConfiguration {
                    resolver: Some(JsResolverConfiguration {
                        experimental_pnpm_catalogs: Some(Bool(true)),
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            }))),
            inline_configuration: None,
        })
        .unwrap();

    let package_manifest = workspace
        .project_layout
        .get_node_manifest_for_package(Utf8Path::new("/project"))
        .expect("package manifest should be indexed");
    let initial_react = package_manifest
        .catalog
        .as_ref()
        .and_then(|catalogs| catalogs.named.get("react19"))
        .and_then(|dependencies| dependencies.get("react"));
    assert_eq!(initial_react, Some("19.0.0"));

    fs_for_updates.insert(
        Utf8PathBuf::from("/project/pnpm-workspace.yaml"),
        WORKSPACE_V2,
    );

    workspace
        .open_file_internal(
            OpenFileReason::Index(IndexTrigger::Update),
            OpenFileParams {
                project_key,
                path: BiomePath::new("/project/pnpm-workspace.yaml"),
                content: FileContent::FromServer,
                document_file_source: None,
                persist_node_cache: false,
                inline_config: None,
                editor_features: None,
            },
        )
        .unwrap();

    let package_manifest = workspace
        .project_layout
        .get_node_manifest_for_package(Utf8Path::new("/project"))
        .expect("package manifest should be indexed");
    let updated_react = package_manifest
        .catalog
        .as_ref()
        .and_then(|catalogs| catalogs.named.get("react19"))
        .and_then(|dependencies| dependencies.get("react"));
    assert_eq!(updated_react, Some("18.3.1"));
}

#[test]
fn store_embedded_nodes_with_current_ranges() {
    const FILE_CONTENT: &str = r#"<html>
    <head>
        <style>
            .#id {}
        </style>
        <script>
            const foo = "bar";
        </script>
    </head>
</html>"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from("/project/file.html"), FILE_CONTENT);

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new("/project/file.html"),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let db = workspace.get_db();
    let snippets = workspace.get_snippets(BiomePath::new("/project/file.html").as_path());
    let documents = workspace.documents.pin();
    let document = documents.get(&Utf8PathBuf::from("/project/file.html"));

    assert!(document.is_some());
    let scripts: Vec<_> = snippets
        .iter()
        .filter(|node| {
            db.source_from_index(node.document_source_index())
                .is_some_and(|source| source.is_javascript_like())
        })
        .collect();
    let styles: Vec<_> = snippets
        .iter()
        .filter(|node| {
            db.source_from_index(node.document_source_index())
                .is_some_and(|source| source.is_css_like())
        })
        .collect();
    assert_eq!(scripts.len(), 1);
    assert_eq!(styles.len(), 1);

    let script = scripts.first().unwrap();
    let style = styles.first().unwrap();

    let script_node = script.parsed();
    assert!(
        script_node
            .unwrap_as_embedded_syntax_node()
            .into_node::<JsLanguage>()
            .text_range_with_trivia()
            .start()
            > TextSize::from(0)
    );

    let style_node = style.parsed();
    assert!(
        style_node
            .unwrap_as_embedded_syntax_node()
            .into_node::<CssLanguage>()
            .text_range_with_trivia()
            .start()
            > TextSize::from(0)
    );
}

#[test]
fn format_html_with_scripts_and_css() {
    const FILE_CONTENT: &str = r#"<html>
    <head>
        <style>
            #id { background-color: red; }
        </style>
        <script type="importmap">
            { "imports":{"circle": "https://example.com/shapes/circle.js","square":"./modules/shapes/square.js"} }
        </script>
        <script>
            const foo = "bar";
            function bar() { const object = { ["literal"]: "SOME OTHER STRING" }; return 1; }
        </script>
    </head>
</html>"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from("/project/file.html"), FILE_CONTENT);

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new("/project/file.html"),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let result = workspace
        .format_file(FormatFileParams {
            path: Utf8PathBuf::from("/project/file.html").into(),
            project_key,
            inline_config: None,
        })
        .unwrap();

    insta::assert_snapshot!(result.as_code(), @r#"
    <html>
    	<head>
    		<style>
    		#id {
    			background-color: red;
    		}
    		</style>
    		<script type="importmap">
    		{
    			"imports": {
    				"circle": "https://example.com/shapes/circle.js",
    				"square": "./modules/shapes/square.js"
    			}
    		}
    		</script>
    		<script>
    		const foo = "bar";
    		function bar() {
    			const object = { ["literal"]: "SOME OTHER STRING" };
    			return 1;
    		}
    		</script>
    	</head>
    </html>
    "#);
}

#[test]
fn format_html_preserves_template_literal_and_block_comment_indentation() {
    // Regression: re-formatting an HTML file whose embedded <script> contains a
    // template literal or whose <style> contains a block comment must not gain
    // extra indentation on each run.
    const FILE_CONTENT: &str = r#"<html>
    <head>
        <script>
            const sql = `
                SELECT *
                FROM users
            `;
        </script>
        <style>
            /*
             * A block comment.
             */
            .foo {
                color: red;
            }
        </style>
    </head>
</html>"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from("/project/file.html"), FILE_CONTENT);

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new("/project/file.html"),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let first = workspace
        .format_file(FormatFileParams {
            path: Utf8PathBuf::from("/project/file.html").into(),
            project_key,
            inline_config: None,
        })
        .unwrap();

    workspace
        .change_file(ChangeFileParams {
            project_key,
            path: BiomePath::new("/project/file.html"),
            content: first.as_code().to_string(),
            version: 1,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let second = workspace
        .format_file(FormatFileParams {
            path: Utf8PathBuf::from("/project/file.html").into(),
            project_key,
            inline_config: None,
        })
        .unwrap();

    assert_eq!(
        first.as_code(),
        second.as_code(),
        "format_file must be idempotent for template literals and block comments"
    );
}

#[test]
fn jsx_everywhere_sets_correct_variant() {
    const TS_FILE_CONTENT: &[u8] = br"
const f = <T1>(arg1: T1) => <T2>(arg2: T2) => {
    return { arg1, arg2 };
}
    ";
    const JS_FILE_CONTENT: &[u8] = br"
function Foo({cond}) {
  return cond ? (
    <True />
  ) : (
    <False />
  );
}
    ";

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from("/project/a.ts"), TS_FILE_CONTENT);
    fs.insert(Utf8PathBuf::from("/project/a.js"), JS_FILE_CONTENT);

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    let js_conf = JsConfiguration {
        parser: Some(JsParserConfiguration {
            jsx_everywhere: Some(Bool(true)),
            ..Default::default()
        }),
        formatter: Some(JsFormatterConfiguration {
            line_width: Some(LineWidth::try_from(30).unwrap()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let configuration = Configuration {
        javascript: Some(js_conf),
        formatter: Some(FormatterConfiguration {
            indent_style: Some(IndentStyle::Space),
            ..Default::default()
        }),
        ..Default::default()
    };

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(configuration))),
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new("/project/a.ts"),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new("/project/a.js"),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let db = workspace.get_db();
    let ts_file_source = workspace.get_file_source("/project/a.ts".into(), false);
    let ts = ts_file_source.to_js_file_source().expect("JS file source");
    assert!(ts.is_typescript());
    assert!(!ts.is_jsx());
    match workspace.get_parse("/project/a.ts".into()) {
        Ok(parse) => assert_eq!(parse.parse_diagnostics(&db).len(), 0),
        Err(error) => panic!("File not available: {error}"),
    }

    let js_file_source = workspace.get_file_source("/project/a.js".into(), false);
    let js = js_file_source.to_js_file_source().expect("JS file source");
    assert!(!js.is_typescript());
    assert!(js.is_jsx());
    match workspace.get_parse("/project/a.js".into()) {
        Ok(parse) => assert_eq!(parse.parse_diagnostics(&db).len(), 0),
        Err(error) => panic!("File not available: {error}"),
    }
    match workspace.format_file(FormatFileParams {
        project_key,
        path: BiomePath::new("/project/a.js"),
        inline_config: None,
    }) {
        Ok(printed) => {
            insta::assert_snapshot!(printed.as_code(), @r###"
            function Foo({ cond }) {
              return cond ? (
                <True />
              ) : (
                <False />
              );
            }
            "###);
        }
        Err(error) => panic!("File not formatted: {error}"),
    }
}

#[test]
fn jsx_everywhere_disabled_correct_variant() {
    const JS_FILE_CONTENT: &[u8] = br"
function Foo({cond}) {
  return cond ? (
    <True />
  ) : (
    <False />
  );
}
    ";

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from("/project/a.js"), JS_FILE_CONTENT);
    fs.insert(Utf8PathBuf::from("/project/a.jsx"), JS_FILE_CONTENT);

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    let js_conf = JsConfiguration {
        parser: Some(JsParserConfiguration {
            jsx_everywhere: Some(Bool(false)),
            ..Default::default()
        }),
        formatter: Some(JsFormatterConfiguration {
            line_width: Some(LineWidth::try_from(30).unwrap()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let configuration = Configuration {
        javascript: Some(js_conf),
        formatter: Some(FormatterConfiguration {
            indent_style: Some(IndentStyle::Space),
            ..Default::default()
        }),
        ..Default::default()
    };

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(configuration))),
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new("/project/a.js"),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new("/project/a.jsx"),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let db = workspace.get_db();
    let js_file_source = workspace.get_file_source("/project/a.js".into(), false);
    let js = js_file_source.to_js_file_source().expect("JS file source");
    assert!(!js.is_typescript());
    assert!(!js.is_jsx());
    match workspace.get_parse("/project/a.js".into()) {
        Ok(parse) => assert_ne!(parse.parse_diagnostics(&db).len(), 0),
        Err(error) => panic!("File not available: {error}"),
    }

    let jsx_file_source = workspace.get_file_source("/project/a.jsx".into(), false);
    let jsx = jsx_file_source.to_js_file_source().expect("JS file source");
    assert!(!jsx.is_typescript());
    assert!(jsx.is_jsx());
    match workspace.get_parse("/project/a.jsx".into()) {
        Ok(parse) => assert_eq!(parse.parse_diagnostics(&db).len(), 0),
        Err(error) => panic!("File not available: {error}"),
    }
    match workspace.format_file(FormatFileParams {
        project_key,
        path: BiomePath::new("/project/a.jsx"),
        inline_config: None,
    }) {
        Ok(printed) => {
            insta::assert_snapshot!(printed.as_code(), @r###"
            function Foo({ cond }) {
              return cond ? (
                <True />
              ) : (
                <False />
              );
            }
            "###);
        }
        Err(error) => panic!("File not formatted: {error}"),
    }
}

#[test]
fn pull_diagnostics_and_actions_for_js_file() {
    const FILE_CONTENT: &[u8] = br#"debugger"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from("/project/file.js"), FILE_CONTENT);

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: false,
            load_configuration_only: false,
            configuration: None,
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new("/project/file.js"),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let result = workspace
        .pull_diagnostics_and_actions(PullDiagnosticsAndActionsParams {
            path: BiomePath::new("/project/file.js"),
            only: vec![],
            skip: vec![],
            enabled_rules: vec![],
            project_key,
            categories: Default::default(),
            inline_config: None,
        })
        .unwrap();

    assert!(!result.diagnostics.is_empty(), "Should have diagnostics");
    assert_eq!(result.diagnostics.len(), 1, "Should have one diagnostic");
    assert_eq!(
        result.diagnostics[0].1.len(),
        3,
        "Should have three actions: fix, and two suppression actions"
    );

    insta::assert_debug_snapshot!(result)
}

/// Regression test for https://github.com/biomejs/biome/issues/9506 and
/// https://github.com/biomejs/biome/issues/9479.
///
/// `<script type="speculationrules">` and `<script type="application/ld+json">`
/// contain JSON-like content that is NOT JavaScript. Before this fix, biome's
/// embed registry fallback would treat these as JavaScript, causing false
/// parse errors and incorrect lint diagnostics.
#[test]
fn no_diagnostics_for_unsupported_script_types() {
    // speculationrules content is JSON-like but is NOT JavaScript.
    // application/ld+json content is JSON-LD, also not JavaScript.
    // Both should be silently skipped by the embed detector (no JS parse errors).
    const FILE_CONTENT: &str = r#"<!doctype html>
<html>
  <head>
    <script type="speculationrules">
      {
        "prerender": [
          { "source": "list", "urls": ["/next-page"] }
        ]
      }
    </script>
    <script type="application/ld+json">
      {
        "@context": "https://schema.org",
        "@type": "Article",
        "headline": "Test"
      }
    </script>
  </head>
</html>"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from("/project/file.html"), FILE_CONTENT);

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: false,
            load_configuration_only: false,
            configuration: None,
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new("/project/file.html"),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let result = workspace
        .pull_diagnostics_and_actions(PullDiagnosticsAndActionsParams {
            path: BiomePath::new("/project/file.html"),
            only: vec![],
            skip: vec![],
            enabled_rules: vec![],
            project_key,
            categories: Default::default(),
            inline_config: None,
        })
        .unwrap();

    assert!(
        result.diagnostics.is_empty(),
        "Expected no diagnostics for unsupported script types, got: {:#?}",
        result.diagnostics
    );
}

/// Regression test for https://github.com/biomejs/biome/issues/9140.
///
/// Astro allows JSX-style attribute shorthand: `<div {prop} />` is sugar for
/// `<div prop={prop} />`. The HTML/Astro parser forwards JSX-bearing template
/// expressions to the JS parser with `EmbeddingKind::Astro { frontmatter: false }`,
/// and the JS parser must accept the shorthand only in that embedding context.
/// In a regular `.jsx` file the same syntax remains a parse error (covered by
/// `crates/biome_js_parser/tests/js_test_suite/error/jsx_shorthand_attribute_outside_astro.jsx`).
#[test]
fn astro_jsx_shorthand_attribute() {
    const FILE_CONTENT: &str = r#"---
const items = ['a', 'b'];
---
<ul>
  {items.map((item) => <li {item}>row</li>)}
</ul>
"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from("/project/file.astro"), FILE_CONTENT);

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: false,
            load_configuration_only: false,
            configuration: None,
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new("/project/file.astro"),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let result = workspace
        .pull_diagnostics_and_actions(PullDiagnosticsAndActionsParams {
            path: BiomePath::new("/project/file.astro"),
            only: vec![],
            skip: vec![],
            enabled_rules: vec![],
            project_key,
            categories: Default::default(),
            inline_config: None,
        })
        .unwrap();

    assert!(
        result.diagnostics.is_empty(),
        "Expected no diagnostics for Astro JSX shorthand attribute, got: {:#?}",
        result.diagnostics
    );
}

#[test]
fn astro_attribute_expression_accepts_tsx() {
    const FILE_CONTENT: &str = r#"---
import Icon from './Icon.astro';
const total = 1;
---
<Icon count={total as number} on={(e: Event) => e} icon={<Icon />} />
"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from("/project/file.astro"), FILE_CONTENT);

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: false,
            load_configuration_only: false,
            configuration: None,
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new("/project/file.astro"),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let result = workspace
        .pull_diagnostics_and_actions(PullDiagnosticsAndActionsParams {
            path: BiomePath::new("/project/file.astro"),
            only: vec![],
            skip: vec![],
            enabled_rules: vec![],
            project_key,
            categories: Default::default(),
            inline_config: None,
        })
        .unwrap();

    assert!(
        result.diagnostics.is_empty(),
        "Expected no diagnostics for TSX syntax in an Astro attribute expression, got: {:#?}",
        result.diagnostics
    );
}

#[test]
fn format_js_with_embedded_css() {
    const FILE_PATH: &str = "/project/file.js";
    const FILE_CONTENT: &str = r#"const Foo = styled.div`
  display:
    flex;
  color : red ;
`;

const Bar = styled(Component)`
  display:
    flex;
  color : red ;
`;"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from(FILE_PATH), FILE_CONTENT);

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                javascript: Some(JsConfiguration {
                    experimental_embedded_snippets_enabled: Some(true.into()),
                    ..Default::default()
                }),
                ..Default::default()
            }))),
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(FILE_PATH),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let result = workspace
        .format_file(FormatFileParams {
            project_key,
            path: Utf8PathBuf::from(FILE_PATH).into(),
            inline_config: None,
        })
        .unwrap();

    insta::assert_snapshot!(result.as_code(), @r"
    const Foo = styled.div`
    	display: flex;
    	color: red;
    `;

    const Bar = styled(Component)`
    	display: flex;
    	color: red;
    `;
    ");
}

#[test]
fn format_js_with_embedded_css_attrs() {
    const FILE_PATH: &str = "/project/file.js";
    const FILE_CONTENT: &str = r#"const Foo = styled.div.attrs({ role: "button" })`
  display:
    flex;
`;

const Bar = styled(Component).attrs(() => ({ role: "button" }))`
  display:
    flex;
`;

const Baz = foo.bar.attrs({})`
  display:
    flex;
`;

const Qux = styled.div.withConfig({}).attrs({})`
  display:
    flex;
`;

const Quux = styled(Component).attrs({}).attrs({})`
  display:
    flex;
`;

const Corge = graphql.a.b()`
  query { a }
`;

const Grault = graphql(A).b()`
  query { a }
`;"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from(FILE_PATH), FILE_CONTENT);

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                javascript: Some(JsConfiguration {
                    experimental_embedded_snippets_enabled: Some(true.into()),
                    ..Default::default()
                }),
                ..Default::default()
            }))),
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(FILE_PATH),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let result = workspace
        .format_file(FormatFileParams {
            project_key,
            path: Utf8PathBuf::from(FILE_PATH).into(),
            inline_config: None,
        })
        .unwrap();

    insta::assert_snapshot!(result.as_code(), @r#"
    const Foo = styled.div.attrs({ role: "button" })`
    	display: flex;
    `;

    const Bar = styled(Component).attrs(() => ({ role: "button" }))`
    	display: flex;
    `;

    const Baz = foo.bar.attrs({})`
      display:
        flex;
    `;

    const Qux = styled.div.withConfig({}).attrs({})`
      display:
        flex;
    `;

    const Quux = styled(Component).attrs({}).attrs({})`
      display:
        flex;
    `;

    const Corge = graphql.a.b()`
      query { a }
    `;

    const Grault = graphql(A).b()`
      query { a }
    `;
    "#);
}

#[test]
fn format_js_with_embedded_css_with_interpolations() {
    const FILE_PATH: &str = "/project/file.js";
    const FILE_CONTENT: &str = r#"const Button = styled.button`
  color:${ (props)=>props.color };
  width : ${({width})=>width}px;
  border-${side}:1px solid;
  ${truncate};
  ${base}   ${hover};
  content: '${quote}';
  background:url(${image("logo.png")});
  ${Icon}:hover &{
    margin:-${gap}px;
  }
  ${mixin}
  /* a comment */
  div{
    margin:0;
  }
  @media (min-width:${breakpoint}px){
    display:none;
  }
  ${(props) => props.active && css`
    color : red ;
  `};
`;"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from(FILE_PATH), FILE_CONTENT);

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                javascript: Some(JsConfiguration {
                    experimental_embedded_snippets_enabled: Some(true.into()),
                    ..Default::default()
                }),
                ..Default::default()
            }))),
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(FILE_PATH),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let result = workspace
        .format_file(FormatFileParams {
            project_key,
            path: Utf8PathBuf::from(FILE_PATH).into(),
            inline_config: None,
        })
        .unwrap();

    insta::assert_snapshot!(result.as_code(), @r#"
    const Button = styled.button`
    	color: ${(props) => props.color};
    	width: ${({ width }) => width}px;
    	border-${side}: 1px solid;
    	${truncate};
    	${base} ${hover};
    	content: '${quote}';
    	background: url(${image("logo.png")});
    	${Icon}:hover & {
    		margin: -${gap}px;
    	}
    	${mixin}
    	/* a comment */
    	div {
    		margin: 0;
    	}
    	@media (min-width: ${breakpoint}px) {
    		display: none;
    	}
    	${(props) =>
    		props.active &&
    		css`
    			color: red;
    		`};
    `;
    "#);

    workspace
        .change_file(ChangeFileParams {
            project_key,
            path: BiomePath::new(FILE_PATH),
            content: result.as_code().to_string(),
            version: 1,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let reformatted = workspace
        .format_file(FormatFileParams {
            project_key,
            path: Utf8PathBuf::from(FILE_PATH).into(),
            inline_config: None,
        })
        .unwrap();

    assert_eq!(
        reformatted.as_code(),
        result.as_code(),
        "Formatter is not idempotent"
    );
}

#[test]
fn format_js_with_embedded_css_breaking_interpolations() {
    const FILE_PATH: &str = "/project/file.js";
    const FILE_CONTENT: &str = r#"const Title = styled.h1`
  font-size: ${(props) => (props.large ? theme.typography.headline.large : theme.typography.headline.medium)};
`;"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from(FILE_PATH), FILE_CONTENT);

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                javascript: Some(JsConfiguration {
                    experimental_embedded_snippets_enabled: Some(true.into()),
                    ..Default::default()
                }),
                ..Default::default()
            }))),
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(FILE_PATH),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let result = workspace
        .format_file(FormatFileParams {
            project_key,
            path: Utf8PathBuf::from(FILE_PATH).into(),
            inline_config: None,
        })
        .unwrap();

    insta::assert_snapshot!(result.as_code(), @r"
    const Title = styled.h1`
    	font-size: ${(props) =>
    		props.large
    			? theme.typography.headline.large
    			: theme.typography.headline.medium};
    `;
    ");
}

#[test]
fn stores_string_jsx_style_attributes_as_css_snippets() {
    const FILE_PATH: &str = "/project/file.jsx";
    const FILE_CONTENT: &str = r#"const Valid = <div style="color: red" />;
const Component = <Component style="color: orange" />;
const Namespaced = <div css:style="color: purple" />;
const Malformed = <. style="color: black" />;
const Expression = <div style={"color: blue"} />;
const Object = <div style={{ color: "green" }} />;
const Empty = <div style />;"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from(FILE_PATH), FILE_CONTENT);
    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                javascript: Some(JsConfiguration {
                    experimental_embedded_snippets_enabled: Some(true.into()),
                    ..Default::default()
                }),
                ..Default::default()
            }))),
            inline_configuration: None,
        })
        .unwrap();
    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(FILE_PATH),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let db = workspace.get_db();
    let snippets = workspace.get_snippets(Utf8Path::new(FILE_PATH));
    let style_snippets = snippets
        .iter()
        .filter(|snippet| {
            db.source_from_index(snippet.document_source_index())
                .and_then(|source| source.to_css_file_source())
                .is_some_and(|source| {
                    matches!(
                        source.as_embedding_kind(),
                        CssEmbeddingKind::HtmlStyleAttribute
                    )
                })
        })
        .collect::<Vec<_>>();

    assert_eq!(style_snippets.len(), 1);
    assert_eq!(
        style_snippets[0]
            .parsed()
            .clone()
            .embedded_syntax::<CssLanguage>()
            .text_with_trivia()
            .to_string(),
        "color: red"
    );
}

#[test]
fn issue_9975() {
    const FILE_PATH: &str = "/project/file.ts";
    const FILE_CONTENT: &str = r#"styled.div`
  svg:first-of-type {
    margin-left: 0;
  }
`;

styled.div`
  div:not(:last-child) {
    border-bottom: 1px solid black;
  }
`;"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from(FILE_PATH), FILE_CONTENT);

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                javascript: Some(JsConfiguration {
                    experimental_embedded_snippets_enabled: Some(true.into()),
                    ..Default::default()
                }),
                ..Default::default()
            }))),
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(FILE_PATH),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let result = workspace
        .pull_diagnostics(PullDiagnosticsParams {
            project_key,
            path: BiomePath::new(FILE_PATH),
            categories: RuleCategories::default(),
            only: vec![],
            skip: vec![],
            enabled_rules: vec![],
            include_code_fix: false,
            inline_config: None,
            max_diagnostics: None,
            diagnostic_level: Severity::Hint,
            enforce_assist: false,
        })
        .unwrap();

    assert_eq!(result.parse_errors, 0);
    assert!(
        result.diagnostics.is_empty(),
        "Expected no diagnostics for styled nested selectors, got: {:#?}",
        result.diagnostics
    );
}

#[test]
fn parses_embedded_css_with_interpolations() {
    const FILE_PATH: &str = "/project/file.ts";
    const FILE_CONTENT: &str = r#"export const Button = styled.button`
  color: ${(props) => props.color};
  width: ${({ width }) => width}px;
  border-${side}: 1px solid;
  ${truncate};
  content: "${quote}";
  background: url(${image("logo.png")});

  ${Icon}:hover & {
    margin: -${gap}px;
  }

  @media (min-width: ${breakpoint}px) {
    display: none;
  }
`;"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from(FILE_PATH), FILE_CONTENT);

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                javascript: Some(JsConfiguration {
                    experimental_embedded_snippets_enabled: Some(true.into()),
                    ..Default::default()
                }),
                ..Default::default()
            }))),
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(FILE_PATH),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let result = workspace
        .pull_diagnostics(PullDiagnosticsParams {
            project_key,
            path: BiomePath::new(FILE_PATH),
            categories: RuleCategories::default(),
            only: vec![],
            skip: vec![],
            enabled_rules: vec![],
            include_code_fix: false,
            inline_config: None,
            max_diagnostics: None,
            diagnostic_level: Severity::Hint,
            enforce_assist: false,
        })
        .unwrap();

    assert_eq!(result.parse_errors, 0);
    assert!(
        result.diagnostics.is_empty(),
        "Expected no diagnostics for styled interpolations, got: {:#?}",
        result.diagnostics
    );
}

#[test]
fn issue_9625() {
    const FILE_PATH: &str = "/project/file.js";
    const FILE_CONTENT: &str = r#"const Portfolio = styled.div`
    display: flex;
  align-items: center;
`;

const PortfolioIcon = styled.div`
  ${({ theme }) => css``
  };
`;"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from(FILE_PATH), FILE_CONTENT);

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                formatter: Some(FormatterConfiguration {
                    indent_style: Some(IndentStyle::Space),
                    ..Default::default()
                }),
                javascript: Some(JsConfiguration {
                    experimental_embedded_snippets_enabled: Some(true.into()),
                    ..Default::default()
                }),
                ..Default::default()
            }))),
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(FILE_PATH),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let result = workspace
        .format_file(FormatFileParams {
            project_key,
            path: Utf8PathBuf::from(FILE_PATH).into(),
            inline_config: None,
        })
        .unwrap();

    insta::assert_snapshot!(result.as_code(), @r"
    const Portfolio = styled.div`
      display: flex;
      align-items: center;
    `;

    const PortfolioIcon = styled.div`
      ${({ theme }) => css``};
    `;
    ");
}

#[test]
fn issue_9994() {
    const FILE_PATH: &str = "/project/file.js";
    const FILE_CONTENT: &str = r#"styled.div`
  div:first-of-type {
    color: black;
  }
  background: black;
`;
"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from(FILE_PATH), FILE_CONTENT);

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                javascript: Some(JsConfiguration {
                    experimental_embedded_snippets_enabled: Some(true.into()),
                    ..Default::default()
                }),
                ..Default::default()
            }))),
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(FILE_PATH),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let diagnostics = workspace
        .pull_diagnostics(PullDiagnosticsParams {
            project_key,
            path: BiomePath::new(FILE_PATH),
            only: vec![],
            skip: vec![],
            enabled_rules: vec![],
            categories: Default::default(),
            include_code_fix: false,
            inline_config: None,
            max_diagnostics: None,
            diagnostic_level: Severity::Error,
            enforce_assist: false,
        })
        .unwrap();

    assert!(
        diagnostics.diagnostics.is_empty(),
        "Expected no diagnostics for issue #9994, got: {:#?}",
        diagnostics.diagnostics
    );

    let result = workspace
        .format_file(FormatFileParams {
            project_key,
            path: Utf8PathBuf::from(FILE_PATH).into(),
            inline_config: None,
        })
        .unwrap();

    insta::assert_snapshot!(result.as_code(), @r#"
    styled.div`
    	div:first-of-type {
    		color: black;
    	}
    	background: black;
    `;
    "#);
}

#[test]
fn issue_9113() {
    const FILE_PATH: &str = "/project/file.ts";
    const FILE_CONTENT: &str = r#"import styled from 'styled-components';

const Wrapper = styled.div`
  height: 20px;

  @media screen and (min-width: 768px) {
    height: 40px;
  }
`;

const Container = styled.div`
	     	display: grid;
	grid-template-rows: auto;
	grid-gap: 2px;
	margin: 4px 4px 0;

    /* top level seems fine */
	grid-template-columns: repeat(3, 1fr);

    	  @media (min-width: 480px) {
    		    grid-template-columns: repeat(4, 1fr);
	}

	   @media (min-width: 640px) {
		  grid-template-columns: repeat(5, 1fr);
	}

    	@media (min-width: 780px) {
    		grid-template-columns: repeat(6, 1fr);
    	}
`;"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from(FILE_PATH), FILE_CONTENT);

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                javascript: Some(JsConfiguration {
                    experimental_embedded_snippets_enabled: Some(true.into()),
                    ..Default::default()
                }),
                ..Default::default()
            }))),
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(FILE_PATH),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let result = workspace
        .pull_diagnostics(PullDiagnosticsParams {
            project_key,
            path: BiomePath::new(FILE_PATH),
            only: vec![],
            skip: vec![],
            enabled_rules: vec![],
            categories: Default::default(),
            include_code_fix: false,
            inline_config: None,
            max_diagnostics: None,
            diagnostic_level: Severity::Error,
            enforce_assist: false,
        })
        .unwrap();

    assert!(
        result.diagnostics.is_empty(),
        "Expected no diagnostics for embedded CSS, got: {:#?}",
        result.diagnostics
    );

    let result = workspace
        .format_file(FormatFileParams {
            project_key,
            path: Utf8PathBuf::from(FILE_PATH).into(),
            inline_config: None,
        })
        .unwrap();

    insta::assert_snapshot!(result.as_code(), @r#"
    import styled from "styled-components";

    const Wrapper = styled.div`
    	height: 20px;

    	@media screen and (min-width: 768px) {
    		height: 40px;
    	}
    `;

    const Container = styled.div`
    	display: grid;
    	grid-template-rows: auto;
    	grid-gap: 2px;
    	margin: 4px 4px 0;

    	/* top level seems fine */
    	grid-template-columns: repeat(3, 1fr);

    	@media (min-width: 480px) {
    		grid-template-columns: repeat(4, 1fr);
    	}

    	@media (min-width: 640px) {
    		grid-template-columns: repeat(5, 1fr);
    	}

    	@media (min-width: 780px) {
    		grid-template-columns: repeat(6, 1fr);
    	}
    `;
    "#);
}

#[test]
fn format_js_with_embedded_graphql() {
    const FILE_PATH: &str = "/project/file.js";
    const FILE_CONTENT: &str = r#"const Foo = gql`
  query PeopleCount {
  people(
       id: $peopleId){
       totalCount
       }}
`;

const Bar = graphql(`
  query PeopleCount {
  people(
       id: $peopleId){
       totalCount
       }}
`);

const Baz = graphql`
  query PeopleCount {
  people(
       id: $peopleId){
       totalCount
       }}
`;"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from(FILE_PATH), FILE_CONTENT);

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                javascript: Some(JsConfiguration {
                    experimental_embedded_snippets_enabled: Some(true.into()),
                    ..Default::default()
                }),
                ..Default::default()
            }))),
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(FILE_PATH),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let result = workspace
        .format_file(FormatFileParams {
            project_key,
            path: Utf8PathBuf::from(FILE_PATH).into(),
            inline_config: None,
        })
        .unwrap();

    insta::assert_snapshot!(result.as_code(), @r"
    const Foo = gql`
    	query PeopleCount {
    		people(id: $peopleId) {
    			totalCount
    		}
    	}
    `;

    const Bar = graphql(`
    	query PeopleCount {
    		people(id: $peopleId) {
    			totalCount
    		}
    	}
    `);

    const Baz = graphql`
    	query PeopleCount {
    		people(id: $peopleId) {
    			totalCount
    		}
    	}
    `;
    ");
}

#[test]
fn issue_9131() {
    const FILE_PATH: &str = "/project/file.js";
    const FILE_CONTENT: &str = r#"
const bulkUpsertTransactionsMutation = graphql(`
  mutation test(
    $input: Test!
  ) {
    test(input: $input) {
      apple
    }
  }
`);

console.log(`test`) // plain template as call argument

const highlight = foo`some tagged template` // unknown tagged template
"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from(FILE_PATH), FILE_CONTENT);

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                javascript: Some(JsConfiguration {
                    experimental_embedded_snippets_enabled: Some(true.into()),
                    ..Default::default()
                }),
                ..Default::default()
            }))),
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(FILE_PATH),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let result = workspace
        .format_file(FormatFileParams {
            project_key,
            path: Utf8PathBuf::from(FILE_PATH).into(),
            inline_config: None,
        })
        .unwrap();

    insta::assert_snapshot!(result.as_code());
}

/// Parenthesized expressions before a graphql tagged template used to crash
/// the formatter because the syntax rewriter removes parentheses, shifting
/// text ranges. The embedding service stores original ranges but the formatter
/// used transformed ranges, causing a mismatch that left orphaned
/// StartEmbedded tags in the document.
///
/// See: https://github.com/biomejs/biome/issues/9484
#[test]
fn issue_9484_parens_before_graphql_call() {
    const FILE_PATH: &str = "/project/file.js";
    const FILE_CONTENT: &str = r#"import {graphql} from "@generated/gql.js";

const a = {}
console.log((a))

const fetchFileUploadUrlQuery =
graphql(`
  query Q {
    field
  }
`);
"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from(FILE_PATH), FILE_CONTENT);

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                javascript: Some(JsConfiguration {
                    experimental_embedded_snippets_enabled: Some(true.into()),
                    ..Default::default()
                }),
                ..Default::default()
            }))),
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(FILE_PATH),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let result = workspace
        .format_file(FormatFileParams {
            project_key,
            path: Utf8PathBuf::from(FILE_PATH).into(),
            inline_config: None,
        })
        .unwrap();

    insta::assert_snapshot!(result.as_code());
}

/// After `format_embedded()` replaces StartEmbedded tags with embedded content
/// containing hard line breaks, `propagate_expand()` must be called again so
/// that enclosing groups learn they need to expand. Without it, elements like
/// `IndentIfGroupBreaks` around the call arguments would not indent because
/// the group mode would still be flat.
#[test]
fn issue_9484_propagate_expand_after_embed() {
    const FILE_PATH: &str = "/project/file.js";
    // Short call where graphql fits on one line without embedding,
    // but embedded formatting inserts hard lines that must expand the group.
    const FILE_CONTENT: &str = r#"const x = foo(graphql`query { a }`, b)
"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from(FILE_PATH), FILE_CONTENT);

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                javascript: Some(JsConfiguration {
                    experimental_embedded_snippets_enabled: Some(true.into()),
                    ..Default::default()
                }),
                ..Default::default()
            }))),
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(FILE_PATH),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let result = workspace
        .format_file(FormatFileParams {
            project_key,
            path: Utf8PathBuf::from(FILE_PATH).into(),
            inline_config: None,
        })
        .unwrap();

    insta::assert_snapshot!(result.as_code());
}

/// Parenthesized JSX return combined with a graphql tagged template literal
/// triggered the same range mismatch as issue_9484_parens_before_graphql_call.
///
/// See: https://github.com/biomejs/biome/issues/9484
#[test]
fn issue_9484_parens_jsx_with_graphql_tag() {
    const FILE_PATH: &str = "/project/file.tsx";
    const FILE_CONTENT: &str = r#"import { graphql, useLazyLoadQuery } from 'react-relay';

export const Page = () => {
  return (<div></div>);
};

const Table = () => {
  const query = useLazyLoadQuery(graphql`
      query Q {
        field
      }
    `, {});
  return <div></div>;
};
"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from(FILE_PATH), FILE_CONTENT);

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                javascript: Some(JsConfiguration {
                    experimental_embedded_snippets_enabled: Some(true.into()),
                    ..Default::default()
                }),
                ..Default::default()
            }))),
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(FILE_PATH),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let result = workspace
        .format_file(FormatFileParams {
            project_key,
            path: Utf8PathBuf::from(FILE_PATH).into(),
            inline_config: None,
        })
        .unwrap();

    insta::assert_snapshot!(result.as_code());
}

#[test]
fn lsp_language_hints_keep_svelte_source_module_path_semantics() {
    const SVELTE_TS_FILE_PATH: &str = "/project/component.svelte.ts";
    const SVELTE_JS_FILE_PATH: &str = "/project/component.svelte.js";

    let fs = MemoryFileSystem::default();
    fs.insert(
        Utf8PathBuf::from(SVELTE_TS_FILE_PATH),
        b"export const count = 1;",
    );
    fs.insert(
        Utf8PathBuf::from(SVELTE_JS_FILE_PATH),
        b"export const count = 1;",
    );

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(SVELTE_TS_FILE_PATH),
            content: FileContent::FromServer,
            document_file_source: Some(DocumentFileSource::from_language_id("typescript", None)),
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(SVELTE_JS_FILE_PATH),
            content: FileContent::FromServer,
            document_file_source: Some(DocumentFileSource::from_language_id("javascript", None)),
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let ts_file_source = workspace.get_file_source(SVELTE_TS_FILE_PATH.into(), false);
    let ts = ts_file_source.to_js_file_source().expect("JS file source");
    assert!(ts.is_svelte_source_module());
    assert!(ts.is_typescript());

    let js_file_source = workspace.get_file_source(SVELTE_JS_FILE_PATH.into(), false);
    let js = js_file_source.to_js_file_source().expect("JS file source");
    assert!(js.is_svelte_source_module());
    assert!(!js.is_typescript());
}

#[cfg(feature = "lang_mdx")]
#[test]
fn lsp_markdown_language_hint_keeps_mdx_path_semantics() {
    const MDX_FILE_PATH: &str = "/project/page.mdx";

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from(MDX_FILE_PATH), b"# Hello, {props.name}\n");

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(MDX_FILE_PATH),
            content: FileContent::FromServer,
            document_file_source: Some(DocumentFileSource::from_language_id("markdown", None)),
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let file_source = workspace.get_file_source(MDX_FILE_PATH.into(), false);
    let markdown = file_source
        .to_markdown_file_source()
        .expect("Markdown file source");
    assert!(markdown.is_mdx());
}

// noUndeclaredClasses

/// A class used in `class="..."` that has no matching `.foo {}` in any `<style>`
/// block should be flagged.
#[test]
fn no_undeclared_classes_reports_unknown_class() {
    const FILE_CONTENT: &str = r#"<style>.card { border: 1px solid; }</style>
<div class="header">Content</div>"#;

    let fs = MemoryFileSystem::default();
    fs.insert(
        Utf8PathBuf::from("/project/index.html"),
        FILE_CONTENT.as_bytes(),
    );

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: false,
            load_configuration_only: false,
            configuration: None,
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new("/project/index.html"),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let result = workspace
        .pull_diagnostics(PullDiagnosticsParams {
            path: BiomePath::new("/project/index.html"),
            only: vec![AnalyzerSelector::from_str("lint/nursery/noUndeclaredClasses").unwrap()],
            skip: vec![],
            enabled_rules: vec![],
            project_key,
            categories: Default::default(),
            include_code_fix: false,
            inline_config: None,
            max_diagnostics: None,
            diagnostic_level: Severity::Hint,
            enforce_assist: false,
        })
        .unwrap();

    assert_eq!(
        result.diagnostics.len(),
        1,
        "Expected one diagnostic for undeclared class 'header'"
    );
    assert!(
        format!("{:?}", result.diagnostics[0]).contains("header"),
        "Diagnostic should mention 'header'"
    );
}

/// When every class used in `class="..."` is defined in a `<style>` block,
/// no diagnostics should be emitted.
#[test]
fn no_undeclared_classes_passes_when_class_is_defined() {
    const FILE_CONTENT: &str = r#"<style>.card { border: 1px solid; }</style>
<div class="card">Content</div>"#;

    let fs = MemoryFileSystem::default();
    fs.insert(
        Utf8PathBuf::from("/project/index.html"),
        FILE_CONTENT.as_bytes(),
    );

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: false,
            load_configuration_only: false,
            configuration: None,
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new("/project/index.html"),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let result = workspace
        .pull_diagnostics(PullDiagnosticsParams {
            path: BiomePath::new("/project/index.html"),
            only: vec![AnalyzerSelector::from_str("lint/nursery/noUndeclaredClasses").unwrap()],
            skip: vec![],
            enabled_rules: vec![],
            project_key,
            categories: Default::default(),
            include_code_fix: false,
            inline_config: None,
            max_diagnostics: None,
            diagnostic_level: Severity::Hint,
            enforce_assist: false,
        })
        .unwrap();

    assert!(
        result.diagnostics.is_empty(),
        "Expected no diagnostics when class is declared"
    );
}

/// An HTML file with no `<style>` blocks and no linked stylesheets should
/// never emit diagnostics, to avoid false positives on unstyled HTML.
#[test]
fn no_undeclared_classes_silent_without_style_info() {
    const FILE_CONTENT: &str = r#"<div class="anything">Content</div>"#;

    let fs = MemoryFileSystem::default();
    fs.insert(
        Utf8PathBuf::from("/project/index.html"),
        FILE_CONTENT.as_bytes(),
    );

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: false,
            load_configuration_only: false,
            configuration: None,
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new("/project/index.html"),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let result = workspace
        .pull_diagnostics(PullDiagnosticsParams {
            path: BiomePath::new("/project/index.html"),
            only: vec![AnalyzerSelector::from_str("lint/nursery/noUndeclaredClasses").unwrap()],
            skip: vec![],
            enabled_rules: vec![],
            project_key,
            categories: Default::default(),
            include_code_fix: false,
            inline_config: None,
            max_diagnostics: None,
            diagnostic_level: Severity::Hint,
            enforce_assist: false,
        })
        .unwrap();

    assert!(
        result.diagnostics.is_empty(),
        "Expected no diagnostics when the file has no style information"
    );
}

/// Multiple classes in one `class` attribute: only undeclared ones flagged.
#[test]
fn no_undeclared_classes_reports_only_undeclared_in_multi_class() {
    const FILE_CONTENT: &str = r#"<style>.card { border: 1px solid; } .title { font-weight: bold; }</style>
<div class="card header title footer">Content</div>"#;

    let fs = MemoryFileSystem::default();
    fs.insert(
        Utf8PathBuf::from("/project/index.html"),
        FILE_CONTENT.as_bytes(),
    );

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: false,
            load_configuration_only: false,
            configuration: None,
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new("/project/index.html"),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let result = workspace
        .pull_diagnostics(PullDiagnosticsParams {
            path: BiomePath::new("/project/index.html"),
            only: vec![AnalyzerSelector::from_str("lint/nursery/noUndeclaredClasses").unwrap()],
            skip: vec![],
            enabled_rules: vec![],
            project_key,
            categories: Default::default(),
            include_code_fix: false,
            inline_config: None,
            max_diagnostics: None,
            diagnostic_level: Severity::Hint,
            enforce_assist: false,
        })
        .unwrap();

    // "card" and "title" are declared; "header" and "footer" are not.
    assert_eq!(
        result.diagnostics.len(),
        2,
        "Expected diagnostics for 'header' and 'footer' only"
    );
}

// noUnusedClasses

/// A CSS class that no JS/HTML file imports or references should be flagged.
#[test]
fn no_unused_classes_reports_unreferenced_class() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        Utf8PathBuf::from("/project/styles.css"),
        b".unused { color: red; }",
    );

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: false,
            load_configuration_only: false,
            configuration: None,
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new("/project/styles.css"),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let result = workspace
        .pull_diagnostics(PullDiagnosticsParams {
            path: BiomePath::new("/project/styles.css"),
            only: vec![AnalyzerSelector::from_str("lint/nursery/noUnusedClasses").unwrap()],
            skip: vec![],
            enabled_rules: vec![],
            project_key,
            categories: Default::default(),
            include_code_fix: false,
            inline_config: None,
            max_diagnostics: None,
            diagnostic_level: Severity::Hint,
            enforce_assist: false,
        })
        .unwrap();

    assert_eq!(
        result.diagnostics.len(),
        1,
        "Expected one diagnostic for unreferenced class 'unused'"
    );
    assert!(
        format!("{:?}", result.diagnostics[0]).contains("unused"),
        "Diagnostic should mention 'unused'"
    );
}

/// A CSS class that is referenced via `className` in a JSX file that imports
/// the stylesheet should not be flagged.
#[test]
fn no_unused_classes_passes_when_class_is_referenced_in_jsx() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        Utf8PathBuf::from("/project/styles.css"),
        b".button { color: blue; }",
    );
    fs.insert(
        Utf8PathBuf::from("/project/App.jsx"),
        b"import \"./styles.css\";\nexport default () => <div className=\"button\" />;",
    );

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: false,
            load_configuration_only: false,
            configuration: None,
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new("/project/styles.css"),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let result = workspace
        .pull_diagnostics(PullDiagnosticsParams {
            path: BiomePath::new("/project/styles.css"),
            only: vec![AnalyzerSelector::from_str("lint/nursery/noUnusedClasses").unwrap()],
            skip: vec![],
            enabled_rules: vec![],
            project_key,
            categories: Default::default(),
            include_code_fix: false,
            inline_config: None,
            max_diagnostics: None,
            diagnostic_level: Severity::Hint,
            enforce_assist: false,
        })
        .unwrap();

    assert!(
        result.diagnostics.is_empty(),
        "Expected no diagnostics when class is referenced in importing JSX"
    );
}

/// Only unused classes should be flagged; referenced ones should pass.
#[test]
fn no_unused_classes_reports_only_unreferenced_classes() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        Utf8PathBuf::from("/project/styles.css"),
        b".used { color: green; } .orphan { color: red; }",
    );
    fs.insert(
        Utf8PathBuf::from("/project/App.jsx"),
        b"import \"./styles.css\";\nexport default () => <div className=\"used\" />;",
    );

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: false,
            load_configuration_only: false,
            configuration: None,
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new("/project/styles.css"),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let result = workspace
        .pull_diagnostics(PullDiagnosticsParams {
            path: BiomePath::new("/project/styles.css"),
            only: vec![AnalyzerSelector::from_str("lint/nursery/noUnusedClasses").unwrap()],
            skip: vec![],
            enabled_rules: vec![],
            project_key,
            categories: Default::default(),
            include_code_fix: false,
            inline_config: None,
            max_diagnostics: None,
            diagnostic_level: Severity::Hint,
            enforce_assist: false,
        })
        .unwrap();

    assert_eq!(
        result.diagnostics.len(),
        1,
        "Expected one diagnostic for unreferenced class 'orphan'"
    );
    assert!(
        format!("{:?}", result.diagnostics[0]).contains("orphan"),
        "Diagnostic should mention 'orphan'"
    );
}

/// A CSS class referenced via a transitive CSS @import chain should not be
/// flagged. If app.jsx imports theme.css which @imports base.css, classes in
/// base.css that are used in app.jsx are considered referenced.
#[test]
fn no_unused_classes_passes_with_transitive_css_import() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        Utf8PathBuf::from("/project/base.css"),
        b".base { box-sizing: border-box; }",
    );
    fs.insert(
        Utf8PathBuf::from("/project/theme.css"),
        b"@import \"./base.css\"; .theme { background: white; }",
    );
    fs.insert(
        Utf8PathBuf::from("/project/App.jsx"),
        b"import \"./theme.css\";\nexport default () => <div className=\"base theme\" />;",
    );

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: false,
            load_configuration_only: false,
            configuration: None,
            inline_configuration: None,
        })
        .unwrap();

    // Open all files so that the module graph is fully populated.
    for path in [
        "/project/App.jsx",
        "/project/theme.css",
        "/project/base.css",
    ] {
        workspace
            .open_file(OpenFileParams {
                project_key,
                path: BiomePath::new(path),
                content: FileContent::FromServer,
                document_file_source: None,
                persist_node_cache: false,
                inline_config: None,
                editor_features: None,
            })
            .unwrap();
    }

    for path in ["/project/base.css", "/project/theme.css"] {
        let result = workspace
            .pull_diagnostics(PullDiagnosticsParams {
                path: BiomePath::new(path),
                only: vec![AnalyzerSelector::from_str("lint/nursery/noUnusedClasses").unwrap()],
                skip: vec![],
                enabled_rules: vec![],
                project_key,
                categories: Default::default(),
                include_code_fix: false,
                inline_config: None,
                max_diagnostics: None,
                diagnostic_level: Severity::Hint,
                enforce_assist: false,
            })
            .unwrap();

        assert!(
            result.diagnostics.is_empty(),
            "Expected no diagnostics for {path} — all classes are transitively referenced"
        );
    }
}

#[test]
fn virtual_documents_preserve_complete_uri_identity() {
    let (workspace, project_key) =
        setup_workspace_and_open_project(MemoryFileSystem::default(), "/project");
    let first_path = BiomePath::new_virtual("untitled:first/../document.js");
    let second_path = BiomePath::new_virtual("untitled:second/../document.js");

    for (path, content) in [
        (first_path.clone(), "const first = 1;"),
        (second_path.clone(), "const second = 2;"),
    ] {
        workspace
            .open_file(OpenFileParams {
                project_key,
                path,
                content: FileContent::FromClient {
                    content: content.into(),
                    version: 0,
                },
                document_file_source: Some(DocumentFileSource::Js(JsFileSource::js_module())),
                persist_node_cache: false,
                inline_config: None,
                editor_features: None,
            })
            .unwrap();
    }

    for (path, expected) in [
        (first_path, "const first = 1;"),
        (second_path, "const second = 2;"),
    ] {
        assert!(
            workspace
                .file_exists(FileExistsParams {
                    file_path: path.clone(),
                })
                .unwrap()
        );
        assert_eq!(
            workspace
                .get_file_content(GetFileContentParams { project_key, path })
                .unwrap(),
            expected
        );
    }
}

#[test]
fn virtual_documents_bypass_filesystem_overrides() {
    let (workspace, project_key) =
        setup_workspace_and_open_project(MemoryFileSystem::default(), "/project");
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                formatter: Some(FormatterConfiguration {
                    format_with_errors: Some(false.into()),
                    ..FormatterConfiguration::default()
                }),
                files: Some(FilesConfiguration {
                    max_size: Some(MaxSize(NonZeroU64::new(2).unwrap())),
                    ..FilesConfiguration::default()
                }),
                javascript: Some(JsConfiguration {
                    parser: Some(JsParserConfiguration {
                        jsx_everywhere: Some(false.into()),
                        ..JsParserConfiguration::default()
                    }),
                    ..JsConfiguration::default()
                }),
                overrides: Some(Overrides(vec![OverridePattern {
                    includes: Some(OverrideGlobs::Globs(Box::new([
                        biome_glob::NormalizedGlob::from_str("**/*").unwrap(),
                    ]))),
                    formatter: Some(OverrideFormatterConfiguration {
                        enabled: Some(false.into()),
                        format_with_errors: Some(false.into()),
                        ..OverrideFormatterConfiguration::default()
                    }),
                    javascript: Some(JsConfiguration {
                        parser: Some(JsParserConfiguration {
                            jsx_everywhere: Some(true.into()),
                            ..JsParserConfiguration::default()
                        }),
                        ..JsConfiguration::default()
                    }),
                    files: Some(OverrideFilesConfiguration {
                        max_size: Some(MaxSize(NonZeroU64::new(1).unwrap())),
                    }),
                    ..OverridePattern::default()
                }])),
                ..Configuration::default()
            }))),
            inline_configuration: None,
        })
        .unwrap();

    let inline_config = Configuration {
        formatter: Some(FormatterConfiguration {
            format_with_errors: Some(true.into()),
            ..FormatterConfiguration::default()
        }),
        files: Some(FilesConfiguration {
            max_size: Some(MaxSize(NonZeroU64::new(1024).unwrap())),
            ..FilesConfiguration::default()
        }),
        ..Configuration::default()
    };
    let virtual_path = BiomePath::new_virtual("untitled:Override-1");
    let document_path = virtual_path;
    workspace
        .open_file(OpenFileParams {
            project_key,
            path: document_path.clone(),
            content: FileContent::FromClient {
                content: "const element = <div />;".into(),
                version: 0,
            },
            document_file_source: Some(DocumentFileSource::Js(JsFileSource::js_module())),
            persist_node_cache: false,
            inline_config: Some(Box::new(inline_config.clone())),
            editor_features: None,
        })
        .unwrap();

    let features = workspace
        .file_features(SupportsFeatureParams {
            project_key,
            path: document_path.clone(),
            features: FeaturesBuilder::new().with_formatter().build(),
            inline_config: Some(Box::new(inline_config.clone())),
            skip_ignore_check: false,
            not_requested_features: FeaturesBuilder::new().build(),
            ignore_kind: IgnoreKind::Ancestors,
        })
        .unwrap();
    assert!(features.features_supported.supports_format());

    let size = workspace
        .check_file_size(CheckFileSizeParams {
            project_key,
            path: document_path.clone(),
        })
        .unwrap();
    assert!(!size.is_too_large());

    let diagnostics = workspace
        .pull_diagnostics(PullDiagnosticsParams {
            project_key,
            path: document_path.clone(),
            categories: RuleCategoriesBuilder::default().with_syntax().build(),
            only: vec![],
            skip: vec![],
            enabled_rules: vec![],
            include_code_fix: false,
            inline_config: Some(Box::new(inline_config.clone())),
            max_diagnostics: None,
            diagnostic_level: Severity::Hint,
            enforce_assist: false,
        })
        .unwrap();
    assert!(!diagnostics.diagnostics.is_empty());

    workspace
        .format_file(FormatFileParams {
            project_key,
            path: document_path,
            inline_config: Some(Box::new(inline_config)),
        })
        .unwrap();
}

#[test]
fn virtual_full_html_documents_parse_embedded_scripts() {
    let (workspace, project_key) =
        setup_workspace_and_open_project(MemoryFileSystem::default(), "/project");
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                html: Some(HtmlConfiguration {
                    experimental_full_support_enabled: Some(true.into()),
                    ..HtmlConfiguration::default()
                }),
                ..Configuration::default()
            }))),
            inline_configuration: None,
        })
        .unwrap();

    let document_path = BiomePath::new_virtual("untitled:Html-1");
    workspace
        .open_file(OpenFileParams {
            project_key,
            path: document_path.clone(),
            content: FileContent::FromClient {
                content: "<script>let value = ;</script>".into(),
                version: 0,
            },
            document_file_source: Some(DocumentFileSource::Js(JsFileSource::vue())),
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let diagnostics = workspace
        .pull_diagnostics(PullDiagnosticsParams {
            project_key,
            path: document_path.clone(),
            categories: RuleCategoriesBuilder::default().with_syntax().build(),
            only: vec![],
            skip: vec![],
            enabled_rules: vec![],
            include_code_fix: false,
            inline_config: None,
            max_diagnostics: None,
            diagnostic_level: Severity::Hint,
            enforce_assist: false,
        })
        .unwrap();
    assert!(!diagnostics.diagnostics.is_empty());

    workspace
        .change_file(ChangeFileParams {
            project_key,
            path: document_path.clone(),
            content: "<script>let value=1</script>".into(),
            version: 1,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();
    let formatted = workspace
        .format_file(FormatFileParams {
            project_key,
            path: document_path,
            inline_config: None,
        })
        .unwrap()
        .into_code();
    assert!(formatted.contains("<script>"), "{formatted}");
}

#[test]
fn virtual_documents_produce_diagnostics() {
    let (workspace, project_key) =
        setup_workspace_and_open_project(MemoryFileSystem::default(), "/project");
    let virtual_path = BiomePath::new_virtual("untitled:folder/../diagnostic.js");
    workspace
        .open_file(OpenFileParams {
            project_key,
            path: virtual_path.clone(),
            content: FileContent::FromClient {
                content: "const value = ;".into(),
                version: 0,
            },
            document_file_source: Some(DocumentFileSource::Js(JsFileSource::js_module())),
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let result = workspace
        .pull_diagnostics(PullDiagnosticsParams {
            project_key,
            path: virtual_path,
            categories: RuleCategoriesBuilder::default().with_syntax().build(),
            only: vec![],
            skip: vec![],
            enabled_rules: vec![],
            include_code_fix: false,
            inline_config: None,
            max_diagnostics: None,
            diagnostic_level: Severity::Hint,
            enforce_assist: false,
        })
        .unwrap();
    assert!(!result.diagnostics.is_empty());
}

#[test]
fn virtual_documents_produce_diagnostics_and_actions() {
    let (workspace, project_key) =
        setup_workspace_and_open_project(MemoryFileSystem::default(), "/project");
    let virtual_path = BiomePath::new_virtual("untitled:folder/../actions.js");
    workspace
        .open_file(OpenFileParams {
            project_key,
            path: virtual_path.clone(),
            content: FileContent::FromClient {
                content: "debugger;".into(),
                version: 0,
            },
            document_file_source: Some(DocumentFileSource::Js(JsFileSource::js_module())),
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let result = workspace
        .pull_diagnostics_and_actions(PullDiagnosticsAndActionsParams {
            project_key,
            path: virtual_path,
            categories: RuleCategoriesBuilder::default().with_lint().build(),
            only: vec![],
            skip: vec![],
            enabled_rules: vec![],
            inline_config: None,
        })
        .unwrap();
    assert!(!result.diagnostics.is_empty());
}

#[test]
fn failed_virtual_open_preserves_other_clients_document() {
    let (workspace, project_key) =
        setup_workspace_and_open_project(MemoryFileSystem::default(), "/project");
    let first = workspace
        .server
        .with_client(&workspace.db_state, ClientId::new(1));
    let second = workspace
        .server
        .with_client(&workspace.db_state, ClientId::new(2));
    let virtual_path = BiomePath::new_virtual("untitled:Untitled-1");
    let document_path = virtual_path.clone();

    first
        .open_file(OpenFileParams {
            project_key,
            path: virtual_path.clone(),
            content: FileContent::FromClient {
                content: "const first = 1;".into(),
                version: 0,
            },
            document_file_source: Some(DocumentFileSource::Js(JsFileSource::js_module())),
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let _error = second
        .open_file(OpenFileParams {
            project_key,
            path: virtual_path,
            content: FileContent::FromClient {
                content: "unsupported".into(),
                version: 0,
            },
            document_file_source: Some(DocumentFileSource::Unknown),
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap_err();

    assert!(
        first
            .file_exists(FileExistsParams {
                file_path: document_path.clone(),
            })
            .unwrap()
    );
    assert_eq!(
        first
            .get_file_content(GetFileContentParams {
                project_key,
                path: document_path.clone(),
            })
            .unwrap(),
        "const first = 1;"
    );
    assert!(
        !second
            .file_exists(FileExistsParams {
                file_path: document_path,
            })
            .unwrap()
    );
}

#[test]
fn concurrent_virtual_open_survives_the_last_view_closing() {
    const TIMEOUT: Duration = Duration::from_secs(5);

    let (workspace, project_key) =
        setup_workspace_and_open_project(MemoryFileSystem::default(), "/project");
    let first = workspace
        .server
        .with_client(&workspace.db_state, ClientId::new(1));
    let second = workspace
        .server
        .with_client(&workspace.db_state, ClientId::new(2));
    let virtual_path = BiomePath::new_virtual("untitled:Untitled-1");
    let document_path = virtual_path.clone();

    first
        .open_file(OpenFileParams {
            project_key,
            path: document_path.clone(),
            content: FileContent::FromClient {
                content: "const first = 1;".into(),
                version: 0,
            },
            document_file_source: Some(DocumentFileSource::Js(JsFileSource::js_module())),
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    workspace
        .server
        .pause_close_after_document_update
        .store(true, Ordering::Release);
    let (closed, opened) = std::thread::scope(|scope| {
        let resume_close = ClearOnDrop(&workspace.server.pause_close_after_document_update);
        let close_path = document_path.clone();
        let close = scope.spawn(move || {
            first.close_file(CloseFileParams {
                project_key,
                path: close_path,
            })
        });
        assert!(wait_until(TIMEOUT, || {
            workspace
                .server
                .close_document_updates
                .load(Ordering::Acquire)
                == 1
        }));

        let opened = second.open_file(OpenFileParams {
            project_key,
            path: virtual_path,
            content: FileContent::FromClient {
                content: "const second = 2;".into(),
                version: 0,
            },
            document_file_source: Some(DocumentFileSource::Js(JsFileSource::js_module())),
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        });
        drop(resume_close);
        (close.join(), opened)
    });

    assert!(opened.is_ok(), "concurrent open failed: {opened:?}");
    assert!(
        closed.expect("close must not unwind").is_ok(),
        "close must succeed"
    );
    assert!(
        second
            .file_exists(FileExistsParams {
                file_path: document_path.clone(),
            })
            .unwrap()
    );
    assert_eq!(
        second
            .get_file_content(GetFileContentParams {
                project_key,
                path: document_path,
            })
            .unwrap(),
        "const second = 2;"
    );
}

#[test]
fn virtual_documents_follow_close_and_client_disconnect_lifecycles() {
    let (workspace, project_key) =
        setup_workspace_and_open_project(MemoryFileSystem::default(), "/project");
    let first = workspace
        .server
        .with_client(&workspace.db_state, ClientId::new(1));
    let second = workspace
        .server
        .with_client(&workspace.db_state, ClientId::new(2));
    let virtual_path = BiomePath::new_virtual("untitled:Untitled-1");

    for (client, content) in [(&first, "const first = 1;"), (&second, "const second = 2;")] {
        client
            .open_file(OpenFileParams {
                project_key,
                path: virtual_path.clone(),
                content: FileContent::FromClient {
                    content: content.into(),
                    version: 0,
                },
                document_file_source: Some(DocumentFileSource::Js(JsFileSource::js_module())),
                persist_node_cache: true,
                inline_config: None,
                editor_features: None,
            })
            .unwrap();
    }

    let document_path = virtual_path.clone();
    assert_eq!(
        first
            .get_file_content(GetFileContentParams {
                project_key,
                path: document_path.clone(),
            })
            .unwrap(),
        "const first = 1;"
    );
    assert_eq!(
        second
            .get_file_content(GetFileContentParams {
                project_key,
                path: document_path.clone(),
            })
            .unwrap(),
        "const second = 2;"
    );

    first
        .close_file(CloseFileParams {
            project_key,
            path: document_path.clone(),
        })
        .unwrap();
    assert!(
        !first
            .file_exists(FileExistsParams {
                file_path: document_path.clone(),
            })
            .unwrap()
    );
    assert!(
        second
            .file_exists(FileExistsParams {
                file_path: document_path.clone(),
            })
            .unwrap()
    );

    first
        .open_file(OpenFileParams {
            project_key,
            path: virtual_path.clone(),
            content: FileContent::FromClient {
                content: "const reopened = 3;".into(),
                version: 1,
            },
            document_file_source: Some(DocumentFileSource::Js(JsFileSource::js_module())),
            persist_node_cache: true,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();
    first.close_client_files().unwrap();
    assert!(
        !first
            .file_exists(FileExistsParams {
                file_path: document_path.clone(),
            })
            .unwrap()
    );
    assert!(
        second
            .file_exists(FileExistsParams {
                file_path: document_path.clone(),
            })
            .unwrap()
    );

    second.close_client_files().unwrap();
    assert!(
        !second
            .file_exists(FileExistsParams {
                file_path: document_path,
            })
            .unwrap()
    );
}

#[test]
fn virtual_documents_keep_client_project_contexts() {
    let (workspace, first_project) =
        setup_workspace_and_open_project(MemoryFileSystem::default(), "/first");
    let second_project = workspace
        .open_project(OpenProjectParams {
            path: BiomePath::new("/second"),
            open_uninitialized: true,
        })
        .unwrap()
        .project_key;

    for (project_key, jsx_everywhere) in [(first_project, false), (second_project, true)] {
        workspace
            .scan_project(ScanProjectParams {
                project_key,
                watch: false,
                force: false,
                scan_kind: ScanKind::NoScanner,
                verbose: false,
                load_configuration_only: false,
                configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                    javascript: Some(JsConfiguration {
                        parser: Some(JsParserConfiguration {
                            jsx_everywhere: Some(jsx_everywhere.into()),
                            ..JsParserConfiguration::default()
                        }),
                        ..JsConfiguration::default()
                    }),
                    ..Configuration::default()
                }))),
                inline_configuration: None,
            })
            .unwrap();
    }

    let first = workspace
        .server
        .with_client(&workspace.db_state, ClientId::new(1));
    let second = workspace
        .server
        .with_client(&workspace.db_state, ClientId::new(2));
    let virtual_path = BiomePath::new_virtual("untitled:Shared-1");
    let document_path = virtual_path;

    for (client, project_key) in [(&first, first_project), (&second, second_project)] {
        client
            .open_file(OpenFileParams {
                project_key,
                path: document_path.clone(),
                content: FileContent::FromClient {
                    content: "const element = <div />;".into(),
                    version: 0,
                },
                document_file_source: Some(DocumentFileSource::Js(JsFileSource::js_module())),
                persist_node_cache: false,
                inline_config: None,
                editor_features: None,
            })
            .unwrap();
    }

    for (client, project_key, expect_diagnostics) in [
        (&first, first_project, true),
        (&second, second_project, false),
    ] {
        let diagnostics = client
            .pull_diagnostics(PullDiagnosticsParams {
                project_key,
                path: document_path.clone(),
                categories: RuleCategoriesBuilder::default().with_syntax().build(),
                only: vec![],
                skip: vec![],
                enabled_rules: vec![],
                include_code_fix: false,
                inline_config: None,
                max_diagnostics: None,
                diagnostic_level: Severity::Hint,
                enforce_assist: false,
            })
            .unwrap()
            .diagnostics;
        assert_eq!(!diagnostics.is_empty(), expect_diagnostics);
    }
}

#[test]
fn virtual_document_rebinds_after_its_project_closes() {
    let (workspace, first_project) =
        setup_workspace_and_open_project(MemoryFileSystem::default(), "/first");
    assert_virtual_document_rebinds_after_its_project_closes(workspace, first_project);
}

#[cfg(feature = "module_graph")]
#[test]
fn virtual_document_rebinds_after_its_project_closes_in_owned_workspace() {
    let (workspace, first_project, _) = lsp_workspace(&[]);
    assert_virtual_document_rebinds_after_its_project_closes(workspace, first_project);
}

fn assert_virtual_document_rebinds_after_its_project_closes(
    workspace: LocalWorkspace,
    first_project: ProjectKey,
) {
    let second_project = workspace
        .open_project(OpenProjectParams {
            path: BiomePath::new("/second"),
            open_uninitialized: true,
        })
        .unwrap()
        .project_key;

    for (project_key, jsx_everywhere) in [(first_project, false), (second_project, true)] {
        workspace
            .scan_project(ScanProjectParams {
                project_key,
                watch: false,
                force: false,
                scan_kind: ScanKind::NoScanner,
                verbose: false,
                load_configuration_only: false,
                configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                    javascript: Some(JsConfiguration {
                        parser: Some(JsParserConfiguration {
                            jsx_everywhere: Some(jsx_everywhere.into()),
                            ..JsParserConfiguration::default()
                        }),
                        ..JsConfiguration::default()
                    }),
                    ..Configuration::default()
                }))),
                inline_configuration: None,
            })
            .unwrap();
    }

    let virtual_path = BiomePath::new_virtual("untitled:Rebind-1");
    let document_path = virtual_path.clone();
    workspace
        .open_file(OpenFileParams {
            project_key: first_project,
            path: document_path.clone(),
            content: FileContent::FromClient {
                content: "const element = <div />;".into(),
                version: 0,
            },
            document_file_source: Some(DocumentFileSource::Js(JsFileSource::js_module())),
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let diagnostics = |project_key| {
        workspace
            .pull_diagnostics(PullDiagnosticsParams {
                project_key,
                path: document_path.clone(),
                categories: RuleCategoriesBuilder::default().with_syntax().build(),
                only: vec![],
                skip: vec![],
                enabled_rules: vec![],
                include_code_fix: false,
                inline_config: None,
                max_diagnostics: None,
                diagnostic_level: Severity::Hint,
                enforce_assist: false,
            })
            .unwrap()
            .diagnostics
    };

    assert!(!diagnostics(first_project).is_empty());
    workspace
        .close_project(CloseProjectParams {
            project_key: first_project,
        })
        .unwrap();
    assert!(
        workspace
            .file_exists(FileExistsParams {
                file_path: document_path.clone(),
            })
            .unwrap()
    );
    let diagnostics = diagnostics(second_project);
    let db = workspace.get_db();
    let source = db
        .get_client_parsed_source(virtual_path.as_path(), ClientId::default())
        .unwrap();
    assert_eq!(db.project_key_for_source(source), Some(second_project));
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}

#[test]
fn go_to_definition_restores_virtual_document_path() {
    const CONTENT: &str = "const value = 1;\nvalue;\n";

    let (workspace, project_key) =
        setup_workspace_and_open_project(MemoryFileSystem::default(), "/project");
    let virtual_path = BiomePath::new_virtual("untitled:Untitled-1");
    workspace
        .open_file(OpenFileParams {
            project_key,
            path: virtual_path.clone(),
            content: FileContent::FromClient {
                content: CONTENT.into(),
                version: 0,
            },
            document_file_source: Some(DocumentFileSource::Js(JsFileSource::js_module())),
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let cursor = TextSize::from(CONTENT.rfind("value").unwrap() as u32);
    let result = workspace
        .go_to_definition(GoToDefinitionParams {
            project_key,
            path: virtual_path.clone(),
            cursor_range: TextRange::new(cursor, cursor),
            enabled: true,
        })
        .unwrap()
        .expect("should find the local definition");

    assert_eq!(
        result.matches,
        vec![(
            virtual_path,
            TextRange::new(TextSize::from(6), TextSize::from(11)),
        )]
    );
}

/// Asserts that a document result points to the expected filesystem path.
fn assert_document_path(path: &BiomePath, expected: &Utf8Path) {
    assert_eq!(path.as_path(), expected);
}

#[test]
fn go_to_definition_named_import() {
    const UTILS_CONTENT: &str = "export function greet() { return 'hello'; }\n";
    const MAIN_CONTENT: &str = "import { greet } from './utils.js';\ngreet();\n";

    let fs = MemoryFileSystem::default();
    fs.insert(
        Utf8PathBuf::from("/project/utils.js"),
        UTILS_CONTENT.as_bytes(),
    );
    fs.insert(
        Utf8PathBuf::from("/project/main.js"),
        MAIN_CONTENT.as_bytes(),
    );

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::TypeAware,
            verbose: false,
            load_configuration_only: false,
            configuration: None,
            inline_configuration: None,
        })
        .unwrap();

    // Cursor on `greet` in `import { greet }` — byte offset 9 (start of "greet")
    let cursor_range = TextRange::new(TextSize::from(9), TextSize::from(9));

    let result = workspace
        .go_to_definition(GoToDefinitionParams {
            project_key,
            enabled: true,
            path: BiomePath::new("/project/main.js"),
            cursor_range,
        })
        .unwrap();

    let definition = result.expect("should find a definition");
    assert_eq!(definition.matches.len(), 1);
    let (path, range) = &definition.matches[0];
    assert_document_path(path, Utf8Path::new("/project/utils.js"));
    // The `greet` binding in utils.js starts at byte 16 (after "export function ")
    assert_eq!(range.start(), TextSize::from(16));
    assert_eq!(range.end(), TextSize::from(21));
}

#[test]
fn go_to_definition_default_import() {
    const UTILS_CONTENT: &str = "export default function myFunc() { return 42; }\n";
    const MAIN_CONTENT: &str = "import myFunc from './utils.js';\nmyFunc();\n";

    let fs = MemoryFileSystem::default();
    fs.insert(
        Utf8PathBuf::from("/project/utils.js"),
        UTILS_CONTENT.as_bytes(),
    );
    fs.insert(
        Utf8PathBuf::from("/project/main.js"),
        MAIN_CONTENT.as_bytes(),
    );

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::TypeAware,
            verbose: false,
            load_configuration_only: false,
            configuration: None,
            inline_configuration: None,
        })
        .unwrap();

    // Cursor on `myFunc` in `import myFunc` — byte offset 7
    let cursor_range = TextRange::new(TextSize::from(7), TextSize::from(7));

    let result = workspace
        .go_to_definition(GoToDefinitionParams {
            project_key,
            enabled: true,
            path: BiomePath::new("/project/main.js"),
            cursor_range,
        })
        .unwrap();

    let definition = result.expect("should find a definition for default import");
    assert_eq!(definition.matches.len(), 1);
    let (path, _range) = &definition.matches[0];
    assert_document_path(path, Utf8Path::new("/project/utils.js"));
}

#[test]
fn go_to_definition_same_file_local_binding() {
    const CONTENT: &str = "const myVar = 42;\nconsole.log(myVar);\n";

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from("/project/main.js"), CONTENT.as_bytes());

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::TypeAware,
            verbose: false,
            load_configuration_only: false,
            configuration: None,
            inline_configuration: None,
        })
        .unwrap();

    // Cursor on `myVar` in `console.log(myVar)` — byte offset 30
    let cursor_range = TextRange::new(TextSize::from(30), TextSize::from(30));

    let result = workspace
        .go_to_definition(GoToDefinitionParams {
            project_key,
            enabled: true,
            path: BiomePath::new("/project/main.js"),
            cursor_range,
        })
        .unwrap();

    let definition = result.expect("should find a local definition");
    assert_eq!(definition.matches.len(), 1);
    let (path, range) = &definition.matches[0];
    assert_document_path(path, Utf8Path::new("/project/main.js"));
    // `myVar` is declared at byte 6 (after "const ")
    assert_eq!(range.start(), TextSize::from(6));
}

#[test]
fn go_to_definition_returns_none_for_node_modules() {
    const UTILS_CONTENT: &str = "export function helper() {}\n";
    const MAIN_CONTENT: &str = "import { helper } from 'external-pkg';\n";

    let fs = MemoryFileSystem::default();
    fs.insert(
        Utf8PathBuf::from("/project/node_modules/external-pkg/index.js"),
        UTILS_CONTENT.as_bytes(),
    );
    fs.insert(
        Utf8PathBuf::from("/project/main.js"),
        MAIN_CONTENT.as_bytes(),
    );

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::TypeAware,
            verbose: false,
            load_configuration_only: false,
            configuration: None,
            inline_configuration: None,
        })
        .unwrap();

    // Cursor on `helper` in `import { helper }` — byte offset 9
    let cursor_range = TextRange::new(TextSize::from(9), TextSize::from(9));

    let result = workspace
        .go_to_definition(GoToDefinitionParams {
            project_key,
            enabled: true,
            path: BiomePath::new("/project/main.js"),
            cursor_range,
        })
        .unwrap();

    match result {
        None => {}
        Some(definition) => {
            assert!(
                definition.matches.is_empty(),
                "should not resolve node_modules imports, got: {:?}",
                definition.matches
            );
        }
    }
}

#[test]
fn go_to_definition_returns_none_for_cursor_on_non_identifier() {
    const CONTENT: &str = "const x = 1;\n";

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from("/project/main.js"), CONTENT.as_bytes());

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::TypeAware,
            verbose: false,
            load_configuration_only: false,
            configuration: None,
            inline_configuration: None,
        })
        .unwrap();

    // Cursor on `=` at byte offset 8
    let cursor_range = TextRange::new(TextSize::from(8), TextSize::from(8));

    let result = workspace
        .go_to_definition(GoToDefinitionParams {
            project_key,
            enabled: true,
            path: BiomePath::new("/project/main.js"),
            cursor_range,
        })
        .unwrap();

    assert!(
        result.is_none(),
        "should return None when cursor is not on an identifier"
    );
}

#[test]
fn go_to_definition_jsx_classname_to_css() {
    // `.btn { color: red; }\n` — "btn" starts at offset 1
    const CSS_CONTENT: &str = ".btn { color: red; }\n";
    // `import './styles.css';\n<div className="btn" />\n`
    // "btn" in className is at offset 38 (after the opening quote at 37)
    const JSX_CONTENT: &str = "import './styles.css';\n<div className=\"btn\" />\n";

    let fs = MemoryFileSystem::default();
    fs.insert(
        Utf8PathBuf::from("/project/styles.css"),
        CSS_CONTENT.as_bytes(),
    );
    fs.insert(
        Utf8PathBuf::from("/project/App.jsx"),
        JSX_CONTENT.as_bytes(),
    );

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::TypeAware,
            verbose: false,
            load_configuration_only: false,
            configuration: None,
            inline_configuration: None,
        })
        .unwrap();

    // Cursor on "btn" inside className="btn" — byte offset 39
    let cursor_range = TextRange::new(TextSize::from(39), TextSize::from(39));

    let result = workspace
        .go_to_definition(GoToDefinitionParams {
            project_key,
            enabled: true,
            path: BiomePath::new("/project/App.jsx"),
            cursor_range,
        })
        .unwrap();

    let definition = result.expect("should resolve className to CSS class");
    assert_eq!(definition.matches.len(), 1);
    let (path, range) = &definition.matches[0];
    assert_document_path(path, Utf8Path::new("/project/styles.css"));
    // "btn" in `.btn` starts at offset 1 (after the dot)
    assert_eq!(range, &TextRange::new(TextSize::from(1), TextSize::from(4)));
}

#[test]
fn go_to_definition_jsx_classname_multiple_classes() {
    const CSS_CONTENT: &str = ".foo { } .bar { } .baz { }\n";
    // `import './styles.css';\n<div className="foo bar baz" />\n`
    const JSX_CONTENT: &str = "import './styles.css';\n<div className=\"foo bar baz\" />\n";

    let fs = MemoryFileSystem::default();
    fs.insert(
        Utf8PathBuf::from("/project/styles.css"),
        CSS_CONTENT.as_bytes(),
    );
    fs.insert(
        Utf8PathBuf::from("/project/App.jsx"),
        JSX_CONTENT.as_bytes(),
    );

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::TypeAware,
            verbose: false,
            load_configuration_only: false,
            configuration: None,
            inline_configuration: None,
        })
        .unwrap();

    // Cursor on "bar" inside className="foo bar baz" — "bar" starts at offset 43
    let cursor_range = TextRange::new(TextSize::from(43), TextSize::from(43));

    let result = workspace
        .go_to_definition(GoToDefinitionParams {
            project_key,
            enabled: true,
            path: BiomePath::new("/project/App.jsx"),
            cursor_range,
        })
        .unwrap();

    let definition = result.expect("should resolve to .bar in CSS");
    assert_eq!(definition.matches.len(), 1);
    let (path, range) = &definition.matches[0];
    assert_document_path(path, Utf8Path::new("/project/styles.css"));
    // ".bar" is at offset 9, so "bar" name starts at 10
    assert_eq!(
        range,
        &TextRange::new(TextSize::from(10), TextSize::from(13))
    );
}

#[test]
fn go_to_definition_html_class_to_css() {
    const CSS_CONTENT: &str = ".header { margin: 0; }\n";
    const HTML_CONTENT: &str =
        "<link rel=\"stylesheet\" href=\"./styles.css\" />\n<div class=\"header\">Hello</div>\n";

    let fs = MemoryFileSystem::default();
    fs.insert(
        Utf8PathBuf::from("/project/styles.css"),
        CSS_CONTENT.as_bytes(),
    );
    fs.insert(
        Utf8PathBuf::from("/project/index.html"),
        HTML_CONTENT.as_bytes(),
    );

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::TypeAware,
            verbose: false,
            load_configuration_only: false,
            configuration: None,
            inline_configuration: None,
        })
        .unwrap();

    // Cursor on "header" inside class="header" — find the offset
    // `<link rel="stylesheet" href="./styles.css" />\n<div class="header">Hello</div>\n`
    // The `class="header"` part: "header" starts after the quote
    let class_value_start = HTML_CONTENT.find("\"header\"").unwrap() + 1; // after the quote
    let cursor_range = TextRange::new(
        TextSize::from(class_value_start as u32),
        TextSize::from(class_value_start as u32),
    );

    let result = workspace
        .go_to_definition(GoToDefinitionParams {
            project_key,
            enabled: true,
            path: BiomePath::new("/project/index.html"),
            cursor_range,
        })
        .unwrap();

    let definition = result.expect("should resolve HTML class to CSS class");
    assert_eq!(definition.matches.len(), 1);
    let (path, range) = &definition.matches[0];
    assert_document_path(path, Utf8Path::new("/project/styles.css"));
    // "header" in `.header` starts at offset 1
    assert_eq!(range, &TextRange::new(TextSize::from(1), TextSize::from(7)));
}

#[test]
fn go_to_definition_html_class_inline_style() {
    const HTML_CONTENT: &str =
        "<style>.card { padding: 1rem; }</style>\n<div class=\"card\">Content</div>\n";

    let fs = MemoryFileSystem::default();
    fs.insert(
        Utf8PathBuf::from("/project/index.html"),
        HTML_CONTENT.as_bytes(),
    );

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: false,
            load_configuration_only: false,
            configuration: None,
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new("/project/index.html"),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    // Cursor on "card" inside class="card"
    let class_value_start = HTML_CONTENT.find("\"card\"").unwrap() + 1;
    let cursor_range = TextRange::new(
        TextSize::from(class_value_start as u32),
        TextSize::from(class_value_start as u32),
    );

    let result = workspace
        .go_to_definition(GoToDefinitionParams {
            project_key,
            enabled: true,
            path: BiomePath::new("/project/index.html"),
            cursor_range,
        })
        .unwrap();

    // Inline style classes should resolve to the same HTML file
    let definition = result.expect("should resolve HTML class to inline style");
    assert_eq!(definition.matches.len(), 1);
    let (path, range) = &definition.matches[0];
    assert_document_path(path, Utf8Path::new("/project/index.html"));
    // "card" in `.card` inside <style> block — must be in parent document coordinates
    let style_offset = HTML_CONTENT.find("<style>").unwrap() + "<style>".len();
    // ".card" starts at offset 0 in snippet, "card" at offset 1
    let expected_start = style_offset + 1;
    let expected_end = expected_start + 4;
    assert_eq!(
        range,
        &TextRange::new(
            TextSize::from(expected_start as u32),
            TextSize::from(expected_end as u32),
        ),
        "range should be in parent document coordinates"
    );
}

/// Regression: `.foobar` must NOT match a lookup for `foo`.
/// Substring matching would incorrectly resolve `foo` to the `.foobar` rule.
#[test]
fn go_to_definition_inline_style_no_substring_match() {
    const HTML_CONTENT: &str =
        "<style>.foobar { color: red; }</style>\n<div class=\"foo\">Content</div>\n";

    let fs = MemoryFileSystem::default();
    fs.insert(
        Utf8PathBuf::from("/project/index.html"),
        HTML_CONTENT.as_bytes(),
    );

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::TypeAware,
            verbose: false,
            load_configuration_only: false,
            configuration: None,
            inline_configuration: None,
        })
        .unwrap();

    let class_value_start = HTML_CONTENT.find("\"foo\"").unwrap() + 1;
    let cursor_range = TextRange::new(
        TextSize::from(class_value_start as u32),
        TextSize::from(class_value_start as u32),
    );

    let result = workspace
        .go_to_definition(GoToDefinitionParams {
            project_key,
            enabled: true,
            path: BiomePath::new("/project/index.html"),
            cursor_range,
        })
        .unwrap();

    match result {
        None => {}
        Some(definition) => {
            assert!(
                definition.matches.is_empty(),
                "`.foobar` should not match a lookup for `foo`, got: {:?}",
                definition.matches
            );
        }
    }
}

#[test]
fn go_to_definition_vue_class_to_inline_style() {
    const VUE_CONTENT: &str = "\
<template>
  <div class=\"card\">Hello</div>
</template>

<style>
.card { padding: 1rem; }
</style>
";
    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from("/App.vue"), VUE_CONTENT.as_bytes());

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    let configuration =
        biome_deserialize::json::deserialize_from_json_str::<biome_configuration::Configuration>(
            r#"{ "html": { "experimentalFullSupportEnabled": true } }"#,
            biome_json_parser::JsonParserOptions::default(),
            "",
        )
        .into_deserialized()
        .unwrap();

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::TypeAware,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(configuration))),
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new("/App.vue"),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    // Cursor on "card" inside class="card"
    let class_value_start = VUE_CONTENT.find("\"card\"").unwrap() + 1;
    let cursor_range = TextRange::new(
        TextSize::from(class_value_start as u32),
        TextSize::from(class_value_start as u32),
    );

    let result = workspace
        .go_to_definition(GoToDefinitionParams {
            project_key,
            enabled: true,
            path: BiomePath::new("/App.vue"),
            cursor_range,
        })
        .unwrap();

    let definition = result.expect("should resolve Vue class to inline style");
    assert_eq!(definition.matches.len(), 1);
    let (path, range) = &definition.matches[0];
    assert_document_path(path, Utf8Path::new("/App.vue"));
    // "card" in `.card` inside <style> block — range must be in parent document coordinates
    let style_offset = VUE_CONTENT.find("<style>").unwrap() + "<style>\n".len();
    // ".card" starts at offset 0 in snippet, "card" at offset 1
    let expected_start = style_offset + 1;
    let expected_end = expected_start + 4;
    assert_eq!(
        range,
        &TextRange::new(
            TextSize::from(expected_start as u32),
            TextSize::from(expected_end as u32),
        ),
        "range should be in parent document coordinates, not snippet-local"
    );
}

#[test]
fn go_to_definition_vue_class_with_script_and_style() {
    const VUE_CONTENT: &str = "\
<script setup>
import { foo } from './file.ts';
foo();
</script>

<div class=\"btn\">Hello</div>

<style>
.btn {
    bottom: 0;
}
</style>
";
    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from("/App.vue"), VUE_CONTENT.as_bytes());

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    let configuration =
        biome_deserialize::json::deserialize_from_json_str::<biome_configuration::Configuration>(
            r#"{ "html": { "experimentalFullSupportEnabled": true } }"#,
            biome_json_parser::JsonParserOptions::default(),
            "",
        )
        .into_deserialized()
        .unwrap();

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::TypeAware,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(configuration))),
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new("/App.vue"),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    // Cursor on "btn" inside class="btn"
    let class_value_start = VUE_CONTENT.find("\"btn\"").unwrap() + 1;
    let cursor_range = TextRange::new(
        TextSize::from(class_value_start as u32),
        TextSize::from(class_value_start as u32),
    );

    let result = workspace
        .go_to_definition(GoToDefinitionParams {
            project_key,
            enabled: true,
            path: BiomePath::new("/App.vue"),
            cursor_range,
        })
        .unwrap();

    let definition = result.expect("should resolve Vue class to inline style with script present");
    assert_eq!(definition.matches.len(), 1);
    let (path, range) = &definition.matches[0];
    assert_document_path(path, Utf8Path::new("/App.vue"));
    // "btn" in `.btn` inside <style> — must be in parent document coordinates
    let style_offset = VUE_CONTENT.find("<style>").unwrap() + "<style>\n".len();
    let expected_start = style_offset + 1; // skip the dot in `.btn`
    let expected_end = expected_start + 3;
    assert_eq!(
        range,
        &TextRange::new(
            TextSize::from(expected_start as u32),
            TextSize::from(expected_end as u32),
        ),
        "range should be in parent document coordinates when both script and style exist"
    );
}

#[test]
fn go_to_definition_vue_class_to_external_css() {
    const CSS_CONTENT: &str = ".wrapper { display: flex; }\n";
    const VUE_CONTENT: &str = "\
<link rel=\"stylesheet\" href=\"./styles.css\" />
<template>
  <div class=\"wrapper\">Hello</div>
</template>
";
    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from("/styles.css"), CSS_CONTENT.as_bytes());
    fs.insert(Utf8PathBuf::from("/App.vue"), VUE_CONTENT.as_bytes());

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    let configuration =
        biome_deserialize::json::deserialize_from_json_str::<biome_configuration::Configuration>(
            r#"{ "html": { "experimentalFullSupportEnabled": true } }"#,
            biome_json_parser::JsonParserOptions::default(),
            "",
        )
        .into_deserialized()
        .unwrap();

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::TypeAware,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(configuration))),
            inline_configuration: None,
        })
        .unwrap();

    // Cursor on "wrapper" inside class="wrapper"
    let class_value_start = VUE_CONTENT.find("\"wrapper\"").unwrap() + 1;
    let cursor_range = TextRange::new(
        TextSize::from(class_value_start as u32),
        TextSize::from(class_value_start as u32),
    );

    let result = workspace
        .go_to_definition(GoToDefinitionParams {
            project_key,
            enabled: true,
            path: BiomePath::new("/App.vue"),
            cursor_range,
        })
        .unwrap();

    let definition = result.expect("should resolve Vue class to external CSS");
    assert_eq!(definition.matches.len(), 1);
    let (path, range) = &definition.matches[0];
    assert_document_path(path, Utf8Path::new("/styles.css"));
    // "wrapper" in `.wrapper` starts at offset 1
    assert_eq!(range, &TextRange::new(TextSize::from(1), TextSize::from(8)));
}

#[test]
fn go_to_definition_html_class_to_css_imported_from_script() {
    const CSS_CONTENT: &str = ".foo { color: red; }\n";
    // Astro-like: CSS imported via JS in a <script> block
    const HTML_CONTENT: &str = "\
<script>
import './styles.css';
</script>

<div class=\"foo\">Hello</div>

<style>
.local { margin: 0; }
</style>
";
    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from("/styles.css"), CSS_CONTENT.as_bytes());
    fs.insert(Utf8PathBuf::from("/index.html"), HTML_CONTENT.as_bytes());

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::TypeAware,
            verbose: false,
            load_configuration_only: false,
            configuration: None,
            inline_configuration: None,
        })
        .unwrap();

    // Cursor on "foo" inside class="foo"
    let class_value_start = HTML_CONTENT.find("\"foo\"").unwrap() + 1;
    let cursor_range = TextRange::new(
        TextSize::from(class_value_start as u32),
        TextSize::from(class_value_start as u32),
    );

    let result = workspace
        .go_to_definition(GoToDefinitionParams {
            project_key,
            enabled: true,
            path: BiomePath::new("/index.html"),
            cursor_range,
        })
        .unwrap();

    let definition = result.expect("should resolve class to CSS imported from script block");
    assert_eq!(definition.matches.len(), 1);
    let (path, range) = &definition.matches[0];
    assert_document_path(path, Utf8Path::new("/styles.css"));
    // "foo" in `.foo` starts at offset 1
    assert_eq!(range, &TextRange::new(TextSize::from(1), TextSize::from(4)));
}

#[test]
fn go_to_definition_css_class_multiple_matches() {
    // `.btn` defined in two separate stylesheets, both imported by a JSX file.
    const CSS_A: &str = ".btn { color: red; }\n";
    const CSS_B: &str = ".btn { font-size: 16px; }\n";
    const JSX_CONTENT: &str = "import './a.css';\nimport './b.css';\n<div className=\"btn\" />\n";

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from("/project/a.css"), CSS_A.as_bytes());
    fs.insert(Utf8PathBuf::from("/project/b.css"), CSS_B.as_bytes());
    fs.insert(
        Utf8PathBuf::from("/project/App.jsx"),
        JSX_CONTENT.as_bytes(),
    );

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::TypeAware,
            verbose: false,
            load_configuration_only: false,
            configuration: None,
            inline_configuration: None,
        })
        .unwrap();

    // "btn" inside className="btn"
    let btn_start = JSX_CONTENT.find("\"btn\"").unwrap() + 1;
    let cursor_range = TextRange::new(
        TextSize::from(btn_start as u32),
        TextSize::from(btn_start as u32),
    );

    let result = workspace
        .go_to_definition(GoToDefinitionParams {
            project_key,
            enabled: true,
            path: BiomePath::new("/project/App.jsx"),
            cursor_range,
        })
        .unwrap();

    let definition = result.expect("should resolve className to CSS class in both files");
    assert_eq!(definition.matches.len(), 2, "expected two matches");

    let paths: Vec<_> = definition.matches.iter().map(|(p, _)| p.clone()).collect();
    assert!(
        paths.contains(&BiomePath::new("/project/a.css")),
        "should contain a.css"
    );
    assert!(
        paths.contains(&BiomePath::new("/project/b.css")),
        "should contain b.css"
    );

    // Both define `.btn` at the same position: "btn" starts at offset 1
    let expected_range = TextRange::new(TextSize::from(1), TextSize::from(4));
    for (_, range) in &definition.matches {
        assert_eq!(range, &expected_range);
    }
}

#[test]
fn go_to_definition_css_class_via_transitive_import() {
    // App.jsx imports app.css, which @imports components.css.
    // `.card` is defined only in components.css — go-to-definition should find it.
    const COMPONENTS_CSS: &str = ".card { border: 1px solid; }\n";
    const APP_CSS: &str = "@import './components.css';\n.wrapper { display: flex; }\n";
    const JSX_CONTENT: &str = "import './app.css';\n<div className=\"card\" />\n";

    let fs = MemoryFileSystem::default();
    fs.insert(
        Utf8PathBuf::from("/project/components.css"),
        COMPONENTS_CSS.as_bytes(),
    );
    fs.insert(Utf8PathBuf::from("/project/app.css"), APP_CSS.as_bytes());
    fs.insert(
        Utf8PathBuf::from("/project/App.jsx"),
        JSX_CONTENT.as_bytes(),
    );

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: false,
            load_configuration_only: false,
            configuration: None,
            inline_configuration: None,
        })
        .unwrap();

    // Cursor on "card" inside className="card"
    let card_start = JSX_CONTENT.find("\"card\"").unwrap() + 1;
    let cursor_range = TextRange::new(
        TextSize::from(card_start as u32),
        TextSize::from(card_start as u32),
    );

    let result = workspace
        .go_to_definition(GoToDefinitionParams {
            project_key,
            enabled: true,
            path: BiomePath::new("/project/App.jsx"),
            cursor_range,
        })
        .unwrap();

    let definition = result.expect("should resolve className to CSS class in transitive import");
    assert_eq!(definition.matches.len(), 1);
    let (path, range) = &definition.matches[0];
    assert_document_path(path, Utf8Path::new("/project/components.css"));
    // "card" in `.card` starts at offset 1 (after the dot)
    assert_eq!(range, &TextRange::new(TextSize::from(1), TextSize::from(5)));
}

#[test]
fn fix_file_respects_inline_format_with_errors() {
    const FILE_PATH: &str = "/project/file.js";
    const FILE_CONTENT: &str = "let a = 1; this is not valid javascript";
    const FORMATTED: &str = "const a = 1;\nthis;\nis;\nnot;\nvalid;\njavascript;\n";

    for (project_format_with_errors, inline_format_with_errors, expected) in [
        (false, true, FORMATTED),
        (true, false, "const a = 1; this is not valid javascript"),
    ] {
        let fs = MemoryFileSystem::default();
        fs.insert(Utf8PathBuf::from(FILE_PATH), FILE_CONTENT);
        let (workspace, project_key) = setup_workspace_and_open_project(fs, "/project");
        workspace
            .scan_project(ScanProjectParams {
                project_key,
                watch: false,
                force: false,
                scan_kind: ScanKind::NoScanner,
                verbose: false,
                load_configuration_only: false,
                configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                    formatter: Some(FormatterConfiguration {
                        format_with_errors: Some(project_format_with_errors.into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                }))),
                inline_configuration: None,
            })
            .unwrap();
        workspace
            .open_file(OpenFileParams {
                project_key,
                path: BiomePath::new(FILE_PATH),
                content: FileContent::FromServer,
                document_file_source: None,
                persist_node_cache: false,
                inline_config: None,
                editor_features: None,
            })
            .unwrap();

        let use_const = AnalyzerSelector::from_str("lint/style/useConst").unwrap();
        let result = workspace
            .fix_file(FixFileParams {
                project_key,
                path: BiomePath::new(FILE_PATH),
                fix_file_mode: FixFileMode::SafeFixes,
                should_format: true,
                only: vec![use_const],
                skip: vec![],
                enabled_rules: vec![use_const],
                rule_categories: RuleCategoriesBuilder::default().with_lint().build(),
                suppression_reason: None,
                inline_config: Some(Box::new(Configuration {
                    formatter: Some(FormatterConfiguration {
                        format_with_errors: Some(inline_format_with_errors.into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                })),
            })
            .unwrap();

        assert_eq!(result.code, expected);
    }
}

#[test]
fn fix_file_is_idempotent_for_template_literals_and_css_block_comments() {
    // Regression: reindent_embedded_code was adding the host indentation prefix
    // to continuation lines inside template literals and CSS block comments, so
    // each successive `biome check --write` stacked another indent level.
    // HTML files exercise the update_snippets → reindent_embedded_code path.
    const FILE_PATH: &str = "/project/page.html";
    const FILE_CONTENT: &str = "<html>\n\t<head>\n\t\t<script>\n\t\t\tconst sql = `\n\t\t\t\tSELECT *\n\t\t\t\tFROM users\n\t\t\t`;\n\t\t</script>\n\t\t<style>\n\t\t\t/*\n\t\t\t * A block comment.\n\t\t\t */\n\t\t\t.foo { color: red; }\n\t\t</style>\n\t</head>\n</html>\n";

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from(FILE_PATH), FILE_CONTENT);

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(FILE_PATH),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let first = workspace
        .fix_file(FixFileParams {
            project_key,
            path: BiomePath::new(FILE_PATH),
            fix_file_mode: FixFileMode::SafeFixes,
            should_format: true,
            only: vec![],
            skip: vec![],
            enabled_rules: vec![],
            rule_categories: RuleCategories::default(),
            suppression_reason: None,
            inline_config: None,
        })
        .unwrap();

    workspace
        .change_file(ChangeFileParams {
            project_key,
            path: BiomePath::new(FILE_PATH),
            content: first.code.clone(),
            version: 1,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let second = workspace
        .fix_file(FixFileParams {
            project_key,
            path: BiomePath::new(FILE_PATH),
            fix_file_mode: FixFileMode::SafeFixes,
            should_format: true,
            only: vec![],
            skip: vec![],
            enabled_rules: vec![],
            rule_categories: RuleCategories::default(),
            suppression_reason: None,
            inline_config: None,
        })
        .unwrap();

    assert_eq!(
        first.code, second.code,
        "fix_file must be idempotent: template literal and block comment continuation lines must not gain an extra indent on each run"
    );
}

#[test]
fn go_to_definition_cursor_before_embedded_script_does_not_underflow() {
    const HTML_CONTENT: &str = "\
<div>foo</div>
<script>
const x = 1;
</script>
";
    let fs = MemoryFileSystem::default();
    fs.insert(
        Utf8PathBuf::from("/project/index.html"),
        HTML_CONTENT.as_bytes(),
    );

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    let configuration =
        biome_deserialize::json::deserialize_from_json_str::<biome_configuration::Configuration>(
            r#"{ "html": { "experimentalFullSupportEnabled": true } }"#,
            biome_json_parser::JsonParserOptions::default(),
            "",
        )
        .into_deserialized()
        .unwrap();

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::TypeAware,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(configuration))),
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new("/project/index.html"),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    // Cursor at offset 0: inside `<div>`, before the embedded `<script>` content.
    let cursor_range = TextRange::new(TextSize::from(0), TextSize::from(0));

    // Must not panic with `attempt to subtract with overflow`.
    let result = workspace
        .go_to_definition(GoToDefinitionParams {
            project_key,
            enabled: true,
            path: BiomePath::new("/project/index.html"),
            cursor_range,
        })
        .unwrap();

    // There is nothing to resolve before the script, so no definition is expected.
    assert!(
        result.is_none_or(|definition| definition.matches.is_empty()),
        "cursor before an embedded script should not resolve to any definition"
    );
}

#[test]
#[cfg(feature = "js_plugin")]
fn javascript_plugin_mutation_fixes_respect_modes_and_preserve_source() {
    use biome_diagnostics::Applicability;
    use biome_plugin_loader::{PluginConfiguration, Plugins};

    const PLUGIN_SOURCE: &str = r#"import { createMutation, factory, registerDiagnostic, ast, defineRule } from "@biomejs/runtime/plugin";

export const useLet = defineRule({
    query: ast("JS_VARIABLE_DECLARATION"),
    run(node) {
        const kindToken = node.token("kindToken");
        if (kindToken?.text !== "var") {
            return;
        }
        const m = createMutation(node);
        m.replaceToken(kindToken, factory.token("LET_KW"));
        m.replaceToken(node.declarators[0].id.token("nameToken"), factory.token("IDENT", "renamed"));
        registerDiagnostic(node, "warning", "Use a named let binding.", {
            mutation: m,
            message: "Use let",
            kind: "FIX_KIND",
        });
    },
});"#;
    const FILE_PATH: &str = "/project/file.js";
    const FILE_CONTENT: &str =
        "const prefix = 'λ';\n/* café */\nvar /* keep */ café = '漢'; // suffix\n";
    const FIXED_CONTENT: &str =
        "const prefix = 'λ';\n/* café */\nlet /* keep */ renamed = '漢'; // suffix\n";
    const SUPPRESSED_CONTENT: &str = "const prefix = 'λ';\n/* café */\n// biome-ignore lint/plugin/useLet: <explanation>\nvar /* keep */ café = '漢'; // suffix\n";

    for (kind, applicability) in [
        ("safe", Applicability::Always),
        ("unsafe", Applicability::MaybeIncorrect),
    ] {
        let fs = MemoryFileSystem::default();
        fs.insert(
            Utf8PathBuf::from("/project/plugin.js"),
            PLUGIN_SOURCE.replace("FIX_KIND", kind),
        );
        fs.insert(Utf8PathBuf::from(FILE_PATH), FILE_CONTENT);
        let (workspace, project_key) = setup_workspace_and_open_project(fs, "/project");
        workspace
            .scan_project(ScanProjectParams {
                project_key,
                watch: false,
                force: false,
                scan_kind: ScanKind::NoScanner,
                verbose: false,
                load_configuration_only: false,
                configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                    plugins: Some(Plugins(vec![PluginConfiguration::Path(
                        "plugin.js".to_string(),
                    )])),
                    ..Default::default()
                }))),
                inline_configuration: None,
            })
            .unwrap();
        workspace
            .open_file(OpenFileParams {
                project_key,
                path: BiomePath::new(FILE_PATH),
                content: FileContent::FromServer,
                document_file_source: None,
                persist_node_cache: false,
                inline_config: None,
                editor_features: None,
            })
            .unwrap();

        let diagnostics = workspace
            .pull_diagnostics_and_actions(PullDiagnosticsAndActionsParams {
                project_key,
                path: BiomePath::new(FILE_PATH),
                only: vec![AnalyzerSelector::Plugin],
                skip: vec![],
                enabled_rules: vec![],
                categories: RuleCategoriesBuilder::default().with_lint().build(),
                inline_config: None,
            })
            .unwrap();
        assert_eq!(diagnostics.diagnostics.len(), 1, "{kind}: {diagnostics:?}");
        let (diagnostic, actions) = &diagnostics.diagnostics[0];
        assert_eq!(diagnostic.severity(), Severity::Warning);
        assert_eq!(
            &FILE_CONTENT[diagnostic.location().span.unwrap()],
            "var /* keep */ café = '漢'"
        );
        let [fix, inline_suppression, top_level_suppression] = actions.as_slice() else {
            panic!("{kind}: {actions:?}");
        };
        assert!(fix.category.matches("quickfix.biome.plugin"));
        assert!(
            inline_suppression
                .category
                .matches("quickfix.suppressRule.inline.biome")
        );
        assert!(
            top_level_suppression
                .category
                .matches("quickfix.suppressRule.topLevel.biome")
        );
        let suggestion = fix.suggestion.as_ref().unwrap();
        assert_eq!(suggestion.applicability, applicability);
        assert_eq!(suggestion.msg, biome_console::markup!("Use let").to_owned());
        assert_eq!(
            suggestion.suggestion.new_string(FILE_CONTENT),
            FIXED_CONTENT
        );

        for mode in [
            FixFileMode::SafeFixes,
            FixFileMode::SafeAndUnsafeFixes,
            FixFileMode::ApplySuppressions,
        ] {
            let result = workspace
                .fix_file(FixFileParams {
                    project_key,
                    path: BiomePath::new(FILE_PATH),
                    fix_file_mode: mode,
                    should_format: false,
                    only: vec![AnalyzerSelector::Plugin],
                    skip: vec![],
                    enabled_rules: vec![],
                    rule_categories: RuleCategoriesBuilder::default().with_lint().build(),
                    suppression_reason: None,
                    inline_config: None,
                })
                .unwrap();
            let applies = mode == FixFileMode::SafeAndUnsafeFixes
                || (mode == FixFileMode::SafeFixes && kind == "safe");
            let suppresses = mode == FixFileMode::ApplySuppressions;
            let expected_code = if applies {
                FIXED_CONTENT
            } else if suppresses {
                SUPPRESSED_CONTENT
            } else {
                FILE_CONTENT
            };
            assert_eq!(result.code, expected_code, "{kind}: {mode:?}");
            assert_eq!(
                result.actions.len(),
                usize::from(applies || suppresses),
                "{kind}: {mode:?}"
            );
            assert_eq!(
                result.skipped_suggested_fixes,
                u32::from(mode == FixFileMode::SafeFixes && kind == "unsafe"),
                "{kind}: {mode:?}"
            );
            assert_eq!(result.errors, 0);
            if applies {
                assert_eq!(
                    result.actions[0].rule_name,
                    Some(("plugin".into(), "anonymous".into()))
                );
            }
        }
    }
}

#[test]
#[cfg(feature = "js_plugin")]
fn typescript_plugin_reports_diagnostics_through_the_workspace() {
    use biome_plugin_loader::{PluginConfiguration, Plugins};

    const PLUGIN_PATH: &str = "/project/plugin.ts";
    const PLUGIN_SOURCE: &str = r#"import { ast, defineRule, registerDiagnostic } from "@biomejs/runtime/plugin";
import type { Severity } from "@biomejs/runtime/plugin";

export const noTopLevelVar = defineRule({
    query: ast("JS_VARIABLE_STATEMENT"),
    run(node): void {
        if (
            node.parent?.kind === "JS_MODULE_ITEM_LIST" &&
            node.parent.parent?.kind === "JS_MODULE" &&
            node.declaration?.kindToken === "var"
        ) {
            registerDiagnostic(
                node,
                "warning" satisfies Severity,
                "Use let or const instead of a top-level var declaration.",
            );
        }
    },
});

export const reportArguments = defineRule({
    query: ast("JS_CALL_ARGUMENT_LIST"),
    run(list): void {
        registerDiagnostic(list, "warning", "Argument list.");
        for (const arg of list.children()) {
            registerDiagnostic(arg, "warning", `Argument: ${arg.text}`);
        }
    },
});"#;
    const FILE_PATH: &str = "/project/file.ts";
    const FILE_CONTENT: &str = "var foo: number = 1;\nexport const bar: string = `${foo}`;\nexport function nested() {\n    var local: number = 2;\n    return local;\n}\nnested(3, 4);\n";

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from(PLUGIN_PATH), PLUGIN_SOURCE);
    fs.insert(Utf8PathBuf::from(FILE_PATH), FILE_CONTENT);

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/project");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                plugins: Some(Plugins(vec![PluginConfiguration::Path(
                    "plugin.ts".to_string(),
                )])),
                ..Default::default()
            }))),
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(FILE_PATH),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let result = workspace
        .pull_diagnostics(PullDiagnosticsParams {
            project_key,
            path: BiomePath::new(FILE_PATH),
            categories: RuleCategories::default(),
            only: vec![],
            skip: vec![],
            enabled_rules: vec![],
            include_code_fix: false,
            inline_config: None,
            max_diagnostics: None,
            diagnostic_level: Severity::Hint,
            enforce_assist: false,
        })
        .unwrap();

    assert_eq!(result.parse_errors, 0);

    let diagnostics: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.category() == Some(biome_diagnostics::category!("plugin")))
        .collect();
    assert_eq!(diagnostics.len(), 4, "{:#?}", result.diagnostics);
    let diagnostic = diagnostics[0];
    assert_eq!(diagnostic.severity(), Severity::Warning);
    assert_eq!(
        serde_json::to_value(diagnostic).unwrap()["description"],
        "Use let or const instead of a top-level var declaration."
    );
    assert_eq!(
        diagnostic.location().span,
        Some(TextRange::new(TextSize::from(0), TextSize::from(20)))
    );
    for (text, message) in [
        ("3, 4", "Argument list."),
        ("3", "Argument: 3"),
        ("4", "Argument: 4"),
    ] {
        let start = FILE_CONTENT.find(text).unwrap() as u32;
        let range = TextRange::new(
            TextSize::from(start),
            TextSize::from(start + text.len() as u32),
        );
        let diagnostic = diagnostics
            .iter()
            .find(|diagnostic| serde_json::to_value(diagnostic).unwrap()["description"] == message)
            .unwrap();
        assert_eq!(diagnostic.severity(), Severity::Warning);
        assert_eq!(diagnostic.location().span, Some(range));
    }
}

mod scan_progress {
    use super::*;
    use crate::{ScanProgress, ScanWait};

    const TIMEOUT: Duration = Duration::from_secs(5);

    fn project_with_files() -> (LocalWorkspace, ProjectKey) {
        let fs = MemoryFileSystem::default();
        fs.insert(Utf8PathBuf::from("/project/package.json"), "{}");
        for name in ["a", "b", "c"] {
            fs.insert(
                Utf8PathBuf::from(format!("/project/{name}.js")),
                "statement();",
            );
        }
        setup_workspace_and_open_project(fs, "/project")
    }

    fn scan_params(project_key: ProjectKey) -> ScanProjectParams {
        ScanProjectParams {
            project_key,
            watch: false,
            force: true,
            scan_kind: ScanKind::Project,
            verbose: false,
            load_configuration_only: false,
            configuration: None,
            inline_configuration: None,
        }
    }

    /// Runs a scan on another thread, and calls `while_paused` once the scan
    /// has paused while it indexes its first file.
    fn while_scan_is_paused<T>(
        workspace: &LocalWorkspace,
        project_key: ProjectKey,
        while_paused: impl FnOnce() -> T,
    ) -> T {
        let test_state = &workspace.server.scanner_test_state;
        test_state
            .pause_file_settings_read
            .store(true, Ordering::Release);
        std::thread::scope(|scope| {
            let scan = scope.spawn(|| workspace.scan_project(scan_params(project_key)));
            assert!(
                wait_until(TIMEOUT, || {
                    test_state
                        .file_settings_read_attempts
                        .load(Ordering::Acquire)
                        >= 1
                }),
                "the scan did not reach file indexing"
            );
            let result = while_paused();
            test_state
                .pause_file_settings_read
                .store(false, Ordering::Release);
            scan.join().unwrap().unwrap();
            result
        })
    }

    #[test]
    fn running_scan_is_visible_until_it_ends() {
        let (workspace, project_key) = project_with_files();

        let progress = while_scan_is_paused(&workspace, project_key, || {
            workspace.scan_progress(project_key)
        });

        assert!(progress.is_some_and(|progress| progress.running));
        assert!(
            workspace
                .scan_progress(project_key)
                .is_some_and(|progress| !progress.running)
        );
    }

    #[test]
    fn running_state_is_cleared_when_a_scan_fails() {
        let (workspace, project_key) = project_with_files();
        workspace
            .server
            .scanner_test_state
            .cancel_first_scan_attempt
            .store(true, Ordering::Release);

        let result = salsa::Cancelled::catch(AssertUnwindSafe(|| {
            workspace.scan_project(scan_params(project_key))
        }));

        assert!(result.is_err());
        assert!(
            workspace
                .scan_progress(project_key)
                .is_some_and(|progress| !progress.running)
        );
    }

    #[test]
    fn scan_of_a_closed_project_leaves_no_progress() {
        let (workspace, project_key) = project_with_files();
        workspace
            .close_project(CloseProjectParams { project_key })
            .unwrap();

        let result = workspace.scan_project(scan_params(project_key));

        assert!(result.is_err());
        assert_eq!(workspace.scan_progress(project_key), None);
    }

    #[test]
    fn counts_grow_during_a_scan_and_are_final_when_it_ends() {
        let (workspace, project_key) = project_with_files();

        let during = while_scan_is_paused(&workspace, project_key, || {
            workspace.scan_progress(project_key)
        })
        .unwrap();
        let after = workspace.scan_progress(project_key).unwrap();

        assert!(during.found > 0);
        assert!(during.indexed < during.found);
        assert_eq!(
            after,
            ScanProgress {
                running: false,
                found: 4,
                indexed: 4,
            }
        );
    }

    #[test]
    fn waiting_returns_when_the_scan_ends() {
        let (workspace, project_key) = project_with_files();
        let test_state = &workspace.server.scanner_test_state;
        test_state
            .pause_file_settings_read
            .store(true, Ordering::Release);

        let (blocked_while_paused, waited) = std::thread::scope(|scope| {
            let scan = scope.spawn(|| workspace.scan_project(scan_params(project_key)));
            assert!(wait_until(TIMEOUT, || {
                test_state
                    .file_settings_read_attempts
                    .load(Ordering::Acquire)
                    >= 1
            }));
            let wait = scope.spawn(|| workspace.wait_for_scan(project_key, TIMEOUT));
            std::thread::sleep(Duration::from_millis(50));
            let blocked_while_paused = !wait.is_finished();
            test_state
                .pause_file_settings_read
                .store(false, Ordering::Release);
            scan.join().unwrap().unwrap();
            (blocked_while_paused, wait.join().unwrap())
        });

        assert!(blocked_while_paused);
        assert_eq!(waited, ScanWait::Finished);
    }

    #[test]
    fn waiting_returns_when_the_time_limit_passes() {
        let (workspace, project_key) = project_with_files();

        let waited = while_scan_is_paused(&workspace, project_key, || {
            workspace.wait_for_scan(project_key, Duration::from_millis(10))
        });

        assert_eq!(waited, ScanWait::TimedOut);
    }

    #[test]
    fn waiting_without_a_running_scan_returns_at_once() {
        let (workspace, project_key) = project_with_files();

        let start = Instant::now();
        let waited = workspace.wait_for_scan(project_key, TIMEOUT);

        assert_eq!(waited, ScanWait::NotRunning);
        assert!(start.elapsed() < TIMEOUT);
    }
}

/// Applies the safe fixes of `rules`, a `linter.rules` configuration, to
/// `content`, a Vue component read with full HTML support.
fn fix_vue_component(content: &str, rules: &str, should_format: bool) -> FixFileResult {
    fix_component("/project/App.vue", content, rules, should_format)
}

/// Applies the safe fixes of `rules`, a `linter.rules` configuration, to
/// `content`, a component stored at `file_path` and read with full HTML
/// support.
fn fix_component(
    file_path: &str,
    content: &str,
    rules: &str,
    should_format: bool,
) -> FixFileResult {
    fix_document(
        file_path,
        content,
        &format!(
            r#"{{ "html": {{ "experimentalFullSupportEnabled": true }}, "linter": {{ "rules": {rules} }} }}"#
        ),
        should_format,
    )
}

/// Applies the safe fixes that `configuration`, a Biome configuration,
/// enables to `content`, a document stored at `file_path`.
fn fix_document(
    file_path: &str,
    content: &str,
    configuration: &str,
    should_format: bool,
) -> FixFileResult {
    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from(file_path), content);
    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/project");

    let configuration =
        biome_deserialize::json::deserialize_from_json_str::<biome_configuration::Configuration>(
            configuration,
            biome_json_parser::JsonParserOptions::default(),
            "",
        )
        .into_deserialized()
        .unwrap();
    let result = workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(configuration))),
            inline_configuration: None,
        })
        .unwrap();
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(file_path),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    workspace
        .fix_file(FixFileParams {
            project_key,
            path: BiomePath::new(file_path),
            fix_file_mode: FixFileMode::SafeFixes,
            should_format,
            only: vec![],
            skip: vec![],
            enabled_rules: vec![],
            rule_categories: RuleCategories::default(),
            suppression_reason: None,
            inline_config: None,
        })
        .unwrap()
}

#[test]
fn fix_file_writes_back_fixes_in_vue_directive_values() {
    const CONTENT: &str =
        "<template>\n  <button @click=\"let a = 1; alert(a)\">x</button>\n</template>\n";
    const RULES: &str = r#"{ "style": { "useConst": "error" } }"#;

    let result = fix_vue_component(CONTENT, RULES, false);
    assert_eq!(
        result.code,
        "<template>\n  <button @click=\"const a = 1; alert(a)\">x</button>\n</template>\n"
    );
    assert_eq!(result.actions.len(), 1);

    let result = fix_vue_component(CONTENT, RULES, true);
    assert_eq!(
        result.code,
        "<template>\n\t<button\n\t\t@click=\"\n\t\t\tconst a = 1;\n\t\t\talert(a);\n\t\t\"\n\t>\n\t\tx\n\t</button>\n</template>\n"
    );
    assert_eq!(result.actions.len(), 1);
}

#[test]
fn fix_file_withholds_fixes_that_would_close_their_attribute_value() {
    const RULES: &str = r#"{ "style": { "noUnusedTemplateLiteral": "error" } }"#;

    // The fix writes `"a"`, which would end the double-quoted value early.
    const DOUBLE_QUOTED: &str =
        "<template>\n  <button @click=\"alert(`a`)\">x</button>\n</template>\n";
    let result = fix_vue_component(DOUBLE_QUOTED, RULES, false);
    assert_eq!(result.code, DOUBLE_QUOTED);
    assert!(result.actions.is_empty(), "{:?}", result.actions);
    assert_eq!(result.errors, 1);

    // The counts describe the code that is kept: both findings remain, and
    // the fix of `noDebugger` is skipped once.
    let result = fix_vue_component(
        "<template>\n  <button @click=\"debugger; alert(`a`)\">x</button>\n</template>\n",
        r#"{ "style": { "noUnusedTemplateLiteral": "error" }, "suspicious": { "noDebugger": "error" } }"#,
        false,
    );
    assert!(result.actions.is_empty(), "{:?}", result.actions);
    assert_eq!(result.errors, 2);
    assert_eq!(result.skipped_suggested_fixes, 1);

    // The fixes of a value are written together, so a fix that can't be
    // written keeps the other fixes of the value out as well.
    const TWO_FIXES: &str =
        "<template>\n  <button @click=\"let a = 1; alert(`x`)\">x</button>\n</template>\n";
    let result = fix_vue_component(
        TWO_FIXES,
        r#"{ "style": { "noUnusedTemplateLiteral": "error", "useConst": "error" } }"#,
        false,
    );
    assert_eq!(result.code, TWO_FIXES);
    assert!(result.actions.is_empty(), "{:?}", result.actions);
    assert_eq!(result.errors, 2);

    const SINGLE_QUOTED: &str =
        "<template>\n  <button @click='alert(`a`)'>x</button>\n</template>\n";
    let result = fix_vue_component(SINGLE_QUOTED, RULES, false);
    assert_eq!(
        result.code,
        "<template>\n  <button @click='alert(\"a\")'>x</button>\n</template>\n"
    );
    assert_eq!(result.actions.len(), 1);
}

#[test]
fn fix_file_withholds_fixes_that_remove_the_last_semicolon_of_a_vue_handler() {
    // Vue runs a handler that contains a `;` as statements, and wraps any
    // other handler in parentheses as an expression, so `if (ok) {}` would no
    // longer compile.
    const CONTENT: &str = "<template>\n  <button @click=\"if (ok);\">x</button>\n</template>\n";
    let result = fix_vue_component(
        CONTENT,
        r#"{ "style": { "useBlockStatements": { "level": "error", "fix": "safe" } } }"#,
        false,
    );
    assert_eq!(result.code, CONTENT);
    assert!(result.actions.is_empty(), "{:?}", result.actions);

    // The `;` of `&amp;` ends the character reference, so Vue doesn't see it.
    const REFERENCE: &str =
        "<template>\n  <button @click=\"if (ok); log('&amp;')\">x</button>\n</template>\n";
    let result = fix_vue_component(
        REFERENCE,
        r#"{ "style": { "useBlockStatements": { "level": "error", "fix": "safe" } } }"#,
        false,
    );
    assert_eq!(result.code, REFERENCE);
    assert!(result.actions.is_empty(), "{:?}", result.actions);
}

#[test]
fn fix_file_withholds_fixes_that_would_form_a_character_reference() {
    // Vue decodes character references in attribute values, so the merged
    // string `"&quot;"` would be read as `"""`.
    const RULES: &str = r#"{ "complexity": { "noUselessStringConcat": "error" } }"#;
    const CONTENT: &str =
        "<template>\n  <button :title='\"&quo\" + \"t;\"'>x</button>\n</template>\n";
    let result = fix_vue_component(CONTENT, RULES, false);
    assert_eq!(result.code, CONTENT);
    assert!(result.actions.is_empty(), "{:?}", result.actions);

    const V_FOR: &str =
        "<template>\n  <li v-for='c in [\"&quo\" + \"t;\"]'>{{ c }}</li>\n</template>\n";
    let result = fix_vue_component(V_FOR, RULES, false);
    assert_eq!(result.code, V_FOR);
    assert!(result.actions.is_empty(), "{:?}", result.actions);
}

#[test]
fn fix_file_withholds_fixes_that_would_close_a_vue_v_for_value() {
    const RULES: &str = r#"{ "style": { "noUnusedTemplateLiteral": "error" } }"#;

    // The fix writes `"ab"`, which would end the double-quoted value early.
    const DOUBLE_QUOTED: &str = "<template>\n  <li v-for=\"c in `ab`\">{{ c }}</li>\n</template>\n";
    let result = fix_vue_component(DOUBLE_QUOTED, RULES, false);
    assert_eq!(result.code, DOUBLE_QUOTED);
    assert!(result.actions.is_empty(), "{:?}", result.actions);

    const SINGLE_QUOTED: &str = "<template>\n  <li v-for='c in `ab`'>{{ c }}</li>\n</template>\n";
    let result = fix_vue_component(SINGLE_QUOTED, RULES, false);
    assert_eq!(
        result.code,
        "<template>\n  <li v-for='c in \"ab\"'>{{ c }}</li>\n</template>\n"
    );
    assert_eq!(result.actions.len(), 1);

    // The default of a variable sits in the same value.
    const DEFAULTS: &str = "<template>\n  <li v-for=\"({ a = `x` }, i) in items\">{{ a }}</li>\n  <li v-for=\"[b = `y`] of pairs\">{{ b }}</li>\n</template>\n";
    let result = fix_vue_component(DEFAULTS, RULES, false);
    assert_eq!(result.code, DEFAULTS);
    assert!(result.actions.is_empty(), "{:?}", result.actions);

    // Formatting doesn't decide whether a fix is written: the quotes of the
    // code are kept as written.
    const FORMATTED: &str = "<template>\n\t<li v-for=\"i in list.filter((x) => x !== 'a' && parseInt(x))\">{{ i }}</li>\n</template>\n";
    let result = fix_vue_component(
        FORMATTED,
        r#"{ "style": { "useNumberNamespace": "error" } }"#,
        true,
    );
    assert_eq!(
        result.code,
        "<template>\n\t<li v-for=\"i in list.filter((x) => x !== 'a' && Number.parseInt(x))\">\n\t\t{{ i }}\n\t</li>\n</template>\n"
    );
    assert_eq!(result.actions.len(), 1);
}

#[test]
fn fix_file_writes_fixes_of_svelte_expressions_in_quoted_values() {
    // Svelte reads a `{...}` expression on its own, so a quote inside it
    // doesn't end the value.
    let result = fix_component(
        "/project/App.svelte",
        "<p title=\"a {`x`}\">text</p>\n",
        r#"{ "style": { "noUnusedTemplateLiteral": "error" } }"#,
        false,
    );
    assert_eq!(result.code, "<p title=\"a {\"x\"}\">text</p>\n");
    assert_eq!(result.actions.len(), 1);
}

#[test]
fn fix_file_writes_fixes_of_style_attributes() {
    const RULES: &str = r#"{ "nursery": { "useConsistentFontWeightNotation": "error" } }"#;

    let result = fix_component(
        "/project/page.html",
        "<p style=\"font-weight: bold\">text</p>\n",
        RULES,
        false,
    );
    assert_eq!(result.code, "<p style=\"font-weight: 700\">text</p>\n");
    assert_eq!(result.actions.len(), 1);

    // An unquoted value has no quotes to write the code between.
    const UNQUOTED: &str = "<p style=font-weight:bold>text</p>\n";
    let result = fix_component("/project/unquoted.html", UNQUOTED, RULES, false);
    assert_eq!(result.code, UNQUOTED);
    assert!(result.actions.is_empty(), "{:?}", result.actions);
    assert_eq!(result.errors, 1);
}

#[test]
fn fix_file_withholds_a_rename_that_the_template_also_needs() {
    const RULES: &str = r#"{ "style": { "useNamingConvention": "error" } }"#;

    // The rename can only edit the script, so the template would keep the
    // old name.
    const SVELTE: &str = "<script>\nconst user_name = \"x\";\n</script>\n\n<p>{user_name}</p>\n";
    let result = fix_component("/project/App.svelte", SVELTE, RULES, false);
    assert_eq!(result.code, SVELTE);
    assert!(result.actions.is_empty(), "{:?}", result.actions);

    const VUE: &str = "<script setup>\nconst user_name = \"x\";\n</script>\n\n<template>\n  <p>{{ user_name }}</p>\n</template>\n";
    let result = fix_vue_component(VUE, RULES, false);
    assert_eq!(result.code, VUE);
    assert!(result.actions.is_empty(), "{:?}", result.actions);

    const ASTRO: &str = "---\nconst user_name = \"x\";\n---\n\n<p>{user_name}</p>\n";
    let result = fix_component("/project/App.astro", ASTRO, RULES, false);
    assert_eq!(result.code, ASTRO);
    assert!(result.actions.is_empty(), "{:?}", result.actions);

    // A variable that only the script uses is renamed.
    let result = fix_component(
        "/project/Local.svelte",
        "<script>\nconst local_name = \"x\";\nconsole.log(local_name);\n</script>\n\n<p>text</p>\n",
        RULES,
        false,
    );
    assert_eq!(
        result.code,
        "<script>\nconst localName = \"x\";\nconsole.log(localName);\n</script>\n\n<p>text</p>\n"
    );
    assert_eq!(result.actions.len(), 1);

    // The parameter of a Svelte snippet is used by the body of the snippet.
    const SNIPPET: &str = "{#snippet row(row_arg)}<td>{row_arg}</td>{/snippet}\n{@render row(1)}\n";
    let result = fix_component("/project/Snippet.svelte", SNIPPET, RULES, false);
    assert_eq!(result.code, SNIPPET);
    assert!(result.actions.is_empty(), "{:?}", result.actions);

    // A variable of a template expression is only visible in that expression.
    let result = fix_vue_component(
        "<template>\n  <button @click=\"(click_event) => log(click_event)\">x</button>\n</template>\n",
        RULES,
        false,
    );
    assert_eq!(
        result.code,
        "<template>\n  <button @click=\"(clickEvent) => log(clickEvent)\">x</button>\n</template>\n"
    );
    assert_eq!(result.actions.len(), 1);

    // A document without a template has no other code that reads the script.
    let result = fix_component(
        "/project/page.html",
        "<script>\nconst user_name = \"x\";\nconsole.log(user_name);\n</script>\n",
        RULES,
        false,
    );
    assert_eq!(
        result.code,
        "<script>\nconst userName = \"x\";\nconsole.log(userName);\n</script>\n"
    );
    assert_eq!(result.actions.len(), 1);
}

#[test]
fn fix_file_withholds_fixes_in_vue_style_bindings() {
    // A `v-bind()` expression sits inside the code of the `<style>` snippet,
    // which has no token of its own to write it into.
    const CONTENT: &str =
        "<template><p>x</p></template>\n<style>\np { color: v-bind('r' + 'ed'); }\n</style>\n";
    const RULES: &str = r#"{ "complexity": { "noUselessStringConcat": "error" } }"#;

    let result = fix_vue_component(CONTENT, RULES, false);
    assert_eq!(result.code, CONTENT);
    assert!(result.actions.is_empty(), "{:?}", result.actions);
}

#[test]
fn fix_file_keeps_code_that_a_comment_in_a_svelte_script_ignores() {
    const CONTENT: &str = "<script>\nlet a = 1;\n// biome-ignore lint/style/useConst: assigned by a preprocessor\nlet b = 2;\nconsole.log(a, b);\n</script>\n";
    const RULES: &str = r#"{ "style": { "useConst": "error" } }"#;

    let result = fix_component("/project/App.svelte", CONTENT, RULES, false);
    assert_eq!(
        result.code,
        "<script>\nconst a = 1;\n// biome-ignore lint/style/useConst: assigned by a preprocessor\nlet b = 2;\nconsole.log(a, b);\n</script>\n"
    );
    assert_eq!(result.actions.len(), 1);
    assert_eq!(result.errors, 0);
}

#[test]
fn fix_file_keeps_code_that_a_svelte_template_comment_ignores() {
    const CONTENT: &str = "<script>\nlet a = 1;\n</script>\n<!-- biome-ignore lint/style/noUnusedTemplateLiteral: kept as a template -->\n<p>{`a`} {a}</p>\n<p>{`b`}</p>\n";
    const RULES: &str =
        r#"{ "style": { "useConst": "error", "noUnusedTemplateLiteral": "error" } }"#;

    let result = fix_component("/project/App.svelte", CONTENT, RULES, false);
    assert_eq!(
        result.code,
        "<script>\nconst a = 1;\n</script>\n<!-- biome-ignore lint/style/noUnusedTemplateLiteral: kept as a template -->\n<p>{`a`} {a}</p>\n<p>{\"b\"}</p>\n"
    );
    assert_eq!(result.actions.len(), 2);
    assert_eq!(result.errors, 0);
}

#[test]
fn fix_file_counts_each_remaining_error_of_a_snippet_once() {
    // The fix of `useConst` makes the snippets run again, and `noDebugger`
    // has no safe fix.
    const CONTENT: &str = "<script>\nlet a = 1;\ndebugger;\nconsole.log(a);\n</script>\n";
    const RULES: &str =
        r#"{ "style": { "useConst": "error" }, "suspicious": { "noDebugger": "error" } }"#;

    let result = fix_component("/project/App.svelte", CONTENT, RULES, false);
    assert_eq!(
        result.code,
        "<script>\nconst a = 1;\ndebugger;\nconsole.log(a);\n</script>\n"
    );
    assert_eq!(result.errors, 1);
    assert_eq!(result.skipped_suggested_fixes, 1);
}

#[test]
fn fix_file_applies_other_rules_to_code_under_a_svelte_template_comment() {
    // The comment covers the whole handler, whose other two fixes come from
    // different rules.
    const CONTENT: &str = "<!-- biome-ignore lint/style/noUnusedTemplateLiteral: kept as a template -->\n<button onclick={() => { let a = `x`; alert(a + (\"b\" + \"c\")); }}>x</button>\n";
    const RULES: &str = r#"{
        "style": { "useConst": "error", "noUnusedTemplateLiteral": "error" },
        "complexity": { "noUselessStringConcat": "error" }
    }"#;

    let result = fix_component("/project/App.svelte", CONTENT, RULES, false);
    assert_eq!(
        result.code,
        "<!-- biome-ignore lint/style/noUnusedTemplateLiteral: kept as a template -->\n<button onclick={() => { const a = `x`; alert(a + (\"bc\")); }}>x</button>\n"
    );
    assert_eq!(result.actions.len(), 2);
    assert_eq!(result.errors, 0);
}

#[test]
fn fix_file_keeps_code_that_svelte_file_and_range_comments_ignore() {
    const RULES: &str =
        r#"{ "style": { "useConst": "error", "noUnusedTemplateLiteral": "error" } }"#;

    const FILE_COMMENT: &str = "<!-- biome-ignore-all lint/style/noUnusedTemplateLiteral: kept as templates -->\n<script>\nlet a = `x`;\nconsole.log(a);\n</script>\n<p>{`a`}</p>\n";
    let result = fix_component("/project/App.svelte", FILE_COMMENT, RULES, false);
    assert_eq!(
        result.code,
        "<!-- biome-ignore-all lint/style/noUnusedTemplateLiteral: kept as templates -->\n<script>\nconst a = `x`;\nconsole.log(a);\n</script>\n<p>{`a`}</p>\n"
    );
    assert_eq!(result.actions.len(), 1);
    assert_eq!(result.errors, 0);

    const RANGE_COMMENT: &str = "<!-- biome-ignore-start lint/style/noUnusedTemplateLiteral: kept as templates -->\n<p>{`a`}</p>\n<!-- biome-ignore-end lint/style/noUnusedTemplateLiteral: kept as templates -->\n<p>{`b`}</p>\n";
    let result = fix_component("/project/App.svelte", RANGE_COMMENT, RULES, false);
    assert_eq!(
        result.code,
        "<!-- biome-ignore-start lint/style/noUnusedTemplateLiteral: kept as templates -->\n<p>{`a`}</p>\n<!-- biome-ignore-end lint/style/noUnusedTemplateLiteral: kept as templates -->\n<p>{\"b\"}</p>\n"
    );
    assert_eq!(result.actions.len(), 1);
    assert_eq!(result.errors, 0);
}

#[test]
fn fix_file_keeps_embedded_css_that_a_javascript_comment_ignores() {
    const CONFIGURATION: &str = r#"{
        "javascript": { "experimentalEmbeddedSnippetsEnabled": true },
        "linter": { "rules": { "nursery": { "useConsistentFontWeightNotation": "error" } } }
    }"#;
    const CONTENT: &str = "// biome-ignore lint/nursery/useConsistentFontWeightNotation: keep the keyword\nconst kept = styled.div`font-weight: bold;`;\nconst fixed = styled.div`font-weight: bold;`;\n";

    let result = fix_document("/project/file.js", CONTENT, CONFIGURATION, false);
    assert_eq!(
        result.code,
        "// biome-ignore lint/nursery/useConsistentFontWeightNotation: keep the keyword\nconst kept = styled.div`font-weight: bold;`;\nconst fixed = styled.div`font-weight: 700;`;\n"
    );
    assert_eq!(result.actions.len(), 1);
    assert_eq!(result.errors, 0);
}

#[test]
fn fix_file_keeps_embedded_code_that_a_markdown_comment_ignores() {
    const CONFIGURATION: &str = r#"{
        "markdown": { "analyzeEmbeds": true },
        "linter": { "rules": { "style": { "noUnusedTemplateLiteral": "error" } } }
    }"#;
    const CONTENT: &str = "# Doc\n\n<!-- biome-ignore-start lint/style/noUnusedTemplateLiteral: example -->\n\n```js\nconst a = `kept`;\nconsole.log(a);\n```\n\n<!-- biome-ignore-end lint/style/noUnusedTemplateLiteral: example -->\n\n```js\nconst b = `fixed`;\nconsole.log(b);\n```\n";

    let result = fix_document("/project/doc.md", CONTENT, CONFIGURATION, false);
    assert_eq!(
        result.code,
        "# Doc\n\n<!-- biome-ignore-start lint/style/noUnusedTemplateLiteral: example -->\n\n```js\nconst a = `kept`;\nconsole.log(a);\n```\n\n<!-- biome-ignore-end lint/style/noUnusedTemplateLiteral: example -->\n\n```js\nconst b = \"fixed\";\nconsole.log(b);\n```\n"
    );
    assert_eq!(result.actions.len(), 1);
    assert_eq!(result.errors, 0);
}

#[test]
fn fix_file_keeps_embedded_graphql_that_a_javascript_comment_ignores() {
    const CONFIGURATION: &str = r#"{
        "javascript": { "experimentalEmbeddedSnippetsEnabled": true },
        "assist": { "actions": { "source": { "useSortedEnumMembers": "on" } } }
    }"#;
    const CONTENT: &str = "// biome-ignore assist/source/useSortedEnumMembers: keep the order\nconst kept = graphql`enum Role { USER ADMIN }`;\nconst fixed = graphql`enum Role { USER ADMIN }`;\n";

    let result = fix_document("/project/file.js", CONTENT, CONFIGURATION, false);
    assert_eq!(
        result.code,
        "// biome-ignore assist/source/useSortedEnumMembers: keep the order\nconst kept = graphql`enum Role { USER ADMIN }`;\nconst fixed = graphql`enum Role { ADMIN USER }`;\n"
    );
    assert_eq!(result.actions.len(), 1);
}

#[test]
fn fix_file_keeps_embedded_languages_that_markdown_comments_ignore() {
    const CONFIGURATION: &str = r#"{
        "markdown": { "analyzeEmbeds": true },
        "linter": {
            "rules": {
                "nursery": {
                    "noTailwindLegacyImportant": "error",
                    "useConsistentFontWeightNotation": "error"
                }
            }
        },
        "assist": {
            "actions": { "source": { "useSortedEnumMembers": "on", "useSortedKeys": "on" } }
        }
    }"#;
    const CONTENT: &str = "# Doc\n\n<!-- biome-ignore-start assist/source/useSortedEnumMembers: example -->\n\n```graphql\nenum Kept { USER ADMIN }\n```\n\n<!-- biome-ignore-end assist/source/useSortedEnumMembers: example -->\n\n```graphql\nenum Fixed { USER ADMIN }\n```\n\n<!-- biome-ignore-start lint/nursery/noTailwindLegacyImportant: example -->\n\n<div class=\"!flex\">kept</div>\n\n<!-- biome-ignore-end lint/nursery/noTailwindLegacyImportant: example -->\n\n<div class=\"!flex\">fixed</div>\n\n<!-- biome-ignore-start lint/nursery/useConsistentFontWeightNotation: example -->\n\n```css\na { font-weight: bold; }\n```\n\n<!-- biome-ignore-end lint/nursery/useConsistentFontWeightNotation: example -->\n\n```css\nb { font-weight: bold; }\n```\n\n<!-- biome-ignore-start assist/source/useSortedKeys: example -->\n\n```json\n{ \"b\": 1, \"a\": 2 }\n```\n\n<!-- biome-ignore-end assist/source/useSortedKeys: example -->\n\n```json\n{ \"d\": 1, \"c\": 2 }\n```\n";

    let result = fix_document("/project/doc.md", CONTENT, CONFIGURATION, false);
    assert_eq!(
        result.code,
        "# Doc\n\n<!-- biome-ignore-start assist/source/useSortedEnumMembers: example -->\n\n```graphql\nenum Kept { USER ADMIN }\n```\n\n<!-- biome-ignore-end assist/source/useSortedEnumMembers: example -->\n\n```graphql\nenum Fixed { ADMIN USER }\n```\n\n<!-- biome-ignore-start lint/nursery/noTailwindLegacyImportant: example -->\n\n<div class=\"!flex\">kept</div>\n\n<!-- biome-ignore-end lint/nursery/noTailwindLegacyImportant: example -->\n\n<div class=\"flex!\">fixed</div>\n\n<!-- biome-ignore-start lint/nursery/useConsistentFontWeightNotation: example -->\n\n```css\na { font-weight: bold; }\n```\n\n<!-- biome-ignore-end lint/nursery/useConsistentFontWeightNotation: example -->\n\n```css\nb { font-weight: 700; }\n```\n\n<!-- biome-ignore-start assist/source/useSortedKeys: example -->\n\n```json\n{ \"b\": 1, \"a\": 2 }\n```\n\n<!-- biome-ignore-end assist/source/useSortedKeys: example -->\n\n```json\n{ \"c\": 2,\"d\": 1 }\n```\n"
    );
    assert_eq!(result.actions.len(), 4);
    assert_eq!(result.errors, 0);
}

#[test]
fn fix_file_keeps_code_that_a_vue_template_comment_ignores() {
    const CONTENT: &str = "<template>\n  <!-- biome-ignore lint/style/useConst: kept as let -->\n  <button @click=\"let a = 1; alert(a)\">x</button>\n  <button @click=\"let b = 1; alert(b)\">y</button>\n</template>\n";
    const RULES: &str = r#"{ "style": { "useConst": "error" } }"#;

    let result = fix_vue_component(CONTENT, RULES, false);
    assert_eq!(
        result.code,
        "<template>\n  <!-- biome-ignore lint/style/useConst: kept as let -->\n  <button @click=\"let a = 1; alert(a)\">x</button>\n  <button @click=\"const b = 1; alert(b)\">y</button>\n</template>\n"
    );
    assert_eq!(result.actions.len(), 1);
    assert_eq!(result.errors, 0);
}

#[test]
fn fix_file_keeps_code_that_astro_template_comments_ignore() {
    const CONTENT: &str = "---\nlet title = \"x\";\n---\n{/* biome-ignore lint/style/noUnusedTemplateLiteral: kept as a template */}\n<p>{`a`} {title}</p>\n<!-- biome-ignore lint/style/noUnusedTemplateLiteral: kept as a template -->\n<p>{`b`}</p>\n<p>{`c`}</p>\n";
    const RULES: &str =
        r#"{ "style": { "useConst": "error", "noUnusedTemplateLiteral": "error" } }"#;

    let result = fix_component("/project/Page.astro", CONTENT, RULES, false);
    assert_eq!(
        result.code,
        "---\nconst title = \"x\";\n---\n{/* biome-ignore lint/style/noUnusedTemplateLiteral: kept as a template */}\n<p>{`a`} {title}</p>\n<!-- biome-ignore lint/style/noUnusedTemplateLiteral: kept as a template -->\n<p>{`b`}</p>\n<p>{\"c\"}</p>\n"
    );
    assert_eq!(result.actions.len(), 2);
    assert_eq!(result.errors, 0);
}

#[cfg(feature = "module_graph")]
#[test]
fn fixing_an_empty_extended_configuration_reloads_the_project() {
    let (workspace, project_key, fs) = lsp_workspace(&[
        ("/project/biome.json", r#"{ "extends": ["./base.json"] }"#),
        ("/project/base.json", ""),
    ]);
    let result = workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::FileSystem(
                ConfigurationPathHint::FromWorkspace("/project".into()),
            )),
            inline_configuration: None,
        })
        .unwrap();
    assert!(!result.configuration_applied);

    fs.insert(
        "/project/base.json".into(),
        r#"{ "formatter": { "lineWidth": 120 } }"#,
    );
    let result = workspace
        .notify_files_changed(NotifyFilesChangedParams {
            paths: vec![BiomePath::new("/project/base.json")],
        })
        .unwrap();

    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let settings = workspace
        .as_workspace()
        .project_get_root_settings(project_key)
        .unwrap();
    assert_eq!(
        settings.formatter.line_width,
        Some(LineWidth::try_from(120).unwrap())
    );
}

#[cfg(feature = "module_graph")]
#[test]
fn reloading_a_configuration_watches_its_new_extends_directory() {
    use crate::scanner::WatcherInstruction;

    let fs = Arc::new(MemoryFileSystem::default());
    fs.insert(
        "/project/biome.json".into(),
        r#"{ "extends": ["../shared-a/base.json"] }"#,
    );
    fs.insert("/shared-a/base.json".into(), "{}");
    fs.insert(
        "/shared-b/base.json".into(),
        r#"{ "formatter": { "lineWidth": 120 } }"#,
    );
    let (watcher_tx, watcher_rx) = crossbeam::channel::unbounded();
    let (service_tx, _) = tokio::sync::watch::channel(ServiceNotification::IndexUpdated);
    let workspace = LocalWorkspace::new(
        fs.clone(),
        watcher_tx,
        service_tx,
        Arc::new(NoopQueryProvider {}),
        None,
    );
    let project_key = workspace
        .open_project(OpenProjectParams {
            path: BiomePath::new("/project"),
            open_uninitialized: true,
        })
        .unwrap()
        .project_key;
    let watched_directory = |directory: &str| {
        watcher_rx.try_iter().any(|instruction| {
            matches!(instruction, WatcherInstruction::WatchFolders(folders) if folders.contains(Utf8Path::new(directory)))
        })
    };
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: true,
            force: false,
            scan_kind: ScanKind::KnownFiles,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::FileSystem(
                ConfigurationPathHint::FromWorkspace("/project".into()),
            )),
            inline_configuration: None,
        })
        .unwrap();
    assert!(watched_directory("/shared-a"));

    fs.insert(
        "/project/biome.json".into(),
        r#"{ "extends": ["../shared-b/base.json"] }"#,
    );
    let result = workspace
        .notify_files_changed(NotifyFilesChangedParams {
            paths: vec![BiomePath::new("/project/biome.json")],
        })
        .unwrap();
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    assert!(watched_directory("/shared-b"));
}

#[cfg(feature = "module_graph")]
#[test]
fn configuration_reload_waits_for_a_pending_write() {
    const TIMEOUT: Duration = Duration::from_secs(5);
    const CONFIG: &str = "/project/biome.json";

    let (workspace, project_key, fs) = lsp_workspace(&[(CONFIG, "{}")]);
    let params = ScanProjectParams {
        project_key,
        watch: false,
        force: false,
        scan_kind: ScanKind::NoScanner,
        verbose: false,
        load_configuration_only: false,
        configuration: Some(ProjectConfiguration::FileSystem(
            ConfigurationPathHint::FromWorkspace("/project".into()),
        )),
        inline_configuration: None,
    };
    workspace.scan_project(params).unwrap();
    fs.insert(CONFIG.into(), r#"{ "formatter": { "lineWidth": 120 } }"#);

    let retained_db = workspace.get_db();
    std::thread::scope(|scope| {
        let setter = scope.spawn(|| {
            workspace
                .db_state
                .insert_root_settings(project_key, Settings::default());
        });
        let pending = wait_until(TIMEOUT, || workspace.db_state.pending_setters() == 1);
        let reload = scope.spawn(|| {
            workspace
                .as_workspace()
                .reload_project_configuration(project_key)
        });
        std::thread::sleep(Duration::from_millis(50));
        drop(retained_db);
        assert!(pending, "the setter must be waiting for the read");
        setter.join().unwrap();
        assert!(reload.join().unwrap().unwrap().is_empty());
    });
    let settings = workspace
        .as_workspace()
        .project_get_root_settings(project_key)
        .unwrap();
    assert_eq!(
        settings.formatter.line_width,
        Some(LineWidth::try_from(120).unwrap())
    );
}

#[cfg(feature = "module_graph")]
#[test]
fn removing_sections_from_the_configuration_restores_their_defaults() {
    let (workspace, project_key, fs) = lsp_workspace(&[(
        "/project/biome.json",
        r#"{
            "formatter": { "lineWidth": 120 },
            "linter": { "enabled": false },
            "assist": { "enabled": false },
            "files": { "maxSize": 10 },
            "json": { "formatter": { "lineWidth": 100 } },
            "overrides": [{ "includes": ["**/*.js"], "linter": { "enabled": true } }]
        }"#,
    )]);
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::FileSystem(
                ConfigurationPathHint::FromWorkspace("/project".into()),
            )),
            inline_configuration: None,
        })
        .unwrap();
    let configured_sections = || {
        let settings = workspace
            .as_workspace()
            .project_get_root_settings(project_key)
            .unwrap();
        [
            ("formatter", settings.formatter.line_width.is_some()),
            ("linter", settings.linter.enabled.is_some()),
            ("assist", settings.assist.enabled.is_some()),
            ("files", settings.files.max_size.is_some()),
            (
                "json",
                settings.languages.json.formatter.line_width.is_some(),
            ),
            ("overrides", !settings.override_settings.patterns.is_empty()),
        ]
        .into_iter()
        .filter_map(|(section, is_configured)| is_configured.then_some(section))
        .collect::<Vec<_>>()
    };
    assert_eq!(
        configured_sections(),
        [
            "formatter",
            "linter",
            "assist",
            "files",
            "json",
            "overrides"
        ]
    );

    fs.insert("/project/biome.json".into(), "{}");
    let result = workspace
        .notify_files_changed(NotifyFilesChangedParams {
            paths: vec![BiomePath::new("/project/biome.json")],
        })
        .unwrap();

    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    assert_eq!(configured_sections(), Vec::<&str>::new());
}

#[cfg(feature = "module_graph")]
#[test]
fn removing_a_section_from_a_nested_configuration_restores_its_defaults() {
    let (workspace, project_key, fs) = lsp_workspace(&[
        ("/project/biome.json", "{}"),
        (
            "/project/nested/biome.json",
            r#"{ "root": false, "formatter": { "lineWidth": 120 } }"#,
        ),
    ]);
    let scan = || {
        let result = workspace
            .scan_project(ScanProjectParams {
                project_key,
                watch: false,
                force: true,
                scan_kind: ScanKind::KnownFiles,
                verbose: false,
                load_configuration_only: false,
                configuration: Some(ProjectConfiguration::FileSystem(
                    ConfigurationPathHint::FromWorkspace("/project".into()),
                )),
                inline_configuration: None,
            })
            .unwrap();
        assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    };
    let line_width = || {
        workspace
            .as_workspace()
            .project_get_settings_for_path(project_key, &BiomePath::new("/project/nested/file.js"))
            .unwrap()
            .formatter
            .line_width
    };
    scan();
    assert_eq!(line_width(), Some(LineWidth::try_from(120).unwrap()));

    fs.insert("/project/nested/biome.json".into(), r#"{ "root": false }"#);
    let result = workspace
        .notify_files_changed(NotifyFilesChangedParams {
            paths: vec![BiomePath::new("/project/nested/biome.json")],
        })
        .unwrap();

    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    assert_eq!(line_width(), None);
}

#[cfg(feature = "module_graph")]
#[test]
fn fixing_a_broken_editorconfig_above_the_project_reloads_the_project() {
    let (workspace, project_key, fs) = lsp_workspace(&[("/.editorconfig", "[*\n")]);
    let inline_configuration = biome_deserialize::json::deserialize_from_json_str::<Configuration>(
        r#"{ "formatter": { "useEditorconfig": true } }"#,
        JsonParserOptions::default(),
        "",
    )
    .into_deserialized();
    let result = workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::FileSystem(
                ConfigurationPathHint::FromWorkspace("/project".into()),
            )),
            inline_configuration,
        })
        .unwrap();
    assert!(!result.configuration_applied);

    fs.insert("/.editorconfig".into(), "[*]\nindent_size = 8\n");
    workspace
        .notify_files_changed(NotifyFilesChangedParams {
            paths: vec![BiomePath::new("/.editorconfig")],
        })
        .unwrap();

    let settings = workspace
        .as_workspace()
        .project_get_root_settings(project_key)
        .unwrap();
    assert_eq!(
        settings.formatter.indent_width,
        Some(IndentWidth::try_from(8).unwrap())
    );
}

mod inline_configuration {
    use super::*;
    use biome_diagnostics::PrintDescription;

    fn configuration(source: &str) -> Configuration {
        biome_deserialize::json::deserialize_from_json_str::<Configuration>(
            source,
            biome_json_parser::JsonParserOptions::default(),
            "",
        )
        .into_deserialized()
        .unwrap()
    }

    /// Loads the configuration files of `/project` with `inline_configuration`
    /// on top, like the language server does.
    fn load_configuration(
        workspace: &LocalWorkspace,
        project_key: ProjectKey,
        inline_configuration: Option<&str>,
        scan_kind: ScanKind,
    ) {
        let result = workspace
            .scan_project(ScanProjectParams {
                project_key,
                watch: false,
                force: false,
                scan_kind,
                verbose: false,
                load_configuration_only: false,
                configuration: Some(ProjectConfiguration::FileSystem(
                    ConfigurationPathHint::FromWorkspace("/project".into()),
                )),
                inline_configuration: inline_configuration.map(configuration),
            })
            .unwrap();
        assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    }

    fn open_file(workspace: &LocalWorkspace, project_key: ProjectKey, path: &str, source: &str) {
        workspace
            .open_file(OpenFileParams {
                project_key,
                path: BiomePath::new(path),
                content: FileContent::from_client(source),
                document_file_source: None,
                persist_node_cache: false,
                inline_config: None,
                editor_features: None,
            })
            .unwrap();
    }

    fn lint_messages(
        workspace: &LocalWorkspace,
        project_key: ProjectKey,
        path: &str,
        inline_config: &str,
    ) -> Vec<String> {
        workspace
            .pull_diagnostics(PullDiagnosticsParams {
                project_key,
                path: BiomePath::new(path),
                categories: RuleCategoriesBuilder::default().with_lint().build(),
                only: Vec::new(),
                skip: Vec::new(),
                enabled_rules: Vec::new(),
                include_code_fix: false,
                inline_config: Some(Box::new(configuration(inline_config))),
                max_diagnostics: None,
                diagnostic_level: Severity::Hint,
                enforce_assist: false,
            })
            .unwrap()
            .diagnostics
            .iter()
            .map(|diagnostic| {
                format!(
                    "{}: {}",
                    diagnostic.category().map_or("", |category| category.name()),
                    PrintDescription(diagnostic)
                )
            })
            .collect()
    }

    fn format(
        workspace: &LocalWorkspace,
        project_key: ProjectKey,
        path: &str,
        inline_config: Option<&str>,
    ) -> String {
        workspace
            .format_file(FormatFileParams {
                project_key,
                path: BiomePath::new(path),
                inline_config: inline_config.map(|source| Box::new(configuration(source))),
            })
            .unwrap()
            .into_code()
    }

    const OBJECT: &str = "const value = { aaaa: 1, bbbbbbbb: 2 };\n";
    const OBJECT_WIDTH_20_INDENT_4: &str = "const value = {\n    aaaa: 1,\n    bbbbbbbb: 2,\n};\n";

    #[test]
    fn keeps_the_linter_options_of_the_project() {
        const PATH: &str = "/project/file.js";
        let fs = MemoryFileSystem::default();
        fs.insert(
            Utf8PathBuf::from("/project/biome.json"),
            r#"{ "linter": { "rules": { "suspicious": { "noDebugger": "off" } } } }"#.as_bytes(),
        );
        let (workspace, project_key) = setup_workspace_and_open_project(fs, "/project");
        load_configuration(&workspace, project_key, None, ScanKind::NoScanner);
        open_file(&workspace, project_key, PATH, "debugger;\n");

        let messages = lint_messages(
            &workspace,
            project_key,
            PATH,
            r#"{ "linter": { "rules": { "suspicious": { "noConsole": "off" } } } }"#,
        );

        assert_eq!(messages, Vec::<String>::new());
    }

    #[test]
    fn keeps_the_formatter_options_of_the_project() {
        const PATH: &str = "/project/file.js";
        let fs = MemoryFileSystem::default();
        fs.insert(
            Utf8PathBuf::from("/project/biome.json"),
            r#"{ "formatter": { "lineWidth": 20, "indentStyle": "space" } }"#.as_bytes(),
        );
        let (workspace, project_key) = setup_workspace_and_open_project(fs, "/project");
        load_configuration(&workspace, project_key, None, ScanKind::NoScanner);
        open_file(&workspace, project_key, PATH, OBJECT);

        let code = format(
            &workspace,
            project_key,
            PATH,
            Some(r#"{ "formatter": { "indentWidth": 4 } }"#),
        );

        assert_eq!(code, OBJECT_WIDTH_20_INDENT_4);
    }

    /// The language server passes the same inline configuration when it loads
    /// the settings and with its requests.
    #[test]
    fn applies_the_inline_configuration_of_the_settings_once() {
        const PATH: &str = "/project/package.json";
        const INLINE: &str = r#"{
            "linter": {
                "rules": {
                    "suspicious": {
                        "useRequiredScripts": {
                            "level": "error",
                            "options": { "requiredScripts": ["build"] }
                        }
                    }
                }
            },
            "overrides": [{
                "includes": ["**/package.json"],
                "linter": { "rules": { "suspicious": { "noDuplicateObjectKeys": "off" } } }
            }]
        }"#;
        let fs = MemoryFileSystem::default();
        fs.insert(Utf8PathBuf::from("/project/biome.json"), "{}".as_bytes());
        let (workspace, project_key) = setup_workspace_and_open_project(fs, "/project");
        load_configuration(&workspace, project_key, Some(INLINE), ScanKind::NoScanner);
        open_file(&workspace, project_key, PATH, "{}\n");

        let expected = vec![
            "lint/suspicious/useRequiredScripts: The required script build is missing from package.json."
                .to_string(),
        ];
        assert_eq!(
            lint_messages(&workspace, project_key, PATH, INLINE),
            expected
        );

        // A request that changes other options doesn't apply the options of
        // the loaded inline configuration again either.
        let other_inline = INLINE.replacen('{', r#"{ "formatter": { "indentWidth": 4 },"#, 1);
        assert_eq!(
            lint_messages(&workspace, project_key, PATH, &other_inline),
            expected
        );
    }

    #[test]
    fn keeps_the_formatter_options_of_nested_settings() {
        const PATH: &str = "/project/packages/a/file.js";
        let fs = MemoryFileSystem::default();
        fs.insert(Utf8PathBuf::from("/project/biome.json"), "{}".as_bytes());
        fs.insert(
            Utf8PathBuf::from("/project/packages/a/biome.json"),
            r#"{ "root": false, "formatter": { "lineWidth": 20, "indentStyle": "space" } }"#
                .as_bytes(),
        );
        fs.insert(Utf8PathBuf::from(PATH), OBJECT.as_bytes());
        let (workspace, project_key) = setup_workspace_and_open_project(fs, "/project");
        const INLINE: &str = r#"{ "formatter": { "indentWidth": 4 } }"#;
        load_configuration(&workspace, project_key, Some(INLINE), ScanKind::KnownFiles);
        open_file(&workspace, project_key, PATH, OBJECT);

        let code = format(&workspace, project_key, PATH, Some(INLINE));

        assert_eq!(code, OBJECT_WIDTH_20_INDENT_4);
    }

    /// When the settings are loaded, a nested configuration that extends the
    /// root one takes precedence over the inline configuration of the root.
    /// The inline configuration of a request takes precedence over both.
    #[test]
    fn inline_configuration_of_a_request_takes_precedence_over_nested_settings_that_extend_the_root()
     {
        const PATH: &str = "/project/packages/a/file.js";
        const INLINE: &str = r#"{ "formatter": { "indentWidth": 4 } }"#;
        const OBJECT_WIDTH_20_INDENT_2: &str = "const value = {\n  aaaa: 1,\n  bbbbbbbb: 2,\n};\n";
        let fs = MemoryFileSystem::default();
        fs.insert(
            Utf8PathBuf::from("/project/biome.json"),
            r#"{ "formatter": { "lineWidth": 20, "indentStyle": "space" } }"#.as_bytes(),
        );
        fs.insert(
            Utf8PathBuf::from("/project/packages/a/biome.json"),
            r#"{ "root": false, "extends": "//", "formatter": { "indentWidth": 2 } }"#.as_bytes(),
        );
        fs.insert(Utf8PathBuf::from(PATH), OBJECT.as_bytes());
        let (workspace, project_key) = setup_workspace_and_open_project(fs, "/project");
        load_configuration(&workspace, project_key, Some(INLINE), ScanKind::KnownFiles);
        open_file(&workspace, project_key, PATH, OBJECT);

        assert_eq!(
            format(&workspace, project_key, PATH, None),
            OBJECT_WIDTH_20_INDENT_2
        );
        assert_eq!(
            format(&workspace, project_key, PATH, Some(INLINE)),
            OBJECT_WIDTH_20_INDENT_4
        );
        assert_eq!(
            format(
                &workspace,
                project_key,
                PATH,
                Some(r#"{ "formatter": { "indentWidth": 4 }, "linter": { "enabled": true } }"#),
            ),
            OBJECT_WIDTH_20_INDENT_4
        );
    }

    /// Requests apply their inline configuration on top of the paths that
    /// the nested settings inherit from the root configuration.
    #[test]
    fn nested_settings_keep_the_stylesheet_of_the_root_configuration() {
        const PATH: &str = "/project/packages/a/file.js";
        const INLINE: &str = r#"{ "tailwind": { "attributes": ["className"] } }"#;
        let fs = MemoryFileSystem::default();
        fs.insert(
            Utf8PathBuf::from("/project/biome.json"),
            r#"{ "tailwind": { "stylesheet": "theme.css" } }"#.as_bytes(),
        );
        fs.insert(
            Utf8PathBuf::from("/project/packages/a/biome.json"),
            r#"{ "root": false, "extends": "//" }"#.as_bytes(),
        );
        fs.insert(Utf8PathBuf::from("/project/theme.css"), "".as_bytes());
        fs.insert(Utf8PathBuf::from(PATH), OBJECT.as_bytes());
        let (workspace, project_key) = setup_workspace_and_open_project(fs, "/project");
        load_configuration(&workspace, project_key, Some(INLINE), ScanKind::KnownFiles);

        let server = workspace.server.with_db_state(&workspace.db_state);
        let db = server.get_db();
        let path = BiomePath::new(PATH);
        for inline_config in [None, Some(Box::new(configuration(INLINE)))] {
            let (_, settings, query) = server
                .project_get_settings_query(&db, project_key, &path, inline_config)
                .unwrap();
            assert_eq!(
                query.effective_settings(&settings).tailwind.stylesheet(),
                Some(Utf8Path::new("/project/theme.css"))
            );
        }
    }

    #[test]
    fn inline_configuration_of_a_request_replaces_the_loaded_overrides() {
        const PATH: &str = "/project/file.js";
        const OBJECT_WIDTH_20_INDENT_2: &str = "const value = {\n  aaaa: 1,\n  bbbbbbbb: 2,\n};\n";
        let fs = MemoryFileSystem::default();
        fs.insert(
            Utf8PathBuf::from("/project/biome.json"),
            r#"{ "formatter": { "lineWidth": 20, "indentStyle": "space" } }"#.as_bytes(),
        );
        let (workspace, project_key) = setup_workspace_and_open_project(fs, "/project");
        load_configuration(
            &workspace,
            project_key,
            Some(
                r#"{ "overrides": [{ "includes": ["**/*.js"], "formatter": { "indentWidth": 4 } }] }"#,
            ),
            ScanKind::NoScanner,
        );
        open_file(&workspace, project_key, PATH, OBJECT);

        let code = format(
            &workspace,
            project_key,
            PATH,
            Some(r#"{ "formatter": { "indentWidth": 2 } }"#),
        );

        assert_eq!(code, OBJECT_WIDTH_20_INDENT_2);
    }
}
