//! Scanner for crawling the file system and indexing documents within projects.
//!
//! In addition to scanning and indexing, the scanner also has a
//! [`watcher`](watcher::Watcher) that can watch scanned folders to keep the
//! index in sync with the filesystem.
//!
//! ## Scanner behaviour
//!
//! An initial project scan runs as an epoch. Database setters must not interrupt
//! it with [`salsa::Cancelled::PendingWrite`].
//!
//! The workspace starts the scan with
//! [`DbState::scan_session`](crate::db::DbState::scan_session), which runs it
//! in four phases:
//!
//! 1. The ignore-file phase discovers ignore files and publishes their matchers.
//! 2. The setup phase reads configuration files and manifests using those matchers.
//! 3. The files phase indexes again the files that the setup phase deferred,
//!    then the other files and their dependencies.
//! 4. The deferred files phase indexes again the files that the files phase
//!    deferred.
//!
//! When the LSP owns the database, the scanner works on a view that can't run
//! Salsa setters. The view records the changes that need setters, and the
//! session publishes them at the end of each phase. Regular writes wait until
//! the session ends, while reads continue.
//!
//! The view can't change the inputs that a file already has. When the content
//! of such a file changed, the setup and files phases defer the file, and the
//! next phase indexes it again with the published content. The other files
//! read the manifests and the JSON files that the resolver reads, so the files
//! phase indexes the files that the setup phase deferred first, and never
//! defers manifests and JSON files itself. The files that the deferred files
//! phase defers are published when the scan ends, and their next indexing
//! updates their services.
//!
//! Watcher-driven updates run outside the scan. If a setter interrupts file
//! indexing, the scanner retries that file instead of restarting a project
//! scan.
//!
//! A file changed during traversal may leave the completed index temporarily
//! stale. A subsequent watcher update indexes the latest file state. This is
//! an intended limitation, because:
//! - Dependencies rarely change during a scan phase
//! - Files opened by the editor still fire `changeFile`, so they are indexed again.
//!
//! A possible desynchronization is negligible.

mod watcher;
mod workspace_bridges;

#[cfg(test)]
mod test_utils;

use crate::diagnostics::Panic;
use crate::module_graph::ModuleDependencies;
use crate::projects::ProjectKey;
use crate::workspace::{ScanProjectResult, ServiceNotification, WorkspaceError};
use biome_diagnostics::serde::Diagnostic;
use biome_diagnostics::{Diagnostic as _, DiagnosticExt, Error, Severity};
use biome_fs::{
    BiomePath, FileSystem, PathInterner, PathKind, TraversalContext, TraversalScope, normalize_path,
};
use camino::{Utf8Path, Utf8PathBuf};
use crossbeam::channel::{Receiver, Sender, unbounded};
use papaya::{HashMap, HashSet, HashSetRef, LocalGuard, Operation};
use parking_lot::{Condvar, Mutex};
use rayon::Scope;
use rustc_hash::{FxHashMap, FxHashSet};
use std::hash::RandomState;
use std::mem;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
#[cfg(not(target_family = "wasm"))]
use std::thread;
use std::time::Duration;
use tracing::instrument;

pub use watcher::{Watcher, WatcherInstruction, WatcherKind, WatcherOptions, watcher_options};
pub(crate) use workspace_bridges::{
    ScannerWatcherBridge, WorkspaceScannerBridge, WorkspaceWatcherBridge,
};

pub(crate) struct ScanOptions {
    /// The kind of scan to perform (targeted, project, etc.).
    pub scan_kind: ScanKind,

    /// Forces scanning of the folder, even if it is already being watched.
    pub force: bool,

    /// Whether diagnostics should be reported for scanned files.
    ///
    /// If `false`, only diagnostics related to Biome configuration files are
    /// reported.
    pub verbose: bool,

    /// Whether the scan should watch every folder it traverses.
    ///
    /// Referenced-files scans watch only folders containing indexed
    /// dependencies.
    pub watch: bool,
}

impl ScanOptions {
    /// Returns whether the scan watches the folders that it traverses, with
    /// the VCS ignore files of the project.
    fn watches_traversed_folders(&self) -> bool {
        self.watch && self.scan_kind.watches_traversed_folders()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ScanFolderKind {
    Project,
    IgnoreFiles,
}

pub(crate) struct ScanResult {
    /// Diagnostics reported while scanning the project.
    ///
    /// If [`ScanOptions::verbose`] is `false`, only diagnostics related to
    /// Biome configuration files are reported.
    pub diagnostics: Vec<Diagnostic>,

    /// Duration of the full scan.
    pub duration: Duration,

    /// List of nested configuration files found inside the project.
    ///
    /// The root configuration is not included in this.
    pub configuration_files: Vec<BiomePath>,
}

/// The reason a traversal considers a path for indexing.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IndexRequestKind {
    /// There is an explicit request for the path to be indexed, due to being
    /// included in the configuration.
    Explicit(IndexTrigger),

    /// The file is being indexed because it is a dependency of one or more
    /// files that were explicitly indexed.
    Dependency(IndexTrigger),

    /// Ignore files are being discovered before a scan uses their matchers.
    IgnoreFileDiscovery,
}

impl IndexRequestKind {
    pub fn trigger(self) -> IndexTrigger {
        match self {
            Self::Explicit(trigger) | Self::Dependency(trigger) => trigger,
            Self::IgnoreFileDiscovery => IndexTrigger::Update,
        }
    }
}

/// Indicates what triggered the index request.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IndexTrigger {
    /// The file is being indexed as part of an initial scanner run.
    InitialScan,

    /// The file is being (re-)indexed as part of an update, either by client
    /// request or a watcher update.
    Update,
}

pub(crate) struct Scanner {
    /// Open projects that have been scanned.
    projects: HashMap<ProjectKey, ScannedProject>,

    /// The scans of each open project, from the start of its first scan.
    scan_trackers: HashMap<ProjectKey, Arc<ScanTracker>>,

    /// All the physical folders that are being watched by the watcher.
    watched_folders: HashSet<Utf8PathBuf>,

    /// Projects physical watcher roots back to every logical path alias.
    watch_aliases: Mutex<FxHashMap<Utf8PathBuf, FxHashSet<Utf8PathBuf>>>,

    /// The physical target of every symbolic link registered as a logical watch folder.
    ///
    /// Locked only while [`Self::watch_aliases`] is locked. A link that resolves to a new target
    /// was retargeted, so the aliases derived through its previous target are stale.
    watched_symlink_targets: Mutex<FxHashMap<Utf8PathBuf, Utf8PathBuf>>,

    /// The logical folders watched for the VCS ignore files and the plugins of each project.
    ///
    /// These folders can be outside the project folder, so they are released separately when the
    /// project is unloaded.
    additional_watch_folders: Mutex<FxHashMap<ProjectKey, FxHashSet<Utf8PathBuf>>>,

    /// Channel sender for instructions to the [`Watcher`].
    watcher_tx: Sender<WatcherInstruction>,
}

#[derive(Clone)]
struct ScannedProject {
    /// The folder of the project.
    path: Utf8PathBuf,

    /// The widest kind among the scans of the project since it opened, unless
    /// a watched scan followed a wider scan that wasn't watched.
    scan_kind: ScanKind,

    /// Whether the scan of [`Self::scan_kind`] is watched.
    watched: bool,
}

impl ScannedProject {
    /// Returns whether the watcher covers every folder that the scan of the
    /// project traversed, so that it keeps the whole index up to date.
    fn watches_traversed_folders(&self) -> bool {
        self.watched && self.scan_kind.watches_traversed_folders()
    }
}

impl Scanner {
    /// Creates an instance of the scanner.
    pub fn new(watcher_tx: Sender<WatcherInstruction>) -> Self {
        Self {
            projects: Default::default(),
            scan_trackers: Default::default(),
            watched_folders: Default::default(),
            watch_aliases: Default::default(),
            watched_symlink_targets: Default::default(),
            additional_watch_folders: Default::default(),
            watcher_tx,
        }
    }

