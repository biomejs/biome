use super::WorkspaceWatcherBridge;
use crate::WorkspaceError;
use crate::diagnostics::WatchError;
use biome_diagnostics::PrintDescription;
use biome_diagnostics::serde::Diagnostic;
use bpaf::Bpaf;
use camino::{Utf8Path, Utf8PathBuf};
use crossbeam::channel::{Receiver, Sender, bounded, unbounded};
use notify::event::{CreateKind, ModifyKind, RemoveKind, RenameMode};
use notify::recommended_watcher;
use notify::{
    Config, Error as NotifyError, Event as NotifyEvent, EventKind, PollWatcher, RecursiveMode,
    Result as NotifyResult, Watcher as NotifyWatcher,
};
use rustc_hash::FxHashSet;
use std::fmt::{Display, Formatter};
use std::path::PathBuf;
use std::str::FromStr;
use std::time::Duration;
use tracing::{debug, error, info, warn};

/// Options that control the Biome daemon server's file watcher.
#[derive(Clone, Debug, Eq, PartialEq, Bpaf)]
pub struct WatcherOptions {
    /// Selects how the daemon server detects file changes. `recommended` uses the operating system's recommended watcher, `polling` periodically checks for changes, and `none` disables watching.
    #[bpaf(
        env("BIOME_WATCHER_KIND"),
        long("watcher-kind"),
        argument("polling|recommended|none"),
        fallback(WatcherKind::Recommended),
        display_fallback
    )]
    pub watcher_kind: WatcherKind,

    /// Sets how often the polling watcher checks for file changes, in milliseconds. This setting applies only when `--watcher-kind=polling`.
    #[bpaf(
        env("BIOME_WATCHER_POLLING_INTERVAL"),
        long("watcher-polling-interval"),
        argument("NUMBER"),
        fallback(2000),
        display_fallback
    )]
    pub polling_interval: u32,
}

impl Default for WatcherOptions {
    fn default() -> Self {
        Self {
            watcher_kind: WatcherKind::Recommended,
            polling_interval: 2000,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Bpaf, Default)]
pub enum WatcherKind {
    /// Polls for changes. This can be slower, but avoids locking directories on Windows.
    Polling,
    /// Uses the strategy recommended by the operating system. Behavior can vary by platform.
    #[default]
    Recommended,
    /// Disables file watching. The daemon and editor integrations will not detect file changes.
    None,
}

impl Display for WatcherKind {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Polling => write!(f, "polling"),
            Self::Recommended => write!(f, "recommended"),
            Self::None => write!(f, "none"),
        }
    }
}

impl FromStr for WatcherKind {
    type Err = &'static str;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "polling" => Ok(Self::Polling),
            "recommended" => Ok(Self::Recommended),
            "none" => Ok(Self::None),
            _ => Err("Invalid watcherKind. Valid values are: polling, recommended, none"),
        }
    }
}

/// Instructions to let the watcher either watch or unwatch a given folder.
#[derive(Debug, Eq, PartialEq)]
pub enum WatcherInstruction {
    /// Watches the specified paths non-recursively.
    WatchFolders(FxHashSet<Utf8PathBuf>),

    /// Unwatches the watched paths starting with the specified path.
    UnwatchFolder(Utf8PathBuf),

    /// Unwatches the specified physical folders when they no longer have a logical alias.
    UnwatchUnusedFolders(FxHashSet<Utf8PathBuf>),

    /// Re-indexes a file after it was closed by a client.
    ReindexFile(Utf8PathBuf),

    /// Stops the watcher entirely.
    Stop,
}

/// Channel for sending instructions to the watcher.
///
/// Only exposes the sender of the channel.
///
/// Implements [Drop] so that the watcher is stopped when the channel goes out
/// of scope.
pub struct WatcherInstructionChannel {
    pub sender: Sender<WatcherInstruction>,
}

impl Drop for WatcherInstructionChannel {
    fn drop(&mut self) {
        let _ = self.sender.send(WatcherInstruction::Stop);
    }
}

/// Watcher to keep the [crate::WorkspaceServer] in sync with the filesystem state.
///
/// Conceptually, it helps to think of the watcher as a helper to the scanner.
/// The watcher watches the same directories as those scanned by the scanner, so
/// the watcher is also instructed to watch folders that were scanned through
/// [crate::Workspace::scan_project].
///
/// When watch events are received, they are handed back to the workspace. If
/// this results in opening new documents, we say they were opened by the
/// scanner, because the end result should be the same. And if we treat the
/// watcher as part of the scanner, it's not even a contradiction :)
pub struct Watcher {
    /// Internal [`notify::Watcher`] instance.
    // Note: The `Watcher` trait doesn't require its implementations to be
    //       `Send`, but it appears all platform implementations are.
    watcher: Option<Box<dyn NotifyWatcher + Send>>,

