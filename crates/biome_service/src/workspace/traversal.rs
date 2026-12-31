//! Command traversal processes the requested roots, not every file the scanner
//! indexed to answer queries about those roots.

mod diagnostics;
mod process_file;
mod report;
#[cfg(test)]
#[path = "traversal.tests.rs"]
mod tests;

use self::diagnostics::PanicDiagnostic;
use self::process_file::{FileStatus, ProcessFile, Search};
use self::report::TraversalReport;
use super::{
    ChangeFileParams, FeatureName, FeaturesSupported, FileFeaturesResult, FixFileMode, IgnoreKind,
    PathIsIgnoredParams, PatternId, ProjectKey, SearchLanguage, SupportsFeatureParams, Workspace,
    WorkspaceError,
};
use crate::extension_error;
use biome_configuration::analyzer::AnalyzerSelector;
use biome_diagnostics::{
    DiagnosticExt, DiagnosticTags, Error, Resource, Severity, category, serde::Diagnostic,
};
use biome_fs::{BiomePath, PathInterner, PathKind, TraversalContext};
use biome_rowan::TextRange;
use camino::Utf8Path;
use crossbeam::queue::SegQueue;
use papaya::{HashMap, HashSet, HashSetRef, LocalGuard};
use serde::{Deserialize, Serialize};
use std::hash::RandomState;
use std::panic::catch_unwind;
use std::sync::{Mutex, PoisonError};
use web_time::{Duration, Instant};

/// Processes the selected paths in an open, configured project. Diagnostic
/// filters and limits apply to per-file failures. Writes take effect immediately
/// and are not rolled back on failure. Do not retry the entire request.
#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TraverseParams {
    pub project_key: ProjectKey,
    /// Files and directories resolved against the caller's working directory.
    pub paths: Vec<BiomePath>,
    pub plan: TraversalPlan,
    pub diagnostics: TraversalDiagnosticOptions,
    /// Refresh the documents of a persistent workspace after all workers finish.
    pub synchronize_workspace: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum TraversalPlan {
    Process(TraversalOptions),
    /// The pattern must remain registered until traversal returns.
    Search {
        pattern: PatternId,
        language: SearchLanguage,
    },
}

#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TraversalOptions {
    pub mode: TraversalMode,
    pub only: Vec<AnalyzerSelector>,
    pub skip: Vec<AnalyzerSelector>,
    pub fix_file_mode: Option<FixFileMode>,
    pub suppression_reason: Option<String>,
    pub write: bool,
    pub enforce_assist: bool,
    pub skip_parse_errors: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TraversalDiagnosticOptions {
    /// Limits diagnostic details across files without reducing the totals.
    /// CI passes the limit to each file but keeps all diagnostics returned
    /// for that file. They still count toward the limit for diffs and errors
    /// reported separately.
    pub max_diagnostics: u32,
    pub diagnostic_level: Severity,
    pub verbose: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum TraversalMode {
    Check,
    Ci,
    Lint,
    Format,
}

#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TraverseResult {
    pub duration: Duration,
    pub evaluated_paths: Vec<EvaluatedPath>,
    /// Totals for all processed files, including diagnostics omitted by the limit.
    pub stats: TraversalStats,
    /// Diagnostic details in arrival order after filtering and limiting.
    pub messages: Vec<TraversalMessage>,
}

/// Records a processed path and whether the command wrote new content to it.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct EvaluatedPath {
    /// The logical filesystem path that was processed.
    path: BiomePath,
    /// Whether processing wrote new content to the path.
    was_written: bool,
}

impl EvaluatedPath {
    fn new(path: BiomePath, was_written: bool) -> Self {
        Self { path, was_written }
    }

    /// Returns the processed logical path.
    pub fn path(&self) -> &BiomePath {
        &self.path
    }