    /// Returns the [`ScanKind`] for the project with the given `project_key`,
    /// if any.
    #[inline]
    pub fn get_scan_kind_for_project(&self, project_key: ProjectKey) -> Option<ScanKind> {
        self.projects
            .pin()
            .get(&project_key)
            .map(|project| project.scan_kind.clone_without_targeting_info())
    }

    /// Marks a scan of the project as running until the returned guard is
    /// dropped, including when the scan fails or panics.
    ///
    /// The first of concurrent scans of the project resets the counts of
    /// [`Self::scan_progress()`], so that they describe the scans that run.
    pub(crate) fn start_scan(&self, project_key: ProjectKey) -> RunningScan {
        let tracker = self
            .scan_trackers
            .pin()
            .get_or_insert_with(project_key, Default::default)
            .clone();
        {
            let mut running = tracker.running.lock();
            if *running == 0 {
                tracker.found.store(0, Ordering::Relaxed);
                tracker.indexed.store(0, Ordering::Relaxed);
            }
            *running += 1;
        }
        RunningScan { tracker }
    }

    /// Returns the progress of the latest scans of the project, or `None` if
    /// no scan of the project started since it opened.
    pub fn scan_progress(&self, project_key: ProjectKey) -> Option<ScanProgress> {
        let tracker = self.scan_trackers.pin().get(&project_key).cloned()?;
        // The counts are read under the lock, so that they are final when the
        // progress says that no scan runs.
        let running = tracker.running.lock();
        Some(ScanProgress {
            running: *running > 0,
            found: tracker.found.load(Ordering::Relaxed),
            indexed: tracker.indexed.load(Ordering::Relaxed),
        })
    }

    /// Blocks until no scan of the project runs, or until `timeout` passes.
    pub fn wait_for_scan(&self, project_key: ProjectKey, timeout: Duration) -> ScanWait {
        let Some(tracker) = self.scan_trackers.pin().get(&project_key).cloned() else {
            return ScanWait::NotRunning;
        };
        let mut running = tracker.running.lock();
        if *running == 0 {
            return ScanWait::NotRunning;
        }
        let result = tracker
            .finished
            .wait_while_for(&mut running, |running| *running > 0, timeout);
        if result.timed_out() {
            ScanWait::TimedOut
        } else {
            ScanWait::Finished
        }
    }

    /// Runs the setup phase of the scan of the project `project_key`: reads
    /// its configuration files, manifests and ignore files.
    ///
    /// Returns `None` when the project is watched and `scan_options` doesn't
    /// force the scan, because the watcher keeps the index up to date.
    /// Otherwise, publish the changes of `workspace`, then pass the result to
    /// [`Self::finish_project_scan()`], with the paths of the files that the
    /// setup phase deferred.
    pub(crate) fn set_up_project_scan<W: WorkspaceScannerBridge>(
        &self,
        workspace: &W,
        project_key: ProjectKey,
        scan_options: ScanOptions,
    ) -> Result<Option<ProjectScan>, WorkspaceError> {
        let project_path = workspace
            .get_project_path(project_key)
            .ok_or_else(WorkspaceError::no_project)?;

        if !scan_options.force && self.is_project_watched(project_key, &project_path) {
            return Ok(None);
        }

        let additional_ignore_roots = self.targeted_vcs_ignore_roots(
            workspace,
            project_key,
            &project_path,
            &scan_options.scan_kind,
        );
        let setup = self.set_up_scan(
            workspace,
            project_key,
            &project_path,
            IndexTrigger::InitialScan,
            &scan_options,
            &additional_ignore_roots,
        );
        Ok(Some(ProjectScan {
            project_key,
            project_path,
            scan_options,
            setup,
        }))
    }

    fn targeted_vcs_ignore_roots<W: WorkspaceScannerBridge>(
        &self,
        workspace: &W,
        project_key: ProjectKey,
        project_path: &Utf8Path,
        scan_kind: &ScanKind,
    ) -> Vec<Utf8PathBuf> {
        let Some((target_paths, _)) = scan_kind.targets() else {
            return Vec::new();
        };
        let Some(vcs_root) = workspace.get_vcs_root(project_key) else {
            return Vec::new();
        };

        let mut roots = FxHashSet::default();
        for target_path in target_paths {
            if target_path.starts_with(project_path) || !target_path.starts_with(&vcs_root) {
                continue;
            }
            let Ok(relative) = target_path.as_path().strip_prefix(&vcs_root) else {
                continue;
            };
            let root = relative.components().next().map_or_else(
                || vcs_root.clone(),
                |component| vcs_root.join(component.as_str()),
            );
            if workspace.fs().path_is_dir(&root) {
                roots.insert(root);
            }
        }

        let mut roots: Vec<_> = roots.into_iter().collect();
        roots.sort_unstable();
        roots
    }

    /// Runs the files phase of `scan`: indexes again the files that the setup
    /// phase deferred, at `deferred_paths`, then the other files of the
    /// project and their dependencies.
    ///
    /// If [`ScanOptions::watch`] is `true`, the scan watches every folder it
    /// traverses. Referenced-files scans instead watch only folders containing
    /// indexed dependencies.
    pub(crate) fn finish_project_scan<W: WorkspaceScannerBridge>(
        &self,
        workspace: &W,
        scan: ProjectScan,
        deferred_paths: Vec<Utf8PathBuf>,
    ) -> ScanProjectResult {
        let ProjectScan {
            project_key,
            project_path,
            scan_options,
            mut setup,
        } = scan;
        setup.deferred_paths = deferred_paths;
        let result = self.scan_files(
            workspace,
            project_key,
            &project_path,
            IndexTrigger::InitialScan,
            &scan_options,
            setup,
        );

        let scanned_project = ScannedProject {
            path: project_path,
            scan_kind: scan_options.scan_kind.clone_without_targeting_info(),
            watched: scan_options.watch,
        };
        // A narrower scan still indexes, but the project keeps the wider scan
        // kind until it closes, because another client of the project can rely
        // on the wider index. The wider entry is kept whole: its `watched` flag
        // describes the folders that its own kind traverses.
        //
        // A wider scan that isn't watched comes from a client that ends with
        // its scan, such as the CLI, so no client relies on it staying up to
        // date, and a narrower watched scan replaces it.
        self.projects
            .pin()
            .compute(project_key, |entry| match entry {
                Some((_, project))
                    if project.scan_kind > scanned_project.scan_kind
                        && (project.watched || !scanned_project.watched) =>
                {
                    Operation::Abort(())
                }
                _ => Operation::Insert(scanned_project.clone()),
            });

        workspace.notify(ServiceNotification::IndexUpdated);

        ScanProjectResult {
            diagnostics: result.diagnostics,
            duration: result.duration,
            configuration_files: result.configuration_files,
        }
    }

    /// Indexes the folder with given `path` within the project with the given
    /// `project_key`.
    ///
    /// The project must already have been scanned using
    /// [`Self::finish_project_scan()`]. The folder will be scanned with the
    /// same scan kind as the project.
    pub fn index_folder<W: WorkspaceScannerBridge>(
        &self,
        workspace: &W,
        project_key: ProjectKey,
        path: &Utf8Path,
    ) -> Result<Vec<Diagnostic>, WorkspaceError> {
        let (scan_kind, watch) = self
            .projects
            .pin()
            .get(&project_key)
            .map(|project| {
                (
                    project.scan_kind.clone_without_targeting_info(),
                    project.watched,
                )
            })
            .ok_or_else(WorkspaceError::no_project)?;

        let scan_options = ScanOptions {
            scan_kind,
            force: true,
            verbose: false,
            watch,
        };

        let result = self.scan(
            workspace,
            project_key,
            path,
            IndexTrigger::Update,
            &scan_options,
        );

        // No need to notify after this scan, because the individual file
        // updates will already trigger notifications.
        Ok(result.diagnostics)
    }

