use crate::TraversalSummary;
use crate::runner::collector::Collector;
use crate::runner::diagnostics::{
    CIFormatDiffDiagnostic, ContentDiffAdvice, FormatDiffDiagnostic, SearchDiagnostic,
};
use crate::runner::execution::Execution;
use crate::runner::impls::commands::traversal::TraversalOutput;
use biome_diagnostics::{
    DiagnosticExt, DiagnosticTags, Error, Resource, Severity, SharedSourceCode,
};
use biome_service::workspace::{
    TraversalMessage as Message, TraversalStat as MessageStat, TraverseResult,
};
use camino::{Utf8Path, Utf8PathBuf};

pub(crate) struct DefaultCollector {
    max_diagnostics: u32,
    verbose: bool,
    diagnostic_level: Severity,
    working_directory: Option<Utf8PathBuf>,
    diagnostics: Vec<Error>,
    summary: TraversalSummary,
}

impl DefaultCollector {
    pub(crate) fn new(working_directory: Option<&Utf8Path>) -> Self {
        Self {
            diagnostic_level: Severity::Hint,
            verbose: false,
            max_diagnostics: 20,
            working_directory: working_directory.map(Utf8Path::to_path_buf),
            diagnostics: Vec::new(),
            summary: TraversalSummary::default(),
        }
    }

    pub(crate) fn with_verbose(mut self, verbose: bool) -> Self {
        self.verbose = verbose;
        self
    }

    pub(crate) fn with_max_diagnostics(mut self, value: u32) -> Self {
        self.max_diagnostics = value;
        self
    }

    pub(crate) fn with_diagnostic_level(mut self, value: Severity) -> Self {
        self.diagnostic_level = value;
        self
    }

    fn should_skip_diagnostic(&self, severity: Severity, tags: DiagnosticTags) -> bool {
        severity < self.diagnostic_level || (tags.is_verbose() && !self.verbose)
    }

    fn should_collect(&mut self) -> bool {
        if self.diagnostics.len() < self.max_diagnostics as usize {
            true
        } else {
            self.summary.diagnostics_not_printed += 1;
            false
        }
    }

    fn to_relative_file_path(&self, path: &str) -> String {
        let path = Utf8Path::new(path);
        self.working_directory
            .as_ref()
            .and_then(|wd| path.strip_prefix(wd).ok())
            .unwrap_or(path)
            .to_string()
    }

    fn collect_diagnostics(
        &mut self,
        file_path: &str,
        source_code: String,
        diagnostics: impl Iterator<Item = Error>,
        mut totals: (u32, u32, u32),
        is_ci: bool,
    ) {
        let file_path = self.to_relative_file_path(file_path);
        let source_code = SharedSourceCode::new(source_code);
        for diag in diagnostics {
            let severity = diag.severity();
            if self.should_skip_diagnostic(severity, diag.tags()) {
                // Workspace totals include verbose diagnostics even when the CLI hides them.
                match severity {
                    Severity::Error => totals.0 = totals.0.saturating_sub(1),
                    Severity::Warning => totals.1 = totals.1.saturating_sub(1),
                    Severity::Information => totals.2 = totals.2.saturating_sub(1),
                    _ => {}
                }
                continue;
            }

            if self.should_collect() || is_ci {
                self.diagnostics.push(
                    diag.with_file_path(file_path.as_str())
                        .with_file_source_code(&source_code),
                );
            }
        }
        self.summary.errors += totals.0;
        self.summary.warnings += totals.1;
        self.summary.infos += totals.2;
    }
}

impl Collector for DefaultCollector {
    type Result = TraversalOutput;