    /// Returns whether processing wrote new content to the path.
    pub fn was_written(&self) -> bool {
        self.was_written
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TraversalStats {
    pub changed: usize,
    pub unchanged: usize,
    pub skipped: usize,
    pub matches: usize,
    pub errors: u32,
    pub warnings: u32,
    pub infos: u32,
    /// Errors encountered while traversing paths, also included in `errors`.
    pub traversal_errors: u32,
    pub suggested_fixes_skipped: u32,
    /// Counts diagnostics skipped during file processing plus those over the
    /// shared limit, including file diagnostics that CI keeps.
    pub diagnostics_not_printed: u32,
}

#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum TraversalMessage {
    Error {
        diagnostic: Box<Diagnostic>,
        use_relative_path: bool,
    },
    Diagnostics {
        file_path: String,
        source_code: String,
        diagnostics: Vec<Diagnostic>,
    },
    Diff {
        file_name: String,
        old: String,
        new: String,
        severity: Severity,
    },
    SearchMatches {
        file_path: String,
        source_code: String,
        matches: Vec<TextRange>,
    },
}

pub(super) fn traverse(workspace: &dyn Workspace, params: TraverseParams) -> TraverseResult {
    let TraverseParams {
        project_key,
        paths,
        plan,
        diagnostics,
        synchronize_workspace,
    } = params;
    match plan {
        TraversalPlan::Process(options) => Traversal::new(
            workspace,
            project_key,
            options,
            diagnostics,
            synchronize_workspace,
        )
        .run(paths),
        TraversalPlan::Search { pattern, language } => Traversal::new(
            workspace,
            project_key,
            Search { pattern, language },
            diagnostics,
            false,
        )
        .run(paths),
    }
}

struct Traversal<'a, P> {
    workspace: &'a dyn Workspace,
    project_key: ProjectKey,
    processor: P,
    features: FeatureName,
    not_requested_features: FeatureName,
    interner: PathInterner,
    diagnostics: TraversalDiagnosticOptions,
    report: Mutex<TraversalReport>,
    evaluated_paths: HashSet<BiomePath>,
    written_paths: HashSet<BiomePath>,
    file_features: HashMap<BiomePath, FeaturesSupported>,
    changed_files: Option<SegQueue<ChangeFileParams>>,
}

impl<'a, P: ProcessFile> Traversal<'a, P> {
    fn new(
        workspace: &'a dyn Workspace,
        project_key: ProjectKey,
        processor: P,
        diagnostics: TraversalDiagnosticOptions,
        synchronize_workspace: bool,
    ) -> Self {
        let (features, not_requested_features) = processor.features();
        let (interner, _) = PathInterner::new();
        Self {
            workspace,
            project_key,
            processor,
            features,
            not_requested_features,
            interner,
            report: Mutex::new(TraversalReport::new(diagnostics.max_diagnostics)),
            diagnostics,
            evaluated_paths: HashSet::default(),
            written_paths: HashSet::default(),
            file_features: HashMap::default(),
            changed_files: synchronize_workspace.then(SegQueue::new),
        }
    }

    fn run(self, paths: Vec<BiomePath>) -> TraverseResult {
        let start = Instant::now();
        self.workspace.fs().traversal(Box::new(|scope| {
            for path in paths {
                scope.evaluate_and_handle(&self, path.into());
            }
        }));

        let written_paths = self.written_paths.pin();
        let mut evaluated_paths: Vec<_> = self
            .evaluated_paths()
            .into_iter()
            .map(|path| EvaluatedPath::new(path.clone(), written_paths.contains(path)))
            .collect();
        evaluated_paths
            .sort_unstable_by(|left, right| left.path().cmp_processing_priority(right.path()));
        let duration = start.elapsed();

        // Publishing changes while other workers are reading can cancel their queries.
        if let Some(changed_files) = &self.changed_files {
            while let Some(change) = changed_files.pop() {
                let path = change.path.clone();
                match self.workspace.change_file(change) {
                    Ok(result) => {
                        for diagnostic in result.diagnostics {
                            self.record_error(diagnostic, false, true);
                        }
                    }
                    Err(err) => self.push_diagnostic(err.with_file_path(path.to_string())),
                }
            }
        }

        let report = self
            .report
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner);
        TraverseResult {
            duration,
            evaluated_paths,
            stats: report.stats,
            messages: report.messages,
        }
    }

    fn file_features(
        &self,
        path: &BiomePath,
        ignore_kind: IgnoreKind,
    ) -> Result<FeaturesSupported, WorkspaceError> {
        let FileFeaturesResult { features_supported } =
            self.workspace.file_features(SupportsFeatureParams {
                project_key: self.project_key,
                path: path.clone(),
                features: self.features,
                inline_config: None,
                skip_ignore_check: false,
                not_requested_features: self.not_requested_features,
                ignore_kind,
            })?;
        Ok(features_supported)
    }

    // The project scan has finished by now, so the ignore settings are complete.
    fn is_ignored_broken_symlink(&self, diagnostic: &Error) -> bool {
        if diagnostic.category() != Some(category!("fs/dereferencedSymlink")) {
            return false;
        }
        let Some(Resource::File(path)) = diagnostic.location().resource else {
            return false;
        };
        let path_kind = PathKind::Directory { is_symlink: true };
        !self.can_handle_with_kind(&BiomePath::new(path), path_kind, false)
    }

    fn missing_handler(&self, path: &BiomePath, err: WorkspaceError) {
        self.push_diagnostic(
            err.with_category(category!("fs/missingHandler"))
                .with_file_path(path.to_string())
                .with_tags(DiagnosticTags::VERBOSE),
        );
    }
}