    /// Loads ignore matchers before the setup phase of a project scan.
    ///
    /// Returns diagnostics from discovery and the time spent loading the matchers.
    pub(crate) fn prepare_project_ignore_files<W: WorkspaceScannerBridge>(
        &self,
        workspace: &W,
        project_key: ProjectKey,
        scan_options: &ScanOptions,
    ) -> Result<(Vec<Diagnostic>, Duration), WorkspaceError> {
        let start = web_time::Instant::now();
        let project_path = workspace
            .get_project_path(project_key)
            .ok_or_else(WorkspaceError::no_project)?;
        if scan_options.scan_kind.is_none()
            || (!scan_options.force && self.is_project_watched(project_key, &project_path))
            || workspace.get_vcs_root(project_key).is_none()
        {
            return Ok((Vec::new(), start.elapsed()));
        }

        if scan_options.watches_traversed_folders() {
            self.watch_project_vcs_paths(workspace, project_key);
        }

        let additional_ignore_roots = self.targeted_vcs_ignore_roots(
            workspace,
            project_key,
            &project_path,
            &scan_options.scan_kind,
        );
        let mut diagnostics = Vec::new();
        for path in std::iter::once(&project_path).chain(&additional_ignore_roots) {
            let (ignore_paths, discovery_diagnostics) = self.discover_ignore_files(
                workspace,
                project_key,
                path,
                IndexTrigger::InitialScan,
                scan_options,
            );
            diagnostics.extend(discovery_diagnostics);
            // A failed update keeps the last usable matchers of `path`, so the rest of the
            // project is still indexed. The error is reported like any other scan diagnostic.
            if let Err(error) =
                workspace.update_project_ignore_files(project_key, path, &ignore_paths)
            {
                let diagnostic = Diagnostic::new(error);
                if DiagnosticsCollector::new(scan_options.verbose).should_collect(&diagnostic) {
                    diagnostics.push(diagnostic);
                }
            }
        }
        Ok((diagnostics, start.elapsed()))
    }

    /// Refreshes ignore matchers before rescanning a folder after an ignore-file event.
    pub fn refresh_ignore_files<W: WorkspaceScannerBridge>(
        &self,
        workspace: &W,
        project_key: ProjectKey,
        path: &Utf8Path,
    ) -> Result<Vec<Diagnostic>, WorkspaceError> {
        if workspace.get_vcs_root(project_key).is_none() {
            return Ok(Vec::new());
        }
        let scan_kind = self
            .get_scan_kind_for_project(project_key)
            .ok_or_else(WorkspaceError::no_project)?;
        let scan_options = ScanOptions {
            scan_kind,
            force: true,
            verbose: false,
            watch: false,
        };
        let (ignore_paths, diagnostics) = self.discover_ignore_files(
            workspace,
            project_key,
            path,
            IndexTrigger::Update,
            &scan_options,
        );
        workspace.update_project_ignore_files(project_key, path, &ignore_paths)?;
        Ok(diagnostics)
    }

    fn discover_ignore_files<W: WorkspaceScannerBridge>(
        &self,
        workspace: &W,
        project_key: ProjectKey,
        path: &Utf8Path,
        trigger: IndexTrigger,
        scan_options: &ScanOptions,
    ) -> (Vec<BiomePath>, Vec<Diagnostic>) {
        let (mut ignore_paths, diagnostics) = self.run_scan_phase(
            workspace,
            project_key,
            trigger,
            IndexRequestKind::IgnoreFileDiscovery,
            scan_options,
            |ctx| {
                workspace
                    .fs()
                    .traversal(Box::new(|scope: &dyn TraversalScope| {
                        scope.evaluate(ctx, path.to_path_buf());
                    }));
                ctx.evaluated_paths
                    .pin()
                    .iter()
                    .filter(|path| path.is_ignore())
                    .cloned()
                    .collect::<Vec<_>>()
            },
        );
        ignore_paths.sort_unstable();
        (ignore_paths, diagnostics)
    }

    pub fn index_dependencies<W: WorkspaceScannerBridge>(
        &self,
        workspace: &W,
        project_key: ProjectKey,
        project_path: &Utf8Path,
        dependencies: ModuleDependencies,
        trigger: IndexTrigger,
    ) -> Result<Vec<Diagnostic>, WorkspaceError> {
        self.index_with_context(workspace, project_key, trigger, true, |ctx| {
            scan_dependencies(project_path, dependencies, ctx).1
        })
    }

    /// Indexes the files at `paths` in parallel, and then the dependencies
    /// that they make reachable.
    ///
    /// Use this for files that a project scan accepted already, such as the
    /// files that it couldn't update. The folders of the dependencies are
    /// watched only when `watch` is set.
    pub(crate) fn index_files<W: WorkspaceScannerBridge>(
        &self,
        workspace: &W,
        project_key: ProjectKey,
        project_path: &Utf8Path,
        paths: Vec<Utf8PathBuf>,
        trigger: IndexTrigger,
        watch: bool,
    ) -> Result<Vec<Diagnostic>, WorkspaceError> {
        self.index_with_context(workspace, project_key, trigger, watch, |ctx| {
            ctx.index_files_in_parallel(paths);
            let dependencies = mem::take(&mut ctx.dependencies)
                .into_inner()
                .into_iter()
                .collect();
            scan_dependencies(project_path, dependencies, ctx).1
        })
    }

    /// Runs `index` with the context of a scan of the project, and returns the
    /// diagnostics it reported. The folders that `index` returns are watched
    /// when `watch` is set.
    fn index_with_context<'a, W: WorkspaceScannerBridge>(
        &self,
        workspace: &'a W,
        project_key: ProjectKey,
        trigger: IndexTrigger,
        watch: bool,
        index: impl FnOnce(&mut ScanContext<'a, W>) -> FxHashSet<Utf8PathBuf>,
    ) -> Result<Vec<Diagnostic>, WorkspaceError> {
        let scan_kind = self
            .get_scan_kind_for_project(project_key)
            .ok_or_else(WorkspaceError::no_project)?;
        let scan_options = ScanOptions {
            scan_kind,
            force: false,
            verbose: false,
            watch,
        };
        let (folders_to_watch, diagnostics) = self.run_scan_phase(
            workspace,
            project_key,
            trigger,
            IndexRequestKind::Explicit(trigger),
            &scan_options,
            index,
        );
        if watch {
            self.watch_folders(workspace.fs(), folders_to_watch);
        }
        Ok(diagnostics)
    }

    /// Runs `phase` with a new scan context. Returns the result of `phase` and
    /// the diagnostics it reported.
    fn run_scan_phase<'a, W: WorkspaceScannerBridge, R>(
        &self,
        workspace: &'a W,
        project_key: ProjectKey,
        trigger: IndexTrigger,
        request_kind: IndexRequestKind,
        scan_options: &ScanOptions,
        phase: impl FnOnce(&mut ScanContext<'a, W>) -> R,
    ) -> (R, Vec<Diagnostic>) {
        let (interner, _path_receiver) = PathInterner::new();
        let (diagnostics_sender, diagnostics_receiver) = unbounded();
        let collector = DiagnosticsCollector::new(scan_options.verbose);

        // The traversal context is scoped to ensure all the channels it
        // contains are properly closed once the phase finishes.
        let mut ctx = ScanContext {
            workspace,
            project_key,
            interner,
            diagnostics_sender,
            evaluated_paths: Default::default(),
            scan_kind: scan_options.scan_kind.clone(),
            trigger,
            request_kind,
            watch_traversed_folders: scan_options.watches_traversed_folders(),
            dependencies: Default::default(),
            // Only a project scan indexes with this trigger.
            tracker: (trigger == IndexTrigger::InitialScan)
                .then(|| self.scan_trackers.pin().get(&project_key).cloned())
                .flatten(),
        };

        #[cfg(not(target_family = "wasm"))]
        let result = thread::scope(|scope| {
            let handler = thread::Builder::new()
                .name("biome::scanner".to_string())
                .spawn_scoped(scope, || collector.run(diagnostics_receiver))
                .expect("failed to spawn scanner thread");

            let result = phase(&mut ctx);

            // Make sure the diagnostics sender is dropped.
            drop(ctx);

            // Wait for the collector thread to finish.
            (result, handler.join().unwrap())
        });

        // WASM can't spawn threads, so the phase and the collector run on the
        // current thread.
        #[cfg(target_family = "wasm")]
        let result = {
            let result = phase(&mut ctx);

            // Close the diagnostics channel before collecting to avoid a deadlock on WASM.
            drop(ctx);
            (result, collector.run(diagnostics_receiver))
        };

        result
    }

