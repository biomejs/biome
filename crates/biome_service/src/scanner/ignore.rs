//! Ignore discovery runs before indexing, so a directory can be pruned before any
//! of its children are visited. Each scope publishes only after its walk succeeds.

use super::{ScanKind, Scanner, WorkspaceScannerBridge};
use crate::WorkspaceError;
use crate::projects::{
    NestedPath, ProjectKey, is_force_ignored_for_settings, is_ignored_by_files_config_for_settings,
};
use crate::settings::{GitIgnoreMatcher, Settings, SettingsIdentity, VcsIgnoredPatterns};
use crate::workspace::IgnoreKind;
use biome_configuration::vcs::VcsClientKind;
use biome_diagnostics::{Error, serde::Diagnostic};
use biome_fs::{
    BiomePath, FileSystem, PathInterner, PathKind, PathRelation, TraversalContext,
    is_node_modules_path, normalize_path,
};
use camino::{Utf8Component, Utf8Path, Utf8PathBuf};
use papaya::{HashSet, HashSetRef, LocalGuard};
use parking_lot::{Mutex, RwLock};
use rustc_hash::{FxHashMap, FxHashSet};
use smallvec::SmallVec;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::hash::RandomState;
use std::sync::{Arc, OnceLock};

/// An owned snapshot of a project's path and ignore settings. Discovery holds
/// no database read guard while traversing files or publishing matchers.
pub(crate) struct IgnoreSettings {
    pub(crate) project_path: Utf8PathBuf,
    pub(crate) root: Arc<Settings>,
    pub(crate) nested: BTreeMap<NestedPath, SettingsIdentity>,
}

impl IgnoreSettings {
    fn is_force_ignored(&self, path: &Utf8Path, ancestors_checked: bool) -> bool {
        is_force_ignored_for_settings(
            &self.project_path,
            &self.root,
            &self.nested,
            path,
            ancestors_checked,
        )
    }

    fn accepts_directory(
        &self,
        path: &BiomePath,
        root: &BiomePath,
        scan_kind: &ScanKind,
        ancestors_checked: bool,
    ) -> bool {
        // Above a nested VCS root, only the route to that root can contain rules.
        if root.relation_to(path) == PathRelation::Outside
            && (!matches!(path.relation_to(root), PathRelation::Descendant(_))
                || !scan_kind.targets_folder(root.as_path()))
        {
            return false;
        }
        let path = path.as_path();
        if !scan_kind.targets_folder(path) {
            return false;
        }
        let (dependency, ignore_kind) = if ancestors_checked {
            (path.file_name() == Some("node_modules"), IgnoreKind::Path)
        } else {
            (is_node_modules_path(path), IgnoreKind::Ancestors)
        };
        !dependency
            && !self.is_force_ignored(path, ancestors_checked)
            && !is_ignored_by_files_config_for_settings(
                &self.project_path,
                &self.root,
                &self.nested,
                path,
                true,
                ignore_kind,
            )
    }
}