    /// Channel receiver for the events from our
    /// [internal watcher](Self::watcher).
    notify_rx: Receiver<NotifyResult<NotifyEvent>>,

    /// Channel receiver for watch instructions.
    instruction_rx: Receiver<WatcherInstruction>,
}

impl Watcher {
    /// Constructor.
    ///
    /// Returns the watcher as well as a channel for sending instructions to the
    /// watcher.
    pub fn new(
        watcher_configuration: WatcherOptions,
    ) -> Result<(Self, WatcherInstructionChannel), WorkspaceError> {
        // We use a bounded channel, because watchers are
        // [intrinsically unreliable](https://docs.rs/notify/latest/notify/#watching-large-directories).
        // If we block the sender, some events may get dropped, but that was
        // already a possibility. So there doesn't really seem to be a
        // justification for using an unbounded sender, which could end up
        // consuming an ever-increasing amount of memory.
        // The actual size of the buffer is an arbitrary choice that we can
        // tweak if we find a need for it.
        let (tx, rx) = bounded::<NotifyResult<NotifyEvent>>(128);

        info!(
            "Starting file watcher with kind \"{}\" with interval \"{}\"",
            watcher_configuration.watcher_kind, watcher_configuration.polling_interval
        );

        let watcher: Option<Box<dyn NotifyWatcher + Send>> =
            match &watcher_configuration.watcher_kind {
                WatcherKind::Polling => {
                    let watcher = PollWatcher::new(
                        tx.clone(),
                        Config::default().with_poll_interval(Duration::from_millis(
                            watcher_configuration.polling_interval as u64,
                        )),
                    )?;
                    Some(Box::new(watcher))
                }
                WatcherKind::Recommended => {
                    let watcher = recommended_watcher(tx)?;
                    Some(Box::new(watcher))
                }
                WatcherKind::None => None,
            };

        let (instruction_tx, instruction_rx) = unbounded();
        let instruction_channel = WatcherInstructionChannel {
            sender: instruction_tx,
        };
        let watcher = Self {
            watcher,
            notify_rx: rx,
            instruction_rx,
        };

        Ok((watcher, instruction_channel))
    }

    /// Runs the watcher.
    ///
    /// This function is expected to run continuously until either the workspace
    /// is dropped (because the workspace server is the one holding the sending
    /// end of the instructions channel) or the watcher (unexpectedly) stops.
    /// Under normal operation, neither should happen before the daemon
    /// terminates.
    #[tracing::instrument(level = "debug", skip(self, workspace))]
    pub fn run(&mut self, workspace: &impl WorkspaceWatcherBridge) {
        if self.watcher.is_none() {
            return;
        }
        loop {
            crossbeam::channel::select! {
                recv(self.notify_rx) -> event => match event {
                    Ok(Ok(event)) => {
                        // TODO: Improve error propagation.
                        let diagnostics = Self::handle_notify_event(workspace, event);
                        for diagnostic in diagnostics {
                            error!("{}", PrintDescription(&diagnostic));
                        }
                    }
                    Ok(Err(error)) => {
                        // TODO: Improve error propagation.
                        warn!("Watcher error: {error}");
                        break;
                    },
                    Err(_) => {
                        // TODO: Improve error propagation.
                        warn!("Watcher stopped unexpectedly");
                        break;
                    }
                },
                recv(self.instruction_rx) -> instruction => match instruction {
                    Ok(WatcherInstruction::WatchFolders(paths)) => {
                        self.watch_folders(workspace, paths);
                    }
                    Ok(WatcherInstruction::UnwatchFolder(path)) => {
                        self.unwatch_folder(workspace, path);
                    }
                    Ok(WatcherInstruction::UnwatchUnusedFolders(paths)) => {
                        self.unwatch_unused_folders(workspace, paths);
                    }
                    Ok(WatcherInstruction::ReindexFile(path)) => {
                        Self::reindex_file(workspace, &path);
                    }
                    Ok(WatcherInstruction::Stop) | Err(_) => {
                        debug!("stop");
                        break; // Received stop instruction or workspace dropped.
                    }
                }
            }
        }

        workspace.notify_stopped();
    }