    /// Updates the index of the file with the given `path`.
    ///
    /// This is done through an instruction instead of calling
    /// [`WorkspaceScannerBridge::index_file()`] directly to ensure it is only
    /// done if the watcher is active.
    pub fn reindex_file(&self, path: Utf8PathBuf) {
        let _ = self.watcher_tx.send(WatcherInstruction::ReindexFile(path));
    }

    /// Returns whether the given logical folder is watched.
    ///
    /// Passing the path to a file always returns `false`.
    fn is_watched(&self, path: &Utf8Path) -> bool {
        let aliases = self.watch_aliases.lock();
        aliases.iter().any(|(physical_path, logical_paths)| {
            logical_paths.contains(path) && self.watched_folders.pin().contains(physical_path)
        })
    }

    /// Returns whether the project was scanned with a watcher that still watches its folder,
    /// and every folder that the scan traversed.
    ///
    /// A folder can also be watched for the ignore files of another project, or for a dependency
    /// that it holds, so a watched folder alone doesn't mean that the watcher keeps the index of
    /// the project up to date.
    fn is_project_watched(&self, project_key: ProjectKey, project_path: &Utf8Path) -> bool {
        self.projects
            .pin()
            .get(&project_key)
            .is_some_and(ScannedProject::watches_traversed_folders)
            && self.is_watched(project_path)
    }

    /// Registers logical folders and asks the watcher to watch their physical locations.
    ///
    /// Physical folders that lose their last alias because a symbolic link now resolves to a new
    /// target are unwatched.
    fn watch_folders(&self, fs: &dyn FileSystem, folders: FxHashSet<Utf8PathBuf>) {
        if folders.is_empty() {
            return;
        }

        let mut folders: Vec<_> = folders.into_iter().collect();
        folders.sort_by_key(|path| path.components().count());

        let (physical_folders, unused_folders) = {
            let mut aliases = self.watch_aliases.lock();
            let mut symlink_targets = self.watched_symlink_targets.lock();
            let mut physical_folders = FxHashSet::default();
            let mut unused_folders = FxHashSet::default();

            for logical_path in folders {
                let is_symlink = fs.path_is_symlink(&logical_path);
                let physical_path = physical_watch_path(fs, &logical_path, is_symlink, &aliases);
                if is_symlink
                    && symlink_targets
                        .insert(logical_path.clone(), physical_path.clone())
                        .is_some_and(|previous_target| previous_target != physical_path)
                {
                    remove_retargeted_aliases(
                        &mut aliases,
                        &logical_path,
                        &physical_path,
                        &mut unused_folders,
                    );
                }
                let mut logical_paths = logical_watch_paths(&physical_path, &aliases);
                logical_paths.insert(logical_path);
                aliases
                    .entry(physical_path.clone())
                    .or_default()
                    .extend(logical_paths);
                physical_folders.insert(physical_path);
            }

            unused_folders.retain(|physical_path| !aliases.contains_key(physical_path));
            (physical_folders, unused_folders)
        };

        let _ = self
            .watcher_tx
            .try_send(WatcherInstruction::WatchFolders(physical_folders));
        self.unwatch_unused_folders(unused_folders);
    }

    /// Asks the watcher to unwatch physical folders that no longer have a logical alias.
    fn unwatch_unused_folders(&self, physical_folders: FxHashSet<Utf8PathBuf>) {
        if !physical_folders.is_empty() {
            let _ = self
                .watcher_tx
                .try_send(WatcherInstruction::UnwatchUnusedFolders(physical_folders));
        }
    }

    /// Projects a physical watcher event to every registered logical alias.
    fn logical_paths_for_watcher_event(&self, path: &Utf8Path) -> Vec<Utf8PathBuf> {
        let aliases = self.watch_aliases.lock();
        let mut paths: Vec<_> = aliases
            .iter()
            .flat_map(|(root, logical_paths)| {
                path.strip_prefix(root)
                    .ok()
                    .into_iter()
                    .flat_map(move |relative_path| {
                        logical_paths
                            .iter()
                            .map(move |logical_path| logical_path.join(relative_path))
                    })
            })
            .collect();
        if paths.is_empty() {
            return vec![path.to_path_buf()];
        }
        paths.sort();
        paths.dedup();
        paths
    }

    /// Informs the workspace the given physical folder is watched.
    ///
    /// Returns `true` if the folder was not yet watched, `false` otherwise.
    fn insert_watched_folder(&self, path: Utf8PathBuf) -> bool {
        self.watched_folders.pin().insert(path)
    }

    /// Stops tracking the physical folder `path` as watched when no logical alias maps to it.
    ///
    /// Returns `true` if the folder was watched and must be unwatched, `false` otherwise.
    fn remove_unused_watched_folder(&self, path: &Utf8Path) -> bool {
        // Holding the alias lock orders this check after any registration of a new alias.
        let aliases = self.watch_aliases.lock();
        !aliases.contains_key(path) && self.watched_folders.pin().remove(path)
    }

    /// Removes the logical aliases `logical_paths` and unwatches physical folders left without
    /// an alias.
    ///
    /// Unlike [`Self::remove_watch_aliases()`], aliases below `logical_paths` are kept.
    fn remove_exact_watch_aliases(&self, logical_paths: &FxHashSet<Utf8PathBuf>) {
        if logical_paths.is_empty() {
            return;
        }
        let unused_folders = {
            let mut aliases = self.watch_aliases.lock();
            let mut unused_folders = FxHashSet::default();
            aliases.retain(|physical_path, aliases_of_folder| {
                aliases_of_folder.retain(|logical_path| !logical_paths.contains(logical_path));
                if aliases_of_folder.is_empty() {
                    unused_folders.insert(physical_path.clone());
                    false
                } else {
                    true
                }
            });
            self.watched_symlink_targets
                .lock()
                .retain(|logical_path, _| !logical_paths.contains(logical_path));
            unused_folders
        };
        self.unwatch_unused_folders(unused_folders);
    }

    /// Removes logical aliases under `path` and unwatches unused physical folders.
    ///
    /// Additional folders that a project uses outside of its own folder are kept, because `path`
    /// can be the folder of another project that is closing.
    fn remove_watch_aliases(&self, path: &Utf8Path, mut callback: impl FnMut(&Utf8Path)) {
        let unused_physical_paths = {
            let additional_folders = self.additional_watch_folders.lock();
            let projects = self.projects.pin();
            let is_used_from_outside = |logical_path: &Utf8PathBuf| {
                additional_folders.iter().any(|(project_key, folders)| {
                    folders.contains(logical_path)
                        && !projects
                            .get(project_key)
                            .is_some_and(|project| logical_path.starts_with(&project.path))
                })
            };
            let mut aliases = self.watch_aliases.lock();
            self.watched_symlink_targets
                .lock()
                .retain(|logical_path, _| !logical_path.starts_with(path));
            let mut unused_physical_paths = Vec::new();
            aliases.retain(|physical_path, logical_paths| {
                logical_paths.retain(|logical_path| {
                    !logical_path.starts_with(path) || is_used_from_outside(logical_path)
                });
                if logical_paths.is_empty() {
                    unused_physical_paths.push(physical_path.clone());
                    false
                } else {
                    true
                }
            });
            unused_physical_paths
        };

        for physical_path in unused_physical_paths {
            if self.watched_folders.pin().remove(&physical_path) {
                callback(&physical_path);
            }
        }
    }

    fn watch_project_vcs_paths<W: WorkspaceScannerBridge>(
        &self,
        workspace: &W,
        project_key: ProjectKey,
    ) {
        let folders: FxHashSet<_> = workspace
            .get_vcs_watch_paths(project_key)
            .into_iter()
            .filter_map(|path| path.parent().map(Utf8Path::to_path_buf))
            .collect();
        self.watch_additional_folders(workspace.fs(), project_key, folders);
    }

