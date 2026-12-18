use super::WorkspaceWatcherBridge;
use crate::WorkspaceError;
use crate::diagnostics::WatchError;
use biome_diagnostics::PrintDescription;
use biome_diagnostics::serde::Diagnostic;
use bpaf::Bpaf;
use camino::{Utf8Path, Utf8PathBuf};
use crossbeam::channel::{Receiver, Sender, bounded, never, unbounded};
use notify::event::{CreateKind, ModifyKind, RemoveKind, RenameMode};
use notify::recommended_watcher;
use notify::{
    Config, Error as NotifyError, Event as NotifyEvent, EventKind, PollWatcher, RecursiveMode,
    Result as NotifyResult, Watcher as NotifyWatcher,
};
use rustc_hash::FxHashSet;
use std::fmt::{Display, Formatter};
use std::ops::ControlFlow;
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
    /// Resolves logical folders and watches their physical locations non-recursively.
    WatchFolders(FxHashSet<Utf8PathBuf>),

    /// Unwatches the watched paths starting with the specified path.
    UnwatchFolder(Utf8PathBuf),

    /// Releases the specified logical folders while preserving their descendants.
    UnwatchExactFolders(FxHashSet<Utf8PathBuf>),

    /// Re-indexes a file after it was closed by a client.
    ReindexFile(Utf8PathBuf),

    /// Stops the watcher entirely.
    Stop,
}

/// Physical paths accepted by the backend before it attempted to commit the batch.
enum WatchResult {
    Committed(FxHashSet<Utf8PathBuf>),
    Failed(FxHashSet<Utf8PathBuf>),
}

/// Physical changes sent to the OS together. A deleted and recreated folder
/// must be unwatched before it can be watched again.
#[derive(Default)]
struct WatchChanges {
    remove: FxHashSet<Utf8PathBuf>,
    add: FxHashSet<Utf8PathBuf>,
}

impl WatchChanges {
    fn is_empty(&self) -> bool {
        self.remove.is_empty() && self.add.is_empty()
    }

    // After a directory becomes a symlink, removing its watch can remove
    // the target's FSEvents filter or a shared inotify descriptor.
    fn restore_shared_targets(&mut self, workspace: &impl WorkspaceWatcherBridge) {
        let mut targets = FxHashSet::default();
        for path in &self.remove {
            if let Ok(target) = path.canonicalize_utf8()
                && target != *path
                && workspace.remove_watched_folder(&target)
            {
                self.add.insert(target.clone());
                targets.insert(target);
            }
        }
        self.remove.extend(targets);
    }

    fn apply(mut self, mut paths: Box<dyn notify::PathsMut + '_>) -> WatchResult {
        for path in self.remove {
            if let Err(error) = paths.remove(path.as_std_path()) {
                warn!("Error unwatching path {path}: {error}");
            }
        }
        self.add.retain(|path| {
            if let Err(error) = paths.add(path.as_std_path(), RecursiveMode::NonRecursive) {
                warn!("Error watching path {path}: {error}");
                return false;
            }
            true
        });
        match paths.commit() {
            Ok(()) => WatchResult::Committed(self.add),
            Err(error) => {
                warn!("Error committing the watched paths: {error}");
                WatchResult::Failed(self.add)
            }
        }
    }
}

/// The event thread owns both alias updates and decisions about which
/// physical watches can be reused while the OS processes the previous batch.
#[derive(Default)]
struct PendingWatches {
    kind: WatcherKind,
    changes: WatchChanges,
    released: FxHashSet<Utf8PathBuf>,
    rejected: FxHashSet<Utf8PathBuf>,
}

