//! Shared fixtures for unit tests of the runner.

use crate::runner::execution::{AnalyzerSelectors, Execution};
use biome_console::MarkupBuf;
use biome_diagnostics::{Category, category};
use biome_service::workspace::{FeatureName, FeaturesBuilder, FeaturesSupported, SupportKind};
use std::time::Duration;

#[derive(Debug)]
pub(crate) struct TestExecution {
    pub(crate) write: bool,
}

impl Execution for TestExecution {
    fn wanted_features(&self) -> FeatureName {
        FeaturesBuilder::new().with_all().build()
    }

    fn not_requested_features(&self) -> FeatureName {
        FeaturesBuilder::new().build()
    }

    fn can_handle(&self, _features: FeaturesSupported) -> bool {
        true
    }

    fn is_vcs_targeted(&self) -> bool {
        false
    }

    fn supports_kind(&self, _file_features: &FeaturesSupported) -> Option<SupportKind> {
        None
    }

    fn get_stdin_file_path(&self) -> Option<&str> {
        None
    }

    fn as_diagnostic_category(&self) -> &'static Category {
        category!("check")
    }

    fn requires_write_access(&self) -> bool {
        self.write
    }

    fn analyzer_selectors(&self) -> AnalyzerSelectors {
        AnalyzerSelectors::default()
    }

    fn summary_phrase(&self, _files: usize, _duration: &Duration) -> MarkupBuf {
        MarkupBuf::default()
    }
}