impl Scanner {
    /// Discovers and publishes VCS ignore matchers for each directory in `scopes`.
    ///
    /// With `continue_on_error`, a project scan reports failed scopes as diagnostics
    /// and keeps indexing. A watcher refresh returns the first error before unloading
    /// the affected folder.
    pub(super) fn load_project_ignore_files(
        workspace: &impl WorkspaceScannerBridge,
        project_key: ProjectKey,
        scopes: &[Utf8PathBuf],
        scan_kind: &ScanKind,
        continue_on_error: bool,
    ) -> Result<Vec<Diagnostic>, WorkspaceError> {
        let settings = workspace.get_ignore_settings(project_key)?;
        let vcs = &settings.root.vcs_settings;
        if !vcs.is_enabled() || !vcs.should_use_ignore_file() {
            return Ok(Vec::new());
        }
        let (Some(matches), Some(client)) = (&vcs.ignore_matches, vcs.client_kind) else {
            return Ok(Vec::new());
        };
        let fs = workspace.fs();
        let root = matches.root_path();
        let mut scopes: Vec<_> = scopes.iter().map(|path| fs.biome_path(path)).collect();
        scopes.sort_unstable();
        scopes.dedup();

        let mut applicable = Cow::Borrowed(matches);
        let mut diagnostics = Vec::new();
        let mut covered = FxHashSet::default();
        let mut pending = scopes.iter();
        while let Some(scope) = pending.next() {
            if covered.remove(scope) {
                continue;
            }
            let result = (|| {
                let root_matcher = if scope == root {
                    let patterns = read_root_git_ignore_patterns(fs, root.as_path());
                    let patterns = patterns.iter().map(String::as_str).collect::<Vec<_>>();
                    Some(VcsIgnoredPatterns::git_ignore(root, &patterns)?)
                } else {
                    None
                };
                let (nested, visited) = if !settings
                    .accepts_directory(scope, root, scan_kind, false)
                    || applicable.is_ignored(scope, true, IgnoreKind::Ancestors)
                {
                    (Vec::new(), None)
                } else {
                    let ancestors = match &root_matcher {
                        Some(matcher) => vec![matcher.clone()],
                        None => applicable.ancestor_matchers_for(scope),
                    };
                    let context = IgnoreDiscovery {
                        fs,
                        settings: &settings,
                        root,
                        scan_kind,
                        ignore_files: client.ignore_files(),
                        ancestors,
                        interner: PathInterner::new().0,
                        files: HashSet::new(),
                        matchers: RwLock::default(),
                        diagnostics: Mutex::default(),
                        error: OnceLock::new(),
                    };
                    context.discover(scope, &mut diagnostics)?
                };

                // An explicit root reloads its own rules. A symlink skipped below a
                // wider input may also be a valid traversal input in its own right.
                let mut newly_covered = SmallVec::<[_; 4]>::new();
                let mut needs_update = false;
                for next in pending.as_slice() {
                    if !matches!(scope.relation_to(next), PathRelation::Descendant(_)) {
                        break;
                    }
                    if next != root
                        && visited.as_ref().is_some_and(|paths| {
                            paths.as_intern_set().pin().contains(next.as_path())
                        })
                    {
                        newly_covered.push(next);
                    } else {
                        needs_update = true;
                    }
                }
                // Only uncovered descendants need a local copy of changes that the
                // owned database won't expose until the phase finishes.
                let update = needs_update.then(|| {
                    let mut updated = applicable.as_ref().clone();
                    if let Some(matcher) = &root_matcher {
                        updated.replace_root_git_match(matcher.clone());
                    }
                    updated.replace_git_matches(scope, &nested);
                    updated
                });
                workspace.store_git_ignores(
                    project_key,
                    root.clone(),
                    root_matcher,
                    scope.to_path_buf(),
                    nested,
                )?;
                covered.extend(newly_covered);
                if let Some(updated) = update {
                    applicable = Cow::Owned(updated);
                }
                Ok(())
            })();
            if let Err(error) = result {
                if !continue_on_error {
                    return Err(error);
                }
                diagnostics.push(Diagnostic::new(error));
            }
        }
        Ok(diagnostics)
    }
}

struct IgnoreDiscovery<'a> {
    fs: &'a dyn FileSystem,
    settings: &'a IgnoreSettings,
    root: &'a BiomePath,
    scan_kind: &'a ScanKind,
    ignore_files: &'a [&'a str],
    ancestors: Vec<GitIgnoreMatcher>,
    interner: PathInterner,
    files: HashSet<BiomePath>,
    matchers: RwLock<FxHashMap<Utf8PathBuf, SmallVec<[GitIgnoreMatcher; 2]>>>,
    diagnostics: Mutex<Vec<Diagnostic>>,
    error: OnceLock<WorkspaceError>,
}

impl IgnoreDiscovery<'_> {
    fn discover(
        self,
        scope: &BiomePath,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Result<(Vec<GitIgnoreMatcher>, Option<PathInterner>), WorkspaceError> {
        self.fs.traversal(Box::new(|traversal| {
            traversal.evaluate(&self, scope.to_path_buf());
        }));
        // A directory is interned before it is opened. A failed listing
        // means we cannot assume that every interned directory was covered.
        let errors = self.diagnostics.into_inner();
        let visited = errors.is_empty().then_some(self.interner);
        diagnostics.extend(errors);
        if let Some(error) = self.error.into_inner() {
            return Err(error);
        }
        let mut nested: Vec<_> = self.matchers.into_inner().into_values().flatten().collect();
        // Preserve the configured precedence of files in the same directory.
        nested.sort_by(|left, right| {
            ignore_directory_order(left.root().as_path(), right.root().as_path())
        });
        Ok((nested, visited))
    }

    fn is_ignored(&self, path: &BiomePath) -> bool {
        // Siblings walk concurrently. Only the matchers along this path apply,
        // with the last matching rule in the closest directory taking priority.
        let matchers = self.matchers.read();
        if !matchers.is_empty()
            && let Some(ignored) = path
                .ancestors()
                .skip(1)
                .take_while(|dir| *dir != self.root.as_path())
                .filter_map(|dir| matchers.get(dir))
                .flat_map(|rules| rules.iter().rev())
                .find_map(|matcher| matcher.matched(path, true))
        {
            return ignored;
        }
        drop(matchers);
        self.ancestors
            .iter()
            .rev()
            .find_map(|matcher| matcher.matched(path, true))
            == Some(true)
    }

    fn load_file(&self, path: &BiomePath, parent: &Utf8Path) -> Result<(), WorkspaceError> {
        let content = self.fs.read_file_from_path(path.as_path())?;
        let matcher = VcsIgnoredPatterns::git_ignore(
            &BiomePath::new(parent),
            &content.lines().collect::<Vec<_>>(),
        )?;
        self.matchers
            .write()
            .entry(parent.to_path_buf())
            .or_default()
            .push(matcher);
        Ok(())
    }
}