    #[tracing::instrument(level = "trace", skip(workspace))]
    fn handle_notify_event(
        workspace: &impl WorkspaceWatcherBridge,
        event: NotifyEvent,
    ) -> Vec<Diagnostic> {
        if matches!(
            &event.kind,
            EventKind::Modify(ModifyKind::Name(RenameMode::Both))
        ) {
            return Self::rename_paths(workspace, event.paths).unwrap_or_else(|error| {
                // TODO: improve error propagation
                warn!("Error processing watch event: {error}");
                vec![]
            });
        }

        let paths = Self::watched_paths(workspace, event.paths);
        if paths.is_empty() {
            return vec![];
        };

        let result = match event.kind {
            EventKind::Access(_) => Ok(vec![]),
            EventKind::Create(create_kind) => match create_kind {
                CreateKind::Folder => Self::index_folders(workspace, paths),
                _ => Self::index_paths(workspace, paths),
            },
            EventKind::Modify(modify_kind) => match modify_kind {
                ModifyKind::Name(RenameMode::From) => Self::unload_paths(workspace, paths),
                ModifyKind::Name(RenameMode::To) => Self::index_paths(workspace, paths),
                ModifyKind::Name(RenameMode::Both) => Ok(vec![]),
                // `RenameMode::Any` and `ModifyKind::Any` need to be included as a catch-all.
                // Without it, we'll miss events on Windows or macOS.
                ModifyKind::Data(_) | ModifyKind::Name(RenameMode::Any) | ModifyKind::Any => {
                    // It's possible to receive Modify(Data) event after the file is removed on macOS.
                    // The logical aliases of one physical path can also disagree, when a stale
                    // alias no longer exists, so each path is checked on its own.
                    let (existing_paths, missing_paths) =
                        paths.into_iter().partition(|path| path.exists());
                    Self::unload_paths(workspace, missing_paths).and_then(|mut diagnostics| {
                        diagnostics.extend(Self::index_paths(workspace, existing_paths)?);
                        Ok(diagnostics)
                    })
                }
                _ => Ok(vec![]),
            },
            EventKind::Remove(remove_kind) => match remove_kind {
                RemoveKind::File => Self::unload_files(workspace, paths),
                _ => Self::unload_paths(workspace, paths),
            },
            EventKind::Any | EventKind::Other => Ok(vec![]),
        };
        result.unwrap_or_else(|error| {
            // TODO: improve error propagation
            warn!("Error processing watch event: {error}");
            vec![]
        })
    }

    /// Processes files that a client saw created, changed or removed, as the
    /// watcher processes its own events.
    pub(crate) fn process_changed_paths(
        workspace: &impl WorkspaceWatcherBridge,
        paths: Vec<Utf8PathBuf>,
    ) -> Vec<Diagnostic> {
        let paths = Self::watched_paths(
            workspace,
            paths
                .into_iter()
                .map(Utf8PathBuf::into_std_path_buf)
                .collect(),
        );
        let (existing_paths, missing_paths) = paths.into_iter().partition(|path| path.exists());
        let result = Self::unload_paths(workspace, missing_paths).and_then(|mut diagnostics| {
            diagnostics.extend(Self::index_paths(workspace, existing_paths)?);
            Ok(diagnostics)
        });
        result.unwrap_or_else(|error| vec![Diagnostic::new(error)])
    }

    fn rename_paths(
        workspace: &impl WorkspaceWatcherBridge,
        paths: Vec<PathBuf>,
    ) -> Result<Vec<Diagnostic>, WorkspaceError> {
        let mut paths = paths.into_iter();
        let (Some(from), Some(to), None) = (paths.next(), paths.next(), paths.next()) else {
            return Ok(vec![]);
        };
        let from_paths = Self::watched_paths(workspace, vec![from]);
        let to_paths = Self::watched_paths(workspace, vec![to]);
        // The destination is indexed even when unloading the source fails, because the source
        // can be an ignore file whose refresh fails on an unrelated ignore file.
        let unloaded = Self::unload_paths(workspace, from_paths);
        let indexed = Self::index_paths(workspace, to_paths);
        let mut diagnostics = unloaded?;
        diagnostics.extend(indexed?);
        Ok(diagnostics)
    }