impl PendingWatches {
    fn apply(
        &mut self,
        workspace: &impl WorkspaceWatcherBridge,
        instruction: WatcherInstruction,
    ) -> ControlFlow<()> {
        match instruction {
            WatcherInstruction::WatchFolders(paths) => {
                let (physical, unused) = workspace.register_watch_folders(paths);
                for path in physical {
                    self.released.remove(&path);
                    self.changes.add.insert(path);
                }
                for path in unused {
                    if workspace.is_watch_alias(&path) {
                        self.invalidate(workspace, path);
                    } else {
                        self.release(path);
                    }
                }
            }
            WatcherInstruction::UnwatchFolder(path) => {
                for unused in workspace.remove_watch_aliases(|logical| logical.starts_with(&path)) {
                    self.invalidate(workspace, unused);
                }
            }
            WatcherInstruction::UnwatchExactFolders(paths) => {
                for path in workspace.remove_watch_aliases(|logical| paths.contains(logical)) {
                    self.release(path);
                }
            }
            WatcherInstruction::ReindexFile(path) => Watcher::reindex_file(workspace, &path),
            WatcherInstruction::Stop => return ControlFlow::Break(()),
        }
        ControlFlow::Continue(())
    }

    // A deleted or replaced directory cannot reuse its old watch, even
    // when a scan has already found a new directory at the same path.
    fn invalidate(&mut self, workspace: &impl WorkspaceWatcherBridge, path: Utf8PathBuf) {
        self.changes.add.remove(&path);
        self.released.remove(&path);
        workspace.remove_watched_folder(&path);
        self.changes.remove.insert(path);
    }

    fn release(&mut self, path: Utf8PathBuf) {
        self.changes.add.remove(&path);
        self.released.insert(path);
    }

    fn take_changes(&mut self, workspace: &impl WorkspaceWatcherBridge) -> WatchChanges {
        for path in self.released.drain() {
            if workspace.remove_watched_folder(&path) {
                self.changes.remove.insert(path);
            }
        }
        let mut changes = std::mem::take(&mut self.changes);
        changes
            .add
            .retain(|path| !workspace.is_watching_folder(path));
        if self.kind == WatcherKind::Recommended
            && cfg!(any(
                target_os = "macos",
                target_os = "linux",
                target_os = "android"
            ))
        {
            changes.restore_shared_targets(workspace);
        }
        changes
    }

    fn acknowledge(&mut self, workspace: &impl WorkspaceWatcherBridge, result: WatchResult) {
        match result {
            WatchResult::Committed(added) => {
                for path in added {
                    // A queued deletion invalidates even a successful registration.
                    if self.rejected.contains(&path) {
                        // Polling may install a partial watch after reporting a read error.
                        self.changes.remove.insert(path);
                    } else if !self.changes.remove.contains(&path) {
                        workspace.insert_watched_folder(path);
                    }
                }
            }
            WatchResult::Failed(added) => {
                // FSEvents retains its path list even if restarting the stream failed.
                // Remove those paths before installing another batch.
                self.changes.remove.extend(workspace.take_watched_folders());
                self.changes.remove.extend(added);
            }
        }
        self.rejected.clear();
    }

    fn apply_queued(
        &mut self,
        workspace: &impl WorkspaceWatcherBridge,
        instructions: &Receiver<WatcherInstruction>,
    ) -> ControlFlow<()> {
        // Limit the batch so later instructions cannot starve events.
        instructions
            .try_iter()
            .take(instructions.len())
            .try_for_each(|instruction| self.apply(workspace, instruction))
    }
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
    kind: WatcherKind,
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
        // Bound the memory used by filesystem events during a scan.
        let (tx, rx) = bounded::<NotifyResult<NotifyEvent>>(128);

        info!(
            "Starting file watcher with kind \"{}\" with interval \"{}\"",
            watcher_configuration.watcher_kind, watcher_configuration.polling_interval
        );

