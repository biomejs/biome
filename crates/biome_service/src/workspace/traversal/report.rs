use super::{Traversal, TraversalDiagnosticOptions, TraversalMessage, TraversalStats};
use crate::workspace::ProcessFileResult;
use biome_diagnostics::{Diagnostic as _, DiagnosticTags, Error, Severity, serde::Diagnostic};
use biome_fs::BiomePath;
use biome_rowan::TextRange;
use std::sync::{MutexGuard, PoisonError};

pub(super) struct TraversalReport {
    pub(super) stats: TraversalStats,
    pub(super) messages: Vec<TraversalMessage>,
    remaining: usize,
}

impl TraversalReport {
    pub(super) fn new(max_diagnostics: u32) -> Self {
        Self {
            stats: TraversalStats::default(),
            messages: Vec::new(),
            remaining: max_diagnostics as usize,
        }
    }

    fn take_diagnostics(&mut self, count: usize) -> usize {
        let retained = count.min(self.remaining);
        self.remaining -= retained;
        self.stats.diagnostics_not_printed += (count - retained) as u32;
        retained
    }

    fn retain_batch<T>(&mut self, batch: &mut Vec<T>, keep_all: bool) -> bool {
        let retained = self.take_diagnostics(batch.len());
        if keep_all {
            return !batch.is_empty();
        }
        if retained == 0 {
            return false;
        }
        batch.truncate(retained);
        batch.shrink_to_fit();
        true
    }
}

impl TraversalDiagnosticOptions {
    fn includes(&self, severity: Severity, tags: DiagnosticTags) -> bool {
        severity >= self.diagnostic_level && (self.verbose || !tags.is_verbose())
    }
}

impl<P> Traversal<'_, P> {
    /// Hold the guard while selecting and appending a batch to preserve arrival
    /// order. Release it before calling the workspace.
    pub(super) fn report(&self) -> MutexGuard<'_, TraversalReport> {
        self.report.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn push_error(&self, error: Error) {
        self.record_error(Diagnostic::new(error), false, true);
    }

    pub(super) fn record_error(
        &self,
        diagnostic: Diagnostic,
        is_traversal_error: bool,
        use_relative_path: bool,
    ) {
        let mut report = self.report();
        if is_traversal_error {
            report.stats.errors += 1;
            report.stats.traversal_errors += 1;
        }
        let severity = diagnostic.severity();
        if !self.diagnostics.includes(severity, diagnostic.tags()) {
            return;
        }
        if !is_traversal_error && severity == Severity::Warning {
            report.stats.warnings += 1;
        } else if severity == Severity::Information {
            report.stats.infos += 1;
        }
        if report.take_diagnostics(1) != 0 {
            report.messages.push(TraversalMessage::Error {
                diagnostic: Box::new(diagnostic),
                use_relative_path,
            });
        }
    }

    pub(super) fn record_diagnostics(
        &self,
        path: &BiomePath,
        source_code: String,
        mut result: ProcessFileResult,
        is_ci: bool,
    ) {
        // Per-file totals include diagnostics omitted by the analyzer's limit.
        // Subtract only the diagnostics hidden by the reporting filters.
        result.diagnostics.retain(|diagnostic| {
            let severity = diagnostic.severity();
            if self.diagnostics.includes(severity, diagnostic.tags()) {
                return true;
            }
            match severity {
                Severity::Error => result.errors = result.errors.saturating_sub(1),
                Severity::Warning => result.warnings = result.warnings.saturating_sub(1),
                Severity::Information => result.infos = result.infos.saturating_sub(1),
                _ => {}
            }
            false
        });

        let mut report = self.report();
        report.stats.errors += result.errors as u32;
        report.stats.warnings += result.warnings as u32;
        report.stats.infos += result.infos as u32;
        report.stats.diagnostics_not_printed += result.skipped_diagnostics as u32;
        // CI reports every diagnostic returned by each file, but they still
        // consume the shared allowance for diffs and standalone errors.
        if report.retain_batch(&mut result.diagnostics, is_ci) {
            report.messages.push(TraversalMessage::Diagnostics {
                file_path: path.to_string(),
                source_code,
                diagnostics: result.diagnostics,
            });
        }
    }

    pub(super) fn record_diff(
        &self,
        path: &BiomePath,
        old: String,
        new: String,
        severity: Severity,
    ) {
        let mut report = self.report();
        if severity == Severity::Error {
            report.stats.errors += 1;
        }
        if self.diagnostics.includes(severity, DiagnosticTags::empty())
            && report.take_diagnostics(1) != 0
        {
            report.messages.push(TraversalMessage::Diff {
                file_name: path.to_string(),
                old,
                new,
                severity,
            });
        }
    }

    pub(super) fn record_matches(
        &self,
        path: &BiomePath,
        source_code: String,
        mut matches: Vec<TextRange>,
    ) {
        let mut report = self.report();
        report.stats.matches += matches.len();
        if !self
            .diagnostics
            .includes(Severity::Information, DiagnosticTags::empty())
        {
            return;
        }
        if report.retain_batch(&mut matches, false) {
            report.messages.push(TraversalMessage::SearchMatches {
                file_path: path.to_string(),
                source_code,
                matches,
            });
        }
    }
}