    /// Watches the folders of `source_paths`, the files that the plugins of a project depend on.
    ///
    /// The closest existing parent is watched instead of a missing folder, so that the watcher
    /// reports when the folder is created. The parents of symbolic links are watched too, so that
    /// it reports when a link gets a new target.
    #[cfg(feature = "plugins")]
    pub(crate) fn watch_plugin_folders(
        &self,
        fs: &dyn FileSystem,
        project_key: ProjectKey,
        source_paths: &FxHashSet<Utf8PathBuf>,
    ) {
        let folders = source_paths
            .iter()
            .flat_map(|path| {
                let folder = path
                    .ancestors()
                    .skip(1)
                    .find(|folder| fs.path_is_dir(folder));
                let link_parents = path
                    .ancestors()
                    .filter(|ancestor| fs.path_is_symlink(ancestor))
                    .filter_map(Utf8Path::parent);
                folder.into_iter().chain(link_parents)
            })
            // Some systems report the changes of the whole disk when its root is watched.
            .filter(|folder| folder.parent().is_some())
            .map(Utf8Path::to_path_buf)
            .collect();
        self.watch_additional_folders(fs, project_key, folders);
    }

    /// Forgets that the additional folders of a project matched by `is_changed` are watched, so
    /// that watching them again takes effect.
    ///
    /// The operating system can stop watching a folder when the folder is removed or moved, even
    /// if another folder takes its place.
    #[cfg(feature = "plugins")]
    pub(crate) fn forget_additional_watched_folders(
        &self,
        project_key: ProjectKey,
        is_changed: impl Fn(&Utf8Path) -> bool,
    ) {
        let additional_folders = self.additional_watch_folders.lock();
        let Some(folders) = additional_folders.get(&project_key) else {
            return;
        };
        let aliases = self.watch_aliases.lock();
        for (physical_path, logical_paths) in aliases.iter() {
            if is_changed(physical_path) && !logical_paths.is_disjoint(folders) {
                self.watched_folders.pin().remove(physical_path);
            }
        }
    }

    fn watch_additional_folders(
        &self,
        fs: &dyn FileSystem,
        project_key: ProjectKey,
        folders: FxHashSet<Utf8PathBuf>,
    ) {
        self.additional_watch_folders
            .lock()
            .entry(project_key)
            .or_default()
            .extend(folders.iter().cloned());
        self.watch_folders(fs, folders);
    }

    /// Performs a file system scan and indexes all supported documents that
    /// qualify for the given `scan_kind`.
    #[instrument(level = "debug", skip(self, workspace, scan_options))]
    fn scan<W: WorkspaceScannerBridge>(
        &self,
        workspace: &W,
        project_key: ProjectKey,
        folder: &Utf8Path,
        trigger: IndexTrigger,
        scan_options: &ScanOptions,
    ) -> ScanResult {
        if scan_options.watches_traversed_folders() {
            self.watch_project_vcs_paths(workspace, project_key);
        }
        let setup = self.set_up_scan(workspace, project_key, folder, trigger, scan_options, &[]);
        self.scan_files(workspace, project_key, folder, trigger, scan_options, setup)
    }

    /// Runs the setup phase of a scan of `folder`: finds its files and reads
    /// its configuration files, manifests and ignore files.
    fn set_up_scan<W: WorkspaceScannerBridge>(
        &self,
        workspace: &W,
        project_key: ProjectKey,
        folder: &Utf8Path,
        trigger: IndexTrigger,
        scan_options: &ScanOptions,
        additional_ignore_roots: &[Utf8PathBuf],
    ) -> ScanSetupResult {
        let ((folder_result, dependencies), diagnostics) = self.run_scan_phase(
            workspace,
            project_key,
            trigger,
            IndexRequestKind::Explicit(trigger),
            scan_options,
            |ctx| {
                let folder_result = self.scan_folder(folder, ctx, ScanFolderKind::Project);
                for ignore_root in additional_ignore_roots {
                    self.scan_folder(ignore_root, ctx, ScanFolderKind::IgnoreFiles);
                }
                let dependencies = mem::take(&mut ctx.dependencies).into_inner();
                (folder_result, dependencies)
            },
        );
        let ScanFolderResult {
            duration,
            configuration_files,
            handleable_paths,
        } = folder_result;
        ScanSetupResult {
            deferred_paths: Vec::new(),
            handleable_paths,
            configuration_files,
            dependencies,
            diagnostics,
            duration,
        }
    }

    /// Runs the files phase of a scan of `folder`: indexes again the files
    /// that `setup` deferred, then the other files that it found and their
    /// dependencies.
    fn scan_files<W: WorkspaceScannerBridge>(
        &self,
        workspace: &W,
        project_key: ProjectKey,
        folder: &Utf8Path,
        trigger: IndexTrigger,
        scan_options: &ScanOptions,
        setup: ScanSetupResult,
    ) -> ScanResult {
        let ScanSetupResult {
            deferred_paths,
            handleable_paths,
            configuration_files,
            mut dependencies,
            mut diagnostics,
            duration: setup_duration,
        } = setup;
        // The setup phase read the configuration files, so the files that
        // they reference are known. No traversal indexes them: they aren't
        // known files, and they can be in an ignored folder or outside the
        // targets of the scan. As dependencies, they are indexed with the
        // files that they import.
        if scan_options.scan_kind.indexes_referenced_files() {
            dependencies.extend(workspace.get_referenced_files(project_key));
        }
        let (duration, files_diagnostics) = self.run_scan_phase(
            workspace,
            project_key,
            trigger,
            IndexRequestKind::Explicit(trigger),
            scan_options,
            |ctx| {
                let start = web_time::Instant::now();
                // The other files read the manifests that the setup phase
                // deferred, so they're indexed first.
                ctx.index_files_in_parallel(deferred_paths);
                let traversal_ctx = &*ctx;
                ctx.workspace
                    .fs()
                    .traversal(Box::new(|scope: &dyn TraversalScope| {
                        for path in &handleable_paths {
                            scope.handle(traversal_ctx, path.clone());
                        }
                    }));
                #[cfg_attr(target_family = "wasm", expect(unused_mut))]
                let mut duration = start.elapsed();

                // WASM has no watcher, and scans don't index dependencies
                // there.
                #[cfg(not(target_family = "wasm"))]
                {
                    let mut all_dependencies = mem::take(&mut ctx.dependencies).into_inner();
                    all_dependencies.extend(dependencies);
                    if !all_dependencies.is_empty() {
                        let (dependencies_duration, folders_to_watch) =
                            scan_dependencies(folder, all_dependencies.into_iter().collect(), ctx);
                        duration += dependencies_duration;
                        // A large project has thousands of dependency folders,
                        // so only keep track of them when they're watched.
                        if scan_options.watch {
                            self.watch_folders(workspace.fs(), folders_to_watch);
                        }
                    }
                }
                #[cfg(target_family = "wasm")]
                let _ = (folder, dependencies);

                duration
            },
        );
        diagnostics.extend(files_diagnostics);

        ScanResult {
            diagnostics,
            duration: setup_duration + duration,
            configuration_files,
        }
    }

