use crate::TraversalSummary;
use crate::runner::collector::Collector;
use crate::runner::diagnostics::{
    CIFormatDiffDiagnostic, ContentDiffAdvice, FormatDiffDiagnostic, SearchDiagnostic,
};
use crate::runner::execution::Execution;
use crate::runner::impls::commands::traversal::TraversalOutput;
use biome_diagnostics::{DiagnosticExt, Error, Resource, SharedSourceCode};
use biome_service::workspace::{TraversalMessage as Message, TraverseResult};
use camino::{Utf8Path, Utf8PathBuf};

pub(crate) struct DefaultCollector {
    working_directory: Option<Utf8PathBuf>,
    diagnostics: Vec<Error>,
}

impl DefaultCollector {
    pub(crate) fn new(working_directory: Option<&Utf8Path>) -> Self {
        Self {
            working_directory: working_directory.map(Utf8Path::to_path_buf),
            diagnostics: Vec::new(),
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
    ) {
        let file_path = self.to_relative_file_path(file_path);
        let source_code = SharedSourceCode::new(source_code);
        self.diagnostics.extend(diagnostics.map(|diag| {
            diag.with_file_path(file_path.as_str())
                .with_file_source_code(&source_code)
        }));
    }
}

impl Collector for DefaultCollector {
    type Result = TraversalOutput;

    fn collect(mut self, result: TraverseResult, execution: &dyn Execution) -> Self::Result {
        for msg in result.messages {
            match msg {
                Message::Error {
                    diagnostic,
                    use_relative_path,
                } => {
                    let mut err = Error::from(*diagnostic);
                    if use_relative_path && let Some(Resource::File(path)) = err.location().resource
                    {
                        let path = self.to_relative_file_path(path);
                        err = err.with_file_path(path);
                    }
                    self.diagnostics.push(err);
                }
                Message::Diagnostics {
                    file_path,
                    source_code,
                    diagnostics,
                } => self.collect_diagnostics(
                    &file_path,
                    source_code,
                    diagnostics.into_iter().map(Error::from),
                ),
                Message::SearchMatches {
                    file_path,
                    source_code,
                    matches,
                } => self.collect_diagnostics(
                    &file_path,
                    source_code,
                    matches
                        .into_iter()
                        .map(|range| SearchDiagnostic.with_file_span(range)),
                ),
                Message::Diff {
                    file_name,
                    old,
                    new,
                    severity,
                } => {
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
            }
        }
        let stats = result.stats;
        TraversalOutput {
            summary: TraversalSummary {
                duration: result.duration,
                scanner_duration: None,
                changed: stats.changed,
                unchanged: stats.unchanged,
                skipped: stats.skipped,
                matches: stats.matches,
                errors: stats.errors,
                warnings: stats.warnings,
                infos: stats.infos,
                suggested_fixes_skipped: stats.suggested_fixes_skipped,
                diagnostics_not_printed: stats.diagnostics_not_printed,
            },
            diagnostics: self.diagnostics,
            evaluated_paths: result.evaluated_paths,
            traversal_errors: stats.traversal_errors,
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
        let collector = DefaultCollector::new(None);
        let matches = (0u32..3)
            .map(|offset| TextRange::at(TextSize::from(offset), 1.into()))
            .collect();
        let result = TraverseResult {
            duration: Default::default(),
            evaluated_paths: vec![],
            stats: Default::default(),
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