const TRAVERSAL_IGNORE_ENTRIES: &[&[u8]] = &[
    b".git",
    b".hg",
    b".svn",
    b".yarn",
    b".DS_Store",
    b"node_modules",
];

impl<P: ProcessFile> TraversalContext for Traversal<'_, P> {
    fn interner(&self) -> &PathInterner {
        &self.interner
    }

    fn evaluated_paths(&self) -> HashSetRef<'_, BiomePath, RandomState, LocalGuard<'_>> {
        self.evaluated_paths.pin()
    }

    fn push_diagnostic(&self, diagnostic: Error) {
        if self.is_ignored_broken_symlink(&diagnostic) {
            return;
        }
        let is_traversal_error = diagnostic.severity() >= Severity::Error;
        // The CLI prints paths rejected before interning as supplied by the
        // filesystem. Missing-handler diagnostics always use the caller's base.
        let use_relative_path = diagnostic.category() == Some(category!("fs/missingHandler"))
            || matches!(diagnostic.location().resource, Some(Resource::File(path))
                if self.interner.as_intern_set().pin().contains(Utf8Path::new(path)));
        self.record_error(
            Diagnostic::new(diagnostic),
            is_traversal_error,
            use_relative_path,
        );
    }

    fn can_handle_with_kind(
        &self,
        biome_path: &BiomePath,
        path_kind: PathKind,
        ancestors_checked: bool,
    ) -> bool {
        if biome_path
            .file_name()
            .is_some_and(|file_name| TRAVERSAL_IGNORE_ENTRIES.contains(&file_name.as_bytes()))
        {
            return false;
        }
        let ignore_kind = if ancestors_checked {
            IgnoreKind::Path
        } else {
            IgnoreKind::Ancestors
        };
        if path_kind.is_dir() {
            return !self
                .workspace
                .is_path_ignored(PathIsIgnoredParams {
                    project_key: self.project_key,
                    path: biome_path.clone(),
                    is_dir: true,
                    features: self.features,
                    ignore_kind,
                })
                .unwrap_or_else(|err| {
                    self.push_diagnostic(err.into());
                    false
                });
        }

        if !path_kind.is_file() {
            return false;
        }

        let file_features = match self.file_features(biome_path, ignore_kind) {
            Ok(file_features) => file_features,
            Err(err) => {
                self.missing_handler(biome_path, err);
                return false;
            }
        };
        if file_features.is_protected() {
            self.push_diagnostic(WorkspaceError::protected_file(biome_path.to_string()).into());
            return false;
        }
        if file_features.is_not_supported()
            && !file_features.is_ignored()
            && !process_file::document_file_source(self.workspace.fs(), biome_path).is_readable()
        {
            self.missing_handler(biome_path, extension_error(biome_path));
            return false;
        }

        let can_handle = self
            .features
            .iter()
            .any(|kind| file_features.supports(kind));
        if can_handle {
            self.file_features
                .pin()
                .insert(biome_path.clone(), file_features);
        }
        can_handle
    }

    fn handle_path(&self, path: BiomePath) {
        self.evaluated_paths.pin().insert(path.clone());
        match catch_unwind(|| self.execute(&path)) {
            Ok(Ok(FileStatus::Changed(file))) => {
                self.written_paths.pin().insert(path);
                if let (Some(changed_files), Some(file)) = (&self.changed_files, file) {
                    changed_files.push(file);
                }
                self.report().stats.changed += 1;
            }
            Ok(Ok(FileStatus::Unchanged)) => self.report().stats.unchanged += 1,
            Ok(Ok(FileStatus::Ignored)) => {}
            Ok(Err(err)) => {
                {
                    let mut report = self.report();
                    report.stats.unchanged += 1;
                    report.stats.skipped += 1;
                }
                self.push_error(err);
            }
            Err(err) => {
                let message = match err.downcast::<String>() {
                    Ok(msg) => format!("processing panicked: {msg}"),
                    Err(err) => match err.downcast::<&'static str>() {
                        Ok(msg) => format!("processing panicked: {msg}"),
                        Err(_) => String::from("processing panicked"),
                    },
                };

                self.push_error(PanicDiagnostic { message }.with_file_path(path.to_string()));
            }
        }
    }

    fn store_path(&self, path: BiomePath) {
        self.evaluated_paths.pin().insert(path);
    }
}
