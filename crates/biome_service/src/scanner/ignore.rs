//! The scanner reads ignore files before indexing so it can skip excluded subtrees.
//! Each traversal uses a settings snapshot and returns compiled rules for one scope.

pub(crate) mod git;

use self::git::GitMatchers;
use super::{ScanKind, Scanner, WorkspaceScannerBridge};
use crate::WorkspaceError;
use crate::db::GitIgnoreCommit;
use crate::projects::{IgnoreSettings, ProjectKey};
use crate::settings::VcsIgnoredPatterns;
use crate::workspace::IgnoreKind;
use biome_configuration::vcs::VcsClientKind;
use biome_diagnostics::{Error, serde::Diagnostic};
use biome_fs::{
    BiomePath, EvaluationMode, FileSystem, PathInterner, PathKind, PathRelation, TraversalContext,
    is_node_modules_path,
};
use camino::{Utf8Component, Utf8Path, Utf8PathBuf};
use crossbeam::channel::{Sender, unbounded};
use papaya::{HashSet, HashSetRef, LocalGuard};
use smallvec::SmallVec;
use std::hash::RandomState;
use std::sync::OnceLock;

impl Scanner {
    /// Discovers VCS ignore files and updates the project's matchers for each scope.
    ///
    /// If `continue_on_error` is set, a failed scope keeps its previous matchers
    /// and contributes a diagnostic. Otherwise the first error stops discovery.
    pub(super) fn load_project_ignore_files(
        workspace: &impl WorkspaceScannerBridge,
        project_key: ProjectKey,
        scopes: &[Utf8PathBuf],
        scan_kind: &ScanKind,
        continue_on_error: bool,
    ) -> Result<Vec<Diagnostic>, WorkspaceError> {
        let fs = workspace.fs();
        let mut scopes: Vec<_> = scopes.iter().map(|path| fs.biome_path(path)).collect();
        // Pop parents before their descendants so a completed walk can remove
        // narrower inputs from the worklist.
        scopes.sort_unstable_by(|left, right| right.cmp(left));
        scopes.dedup();
        let mut settings = workspace.get_ignore_settings(project_key)?;
        // Publication advances the settings identity, but sibling scopes don't
        // need to search one another's newly installed matchers.
        let mut initial = settings.root_settings.clone();
        let mut inherited = None;
        let mut diagnostics = Vec::new();
        while let Some(scope) = scopes.pop() {
            let vcs = &initial.as_ref().vcs_settings;
            if !vcs.is_enabled() || !vcs.should_use_ignore_file() {
                break;
            }
            let (Some(matches), Some(client)) = (&vcs.ignore_matches, vcs.client_kind) else {
                break;
            };
            let mut scope_diagnostics = Vec::new();
            let scan = IgnoreScan {
                fs,
                settings: &settings,
                root: matches.root_path(),
                scan_kind,
                client,
                applicable: matches,
                diagnostics: &mut scope_diagnostics,
            };
            match scan.load_scope(workspace, project_key, scope, &mut scopes, &mut inherited) {
                Ok(GitIgnoreCommit::Retry(stale)) => {
                    // Only the uncommitted scope needs a new walk and diagnostics.
                    scopes.push(stale);
                    settings = workspace.get_ignore_settings(project_key)?;
                    initial = settings.root_settings.clone();
                    inherited = None;
                    continue;
                }
                Ok(GitIgnoreCommit::Stored(root)) => settings.root_settings = root,
                Ok(GitIgnoreCommit::Deferred) => {}
                Err(error) if continue_on_error => scope_diagnostics.push(Diagnostic::new(error)),
                Err(error) => return Err(error),
            }
            diagnostics.extend(scope_diagnostics);
        }
        Ok(diagnostics)
    }
}

/// Rules and diagnostics for one attempt at discovering a scope.
struct IgnoreScan<'a> {
    fs: &'a dyn FileSystem,
    settings: &'a IgnoreSettings,
    root: &'a BiomePath,
    scan_kind: &'a ScanKind,
    client: VcsClientKind,
    applicable: &'a VcsIgnoredPatterns,
    diagnostics: &'a mut Vec<Diagnostic>,
}