    /// Finds the files of `folder` and indexes its configuration files,
    /// manifests and ignore files.
    ///
    /// Returns the other files, for the files phase of the scan to index.
    #[instrument(level = "debug", skip(self, ctx))]
    fn scan_folder<W: WorkspaceScannerBridge>(
        &self,
        folder: &Utf8Path,
        ctx: &ScanContext<W>,
        kind: ScanFolderKind,
    ) -> ScanFolderResult {
        let start = web_time::Instant::now();

        let workspace = ctx.workspace;
        let fs = workspace.fs();
        fs.traversal(Box::new(move |scope: &dyn TraversalScope| {
            scope.evaluate(ctx, folder.to_path_buf());
        }));

        let mut evaluated_paths: Vec<_> = ctx
            .evaluated_paths()
            .iter()
            .filter(|path| path.starts_with(folder))
            .cloned()
            .collect();
        let mut configs = Vec::new();
        let mut manifests = Vec::new();
        let mut handleable_paths = Vec::with_capacity(evaluated_paths.len());
        let mut ignore_paths = Vec::new();
        let mut folders_to_watch = FxHashSet::<Utf8PathBuf>::default();

        evaluated_paths.sort_unstable_by(BiomePath::cmp_processing_priority);

        // We want to process files that closest to the project root first. For
        // example, we must process first the `.gitignore` at the root of the
        // project.
        for path in evaluated_paths {
            if path.is_ignore() {
                ignore_paths.push(path);
            } else if ctx.watch_traversed_folders
                && fs.path_kind(path.as_path()).is_ok_and(PathKind::is_dir)
            {
                folders_to_watch.insert(path.into());
            } else if kind == ScanFolderKind::Project {
                if path.is_config() {
                    configs.push(path);
                } else if path.is_manifest() {
                    manifests.push(path);
                } else {
                    handleable_paths.push(path);
                }
            }
        }
        self.watch_folders(fs, folders_to_watch);
        if kind == ScanFolderKind::Project {
            ctx.record_found(configs.len() + manifests.len() + handleable_paths.len());
            fs.traversal(Box::new(|scope: &dyn TraversalScope| {
                for path in &configs {
                    scope.handle(ctx, path.clone());
                }
            }));
            fs.traversal(Box::new(|scope: &dyn TraversalScope| {
                for path in &manifests {
                    scope.handle(ctx, path.clone());
                }
            }));

            let result = workspace.update_project_config_files(ctx.project_key, &configs);
            match result {
                Ok(diagnostics) => {
                    for diagnostic in diagnostics {
                        ctx.send_diagnostic(diagnostic)
                    }
                }
                Err(error) => {
                    ctx.send_diagnostic(error);
                }
            }
        }

        let result = workspace.update_project_ignore_files(ctx.project_key, folder, &ignore_paths);
        if let Err(error) = result {
            ctx.send_diagnostic(error);
        }

        ScanFolderResult {
            duration: start.elapsed(),
            configuration_files: configs,
            handleable_paths,
        }
    }

    /// Instructs the watcher to stop watching the given folder with the given
    /// `path`.
    ///
    /// This will remove the folder from [`Self::watched_folders`].
    pub fn unload_folder(&self, path: Utf8PathBuf) {
        let _ = self
            .watcher_tx
            .try_send(WatcherInstruction::UnwatchFolder(path));
    }

    /// Unloads the project from the scanner and instructs the watcher to stop
    /// watching it.
    ///
    /// This does _not_ take care of unloading the documents inside the folder.
    pub fn unload_project(&self, project_key: ProjectKey, project_path: Utf8PathBuf) {
        self.projects.pin().remove(&project_key);
        self.scan_trackers.pin().remove(&project_key);
        let additional_folders = self.release_additional_watch_folders(project_key, &project_path);
        self.unload_folder(project_path);
        self.remove_exact_watch_aliases(&additional_folders);
    }

    /// Returns the additional watch folders of `project_key` that no other open project uses.
    ///
    /// Folders inside `project_path` are excluded, because unloading the project folder removes
    /// them. Folders inside another watched project are kept, because its scan may watch them.
    fn release_additional_watch_folders(
        &self,
        project_key: ProjectKey,
        project_path: &Utf8Path,
    ) -> FxHashSet<Utf8PathBuf> {
        let mut additional_watch_folders = self.additional_watch_folders.lock();
        let Some(mut folders) = additional_watch_folders.remove(&project_key) else {
            return FxHashSet::default();
        };
        let projects = self.projects.pin();
        folders.retain(|folder| {
            !folder.starts_with(project_path)
                && !additional_watch_folders
                    .values()
                    .any(|other_folders| other_folders.contains(folder))
                && !projects.values().any(|project| {
                    project.watches_traversed_folders() && folder.starts_with(&project.path)
                })
        });
        folders
    }
}

struct ScanFolderResult {
    /// Duration of the scan.
    pub duration: Duration,

    /// List of nested configuration files found inside the folder.
    ///
    /// The root configuration is not included in this.
    pub configuration_files: Vec<BiomePath>,

    /// The files for the files phase of the scan to index.
    pub handleable_paths: Vec<BiomePath>,
}

/// The result of the setup phase of a folder scan, for its files phase.
struct ScanSetupResult {
    /// The files that the setup phase deferred, for the files phase to index
    /// again before the other files. Only a project scan defers them.
    deferred_paths: Vec<Utf8PathBuf>,

    /// The files for the files phase to index.
    handleable_paths: Vec<BiomePath>,

    /// The nested configuration files of the folder.
    configuration_files: Vec<BiomePath>,

    /// The dependencies of the files that the setup phase indexed.
    dependencies: Vec<Utf8PathBuf>,

    diagnostics: Vec<Diagnostic>,

    duration: Duration,
}

/// A project scan after its setup phase. [`Scanner::finish_project_scan()`]
/// runs its files phase.
pub(crate) struct ProjectScan {
    project_key: ProjectKey,
    project_path: Utf8PathBuf,
    scan_options: ScanOptions,
    setup: ScanSetupResult,
}

impl ProjectScan {
    /// Returns the nested configuration files of the project.
    pub(crate) fn configuration_files(&self) -> &[BiomePath] {
        &self.setup.configuration_files
    }
}

/// The progress of the latest scans of a project.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScanProgress {
    /// Whether a scan of the project is running.
    pub running: bool,

    /// The number of files that the scans found to index. It grows once each
    /// scan has traversed the project, and then with each dependency that the
    /// scan schedules.
    pub found: usize,

    /// The number of files among [`Self::found`] that the scans indexed.
    pub indexed: usize,
}

/// How [`Scanner::wait_for_scan()`] returned.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScanWait {
    /// No scan of the project was running.
    NotRunning,

    /// The running scans of the project ended.
    Finished,

    /// The time limit passed while a scan was still running.
    TimedOut,
}

/// The state of the scans of one project, shared with the threads that read
/// their progress.
#[derive(Default)]
struct ScanTracker {
    /// The number of scans of the project that are running.
    running: Mutex<usize>,

    /// Notified when the last running scan ends.
    finished: Condvar,

    found: AtomicUsize,

    indexed: AtomicUsize,
}

/// Keeps a scan of a project marked as running until it is dropped.
pub(crate) struct RunningScan {
    tracker: Arc<ScanTracker>,
}

impl Drop for RunningScan {
    fn drop(&mut self) {
        let mut running = self.tracker.running.lock();
        *running -= 1;
        if *running == 0 {
            self.tracker.finished.notify_all();
        }
    }
}

/// Resolves the physical folder that must be watched for a logical folder.
///
/// `is_symlink` tells whether `logical_path` itself is a symbolic link.
fn physical_watch_path(
    fs: &dyn FileSystem,
    logical_path: &Utf8Path,
    is_symlink: bool,
    aliases: &FxHashMap<Utf8PathBuf, FxHashSet<Utf8PathBuf>>,
) -> Utf8PathBuf {
    if is_symlink {
        let mut physical_path = logical_path.to_path_buf();
        for _ in 0..=3 {
            if !fs.path_is_symlink(&physical_path) {
                return physical_path;
            }

            let Ok(target) = fs.read_link(&physical_path) else {
                break;
            };
            physical_path = if target.is_absolute() {
                normalize_path(&target)
            } else {
                let parent = physical_path.parent().unwrap_or(Utf8Path::new(""));
                normalize_path(&parent.join(target))
            };
        }
    }

    aliases
        .iter()
        .flat_map(|(physical_root, logical_roots)| {
            logical_roots.iter().filter_map(move |logical_root| {
                logical_path
                    .strip_prefix(logical_root)
                    .ok()
                    .map(|relative| {
                        (
                            logical_root.components().count(),
                            physical_root.join(relative),
                        )
                    })
            })
        })
        .max_by_key(|(depth, _)| *depth)
        .map_or_else(|| logical_path.to_path_buf(), |(_, path)| path)
}

/// Removes the aliases at or below the retargeted symbolic link `logical_path` from physical
/// folders outside its new target `physical_path`.
///
/// Physical folders left without an alias are removed and collected into `unused_folders`.
fn remove_retargeted_aliases(
    aliases: &mut FxHashMap<Utf8PathBuf, FxHashSet<Utf8PathBuf>>,
    logical_path: &Utf8Path,
    physical_path: &Utf8Path,
    unused_folders: &mut FxHashSet<Utf8PathBuf>,
) {
    aliases.retain(|physical_root, logical_roots| {
        if physical_root.starts_with(physical_path) {
            return true;
        }
        logical_roots.retain(|logical_root| !logical_root.starts_with(logical_path));
        if logical_roots.is_empty() {
            unused_folders.insert(physical_root.clone());
            false
        } else {
            true
        }
    });
}

