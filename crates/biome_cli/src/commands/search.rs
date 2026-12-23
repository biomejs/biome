use crate::CliDiagnostic;
use crate::cli_options::CliOptions;
use crate::runner::execution::{AnalyzerSelectors, Execution};
use crate::runner::impls::commands::traversal::TraversalCommand;
use crate::runner::impls::executions::summary_verb::SummaryVerbExecution;
use biome_configuration::vcs::VcsConfiguration;
use biome_configuration::{Configuration, FilesConfiguration};
use biome_console::{Console, MarkupBuf};
use biome_deserialize::Merge;
use biome_diagnostics::{Category, category};
use biome_fs::FileSystem;
use biome_service::workspace::{
    DropPatternParams, ParsePatternParams, PatternId, ScanKind, SearchLanguage, TraversalPlan,
};
use biome_service::{Workspace, WorkspaceError};
use camino::Utf8PathBuf;
use std::ffi::OsString;
use std::time::Duration;

pub(crate) struct SearchCommandPayload {
    pub(crate) files_configuration: Option<FilesConfiguration>,
    pub(crate) paths: Vec<OsString>,
    pub(crate) pattern: String,
    pub(crate) language: Option<SearchLanguage>,
    pub(crate) stdin_file_path: Option<String>,
    pub(crate) vcs_configuration: Option<VcsConfiguration>,
}

struct SearchExecution {
    /// The required `PATTERN` argument is the GritQL pattern to find. It must be a search pattern
    /// because rewrites are not supported.
    pattern: PatternId,

    /// Selects the language grammar used for the pattern and searched code: CSS, JavaScript, or JSON.
    ///
    /// GritQL patterns are specific to their target grammar, so a search cannot target multiple
    /// languages at once.
    ///
    /// Defaults to `javascript`.
    language: Option<SearchLanguage>,

    stdin_file_path: Option<String>,
}

impl Execution for SearchExecution {
    fn on_post_crawl(&self, workspace: &dyn Workspace) -> Result<(), WorkspaceError> {
        workspace.drop_pattern(DropPatternParams {
            pattern: self.pattern.clone(),
        })
    }

    fn is_vcs_targeted(&self) -> bool {
        false
    }

    fn get_stdin_file_path(&self) -> Option<&str> {
        self.stdin_file_path.as_deref()
    }

    fn as_diagnostic_category(&self) -> &'static Category {
        category!("search")
    }

    fn is_search(&self) -> bool {
        true
    }

    fn requires_write_access(&self) -> bool {
        false
    }

    fn analyzer_selectors(&self) -> AnalyzerSelectors {
        AnalyzerSelectors::default()
    }

    fn traversal_plan(&self, _options: &CliOptions) -> TraversalPlan {
        TraversalPlan::Search {
            pattern: self.pattern.clone(),
            language: self.language.clone().unwrap_or_default(),
        }
    }

    fn summary_phrase(&self, files: usize, duration: &Duration) -> MarkupBuf {
        SummaryVerbExecution.summary_verb("Searched", files, duration)
    }
}

impl TraversalCommand for SearchCommandPayload {
    fn command_name(&self) -> &'static str {
        "search"
    }

    fn minimal_scan_kind(&self) -> Option<ScanKind> {
        Some(ScanKind::KnownFiles)
    }
    fn get_execution(
        &self,
        _cli_options: &CliOptions,
        _console: &mut dyn Console,
        workspace: &dyn Workspace,
    ) -> Result<Box<dyn Execution>, CliDiagnostic> {
        let pattern = workspace
            .parse_pattern(ParsePatternParams {
                pattern: self.pattern.clone(),
                default_language: self.language.clone().unwrap_or_default(),
            })?
            .pattern_id;
        Ok(Box::new(SearchExecution {
            stdin_file_path: self.stdin_file_path.clone(),
            language: self.language.clone(),
            pattern,
        }))
    }

    fn merge_configuration(
        &mut self,
        mut loaded_configuration: Configuration,
        _loaded_directory: Option<Utf8PathBuf>,
        _loaded_file: Option<Utf8PathBuf>,
        _fs: &dyn FileSystem,
        _console: &mut dyn Console,
    ) -> Result<Configuration, WorkspaceError> {
        loaded_configuration
            .files
            .merge_with(self.files_configuration.clone());
        loaded_configuration
            .vcs
            .merge_with(self.vcs_configuration.clone());

        Ok(loaded_configuration)
    }

    fn get_files_to_process(
        &self,
        _fs: &dyn FileSystem,
        _configuration: &Configuration,
    ) -> Result<Vec<OsString>, CliDiagnostic> {
        Ok(self.paths.clone())
    }
}
