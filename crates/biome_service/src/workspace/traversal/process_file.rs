use super::diagnostics::{ResultExt, ResultIoExt, SkippedDiagnostic, UnhandledDiagnostic};
use super::{Traversal, TraversalMessage as Message, TraversalMode, TraversalOptions};
use crate::diagnostics::FileTooLarge;
use crate::workspace::{
    ChangeFileParams, FeatureName, FeaturesBuilder, FeaturesSupported, FileContent,
    FileExistsParams, FileGuard, IgnoreKind, OpenFileParams, PatternId, ProcessFileParams,
    ProjectKey, SearchLanguage,
};
use crate::{Workspace, WorkspaceError};
use biome_analyze::RuleCategoriesBuilder;
use biome_diagnostics::{
    Category, Diagnostic, DiagnosticExt, DiagnosticTags, Error, Severity, category,
};
use biome_fs::{
    BiomePath, File, FileSystem, OpenOptions, TraversalContext, resolve_symbolic_link_target,
};
use biome_languages::DocumentFileSource;
use std::panic::RefUnwindSafe;

#[derive(Debug)]
pub(super) enum FileStatus {
    Changed(Option<ChangeFileParams>),
    Unchanged,
    Ignored,
}

type FileResult = Result<FileStatus, Error>;

pub(super) fn document_file_source(
    fs: &dyn FileSystem,
    biome_path: &BiomePath,
) -> DocumentFileSource {
    let source = DocumentFileSource::from_path(biome_path.as_path(), false);
    if source != DocumentFileSource::Unknown {
        return source;
    }

    resolve_symbolic_link_target(fs, biome_path.as_path())
        .ok()
        .flatten()
        .map_or(source, |target| {
            DocumentFileSource::from_path(&target, false)
        })
}

pub(super) trait ProcessFile: Send + Sync + RefUnwindSafe + Sized {
    fn features(&self) -> (FeatureName, FeatureName);
    fn category(&self) -> &'static Category;
    fn write(&self) -> bool;

    fn process_file(
        &self,
        ctx: &Traversal<'_, Self>,
        file: &mut WorkspaceFile,
        features: &FeaturesSupported,
    ) -> FileResult;
}

impl<P: ProcessFile> Traversal<'_, P> {
    pub(super) fn execute(&self, path: &BiomePath) -> FileResult {
        let file_features = self.file_features.pin().get(path).cloned();
        let file_features = match file_features {
            Some(features) => features,
            None => self
                .file_features(path, IgnoreKind::Ancestors)
                .with_file_path_and_code_and_tags(
                    path.to_string(),
                    category!("fs/missingHandler"),
                    DiagnosticTags::VERBOSE,
                )?,
        };

        if file_features.is_ignored() || file_features.is_not_enabled() {
            return Ok(FileStatus::Ignored);
        }
        if file_features.is_not_supported()
            || !document_file_source(self.workspace.fs(), path).is_readable()
        {
            return Err(UnhandledDiagnostic.with_file_path(path.to_string()));
        }

        let mut file = WorkspaceFile::new(
            self.workspace,
            self.project_key,
            path.clone(),
            self.processor.write(),
        )?;
        let result = file.guard.check_file_size()?;
        if result.is_too_large() {
            self.push_diagnostic(
                FileTooLarge::from(result)
                    .with_file_path(path.to_string())
                    .with_category(self.processor.category()),
            );
            return Ok(FileStatus::Ignored);
        }
        self.processor.process_file(self, &mut file, &file_features)
    }
}

impl TraversalMode {
    /// Returns the requested and excluded features for file selection and stdin.
    pub fn features(self) -> (FeatureName, FeatureName) {
        match self {
            Self::Check | Self::Ci => (
                FeaturesBuilder::new().with_all().without_search().build(),
                FeaturesBuilder::new().with_search().build(),
            ),
            Self::Lint => (
                FeaturesBuilder::new().with_linter().build(),
                FeaturesBuilder::new()
                    .with_formatter()
                    .with_assist()
                    .with_search()
                    .build(),
            ),
            Self::Format => (
                FeaturesBuilder::new().with_formatter().build(),
                FeaturesBuilder::new()
                    .with_linter()
                    .with_assist()
                    .with_search()
                    .build(),
            ),
        }
    }
}