/// Returns every logical alias of a physical watcher folder.
fn logical_watch_paths(
    physical_path: &Utf8Path,
    aliases: &FxHashMap<Utf8PathBuf, FxHashSet<Utf8PathBuf>>,
) -> FxHashSet<Utf8PathBuf> {
    // Look up the ancestors of `physical_path` instead of iterating over every
    // alias, which made watching thousands of folders quadratic.
    physical_path
        .ancestors()
        .filter_map(|physical_root| {
            let logical_roots = aliases.get(physical_root)?;
            let relative = physical_path.strip_prefix(physical_root).ok()?;
            Some(
                logical_roots
                    .iter()
                    .map(move |logical_root| logical_root.join(relative)),
            )
        })
        .flatten()
        .collect()
}

#[instrument(level = "debug", skip(ctx))]
fn scan_dependencies<W: WorkspaceScannerBridge>(
    project_path: &Utf8Path,
    dependencies: ModuleDependencies,
    ctx: &mut ScanContext<W>,
) -> (Duration, FxHashSet<Utf8PathBuf>) {
    let start = web_time::Instant::now();

    let dependencies: Vec<_> = dependencies
        .into_iter()
        .filter(|dependency_path| dependency_path.starts_with(project_path))
        .collect();

    // A scan that watches the folders that it traverses already watches
    // `project_path`. The other scans watch it for the dependencies that it
    // holds.
    let includes_project_path = !ctx.scan_kind.watches_traversed_folders();
    let collect_folders = |folders: &mut FxHashSet<Utf8PathBuf>, dependency_path: &Utf8Path| {
        if includes_project_path && dependency_path.parent() == Some(project_path) {
            folders.insert(project_path.to_path_buf());
        }
        for ancestor in dependency_path.ancestors().skip(1) {
            // If an ancestor was already in the set, its parents must be too.
            if ancestor == project_path || folders.contains(ancestor) {
                break;
            }

            folders.insert(ancestor.to_path_buf());
        }
    };

    // First collect all the folders of the given dependencies.
    let mut folders = FxHashSet::default();
    for dependency_path in &dependencies {
        collect_folders(&mut folders, dependency_path);
    }

    let scheduled = HashSet::new();

    rayon::scope(|s| {
        fn index_dependency<'a, W: WorkspaceScannerBridge>(
            s: &Scope<'a>,
            ctx: &'a ScanContext<'a, W>,
            scheduled: &'a HashSet<Utf8PathBuf>,
            dependency_path: Utf8PathBuf,
        ) {
            let path = ctx.workspace.fs().biome_path(&dependency_path);
            let dependencies = open_file(ctx, path, ctx.trigger);
            ctx.record_indexed();
            ctx.dependencies.lock().extend(dependencies.clone());

            for dependency_path in dependencies {
                let is_ignored = ctx
                    .workspace
                    .is_ignored(
                        ctx.project_key,
                        &ctx.scan_kind,
                        &dependency_path,
                        IndexRequestKind::Dependency(ctx.trigger),
                        None,
                        false,
                    )
                    .unwrap_or(true);
                if !is_ignored && scheduled.pin().insert(dependency_path.clone()) {
                    ctx.record_found(1);
                    s.spawn(move |s| index_dependency(s, ctx, scheduled, dependency_path));
                }
            }
        }

        for dependency_path in dependencies {
            let is_ignored = ctx
                .workspace
                .is_ignored(
                    ctx.project_key,
                    &ctx.scan_kind,
                    &dependency_path,
                    IndexRequestKind::Dependency(ctx.trigger),
                    None,
                    false,
                )
                .unwrap_or(true);
            if !is_ignored && scheduled.pin().insert(dependency_path.clone()) {
                ctx.record_found(1);
                s.spawn(|s| index_dependency(s, ctx, &scheduled, dependency_path));
            }
        }
    });

    // Extend the folders with those of the transitive dependencies.
    let dependencies_mutex = mem::take(&mut ctx.dependencies);
    let dependencies = dependencies_mutex.into_inner();
    for dependency_path in dependencies {
        collect_folders(&mut folders, &dependency_path);
    }

    (start.elapsed(), folders)
}

struct DiagnosticsCollector {
    /// The minimum level of diagnostic we should collect.
    diagnostic_level: Severity,
}

impl DiagnosticsCollector {
    fn new(verbose: bool) -> Self {
        Self {
            diagnostic_level: if verbose {
                Severity::Hint
            } else {
                Severity::Error
            },
        }
    }

    /// Checks whether the given `diagnostic` should be collected or not.
    fn should_collect(&self, diagnostic: &Diagnostic) -> bool {
        diagnostic.severity() >= self.diagnostic_level || diagnostic.tags().is_internal()
    }

    fn run(&self, receiver: Receiver<Diagnostic>) -> Vec<Diagnostic> {
        let mut diagnostics = Vec::new();

        while let Ok(diagnostic) = receiver.recv() {
            if self.should_collect(&diagnostic) {
                diagnostics.push(diagnostic);
            }
        }

        diagnostics
    }
}

/// Context object shared between directory traversal tasks.
pub(crate) struct ScanContext<'app, W: WorkspaceScannerBridge> {
    /// [Workspace] instance.
    pub(crate) workspace: &'app W,

    /// Key of the project within which this scanner is active.
    project_key: ProjectKey,

    /// Logical path interner used by the filesystem traversal.
    interner: PathInterner,

    /// Channel for reporting diagnostics during scanning.
    pub(crate) diagnostics_sender: Sender<Diagnostic>,

    /// List of paths that should be processed.
    pub(crate) evaluated_paths: HashSet<BiomePath>,

    /// What the scanner should target.
    scan_kind: ScanKind,

    /// The trigger that initiated this scan.
    trigger: IndexTrigger,

    /// The policy used to select paths during traversal.
    request_kind: IndexRequestKind,

    /// Whether the folders that the scan traverses need to be watched.
    watch_traversed_folders: bool,

    /// Dependencies discovered during scanning.
    dependencies: Mutex<Vec<Utf8PathBuf>>,

    /// Counts the files that a project scan finds and indexes.
    tracker: Option<Arc<ScanTracker>>,
}

// The kinds compare in the order of their declaration, from the kind that
// indexes the least to the kind that indexes the most. A targeted kind comes
// right after the kind that it narrows, so that a comparison such as
// `kind >= ScanKind::ReferencedFiles` also holds for the targeted kind.
#[derive(
    Debug, Clone, Default, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum ScanKind {
    /// The scanner should not be triggered.
    #[default]
    NoScanner,
    /// Scans for limited, known files across the repository.
    KnownFiles,
    /// Scans for limited, knows files, but only within a set of predefined
    /// paths.
    #[serde(rename_all = "camelCase")]
    TargetedKnownFiles {
        /// The paths to target by the scanner.
        ///
        /// If a target path indicates a folder, all files within are scanned as well.
        ///
        /// Target paths must be absolute.
        target_paths: Vec<BiomePath>,

        /// Determines whether the file scanner should descend into
        /// subdirectories of the target paths.
        descend_from_targets: bool,
    },
    /// Scans for the same files as `knownFiles`. It also indexes the files
    /// that the configuration refers to by path, and the files that those
    /// files import.
    ///
    /// A file that the configuration references isn't indexed when it is
    /// outside the project folder. WebAssembly builds don't index referenced
    /// files or their imports: there, this kind scans like `knownFiles`.
    ReferencedFiles,
    /// Scans for the same files as `targetedKnownFiles`. It also indexes the
    /// files that the configuration refers to by path, and the files that
    /// those files import, even outside the target paths.
    ///
    /// A file that the configuration references isn't indexed when it is
    /// outside the project folder. WebAssembly builds don't index referenced
    /// files or their imports: there, this kind scans like `targetedKnownFiles`.
    #[serde(rename_all = "camelCase")]
    TargetedReferencedFiles {
        /// The paths to target by the scanner.
        ///
        /// If a target path indicates a folder, all files within are scanned as well.
        ///
        /// Target paths must be absolute.
        target_paths: Vec<BiomePath>,

        /// Determines whether the file scanner should descend into
        /// subdirectories of the target paths.
        descend_from_targets: bool,
    },
    /// Scans the entire repository, indexing all files to enable project rules.
    Project,

    /// Scans the entire repository, indexing all files to enable type inference rules
    TypeAware,
}

