use super::*;
use crate::test_utils::setup_workspace_and_open_project;
use biome_fs::MemoryFileSystem;
use biome_plugin_loader::{PluginConfiguration, Plugins};

#[test]
fn missing_plugin_cache_reports_configured_plugins() {
    let (workspace, _) = setup_workspace_and_open_project(MemoryFileSystem::default(), "/project");
    let workspace = workspace.as_workspace();

    let plugins = workspace
        .get_analyzer_plugins_for_project(Utf8Path::new("/project"), &Plugins::default())
        .unwrap();
    assert!(plugins.is_empty());

    let plugins = Plugins(vec![PluginConfiguration::Path(
        "/project/plugin.grit".to_string(),
    )]);
    let diagnostics = workspace
        .get_analyzer_plugins_for_project(Utf8Path::new("/project"), &plugins)
        .unwrap_err();

    assert_eq!(diagnostics.len(), 1);
    assert_eq!(
        diagnostics[0].to_string(),
        "Plugin is requested but not loaded: /project/plugin.grit"
    );
}

#[test]
fn plugin_source_paths_follow_the_configured_plugins() {
    let fs = Arc::new(MemoryFileSystem::default());
    let source: &[u8] = b"language js\n`foo`";
    fs.insert("/project/direct.grit".into(), source);
    fs.insert(
        "/project/package/biome-manifest.json".into(),
        r#"{ "version": 1, "plugins": { "rules": [{ "rule": "./rule.grit" }] } }"#,
    );
    fs.insert("/project/package/rule.grit".into(), source);

    let (watcher_tx, _watcher_rx) = crossbeam::channel::unbounded();
    let (service_tx, _) = watch::channel(ServiceNotification::IndexUpdated);
    let workspace = LocalWorkspace::new(
        fs.clone(),
        watcher_tx,
        service_tx,
        Arc::new(crate::workspace::NoopQueryProvider {}),
        None,
    );
    let OpenProjectResult { project_key } = workspace
        .open_project(OpenProjectParams {
            path: BiomePath::new("/project"),
            open_uninitialized: true,
        })
        .unwrap();
    let update_settings = |plugins: &[&str]| {
        workspace.update_settings(UpdateSettingsParams {
            project_key,
            workspace_directory: Some(BiomePath::new("/project")),
            configuration: Configuration {
                plugins: Some(Plugins(
                    plugins
                        .iter()
                        .map(|path| PluginConfiguration::Path((*path).to_string()))
                        .collect(),
                )),
                ..Default::default()
            },
            extended_configurations: Default::default(),
            module_graph_resolution_kind: Default::default(),
        })
    };
    let source_paths = || {
        let mut paths: Vec<_> = workspace
            .server
            .configured_plugins
            .lock()
            .values()
            .flat_map(|configured| configured.source_paths.iter().cloned())
            .collect();
        paths.sort_unstable();
        paths
    };

    // The missing plugin is included, so that creating it loads the plugins again.
    update_settings(&["./missing.grit"]).unwrap_err();
    assert_eq!(source_paths(), ["/project/missing.grit"]);

    update_settings(&["./direct.grit", "./package"]).unwrap();
    let loaded_paths = [
        "/project/direct.grit",
        "/project/package/biome-manifest.json",
        "/project/package/biome-manifest.jsonc",
        "/project/package/rule.grit",
    ];
    assert_eq!(source_paths(), loaded_paths);

    // The invalid manifest hides its rule, but the rule stays in the list until the plugins load.
    fs.insert("/project/package/biome-manifest.json".into(), "{");
    update_settings(&["./direct.grit", "./package"]).unwrap_err();
    assert_eq!(source_paths(), loaded_paths);

    // A missing rule is included before it has ever loaded.
    fs.insert(
        "/project/package/biome-manifest.json".into(),
        r#"{ "version": 1, "plugins": { "rules": [{ "rule": "./created-later.grit" }] } }"#,
    );
    update_settings(&["./package"]).unwrap_err();
    assert!(source_paths().contains(&Utf8PathBuf::from("/project/package/created-later.grit")));

    update_settings(&["./direct.grit"]).unwrap();
    assert_eq!(source_paths(), ["/project/direct.grit"]);

    workspace
        .close_project(CloseProjectParams { project_key })
        .unwrap();
    assert!(workspace.server.configured_plugins.lock().is_empty());
}

#[test]
fn fixed_plugin_of_a_nested_configuration_stays_reported_until_the_configuration_loads() {
    let fs = Arc::new(MemoryFileSystem::default());
    fs.insert("/project/nested/plugin.grit".into(), "language js\n`");
    let (workspace, project_key) = setup_workspace_and_open_project(fs.clone(), "/project");
    let update_settings = || {
        workspace.update_settings(UpdateSettingsParams {
            project_key,
            workspace_directory: Some(BiomePath::new("/project/nested")),
            configuration: Configuration {
                root: Some(false.into()),
                plugins: Some(Plugins(vec![PluginConfiguration::Path(
                    "./plugin.grit".to_string(),
                )])),
                ..Default::default()
            },
            extended_configurations: Default::default(),
            module_graph_resolution_kind: Default::default(),
        })
    };
    update_settings().unwrap_err();
    assert!(workspace.has_plugin_errors(project_key));

    fs.insert("/project/nested/plugin.grit".into(), "language js\n`foo`");
    let revision = workspace.plugin_revision();
    let errors = workspace
        .as_workspace()
        .reload_plugins(|path| path == "/project/nested/plugin.grit");
    assert!(errors.is_empty());
    assert_ne!(workspace.plugin_revision(), revision);
    assert!(workspace.has_plugin_errors(project_key));

    update_settings().unwrap();
    assert!(!workspace.has_plugin_errors(project_key));
}

#[cfg(unix)]
#[test]
fn resolves_symbolic_links_inside_a_linked_directory() {
    let mut fs = biome_fs::TemporaryFs::new("resolves_symbolic_links_inside_a_linked_directory");
    fs.create_file("shared/rules/plugin.grit", "");
    fs.create_file("shared/tools/.keep", "");
    fs.create_file("app/.keep", "");
    let root = fs.working_directory.canonicalize_utf8().unwrap();
    let link = |target: &str, path: &str| {
        std::os::unix::fs::symlink(target, root.join(path)).unwrap();
    };
    link("../rules/plugin.grit", "shared/tools/plugin.grit");
    link("../shared/tools", "app/tools");

    assert_eq!(
        resolve_symbolic_links(&fs.create_os(), &root.join("app/tools/plugin.grit")),
        root.join("shared/rules/plugin.grit")
    );
}