impl ProcessFile for TraversalOptions {
    fn features(&self) -> (FeatureName, FeatureName) {
        self.mode.features()
    }

    fn category(&self) -> &'static Category {
        match self.mode {
            TraversalMode::Check => category!("check"),
            TraversalMode::Ci => category!("ci"),
            TraversalMode::Lint => category!("lint"),
            TraversalMode::Format => category!("format"),
        }
    }

    fn write(&self) -> bool {
        self.write
    }

    fn process_file(
        &self,
        ctx: &Traversal<'_, Self>,
        file: &mut WorkspaceFile,
        features: &FeaturesSupported,
    ) -> FileResult {
        let check = matches!(self.mode, TraversalMode::Check | TraversalMode::Ci);
        let format_only = self.mode == TraversalMode::Format;
        let mut categories = RuleCategoriesBuilder::default().with_syntax();
        if !format_only && features.supports_lint() {
            categories = categories.with_lint();
        }
        if check && features.supports_assist() {
            categories = categories.with_assist();
        }

        let result = ctx
            .workspace
            .process_file(ProcessFileParams {
                project_key: ctx.project_key,
                path: file.path.clone(),
                content: FileContent::FromServer,
                categories: categories.build(),
                only: self.only.clone(),
                skip: self.skip.clone(),
                enabled_rules: vec![],
                fix_file_mode: self.fix_file_mode,
                suppression_reason: self.suppression_reason.clone(),
                format: format_only || (check && features.supports_format()),
                write: self.write,
                include_code_fix: !format_only,
                max_diagnostics: Some(self.max_diagnostics),
                diagnostic_level: self.diagnostic_level,
                enforce_assist: self.enforce_assist,
                skip_parse_errors: self.skip_parse_errors,
            })
            .with_file_path_and_code(file.path.to_string(), self.category())?;

        if self.fix_file_mode.is_some() {
            ctx.push_message(Message::SkippedFixes {
                skipped_suggested_fixes: result.skipped_suggested_fixes,
            });
        }

        if result.parse_errors > 0 && self.skip_parse_errors {
            ctx.push_message(
                SkippedDiagnostic
                    .with_file_path(file.path.to_string())
                    .into(),
            );
            return Ok(if check {
                FileStatus::Unchanged
            } else {
                FileStatus::Ignored
            });
        }

        let output = result.output;
        let mut diagnostics = result.diagnostics;
        if format_only {
            diagnostics.retain(|diagnostic| diagnostic.severity() >= Severity::Error);
        }
        if format_only || !diagnostics.is_empty() || result.skipped_diagnostics > 0 {
            // Fixes report diagnostics against the updated source. A formatting
            // diff, on the other hand, still refers to the original input.
            let source_code = if diagnostics.is_empty() {
                String::new()
            } else if (self.mode == TraversalMode::Lint || self.fix_file_mode.is_some())
                && let Some(output) = &output
            {
                output.clone()
            } else {
                file.input()?
            };
            ctx.push_message(Message::Diagnostics {
                file_path: file.path.to_string(),
                source_code,
                diagnostics,
                skipped_diagnostics: result.skipped_diagnostics as u32,
                errors: result.errors,
                warnings: result.warnings,
                infos: result.infos,
            });
        }

        let format_failed = result.format_with_errors_disabled && (format_only || check);
        if format_failed {
            let error =
                WorkspaceError::format_with_errors_disabled().with_file_path(file.path.to_string());
            if format_only {
                return Err(error);
            }
            ctx.push_message(error.into());
        }

        if let Some(output) = output {
            if self.write {
                let changed = file.write_to_disk(output)?;
                if !format_failed {
                    return Ok(FileStatus::Changed(changed));
                }
            } else {
                ctx.push_message(Message::Diff {
                    file_name: file.path.to_string(),
                    old: file.input()?,
                    new: output,
                });
            }
        }
        if format_failed {
            ctx.push_message(Message::Failure);
        }
        Ok(FileStatus::Unchanged)
    }
}

