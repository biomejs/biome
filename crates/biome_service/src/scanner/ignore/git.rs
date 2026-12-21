//! Git ignore sources and matcher precedence for the scanner.

use crate::WorkspaceError;
use crate::db::GitIgnoreUpdate;
use crate::settings::{GitIgnoreMatcher, VcsIgnoredPatterns};
use crate::workspace::IgnoreKind;
use biome_configuration::vcs::VcsClientKind;
use biome_fs::{BiomePath, FileSystem, PathInterner, normalize_path};
use camino::{Utf8Path, Utf8PathBuf};
use parking_lot::RwLock;
use rustc_hash::FxHashMap;
use smallvec::SmallVec;

use super::{IgnoreScan, vcs_ignore_ancestor_directories};

/// Reloads the root rules only for a scan of the VCS root itself. A narrower
/// scan inherits its ancestor rules and replaces only the matchers below them.
pub(super) fn discover(
    scan: &mut IgnoreScan<'_>,
    scope: BiomePath,
    applicable: &VcsIgnoredPatterns,
) -> Result<(GitIgnoreUpdate, Option<PathInterner>), WorkspaceError> {
    let mut rules = GitIgnoreUpdate {
        expected_vcs_root: scan.root.clone(),
        root: if scope == *scan.root {
            Some(read_root_git_ignore(scan.fs, scan.root)?.0)
        } else {
            None
        },
        scope,
        nested: Vec::new(),
    };
    if !scan.accepts_directory(&rules.scope, false)
        || applicable.is_ignored(&rules.scope, true, IgnoreKind::Ancestors)
    {
        return Ok((rules, None));
    }

    let ancestors = match &rules.root {
        Some(matcher) => vec![matcher.clone()],
        None => applicable.ancestor_matchers_for(&rules.scope),
    };
    let matchers = GitMatchers::new(ancestors);
    let visited = scan.walk(&rules.scope, &matchers)?;
    rules.nested = matchers.into_nested();
    Ok((rules, visited))
}

/// The Git rules available to one traversal, including rules above its input.
pub(super) struct GitMatchers {
    ancestors: Vec<GitIgnoreMatcher>,
    // Sibling walks read ancestor rules concurrently. A writer only appends
    // an already compiled matcher to its directory's list, in precedence order.
    // Keep both `.gitignore` and `.ignore` inline.
    nested: RwLock<FxHashMap<Utf8PathBuf, SmallVec<[GitIgnoreMatcher; 2]>>>,
}

impl GitMatchers {
    fn new(ancestors: Vec<GitIgnoreMatcher>) -> Self {
        Self {
            ancestors,
            nested: RwLock::default(),
        }
    }

    pub(super) fn load_file(
        &self,
        fs: &dyn FileSystem,
        path: &BiomePath,
        parent: &Utf8Path,
    ) -> Result<(), WorkspaceError> {
        let content = fs.read_file_from_path(path.as_path())?;
        let matcher = VcsIgnoredPatterns::git_ignore(
            &BiomePath::new(parent),
            &content.lines().collect::<Vec<_>>(),
        )?;
        self.nested
            .write()
            .entry(parent.to_path_buf())
            .or_default()
            .push(matcher);
        Ok(())
    }

    /// Checks the directory itself after its parents have been accepted.
    pub(super) fn is_ignored(&self, path: &BiomePath, root: &BiomePath) -> bool {
        // Siblings walk concurrently. Only the matchers along this path apply,
        // with the last matching rule in the closest directory taking priority.
        let matchers = self.nested.read();
        if !matchers.is_empty()
            && let Some(ignored) = path
                .ancestors()
                .skip(1)
                .take_while(|dir| *dir != root.as_path())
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

    fn into_nested(self) -> Vec<GitIgnoreMatcher> {
        let mut matchers: Vec<_> = self.nested.into_inner().into_values().flatten().collect();
        // A stable sort preserves the file precedence within each directory.
        matchers.sort_by(|left, right| {
            let left = left.root().as_path();
            let right = right.root().as_path();
            left.components()
                .count()
                .cmp(&right.components().count())
                .then_with(|| left.cmp(right))
        });
        matchers
    }
}

/// The ignore rules of a project, read from its VCS root and from the directories between the VCS
/// root and the project folder.
pub(crate) struct ProjectGitIgnores {
    /// The matchers of every ignore file that was read.
    pub(crate) matches: VcsIgnoredPatterns,
    /// Whether the ignore files of the VCS root contain no pattern.
    pub(crate) root_is_empty: bool,
}

/// Reads the root rules in Git precedence order and reports whether they were empty.
fn read_root_git_ignore(
    fs: &dyn FileSystem,
    root: &BiomePath,
) -> Result<(GitIgnoreMatcher, bool), WorkspaceError> {
    let exclude = resolve_git_info_exclude_path(fs, root.as_path())
        .and_then(|path| fs.read_file_from_path(&path).ok());
    let files = read_ignore_files(fs, root.as_path());
    let patterns: Vec<_> = exclude
        .iter()
        .chain(&files)
        .flat_map(|file| file.lines())
        .collect();
    Ok((
        VcsIgnoredPatterns::git_ignore(root, &patterns)?,
        patterns.is_empty(),
    ))
}

fn read_ignore_files(fs: &dyn FileSystem, directory: &Utf8Path) -> SmallVec<[String; 2]> {
    VcsClientKind::Git
        .ignore_files()
        .iter()
        .filter_map(|name| fs.read_file_from_path(&directory.join(name)).ok())
        .collect()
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
    let (root, root_is_empty) = read_root_git_ignore(fs, vcs_root)?;
    let mut matches = VcsIgnoredPatterns::Git {
        root,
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
            let files = read_ignore_files(fs, ignore_directory.as_path());
            if !files.is_empty() {
                let patterns: Vec<_> = files.iter().flat_map(|file| file.lines()).collect();
                matches.insert_git_match(VcsIgnoredPatterns::git_ignore(
                    &ignore_directory,
                    &patterns,
                )?);
            }
        }
    }
    Ok(ProjectGitIgnores {
        matches,
        root_is_empty,
    })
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

/// Resolves `info/exclude` in the shared Git directory, including linked worktrees.
pub(crate) fn resolve_git_info_exclude_path(
    fs: &dyn FileSystem,
    directory: &Utf8Path,
) -> Option<Utf8PathBuf> {
    let git_dir = resolve_git_dir(fs, directory)?;
    let git_common_dir = resolve_git_common_dir(fs, &git_dir);
    Some(git_common_dir.join("info/exclude"))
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