impl TraversalContext for IgnoreDiscovery<'_> {
    fn files_before_directories(&self) -> &[&str] {
        self.ignore_files
    }

    fn interner(&self) -> &PathInterner {
        &self.interner
    }

    fn push_diagnostic(&self, error: Error) {
        self.diagnostics.lock().push(Diagnostic::new(error));
    }

    fn can_handle_with_kind(
        &self,
        path: &BiomePath,
        kind: PathKind,
        ancestors_checked: bool,
    ) -> bool {
        if self.error.get().is_some() || kind.is_symlink() {
            return false;
        }
        // The scope itself was checked before starting the traversal.
        if !ancestors_checked {
            return kind.is_dir();
        }
        if kind.is_file() {
            // Root files are already combined with .git/info/exclude.
            let PathRelation::Descendant(relative) = self.root.relation_to(path) else {
                return false;
            };
            return relative.components().nth(1).is_some()
                && !self.settings.is_force_ignored(path.as_path(), true);
        }
        self.settings
            .accepts_directory(path, self.root, self.scan_kind, true)
            && !self.is_ignored(path)
    }

    fn store_path(&self, path: BiomePath) {
        if let Some(parent) = path.parent() {
            if let Err(error) = self.load_file(&path, parent) {
                let _ = self.error.set(error);
            } else {
                self.files.pin().insert(path);
            }
        }
    }

    fn handle_path(&self, path: BiomePath) {
        self.store_path(path);
    }

    fn evaluated_paths(&self) -> HashSetRef<'_, BiomePath, RandomState, LocalGuard<'_>> {
        self.files.pin()
    }
}

fn ignore_directory_order(left: &Utf8Path, right: &Utf8Path) -> std::cmp::Ordering {
    left.components()
        .count()
        .cmp(&right.components().count())
        .then_with(|| left.cmp(right))
}

fn resolve_git_path(base: &Utf8Path, path: &str) -> Utf8PathBuf {
    let path = Utf8Path::new(path);
    let resolved_path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    };

    normalize_path(&resolved_path)
}

pub(crate) fn resolve_git_info_exclude_path(
    fs: &dyn FileSystem,
    directory: &Utf8Path,
) -> Option<Utf8PathBuf> {
    let git_dir = resolve_git_dir(fs, directory)?;
    let git_common_dir = resolve_git_common_dir(fs, &git_dir);

    // Git treats `$GIT_DIR/info/exclude` as repository-local ignore rules. In a
    // linked worktree, Git resolves this path through `commondir`, so the
    // exclude file is shared from the common Git directory.
    Some(git_common_dir.join("info/exclude"))
}

fn read_git_info_exclude_patterns(fs: &dyn FileSystem, path: &Utf8Path) -> Option<Vec<String>> {
    fs.read_file_from_path(path)
        .map(|content| content.lines().map(String::from).collect())
        .ok()
}

fn read_ignore_file_patterns(fs: &dyn FileSystem, directory: &Utf8Path) -> Option<Vec<String>> {
    let mut patterns = Vec::new();
    let mut found = false;
    for file_name in VcsClientKind::Git.ignore_files() {
        if let Ok(content) = fs.read_file_from_path(&directory.join(file_name)) {
            found = true;
            patterns.extend(content.lines().map(String::from));
        }
    }
    found.then_some(patterns)
}