pub(super) struct Search {
    pub(super) pattern: PatternId,
    pub(super) language: SearchLanguage,
}

impl ProcessFile for Search {
    fn features(&self) -> (FeatureName, FeatureName) {
        (
            FeaturesBuilder::new().with_search().build(),
            FeaturesBuilder::new().with_all().without_search().build(),
        )
    }

    fn category(&self) -> &'static Category {
        category!("search")
    }

    fn write(&self) -> bool {
        false
    }

    fn process_file(
        &self,
        ctx: &Traversal<'_, Self>,
        file: &mut WorkspaceFile,
        _features: &FeaturesSupported,
    ) -> FileResult {
        let source = document_file_source(ctx.workspace.fs(), &file.path);
        let compatible = match self.language {
            #[cfg(feature = "lang_js")]
            SearchLanguage::Js => source.is_javascript_like(),
            #[cfg(feature = "lang_css")]
            SearchLanguage::Css => source.is_css_like(),
            SearchLanguage::Json => source.is_json_like(),
            #[cfg(not(all(feature = "lang_js", feature = "lang_css")))]
            _ => false,
        };
        if !compatible {
            return Ok(FileStatus::Ignored);
        }

        let result = file
            .guard
            .search_pattern(&self.pattern)
            .with_file_path_and_code(file.path.to_string(), self.category())?;
        if !result.matches.is_empty() {
            ctx.push_message(Message::SearchMatches {
                file_path: file.path.to_string(),
                source_code: file.input()?,
                matches: result.matches,
            });
        }
        Ok(FileStatus::Unchanged)
    }
}

/// Holds the scanned workspace document and the filesystem handle for a processed file.
pub(super) struct WorkspaceFile<'app> {
    guard: FileGuard<'app, dyn Workspace + 'app>,
    file: Box<dyn File>,
    path: BiomePath,
}

impl<'app> WorkspaceFile<'app> {
    /// Borrows an indexed document or opens a temporary one from disk.
    fn new(
        workspace: &'app dyn Workspace,
        project_key: ProjectKey,
        path: BiomePath,
        write: bool,
    ) -> Result<Self, Error> {
        let open_options = OpenOptions::default().read(true).write(write);

        let mut file = workspace
            .fs()
            .open_with_options(path.as_path(), open_options)
            .with_file_path(path.to_string())?;

        if workspace.file_exists(FileExistsParams {
            file_path: path.clone(),
        })? {
            let guard = FileGuard::borrowed(workspace, project_key, path.clone())
                .with_file_path_and_code(path.to_string(), category!("internalError/fs"))?;
            Ok(Self { guard, path, file })
        } else {
            let guard = FileGuard::new(workspace, project_key, path.clone())
                .with_file_path_and_code(path.to_string(), category!("internalError/fs"))?;
            let mut input = String::new();
            file.read_to_string(&mut input)
                .with_file_path(path.to_string())?;
            workspace.open_file(OpenFileParams {
                project_key,
                document_file_source: None,
                path: path.clone(),
                content: FileContent::from_client(input),
                persist_node_cache: false,
                inline_config: None,
                editor_features: None,
            })?;
            Ok(Self { guard, path, file })
        }
    }

    fn input(&self) -> Result<String, WorkspaceError> {
        self.guard.get_file_content()
    }

    fn write_to_disk(&mut self, content: String) -> Result<Option<ChangeFileParams>, Error> {
        self.file
            .set_content(content.as_bytes())
            .with_file_path(self.path.to_string())?;
        // A temporary document closes when the worker drops its guard. Only
        // borrowed documents will still need their disk view updated.
        Ok((!self.guard.close_on_drop).then(|| ChangeFileParams {
            project_key: self.guard.project_key,
            path: self.path.clone(),
            content,
            version: self.file.file_version(),
            inline_config: None,
            editor_features: None,
        }))
    }
}

#[cfg(test)]
#[path = "process_file.tests.rs"]
mod tests;
