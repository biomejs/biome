use std::sync::Arc;

use biome_configuration::Configuration;
use biome_fs::{BiomePath, FileSystem, MemoryFileSystem};
use biome_rowan::{TextRange, TextSize};
use camino::Utf8Path;
use crossbeam::channel::{Receiver, unbounded};
use tokio::sync::watch;

use crate::projects::ProjectKey;
use crate::settings::ModuleGraphResolutionKind;
use crate::workspace::{
    FileContent, NoopQueryProvider, OpenFileParams, OpenProjectParams, OpenProjectResult, ScanKind,
    ScanProjectParams, ServiceNotification, UpdateSettingsParams,
};
use crate::{LocalWorkspace, WatcherInstruction, Workspace};

/// Marks the cursor in test sources. `|` is not used because it is the
/// TypeScript union operator.
pub const CURSOR: &str = "<|>";

/// Removes the [CURSOR] marker and the `«` and `»` markers around expected
/// ranges from `marked_source`.
///
/// Returns the source, the cursor offset, and the range between each pair of
/// `«` and `»`.
pub fn unmark(marked_source: &str) -> (String, Option<TextSize>, Vec<TextRange>) {
    let mut source = String::new();
    let mut cursor = None;
    let mut ranges = Vec::new();
    let mut range_start = None;
    let mut rest = marked_source;
    while let Some(character) = rest.chars().next() {
        let offset = TextSize::from(source.len() as u32);
        if let Some(after) = rest.strip_prefix(CURSOR) {
            cursor = Some(offset);
            rest = after;
            continue;
        }
        match character {
            '«' => range_start = Some(offset),
            '»' => ranges.push(TextRange::new(
                range_start
                    .take()
                    .expect("a marked range should open before it closes"),
                offset,
            )),
            _ => source.push(character),
        }
        rest = &rest[character.len_utf8()..];
    }
    (source, cursor, ranges)
}

/// A document opened by [open_in_scanned_project].
pub struct ScannedProjectDocument {
    pub workspace: LocalWorkspace,
    pub project_key: ProjectKey,
    pub path: BiomePath,
    /// The offset of the [CURSOR] marker in the document.
    pub cursor: TextSize,
    /// The ranges marked with `«` and `»` in the other files of the project,
    /// then in the document.
    pub marked_ranges: Vec<(BiomePath, TextRange)>,
}

/// Opens `marked_source`, without its markers, as the unsaved content of the
/// document `/project/{file_name}`, which is saved empty in a scanned project
/// that also contains `files`, given by path relative to `/project`. The
/// contents of `files` can mark ranges too.
pub fn open_in_scanned_project(
    files: &[(&str, &str)],
    file_name: &str,
    marked_source: &str,
) -> ScannedProjectDocument {
    open_in_scanned_project_with_configuration(
        Configuration::default(),
        files,
        file_name,
        marked_source,
    )
}

/// Opens `marked_source` as [open_in_scanned_project] does, in a project
/// with `configuration`.
pub fn open_in_scanned_project_with_configuration(
    configuration: Configuration,
    files: &[(&str, &str)],
    file_name: &str,
    marked_source: &str,
) -> ScannedProjectDocument {
    let fs = MemoryFileSystem::default();
    // The scan indexes only the files on disk, and a document that isn't
    // indexed has no imports to follow.
    fs.insert(format!("/project/{file_name}").into(), "");
    let mut marked_ranges = Vec::new();
    for (name, marked_content) in files {
        let (content, _, ranges) = unmark(marked_content);
        let path = format!("/project/{name}");
        fs.insert(path.clone().into(), content);
        marked_ranges.extend(
            ranges
                .into_iter()
                .map(|range| (BiomePath::new(&path), range)),
        );
    }
    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/project");
    workspace
        .update_settings(UpdateSettingsParams {
            project_key,
            workspace_directory: Some(BiomePath::new("/project")),
            configuration,
            extended_configurations: vec![],
            module_graph_resolution_kind: ModuleGraphResolutionKind::Modules,
        })
        .unwrap();
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: false,
        })
        .unwrap();

    let (source, cursor, ranges) = unmark(marked_source);
    let path = BiomePath::new(format!("/project/{file_name}"));
    marked_ranges.extend(ranges.into_iter().map(|range| (path.clone(), range)));
    workspace
        .open_file(OpenFileParams {
            project_key,
            path: path.clone(),
            content: FileContent::FromClient {
                content: source,
                version: 0,
            },
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    ScannedProjectDocument {
        workspace,
        project_key,
        path,
        cursor: cursor.expect("the source should contain a cursor marker"),
        marked_ranges,
    }
}

/// Convenience call for setting up the workspace and opening a project.
///
/// Uses the given `fs` and `project_path`. Does not set up a real watcher.
pub fn setup_workspace_and_open_project(
    fs: impl FileSystem + 'static,
    project_path: &str,
) -> (LocalWorkspace, ProjectKey) {
    let (workspace, project_key, ..) =
        setup_workspace_and_open_project_and_get_watcher_instruction_receiver(fs, project_path);
    (workspace, project_key)
}

/// Sets up a disposable workspace for document-only updates.
pub fn setup_disposable_workspace_and_open_project(
    fs: impl FileSystem + 'static,
    project_path: &str,
) -> (LocalWorkspace, ProjectKey) {
    let (watcher_tx, _) = unbounded();
    let (service_tx, _) = watch::channel(ServiceNotification::IndexUpdated);
    let project_path = fs.biome_path(Utf8Path::new(project_path));
    let workspace = LocalWorkspace::new(
        Arc::new(fs),
        watcher_tx,
        service_tx,
        Arc::new(NoopQueryProvider {}),
        None,
    );
    let OpenProjectResult { project_key } = workspace
        .open_project(OpenProjectParams {
            path: project_path,
            open_uninitialized: true,
        })
        .expect("can open project");
    (workspace, project_key)
}

/// Convenience call for setting up the workspace, opening a project, and
/// getting a receiver for watcher instructions.
///
/// Watcher instructions are those that would be sent *to* the watcher. No real
/// watcher is set up.
///
/// Uses the given `fs` and `project_path`.
pub(super) fn setup_workspace_and_open_project_and_get_watcher_instruction_receiver(
    fs: impl FileSystem + 'static,
    project_path: &str,
) -> (LocalWorkspace, ProjectKey, Receiver<WatcherInstruction>) {
    let (watcher_tx, watcher_rx) = unbounded();
    let (service_tx, _) = watch::channel(ServiceNotification::IndexUpdated);
    let project_path = fs.biome_path(Utf8Path::new(project_path));
    let workspace = LocalWorkspace::new(
        Arc::new(fs),
        watcher_tx,
        service_tx,
        Arc::new(NoopQueryProvider {}),
        None,
    );
    let OpenProjectResult { project_key } = workspace
        .open_project(OpenProjectParams {
            path: project_path,
            open_uninitialized: true,
        })
        .expect("can open project");

    (workspace, project_key, watcher_rx)
}
