use std::sync::Arc;

use biome_fs::FileSystem;
use camino::Utf8Path;
use crossbeam::channel::{Receiver, unbounded};
use tokio::sync::watch;

use crate::projects::ProjectKey;
use crate::workspace::{
    NoopQueryProvider, OpenProjectParams, OpenProjectResult, ServiceNotification,
};
use crate::{LocalWorkspace, WatcherInstruction, Workspace};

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
            skip_root_search: false,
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
            skip_root_search: false,
        })
        .expect("can open project");

    (workspace, project_key, watcher_rx)
}