pub(crate) fn vcs_ignore_ancestor_directories(
    vcs_root: &Utf8Path,
    project_path: &Utf8Path,
) -> Vec<Utf8PathBuf> {
    let mut directories = vec![vcs_root.to_path_buf()];
    let Ok(relative_path) = project_path.strip_prefix(vcs_root) else {
        return directories;
    };
    if relative_path
        .components()
        .any(|component| component == Utf8Component::ParentDir)
    {
        return directories;
    }

    let mut directory = vcs_root.to_path_buf();
    for component in relative_path.components() {
        directory.push(component.as_str());
        directories.push(directory.clone());
    }
    directories
}

fn read_root_git_ignore_patterns(fs: &dyn FileSystem, directory: &Utf8Path) -> Vec<String> {
    let mut patterns = resolve_git_info_exclude_path(fs, directory)
        .as_deref()
        .and_then(|path| read_git_info_exclude_patterns(fs, path))
        .unwrap_or_default();
    patterns.extend(read_ignore_file_patterns(fs, directory).unwrap_or_default());
    patterns
}

/// The ignore rules of a project, read from its VCS root and from the directories between the VCS
/// root and the project folder.
pub(crate) struct ProjectGitIgnores {
    /// The matchers of every ignore file that was read.
    pub(crate) matches: VcsIgnoredPatterns,
    /// Whether the ignore files of the VCS root contain no pattern.
    pub(crate) root_is_empty: bool,
}

/// Reads the ignore files of `vcs_root` and of the directories between `vcs_root` and
/// `project_path`.
///
/// The walk stops at the first directory that the patterns read so far ignore, because Git doesn't
/// read the ignore files of ignored directories.
pub(crate) fn read_project_git_ignores(
    fs: &dyn FileSystem,
    vcs_root: &BiomePath,
    project_path: Option<&Utf8Path>,
) -> Result<ProjectGitIgnores, WorkspaceError> {
    let root_patterns = read_root_git_ignore_patterns(fs, vcs_root.as_path());
    let root_pattern_refs = root_patterns.iter().map(String::as_str).collect::<Vec<_>>();
    let mut matches = VcsIgnoredPatterns::Git {
        root: VcsIgnoredPatterns::git_ignore(vcs_root, root_pattern_refs.as_slice())?,
        nested: vec![],
    };

    if let Some(project_path) = project_path {
        for ignore_directory in vcs_ignore_ancestor_directories(vcs_root.as_path(), project_path)
            .into_iter()
            .skip(1)
        {
            let ignore_directory = fs.biome_path(&ignore_directory);
            if matches.is_ignored(&ignore_directory, true, IgnoreKind::Ancestors) {
                break;
            }
            if let Some(patterns) = read_ignore_file_patterns(fs, ignore_directory.as_path()) {
                let pattern_refs = patterns.iter().map(String::as_str).collect::<Vec<_>>();
                matches.insert_git_match(VcsIgnoredPatterns::git_ignore(
                    &ignore_directory,
                    pattern_refs.as_slice(),
                )?);
            }
        }
    }

    Ok(ProjectGitIgnores {
        matches,
        root_is_empty: root_patterns.is_empty(),
    })
}

fn resolve_git_dir(fs: &dyn FileSystem, directory: &Utf8Path) -> Option<Utf8PathBuf> {
    let dot_git = directory.join(".git");

    // Linked worktrees and submodules use a `.git` file whose `gitdir:` entry
    // points at the real Git directory. Regular repositories use `.git` as the
    // Git directory itself.
    match fs.read_file_from_path(dot_git.as_ref()) {
        Ok(content) => content.lines().find_map(|line| {
            let gitdir = line.strip_prefix("gitdir:")?.trim();
            Some(resolve_git_path(directory, gitdir))
        }),
        Err(_) => fs.path_is_dir(&dot_git).then_some(dot_git),
    }
}

fn resolve_git_common_dir(fs: &dyn FileSystem, git_dir: &Utf8Path) -> Utf8PathBuf {
    // A linked worktree's gitdir is worktree-specific, while repository-wide
    // files such as `info/exclude` live under the common Git directory.
    // `commondir` stores that path, relative to `git_dir` when not absolute.
    let Ok(content) = fs.read_file_from_path(git_dir.join("commondir").as_ref()) else {
        return git_dir.to_path_buf();
    };

    content
        .lines()
        .next()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map_or_else(
            || git_dir.to_path_buf(),
            |commondir| resolve_git_path(git_dir, commondir),
        )
}
