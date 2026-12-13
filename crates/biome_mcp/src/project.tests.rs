use crate::server_test_utils::{ROOT, TestDaemon, text_of};
use biome_configuration::{Configuration, FilesConfiguration};
use biome_fs::BiomePath;
use biome_glob::NormalizedGlob;
use biome_service::Workspace;
use biome_service::projects::ProjectKey;
use biome_service::settings::ModuleGraphResolutionKind;
use biome_service::workspace::{
    CloseProjectParams, OpenProjectParams, OpenProjectResult, UpdateSettingsParams,
};
use camino::Utf8Path;
use std::str::FromStr;

/// A project whose `biome.json` searches every file, so a search that skips
/// `src/utils` used other settings.
const FILES: &[(&str, &str)] = &[
    ("biome.json", r#"{ "files": { "includes": ["**"] } }"#),
    ("src/app.ts", "console.log(app);\n"),
    ("src/utils/date.ts", "console.log(date);\n"),
];

const SEARCH: &str = r#"{"pattern": "`console.log($arguments)`"}"#;

/// Opens [ROOT] as the editor of `daemon`, with settings that ignore
/// `src/utils`, as an editor's extension options can.
fn open_as_editor(daemon: &TestDaemon) -> ProjectKey {
    let editor = daemon.editor();
    let OpenProjectResult { project_key } = editor
        .open_project(OpenProjectParams {
            path: BiomePath::new(ROOT),
            open_uninitialized: true,
        })
        .expect("the editor should open the project");
    let includes = ["**", "!src/utils"]
        .into_iter()
        .map(|glob| NormalizedGlob::from_str(glob).expect("the glob should be valid"))
        .collect();
    editor
        .update_settings(UpdateSettingsParams {
            project_key,
            configuration: Configuration {
                files: Some(FilesConfiguration {
                    includes: Some(includes),
                    ..Default::default()
                }),
                ..Default::default()
            },
            workspace_directory: Some(BiomePath::new(ROOT)),
            extended_configurations: Default::default(),
            module_graph_resolution_kind: ModuleGraphResolutionKind::None,
        })
        .expect("the editor should load its settings");
    project_key
}

#[tokio::test]
async fn a_session_keeps_the_settings_of_an_editor() {
    let daemon = TestDaemon::new(FILES);
    open_as_editor(&daemon);
    let server = daemon.connect(ROOT).await;

    let report = text_of(&server.call_tool("search", SEARCH).await);
    server.shutdown().await;

    assert!(report.contains("src/app.ts"), "{report}");
    assert!(!report.contains("src/utils/date.ts"), "{report}");
}

#[tokio::test]
async fn the_project_stays_open_while_the_session_uses_it() {
    let daemon = TestDaemon::new(FILES);
    let project_key = open_as_editor(&daemon);
    let server = daemon.connect(ROOT).await;
    let before = text_of(&server.call_tool("search", SEARCH).await);

    daemon
        .editor()
        .close_project(CloseProjectParams { project_key })
        .expect("the editor should close the project");
    let after = text_of(&server.call_tool("search", SEARCH).await);
    server.shutdown().await;

    assert_eq!(before, after);
}

#[tokio::test]
async fn the_session_closes_its_project_when_it_ends() {
    let daemon = TestDaemon::new(FILES);
    let server = daemon.connect(ROOT).await;
    server.call_tool("search", SEARCH).await;
    let open_during_session = daemon
        .editor()
        .find_project_for_path(Utf8Path::new(ROOT))
        .is_some();

    server.shutdown().await;

    assert!(open_during_session);
    assert_eq!(
        daemon.editor().find_project_for_path(Utf8Path::new(ROOT)),
        None
    );
}

#[tokio::test]
async fn a_session_without_configuration_joins_the_open_project() {
    let files: Vec<_> = FILES
        .iter()
        .copied()
        .filter(|(path, _)| *path != "biome.json")
        .collect();
    let daemon = TestDaemon::new(&files);
    let project_key = open_as_editor(&daemon);
    let server = daemon.connect("/project/src").await;

    let report = text_of(&server.call_tool("search", SEARCH).await);
    let joined = daemon
        .editor()
        .find_project_for_path(Utf8Path::new("/project/src"));
    server.shutdown().await;

    assert_eq!(joined, Some(project_key));
    assert!(report.contains("app.ts"), "{report}");
    assert!(!report.contains("date.ts"), "{report}");
}