impl IgnoreScan<'_> {
    /// Checks the scan targets and project configuration before consulting VCS rules.
    /// A scope starts with unchecked ancestors, unlike a child reached during traversal.
    fn accepts_directory(&self, path: &BiomePath, ancestors_checked: bool) -> bool {
        // Above a nested VCS root, only the route to that root can contain rules.
        if self.root.relation_to(path) == PathRelation::Outside
            && (!matches!(path.relation_to(self.root), PathRelation::Descendant(_))
                || !self.scan_kind.targets_folder(self.root.as_path()))
        {
            return false;
        }
        let path = path.as_path();
        if !self.scan_kind.targets_folder(path) {
            return false;
        }
        let (dependency, ignore_kind) = if ancestors_checked {
            (path.file_name() == Some("node_modules"), IgnoreKind::Path)
        } else {
            (is_node_modules_path(path), IgnoreKind::Ancestors)
        };
        !dependency
            && self
                .settings
                .filter(path, ancestors_checked)
                .is_some_and(|filter| !filter.is_ignored_by_files_config(true, ignore_kind))
    }

    /// Publishes one scope's rules and removes the targets its walk covered
    /// from `pending`. Unvisited descendants inherit the rules even if the
    /// database defers the write. A failed or stale walk changes neither.
    fn load_scope(
        mut self,
        workspace: &impl WorkspaceScannerBridge,
        project_key: ProjectKey,
        scope: BiomePath,
        pending: &mut Vec<BiomePath>,
        inherited: &mut Option<VcsIgnoredPatterns>,
    ) -> Result<GitIgnoreCommit, WorkspaceError> {
        let applicable = inherited.as_ref().unwrap_or(self.applicable);
        let (rules, visited) = match self.client {
            VcsClientKind::Git => git::discover(&mut self, scope, applicable)?,
        };

        // Descendants form a suffix of the reverse-sorted worklist.
        let descendants = pending
            .iter()
            .rev()
            .take_while(|next| matches!(rules.scope.relation_to(next), PathRelation::Descendant(_)))
            .count();
        let first = pending.len() - descendants;
        let covered = |next: &BiomePath| {
            // Only a walk starting at the VCS root reloads its own ignore files.
            next != self.root
                && visited
                    .as_ref()
                    .is_some_and(|paths| paths.as_intern_set().pin().contains(next.as_path()))
        };
        let next_rules = pending[first..].iter().any(|next| !covered(next)).then(|| {
            let mut matches = applicable.clone();
            rules.replace_matches(&mut matches);
            matches
        });

        let commit = workspace.store_git_ignores(project_key, rules, self.settings)?;
        if matches!(commit, GitIgnoreCommit::Retry(_)) {
            return Ok(commit);
        }
        if let Some(matches) = next_rules {
            *inherited = Some(matches);
        }
        if visited.is_some() && descendants != 0 {
            pending
                .extract_if(first.., |next| covered(next))
                .for_each(drop);
        }
        Ok(commit)
    }

    /// Returns visited paths only when every directory listing succeeded.
    fn walk(
        &mut self,
        scope: &BiomePath,
        matchers: &GitMatchers,
    ) -> Result<Option<PathInterner>, WorkspaceError> {
        let file_names: SmallVec<[_; 2]> = self
            .client
            .ignore_files()
            .iter()
            .map(Utf8Path::new)
            .collect();
        let (diagnostics_sender, diagnostics_receiver) = unbounded();
        let context = IgnoreDiscovery {
            scan: self,
            interner: PathInterner::new().0,
            files: HashSet::new(),
            file_names: &file_names,
            matchers,
            diagnostics_sender,
            error: OnceLock::new(),
        };
        self.fs.traversal(Box::new(|traversal| {
            traversal.evaluate(&context, scope.to_path_buf());
        }));
        let IgnoreDiscovery {
            interner, error, ..
        } = context;
        // Traversal has joined all workers. A listing failure means an interned
        // directory may not have been read, so narrower scopes must still run.
        let visited = diagnostics_receiver.is_empty().then_some(interner);
        self.diagnostics.extend(diagnostics_receiver.try_iter());
        if let Some(error) = error.into_inner() {
            return Err(error);
        }
        Ok(visited)
    }
}

struct IgnoreDiscovery<'scope, 'project> {
    scan: &'scope IgnoreScan<'project>,
    interner: PathInterner,
    files: HashSet<BiomePath>,
    file_names: &'scope [&'scope Utf8Path],
    matchers: &'scope GitMatchers,
    diagnostics_sender: Sender<Diagnostic>,
    // Parallel workers stop on the first read or pattern error. Unlike a listing
    // diagnostic, this error prevents replacing any matchers in the scope.
    error: OnceLock<WorkspaceError>,
}

impl TraversalContext for IgnoreDiscovery<'_, '_> {
    fn evaluation_mode(&self) -> EvaluationMode<'_> {
        EvaluationMode::FilesBeforeDirectories(self.file_names)
    }

    fn interner(&self) -> &PathInterner {
        &self.interner
    }

    fn push_diagnostic(&self, error: Error) {
        self.diagnostics_sender.send(Diagnostic::new(error)).ok();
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
            // The client loads the root rules before traversal.
            let PathRelation::Descendant(relative) = self.scan.root.relation_to(path) else {
                return false;
            };
            return relative.components().nth(1).is_some()
                && self.scan.settings.filter(path.as_path(), true).is_some();
        }
        self.scan.accepts_directory(path, true) && !self.matchers.is_ignored(path, self.scan.root)
    }

    fn store_path(&self, path: BiomePath) {
        if let Some(parent) = path.parent() {
            if let Err(error) = self.matchers.load_file(self.scan.fs, &path, parent) {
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

/// Returns the directories from the VCS root through the project, in precedence order.
/// Only the VCS root applies when the project lies outside it.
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