        let watcher: Option<Box<dyn NotifyWatcher + Send>> =
            match &watcher_configuration.watcher_kind {
                WatcherKind::Polling => {
                    let watcher = PollWatcher::new(
                        move |event: NotifyResult<NotifyEvent>| {
                            // Polling continues after traversal errors such as symlink loops.
                            if let Err(error) = &event
                                && error.paths.is_empty()
                            {
                                warn!("Polling error: {error}");
                            } else {
                                let _ = tx.send(event);
                            }
                        },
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
            kind: watcher_configuration.watcher_kind,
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
        let Some(watcher) = self.watcher.as_mut() else {
            return;
        };
        // Inotify handles synchronous watch requests on the thread that sends events.
        // Keep draining the bounded event queue while a request waits for that thread.
        let notify_rx = std::mem::replace(&mut self.notify_rx, never());
        std::thread::scope(|scope| {
            let (tx, rx) = bounded::<WatchChanges>(1);
            let (completed, acknowledgements) = bounded(1);
            if let Err(error) = std::thread::Builder::new()
                .name("biome-watcher-backend".into())
                .spawn_scoped(scope, move || {
                    for changes in rx {
                        if completed.send(changes.apply(watcher.paths_mut())).is_err() {
                            break;
                        }
                    }
                })
            {
                error!("Could not start the watcher backend thread: {error}");
                return;
            }
            Self::process_events(
                workspace,
                self.kind.clone(),
                self.instruction_rx.clone(),
                notify_rx,
                tx,
                acknowledgements,
            );
        });
        workspace.notify_stopped();
    }

    fn process_events(
        workspace: &impl WorkspaceWatcherBridge,
        kind: WatcherKind,
        mut instructions: Receiver<WatcherInstruction>,
        events: Receiver<NotifyResult<NotifyEvent>>,
        changes: Sender<WatchChanges>,
        completed: Receiver<WatchResult>,
    ) {
        let mut pending = PendingWatches {
            kind,
            ..Default::default()
        };
        let mut busy = false;
        let mut stopping = false;
        loop {
            let mut notification = None;
            let mut acknowledgement = None;
            crossbeam::channel::select_biased! {
                recv(completed) -> added => {
                    let Ok(added) = added else {
                        workspace.take_watched_folders();
                        break;
                    };
                    acknowledgement = Some(added);
                    busy = false;
                },
                recv(events) -> event => {
                    let Ok(event) = event else {
                        warn!("Watcher stopped unexpectedly");
                        workspace.take_watched_folders();
                        break;
                    };
                    notification = Some(event);
                },
                recv(instructions) -> instruction => {
                    stopping = match instruction {
                        Ok(instruction) => pending.apply(workspace, instruction).is_break(),
                        Err(_) => true,
                    };
                }
            }
            // PollWatcher reports rejected paths through its event handler before
            // returning success. Check events queued before publishing the batch.
            let queued = if acknowledgement.is_some() {
                events.len()
            } else {
                0
            };
            for event in notification
                .into_iter()
                .chain(events.try_iter().take(queued))
            {
                let event = match event {
                    Ok(event) => event,
                    Err(error) => {
                        warn!("Watcher error: {error}");
                        if error.paths.is_empty() {
                            workspace.take_watched_folders();
                            return;
                        }
                        if busy || acknowledgement.is_some() {
                            pending.rejected.extend(
                                error
                                    .paths
                                    .into_iter()
                                    .filter_map(|path| Utf8PathBuf::from_path_buf(path).ok()),
                            );
                        }
                        continue;
                    }
                };
                // The previous event may have queued a retarget or a removal.
                if !stopping {
                    stopping = pending.apply_queued(workspace, &instructions).is_break();
                }
                if !stopping {
                    for diagnostic in Self::handle_notify_event(workspace, event) {
                        error!("{}", PrintDescription(&diagnostic));
                    }
                }
            }
            if !stopping {
                stopping = pending.apply_queued(workspace, &instructions).is_break();
            }
            if let Some(added) = acknowledgement {
                pending.acknowledge(workspace, added);
            }
            if !busy {
                let batch = pending.take_changes(workspace);
                if !batch.is_empty() {
                    if changes.send(batch).is_err() {
                        workspace.take_watched_folders();
                        break;
                    }
                    busy = true;
                }
            }
            if stopping {
                if !busy {
                    break;
                }
                // Drain the bounded event queue until the last OS request finishes.
                instructions = never();
            }
        }
        debug!("stop");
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