    fn collect(mut self, result: TraverseResult, execution: &dyn Execution) -> Self::Result {
        let mut traversal_errors = 0;
        self.summary.duration = result.duration;
        for msg in result.messages {
            match msg {
                Message::SkippedFixes {
                    skipped_suggested_fixes,
                } => {
                    self.summary.suggested_fixes_skipped += skipped_suggested_fixes;
                }
                Message::Failure => {
                    self.summary.errors += 1;
                }
                Message::Error {
                    diagnostic,
                    is_traversal_error,
                    use_relative_path,
                } => {
                    let mut err = Error::from(*diagnostic);
                    if is_traversal_error {
                        self.summary.errors += 1;
                        traversal_errors += 1;
                    }
                    if self.should_skip_diagnostic(err.severity(), err.tags()) {
                        continue;
                    }
                    if !is_traversal_error && err.severity() == Severity::Warning {
                        self.summary.warnings += 1;
                    } else if err.severity() == Severity::Information {
                        self.summary.infos += 1;
                    }
                    if self.should_collect() {
                        if use_relative_path
                            && let Some(Resource::File(path)) = err.location().resource
                        {
                            let path = self.to_relative_file_path(path);
                            err = err.with_file_path(path);
                        }
                        self.diagnostics.push(err);
                    }
                }
                Message::Diagnostics {
                    file_path,
                    source_code,
                    diagnostics,
                    skipped_diagnostics,
                    errors,
                    warnings,
                    infos,
                } => {
                    self.summary.diagnostics_not_printed += skipped_diagnostics;
                    self.collect_diagnostics(
                        &file_path,
                        source_code,
                        diagnostics.into_iter().map(Error::from),
                        (errors as u32, warnings as u32, infos as u32),
                        execution.is_ci(),
                    );
                }
                Message::SearchMatches {
                    file_path,
                    source_code,
                    matches,
                } => {
                    self.summary.matches += matches.len();
                    self.collect_diagnostics(
                        &file_path,
                        source_code,
                        matches
                            .into_iter()
                            .map(|range| SearchDiagnostic.with_file_span(range)),
                        (0, 0, 0),
                        execution.is_ci(),
                    );
                }
                Message::Diff {
                    file_name,
                    old,
                    new,
                } => {
                    let is_error = execution.is_ci()
                        || execution.is_format()
                        || execution.is_check() && !execution.requires_write_access();
                    let severity = if is_error {
                        self.summary.errors += 1;
                        Severity::Error
                    } else {
                        Severity::Hint
                    };
                    if self.should_skip_diagnostic(severity, DiagnosticTags::empty())
                        || !self.should_collect()
                    {
                        continue;
                    }
                    let file_path = self.to_relative_file_path(&file_name);
                    let source = SharedSourceCode::new(old.clone());
                    let diff = ContentDiffAdvice { old, new };
                    let diag = if execution.is_ci() {
                        CIFormatDiffDiagnostic { diff }.with_severity(severity)
                    } else {
                        FormatDiffDiagnostic { diff }.with_severity(severity)
                    };
                    self.diagnostics.push(
                        diag.with_file_source_code(&source)
                            .with_file_path(file_path),
                    );
                }
                Message::Stats(stats) => match stats {
                    MessageStat::Changed => self.summary.changed += 1,
                    MessageStat::Unchanged => self.summary.unchanged += 1,
                    MessageStat::Skipped => self.summary.skipped += 1,
                },
            }
        }
        TraversalOutput {
            summary: self.summary,
            diagnostics: self.diagnostics,
            evaluated_paths: result.evaluated_paths,
            traversal_errors,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::DefaultCollector;
    use crate::runner::collector::Collector;
    use crate::runner::test_utils::TestExecution;
    use biome_rowan::{TextRange, TextSize};
    use biome_service::workspace::{TraversalMessage, TraverseResult};

    #[test]
    fn diagnostics_of_one_file_share_its_source_text() {
        let collector = DefaultCollector::new(None).with_max_diagnostics(u32::MAX);
        let matches = (0u32..3)
            .map(|offset| TextRange::at(TextSize::from(offset), 1.into()))
            .collect();
        let result = TraverseResult {
            duration: Default::default(),
            evaluated_paths: vec![],
            messages: vec![TraversalMessage::SearchMatches {
                file_path: "file.json".to_string(),
                source_code: "abc".to_string(),
                matches,
            }],
        };
        let collected = collector
            .collect(result, &TestExecution { write: false })
            .diagnostics;
        assert_eq!(collected.len(), 3);
        let texts: Vec<_> = collected
            .iter()
            .map(|diagnostic| diagnostic.location().source_code.unwrap().text.as_ptr())
            .collect();
        assert!(
            texts.iter().all(|text| *text == texts[0]),
            "each diagnostic holds its own copy of the source text"
        );
    }
}
