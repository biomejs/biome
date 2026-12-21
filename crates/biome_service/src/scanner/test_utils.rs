use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, mpsc};

use crate::projects::ProjectKey;
use crate::{WatcherInstruction, WorkspaceError};
use biome_diagnostics::serde::Diagnostic;
use biome_fs::{
    BiomePath, File, FileSystem, FileSystemDiagnostic, OpenOptions, PathKind, TraversalScope,
    normalize_path,
};
use camino::{Utf8Path, Utf8PathBuf};
use papaya::HashSet;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};

use super::watcher::WatcherInstructionChannel;
use super::{ScanKind, WorkspaceWatcherBridge};

/// Counts file opens and traversals on either filesystem.
pub(crate) struct CountingFs {
    inner: Box<dyn FileSystem>,
    traversals: AtomicUsize,
    opens: Mutex<FxHashMap<Utf8PathBuf, usize>>,
    pause: Mutex<Option<TraversalPause>>,
}

struct TraversalPause {
    index: usize,
    entered: mpsc::Sender<()>,
    resume: mpsc::Receiver<()>,
}

impl CountingFs {
    pub(crate) fn new(inner: impl FileSystem + 'static) -> Self {
        Self {
            inner: Box::new(inner),
            traversals: AtomicUsize::default(),
            opens: Mutex::default(),
            pause: Mutex::default(),
        }
    }

    pub(crate) fn open_count(&self, path: impl AsRef<Utf8Path>) -> usize {
        self.opens
            .lock()
            .unwrap()
            .get(&normalize_path(path.as_ref()))
            .copied()
            .unwrap_or_default()
    }

    /// Runs `change` after `skip` traversals, with the next one paused before enumeration.
    pub(crate) fn during_traversal(
        &self,
        skip: usize,
        scan: impl FnOnce() + Send,
        change: impl FnOnce(),
    ) {
        let (entered, started) = mpsc::channel();
        let (resume, wait) = mpsc::channel();
        *self.pause.lock().unwrap() = Some(TraversalPause {
            index: self.traversal_count() + skip,
            entered,
            resume: wait,
        });
        std::thread::scope(move |scope| {
            scope.spawn(scan);
            started
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap();
            change();
            resume.send(()).unwrap();
        });
    }

    pub(crate) fn traversal_count(&self) -> usize {
        self.traversals.load(Ordering::Relaxed)
    }
}

impl FileSystem for CountingFs {
    fn open_with_options(
        &self,
        path: &Utf8Path,
        options: OpenOptions,
    ) -> io::Result<Box<dyn File>> {
        *self
            .opens
            .lock()
            .unwrap()
            .entry(normalize_path(path))
            .or_default() += 1;
        self.inner.open_with_options(path, options)
    }

    fn traversal<'scope>(
        &'scope self,
        func: Box<dyn FnOnce(&dyn TraversalScope<'scope>) + Send + '_>,
    ) {
        let index = self.traversals.fetch_add(1, Ordering::Relaxed);
        let pause = self
            .pause
            .lock()
            .unwrap()
            .take_if(|pause| pause.index == index);
        if let Some(pause) = pause {
            pause.entered.send(()).unwrap();
            pause.resume.recv().unwrap();
        }
        self.inner.traversal(func)
    }

    fn working_directory(&self) -> Option<Utf8PathBuf> {
        self.inner.working_directory()
    }

    fn path_exists(&self, path: &Utf8Path) -> bool {
        self.inner.path_exists(path)
    }

    fn path_kind(&self, path: &Utf8Path) -> Result<PathKind, FileSystemDiagnostic> {
        self.inner.path_kind(path)
    }

    fn symlink_path_kind(&self, path: &Utf8Path) -> Result<PathKind, FileSystemDiagnostic> {
        self.inner.symlink_path_kind(path)
    }

    fn read_link(&self, path: &Utf8Path) -> io::Result<Utf8PathBuf> {
        self.inner.read_link(path)
    }

    fn get_changed_files(&self, base: &str) -> io::Result<Vec<String>> {
        self.inner.get_changed_files(base)
    }

    fn get_staged_files(&self) -> io::Result<Vec<String>> {
        self.inner.get_staged_files()
    }
}

/// Mock bridge that can be used for testing the watcher.
///
pub(super) struct MockWorkspaceWatcherBridge<'a> {
    fs: &'a dyn FileSystem,
    project_key: ProjectKey,
    scan_kind: ScanKind,
    tx: mpsc::Sender<()>,

    /// Files that are ignored by the workspace.
    ///
    /// Exposed to allow tests to refuse watcher requests.
    pub ignored_paths: FxHashSet<Utf8PathBuf>,

    /// Files that the watcher requested to be indexed.
    ///
    /// Exposed in order to observe watcher side-effects.
    pub indexed_files: HashSet<Utf8PathBuf, FxBuildHasher>,

    /// Folders that the watcher requested to be indexed.
    ///
    /// Exposed in order to observe watcher side-effects.
    pub indexed_folders: HashSet<Utf8PathBuf, FxBuildHasher>,

    /// Folders that the watcher registered as being watched.
    ///
    /// Exposed in order to observe watcher side-effects.
    pub watched_folders: HashSet<Utf8PathBuf, FxBuildHasher>,

    /// Logical aliases keyed by physical watcher event path.
    pub logical_paths_by_physical_path: FxHashMap<Utf8PathBuf, Vec<Utf8PathBuf>>,
    /// Folders whose ignore files fail to refresh.
    ///
    /// Exposed to allow tests to simulate unreadable ignore files.
    pub failing_ignore_refreshes: FxHashSet<Utf8PathBuf>,
}