    /// Filters the paths to make sure only paths within watched folders remain.
    fn watched_paths(
        workspace: &impl WorkspaceWatcherBridge,
        paths: Vec<PathBuf>,
    ) -> Vec<Utf8PathBuf> {
        paths
            .into_iter()
            .filter_map(|path| Utf8PathBuf::from_path_buf(path).ok())
            .flat_map(|path| workspace.logical_paths_for_watcher_event(&path))
            .filter_map(|path| {
                if workspace.is_vcs_watch_path(&path)
                    || workspace.is_configuration_watch_path(&path)
                    || workspace.fs().biome_path(&path).is_ignore()
                {
                    return Some(path);
                }
                workspace
                    .find_project_with_scan_kind_for_path(&path)
                    .and_then(|(project_key, scan_kind)| {
                        match workspace.is_ignored(project_key, &scan_kind, &path, None) {
                            Ok(is_ignored) => (!is_ignored).then_some(path),
                            Err(_) => None,
                        }
                    })
            })
            .collect()
    }

    fn index_folders(
        workspace: &impl WorkspaceWatcherBridge,
        paths: Vec<Utf8PathBuf>,
    ) -> Result<Vec<Diagnostic>, WorkspaceError> {
        let mut diagnostics = vec![];
        for path in paths {
            let result = workspace.index_folder(&path)?;
            diagnostics.extend(result);
        }

        Ok(diagnostics)
    }

    /// Indexes open one or more files or folders.
    ///
    /// If you already know the paths are folders, use [`Self::index_folders()`]
    /// instead.
    fn index_paths(
        workspace: &impl WorkspaceWatcherBridge,
        paths: Vec<Utf8PathBuf>,
    ) -> Result<Vec<Diagnostic>, WorkspaceError> {
        let mut diagnostics = vec![];
        for path in paths {
            let result = Self::index_path(workspace, &path)?;
            diagnostics.extend(result);
        }

        Ok(diagnostics)
    }

    /// Indexes an individual file or folder.
    ///
    /// If you already know the path is a folder, use [`Self::index_folder()`]
    /// instead. If you know it is a file, you should directly call
    /// [`WorkspaceWatcherBridge::index_file()`] instead.
    fn index_path(
        workspace: &impl WorkspaceWatcherBridge,
        path: &Utf8Path,
    ) -> Result<Vec<Diagnostic>, WorkspaceError> {
        if workspace.is_configuration_watch_path(path) {
            let mut diagnostics = workspace.reload_configurations_from(path)?;
            // The file is also indexed when it belongs to a project, like any
            // other file of the project.
            if let Some(project_key) = workspace.find_project_for_path(path) {
                diagnostics
                    .extend(workspace.index_file(project_key, workspace.fs().biome_path(path))?);
            }
            return Ok(diagnostics);
        }
        if workspace.is_vcs_watch_path(path) {
            return workspace.refresh_vcs_watch_path(path);
        }
        if workspace.fs().biome_path(path).is_ignore() {
            return path.parent().map_or_else(
                || Ok(vec![]),
                |parent| workspace.refresh_ignore_files(parent),
            );
        }
        if workspace.fs().path_is_dir(path) {
            workspace.index_folder(path)
        } else {
            let Some(project_key) = workspace.find_project_for_path(path) else {
                return Ok(vec![]); // file events outside our projects can be safely ignored.
            };

            workspace.index_file(project_key, workspace.fs().biome_path(path))
        }
    }

    /// Unloads the given `paths` from the workspace index.
    fn unload_files(
        workspace: &impl WorkspaceWatcherBridge,
        paths: Vec<Utf8PathBuf>,
    ) -> Result<Vec<Diagnostic>, WorkspaceError> {
        let mut diagnostics = vec![];
        for path in paths {
            if workspace.is_configuration_watch_path(&path) {
                diagnostics.extend(workspace.reload_configurations_from(&path)?);
            }
            if workspace.is_vcs_watch_path(&path) {
                diagnostics.extend(workspace.refresh_vcs_watch_path(&path)?);
                continue;
            }
            if workspace.fs().biome_path(&path).is_ignore() {
                if let Some(parent) = path.parent() {
                    diagnostics.extend(workspace.refresh_ignore_files(parent)?);
                }
                continue;
            }
            let Some(project_key) = workspace.find_project_for_path(&path) else {
                return Ok(vec![]);
            };
            diagnostics.extend(workspace.unload_file(&path, project_key)?);
        }

        Ok(diagnostics)
    }

