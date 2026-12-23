//! Command traversal processes the requested roots, not every file the scanner
//! indexed to answer queries about those roots.

mod diagnostics;
mod process_file;
#[cfg(test)]
#[path = "traversal.tests.rs"]
mod tests;

use self::diagnostics::PanicDiagnostic;
use self::process_file::{FileStatus, ProcessFile, Search};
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
use web_time::{Duration, Instant};

/// Processes the selected paths in an open, configured project. Per-file
/// failures are returned as messages. Writes take effect immediately and
/// are not rolled back on failure. Do not retry the entire request.
#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TraverseParams {
    pub project_key: ProjectKey,
    /// Files and directories resolved against the caller's working directory.
    pub paths: Vec<BiomePath>,
    pub plan: TraversalPlan,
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
    pub max_diagnostics: u32,
    pub diagnostic_level: Severity,
    pub enforce_assist: bool,
    pub skip_parse_errors: bool,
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
    /// Messages in arrival order, before the caller applies its diagnostic limit.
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

#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum TraversalStat {
    Changed,
    Unchanged,
    Skipped,
}

#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum TraversalMessage {
    Stats(TraversalStat),
    SkippedFixes {
        skipped_suggested_fixes: u32,
    },
    Failure,
    Error {
        diagnostic: Box<Diagnostic>,
        is_traversal_error: bool,
        use_relative_path: bool,
    },
    Diagnostics {
        file_path: String,
        source_code: String,
        diagnostics: Vec<Diagnostic>,
        skipped_diagnostics: u32,
        /// Severity totals include diagnostics omitted by the per-file limit.
        errors: usize,
        warnings: usize,
        infos: usize,
    },
    Diff {
        file_name: String,
        old: String,
        new: String,
    },
    SearchMatches {
        file_path: String,
        source_code: String,
        matches: Vec<TextRange>,
    },
}

impl From<Error> for TraversalMessage {
    fn from(error: Error) -> Self {
        Self::Error {
            diagnostic: Box::new(Diagnostic::new(error)),
            is_traversal_error: false,
            use_relative_path: true,
        }
    }
}

pub(super) fn traverse(workspace: &dyn Workspace, params: TraverseParams) -> TraverseResult {
    let TraverseParams {
        project_key,
        paths,
        plan,
        synchronize_workspace,
    } = params;
    match plan {
        TraversalPlan::Process(options) => {
            Traversal::new(workspace, project_key, options, synchronize_workspace).run(paths)
        }
        TraversalPlan::Search { pattern, language } => {
            Traversal::new(workspace, project_key, Search { pattern, language }, false).run(paths)
        }
    }
}

struct Traversal<'a, P> {
    workspace: &'a dyn Workspace,
    project_key: ProjectKey,
    processor: P,
    features: FeatureName,
    not_requested_features: FeatureName,
    interner: PathInterner,
    messages: SegQueue<TraversalMessage>,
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
            messages: SegQueue::new(),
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
                            self.push_message(TraversalMessage::Error {
                                diagnostic: Box::new(diagnostic),
                                is_traversal_error: false,
                                use_relative_path: true,
                            });
                        }
                    }
                    Err(err) => self.push_diagnostic(err.with_file_path(path.to_string())),
                }
            }
        }

        TraverseResult {
            duration,
            evaluated_paths,
            messages: self.messages.into_iter().collect(),
        }
    }

    fn push_message(&self, msg: TraversalMessage) {
        self.messages.push(msg);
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
        let is_traversal_error = diagnostic.severity() >= Severity::Error;
        // The CLI prints paths rejected before interning as supplied by the
        // filesystem. Missing-handler diagnostics always use the caller's base.
        let use_relative_path = diagnostic.category() == Some(category!("fs/missingHandler"))
            || matches!(diagnostic.location().resource, Some(Resource::File(path))
                if self.interner.as_intern_set().pin().contains(Utf8Path::new(path)));
        self.push_message(TraversalMessage::Error {
            diagnostic: Box::new(Diagnostic::new(diagnostic)),
            is_traversal_error,
            use_relative_path,
        });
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
                self.push_message(TraversalMessage::Stats(TraversalStat::Changed));
            }
            Ok(Ok(FileStatus::Unchanged)) => {
                self.push_message(TraversalMessage::Stats(TraversalStat::Unchanged));
            }
            Ok(Ok(FileStatus::Ignored)) => {}
            Ok(Err(err)) => {
                self.push_message(TraversalMessage::Stats(TraversalStat::Unchanged));
                self.push_message(TraversalMessage::Stats(TraversalStat::Skipped));
                self.push_message(err.into());
            }
            Err(err) => {
                let message = match err.downcast::<String>() {
                    Ok(msg) => format!("processing panicked: {msg}"),
                    Err(err) => match err.downcast::<&'static str>() {
                        Ok(msg) => format!("processing panicked: {msg}"),
                        Err(_) => String::from("processing panicked"),
                    },
                };

                self.push_message(
                    PanicDiagnostic { message }
                        .with_file_path(path.to_string())
                        .into(),
                );
            }
        }
    }

    fn store_path(&self, path: BiomePath) {
        self.evaluated_paths.pin().insert(path);
    }
}