impl<'a> MockWorkspaceWatcherBridge<'a> {
    /// Creates a new instance of the mock bridge.
    ///
    /// Only a single project is "opened" in the workspace it pretends to
    /// represent, and it pretends to be scanned with the given `scan_kind`.
    ///
    /// Besides the bridge itself, this function also returns a receiver for
    /// notifications from the watcher.
    pub fn new(
        fs: &'a dyn FileSystem,
        project_key: ProjectKey,
        scan_kind: ScanKind,
    ) -> (Self, mpsc::Receiver<()>) {
        let (tx, rx) = mpsc::channel();

        let this = Self {
            fs,
            project_key,
            scan_kind,
            tx,
            ignored_paths: Default::default(),
            indexed_files: Default::default(),
            indexed_folders: Default::default(),
            watched_folders: Default::default(),
            logical_paths_by_physical_path: Default::default(),
            failing_ignore_refreshes: Default::default(),
        };
        (this, rx)
    }
}

impl WorkspaceWatcherBridge for MockWorkspaceWatcherBridge<'_> {
    fn fs(&self) -> &dyn FileSystem {
        self.fs
    }

    fn find_project_for_path(&self, _path: &Utf8Path) -> Option<ProjectKey> {
        Some(self.project_key)
    }

    fn find_project_with_scan_kind_for_path(
        &self,
        _path: &Utf8Path,
    ) -> Option<(ProjectKey, ScanKind)> {
        Some((self.project_key, self.scan_kind.clone()))
    }

    fn is_ignored(
        &self,
        project_key: ProjectKey,
        scan_kind: &ScanKind,
        path: &Utf8Path,
        _path_kind: Option<PathKind>,
    ) -> Result<bool, WorkspaceError> {
        assert_eq!(project_key, self.project_key);
        assert_eq!(*scan_kind, self.scan_kind);

        Ok(self.ignored_paths.contains(path))
    }

    fn index_file(
        &self,
        project_key: ProjectKey,
        path: BiomePath,
    ) -> Result<Vec<Diagnostic>, WorkspaceError> {
        assert_eq!(project_key, self.project_key);

        self.indexed_files.pin().insert(path.into());
        self.tx.send(()).expect("can send notification");

        Ok(vec![])
    }

    fn index_folder(&self, path: &Utf8Path) -> Result<Vec<Diagnostic>, WorkspaceError> {
        self.indexed_folders.pin().insert(path.to_path_buf());
        self.tx.send(()).expect("can send notification");

        Ok(vec![])
    }

    fn refresh_ignore_files(&self, path: &Utf8Path) -> Result<Vec<Diagnostic>, WorkspaceError> {
        if self.failing_ignore_refreshes.contains(path) {
            return Err(WorkspaceError::no_project());
        }
        self.index_folder(path)
    }

    fn is_vcs_watch_path(&self, _path: &Utf8Path) -> bool {
        false
    }

    fn refresh_vcs_watch_path(&self, _path: &Utf8Path) -> Result<Vec<Diagnostic>, WorkspaceError> {
        Ok(Vec::new())
    }

    fn insert_watched_folder(&self, path: Utf8PathBuf) -> bool {
        let newly_watched = self.watched_folders.pin().insert(path);
        self.tx.send(()).expect("can send notification");
        newly_watched
    }

    fn logical_paths_for_watcher_event(&self, path: &Utf8Path) -> Vec<Utf8PathBuf> {
        self.logical_paths_by_physical_path
            .get(path)
            .cloned()
            .unwrap_or_else(|| vec![path.to_path_buf()])
    }

    fn remove_watch_aliases(&self, path: &Utf8Path, mut callback: impl FnMut(&Utf8Path)) {
        self.watched_folders.pin().retain(|watched_path| {
            if watched_path.starts_with(path) {
                callback(watched_path);
                false
            } else {
                true
            }
        });
        self.tx.send(()).expect("can send notification");
    }

    fn remove_unused_watched_folder(&self, path: &Utf8Path) -> bool {
        let removed = self.watched_folders.pin().remove(path);
        self.tx.send(()).expect("can send notification");
        removed
    }

    fn unload_file(
        &self,
        path: &Utf8Path,
        _project_key: ProjectKey,
    ) -> Result<Vec<Diagnostic>, WorkspaceError> {
        self.indexed_files.pin().remove(path);
        self.tx.send(()).expect("can send notification");

        Ok(vec![])
    }

    fn unload_path(
        &self,
        path: &Utf8Path,
        _project_key: ProjectKey,
    ) -> Result<Vec<Diagnostic>, WorkspaceError> {
        self.indexed_files.pin().remove(path);
        self.indexed_folders.pin().remove(path);
        self.tx.send(()).expect("can send notification");

        Ok(vec![])
    }

    fn notify_stopped(&self) {}
}

/// Utility to send [`WatcherInstruction::Stop`] to the watcher on `Drop`.
///
/// This is useful to guarantee tests that instantiate the watcher will
/// terminate when an assertion fails and the test is aborted early.
pub struct StopSender(pub WatcherInstructionChannel);

impl Drop for StopSender {
    fn drop(&mut self) {
        self.0
            .sender
            .send(WatcherInstruction::Stop)
            .expect("can send stop instruction");
    }
}