    /// Unloads the given `paths` from the workspace index.
    ///
    /// If you already know the paths are files, use [`Self::unload_files()`]
    /// instead.
    fn unload_paths(
        workspace: &impl WorkspaceWatcherBridge,
        paths: Vec<Utf8PathBuf>,
    ) -> Result<Vec<Diagnostic>, WorkspaceError> {
        let mut diagnostics = vec![];
        for path in &paths {
            if workspace.is_configuration_watch_path(path) {
                diagnostics.extend(workspace.reload_configurations_from(path)?);
            }
            if workspace.is_vcs_watch_path(path) {
                diagnostics.extend(workspace.refresh_vcs_watch_path(path)?);
                continue;
            }
            if workspace.fs().biome_path(path).is_ignore() {
                if let Some(parent) = path.parent() {
                    diagnostics.extend(workspace.refresh_ignore_files(parent)?);
                }
                continue;
            }
            let Some(project_key) = workspace.find_project_for_path(path) else {
                return Ok(vec![]);
            };
            let result = workspace.unload_path(path, project_key)?;
            diagnostics.extend(result);
        }

        Ok(diagnostics)
    }

    /// Reindexes an individual file if the watcher (still) has interest in it.
    #[tracing::instrument(level = "debug", skip(workspace))]
    fn reindex_file(workspace: &impl WorkspaceWatcherBridge, path: &Utf8Path) {
        let Some(project_key) = workspace.find_project_for_path(path) else {
            return; // file events outside our projects can be safely ignored.
        };

        if let Err(error) = workspace.index_file(project_key, workspace.fs().biome_path(path)) {
            // TODO: Improve error propagation.
            warn!("Error re-indexing path {path}: {error}");
        }
    }

    #[tracing::instrument(level = "debug", skip(self, workspace, paths))]
    fn watch_folders(
        &mut self,
        workspace: &impl WorkspaceWatcherBridge,
        paths: FxHashSet<Utf8PathBuf>,
    ) {
        if let Some(mut watcher_paths) = self.watcher.as_mut().map(|w| w.paths_mut()) {
            for path in paths {
                let std_path = path.as_std_path();
                if !workspace.insert_watched_folder(path.clone()) {
                    continue; // Already watching.
                }

                if let Err(error) = watcher_paths.add(std_path, RecursiveMode::NonRecursive) {
                    // TODO: Improve error propagation.
                    warn!("Error watching path {path}: {error}");
                }
            }

            if let Err(error) = watcher_paths.commit() {
                // TODO: Improve error propagation.
                warn!("Error committing the watched paths: {error}");
            }
        }
    }

    #[tracing::instrument(level = "debug", skip(self, workspace))]
    fn unwatch_folder(&mut self, workspace: &impl WorkspaceWatcherBridge, path: Utf8PathBuf) {
        if let Some(mut watcher_paths) = self.watcher.as_mut().map(|w| w.paths_mut()) {
            workspace.remove_watch_aliases(&path, |watched_path| {
                if let Err(error) = watcher_paths.remove(watched_path.as_std_path()) {
                    // TODO: Improve error propagation.
                    warn!("Error unwatching path {}: {error}", watched_path);
                }
            });

            if let Err(error) = watcher_paths.commit() {
                // TODO: Improve error propagation.
                warn!("Error committing the watched paths: {error}");
            }
        }
    }

    #[tracing::instrument(level = "debug", skip(self, workspace))]
    fn unwatch_unused_folders(
        &mut self,
        workspace: &impl WorkspaceWatcherBridge,
        paths: FxHashSet<Utf8PathBuf>,
    ) {
        if let Some(mut watcher_paths) = self.watcher.as_mut().map(|w| w.paths_mut()) {
            for path in paths {
                if !workspace.remove_unused_watched_folder(&path) {
                    continue;
                }
                if let Err(error) = watcher_paths.remove(path.as_std_path()) {
                    // TODO: Improve error propagation.
                    warn!("Error unwatching path {path}: {error}");
                }
            }

            if let Err(error) = watcher_paths.commit() {
                // TODO: Improve error propagation.
                warn!("Error committing the watched paths: {error}");
            }
        }
    }
}

impl From<NotifyError> for WorkspaceError {
    fn from(error: NotifyError) -> Self {
        Self::WatchError(WatchError {
            reason: error.to_string(),
        })
    }
}

#[cfg(test)]
#[path = "watcher.tests.rs"]
mod tests;