impl ScanKind {
    /// Returns a clone of `self`, but drops any `target_paths` if present.
    ///
    /// This makes the scan kind cheaper to clone in use cases where the
    /// `target_paths` are no longer relevant, such as the watcher.
    pub const fn clone_without_targeting_info(&self) -> Self {
        match self {
            Self::NoScanner => Self::NoScanner,
            Self::KnownFiles => Self::KnownFiles,
            Self::Project => Self::Project,
            Self::TargetedKnownFiles { .. } => Self::KnownFiles,
            Self::ReferencedFiles | Self::TargetedReferencedFiles { .. } => Self::ReferencedFiles,
            Self::TypeAware => Self::TypeAware,
        }
    }

    pub const fn is_project(&self) -> bool {
        matches!(self, Self::Project)
    }

    pub const fn is_type_aware(&self) -> bool {
        matches!(self, Self::TypeAware)
    }

    pub const fn is_known_files(&self) -> bool {
        matches!(self, Self::KnownFiles)
    }

    pub const fn is_none(&self) -> bool {
        matches!(self, Self::NoScanner)
    }

    /// Returns whether a scan of this kind indexes the files that the
    /// configuration references, and the files that those import.
    pub fn indexes_referenced_files(&self) -> bool {
        *self >= Self::ReferencedFiles
    }

    /// Returns whether a client that outlives the scan, such as an editor,
    /// must ask for the scan to be watched.
    pub fn needs_watching(&self) -> bool {
        self.indexes_referenced_files()
    }

    /// Returns the target paths of a targeted kind, and whether its scan
    /// descends into the folders among them.
    fn targets(&self) -> Option<(&[BiomePath], bool)> {
        match self {
            Self::TargetedKnownFiles {
                target_paths,
                descend_from_targets,
            }
            | Self::TargetedReferencedFiles {
                target_paths,
                descend_from_targets,
            } => Some((target_paths, *descend_from_targets)),
            Self::NoScanner
            | Self::KnownFiles
            | Self::ReferencedFiles
            | Self::Project
            | Self::TypeAware => None,
        }
    }

    /// Returns whether a scan of this kind traverses `folder`. A targeted
    /// kind only traverses the folders that lead to a target path or, when it
    /// descends from its targets, the folders inside one.
    pub(crate) fn targets_folder(&self, folder: &Utf8Path) -> bool {
        self.targets()
            .is_none_or(|(target_paths, descend_from_targets)| {
                target_paths.iter().any(|target_path| {
                    target_path.starts_with(folder)
                        || (descend_from_targets && folder.starts_with(target_path.as_path()))
                })
            })
    }

    /// Returns whether a watched scan of this kind watches every folder that
    /// it traverses, with the VCS ignore files of the project.
    ///
    /// Editors ask for [`Self::ReferencedFiles`] scans to be watched in every
    /// project. Those scans watch only the folders of the dependencies that
    /// they index, so that a project whose configuration references no file
    /// is not watched at all.
    const fn watches_traversed_folders(&self) -> bool {
        !matches!(
            self,
            Self::ReferencedFiles | Self::TargetedReferencedFiles { .. }
        )
    }
}

impl<W: WorkspaceScannerBridge> ScanContext<'_, W> {
    /// Send a message to the display thread
    pub(crate) fn send_diagnostic(&self, diagnostic: impl Into<Diagnostic>) {
        self.diagnostics_sender.send(diagnostic.into()).ok();
    }

    /// Counts `count` files that the scan found and will index.
    fn record_found(&self, count: usize) {
        if let Some(tracker) = &self.tracker {
            tracker.found.fetch_add(count, Ordering::Relaxed);
        }
    }

    /// Counts a file that the scan indexed.
    fn record_indexed(&self) {
        if let Some(tracker) = &self.tracker {
            tracker.indexed.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Indexes the files at `paths` in parallel, and adds their dependencies
    /// to [Self::dependencies].
    ///
    /// The files are indexed again, so the scan doesn't count them.
    fn index_files_in_parallel(&self, paths: Vec<Utf8PathBuf>) {
        rayon::scope(|scope| {
            for path in paths {
                scope.spawn(move |_| {
                    let path = self.workspace.fs().biome_path(&path);
                    let dependencies = open_file(self, path, self.trigger);
                    self.dependencies.lock().extend(dependencies);
                });
            }
        });
    }
}

impl<W: WorkspaceScannerBridge> TraversalContext for ScanContext<'_, W> {
    fn interner(&self) -> &PathInterner {
        &self.interner
    }

    fn evaluated_paths(&self) -> HashSetRef<'_, BiomePath, RandomState, LocalGuard<'_>> {
        self.evaluated_paths.pin()
    }

    fn push_diagnostic(&self, error: Error) {
        self.send_diagnostic(Diagnostic::new(error));
    }

    // This is the main filtering logic applied by the scanner.
    //
    // Whether the scanner handles a file or not is based on:
    // - The file path and whether that path is being ignored, and/or whether
    //   the path belongs to a dependency.
    // - The kind of file system entry the path points to.
    // - The kind of scan we are performing.
    fn can_handle_with_kind(
        &self,
        path: &BiomePath,
        path_kind: PathKind,
        ancestors_checked: bool,
    ) -> bool {
        match self.workspace.is_ignored(
            self.project_key,
            &self.scan_kind,
            path.as_path(),
            self.request_kind,
            Some(path_kind),
            ancestors_checked,
        ) {
            Ok(is_ignored) => !is_ignored,
            Err(_) => {
                // Pretend we can handle it so we can give a meaningful error
                // when it fails.
                true
            }
        }
    }

    fn handle_path(&self, path: BiomePath) {
        let dependencies = open_file(self, path, self.trigger);
        self.record_indexed();
        self.dependencies.lock().extend(dependencies);
    }

    fn store_path(&self, path: BiomePath) {
        self.evaluated_paths.pin().insert(path);
    }

    fn should_store_dirs(&self) -> bool {
        self.watch_traversed_folders
    }
}

/// Instructs the workspace to open a single file and submits diagnostics in
/// case of an error.
///
/// The call to the workspace method is also wrapped in a [catch_unwind] block
/// so panics are caught, and diagnostics are submitted in case of panic too.
fn open_file<W: WorkspaceScannerBridge>(
    ctx: &ScanContext<W>,
    path: BiomePath,
    trigger: IndexTrigger,
) -> ModuleDependencies {
    // Indexing the file doesn't take the locks of `ctx`, so a panic can't
    // leave the values that they guard inconsistent.
    match catch_unwind(AssertUnwindSafe(|| {
        ctx.workspace
            .index_file(ctx.project_key, path.clone(), trigger)
    })) {
        Ok(Ok((dependencies, diagnostics))) => {
            for diagnostic in diagnostics {
                ctx.push_diagnostic(diagnostic.with_file_path(path.as_str()));
            }
            dependencies
        }
        Ok(Err(err)) => {
            let mut error: Error = err.into();
            if !path.is_config() && error.severity() >= Severity::Error {
                error = error
                    .with_severity(Severity::Warning)
                    .with_file_path(path.as_str());
            }
            ctx.push_diagnostic(error);

            Default::default()
        }
        Err(err) => {
            let error = match err.downcast::<String>() {
                Ok(description) => Panic::with_file_and_message(path.as_path(), *description),
                Err(err) => match err.downcast::<&'static str>() {
                    Ok(description) => Panic::with_file_and_message(path.as_path(), *description),
                    Err(_) => Panic::with_file(path.as_path()),
                },
            };

            ctx.send_diagnostic(error);

            Default::default()
        }
    }
}

#[cfg(test)]
#[path = "scanner.tests.rs"]
mod tests;

#[cfg(test)]
#[path = "scanner/referenced_files.tests.rs"]
mod referenced_files_tests;
