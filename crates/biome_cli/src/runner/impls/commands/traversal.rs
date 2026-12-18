use crate::cli_options::CliOptions;
use crate::runner::CommandRunner;
use crate::runner::crawler::EvaluatedPath;
use crate::runner::execution::Execution;
use crate::runner::impls::collectors::default::DefaultCollector;
use crate::runner::impls::crawlers::default::DefaultCrawler;
use crate::runner::impls::finalizers::default::DefaultFinalizer;
use crate::runner::impls::handlers::default::DefaultHandler;
use crate::runner::process_file::ProcessFile;
use crate::{CliDiagnostic, TraversalSummary};
use biome_configuration::Configuration;
use biome_console::Console;
use biome_diagnostics::Error;
use biome_fs::FileSystem;
use biome_service::workspace::ScanKind;
use biome_service::{Workspace, WorkspaceError};
use camino::Utf8PathBuf;
use std::ffi::OsString;
use std::ops::{Deref, DerefMut};

/// A trait that returns a [TraverseResult] from a traversal command.
pub(crate) struct TraversalCommandImpl<C, P>(pub C)
where
    P: ProcessFile,
    C: TraversalCommand<ProcessFile = P>;

impl<C, P> Deref for TraversalCommandImpl<C, P>
where
    P: ProcessFile,
    C: TraversalCommand<ProcessFile = P>,
{
    type Target = C;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<C, P> DerefMut for TraversalCommandImpl<C, P>
where
    P: ProcessFile,
    C: TraversalCommand<ProcessFile = P>,
{
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

pub(crate) trait TraversalCommand {
    type ProcessFile: ProcessFile;

    /// Alias of [CommandRunner::command_name]
    fn command_name(&self) -> &'static str;

    /// Alias of [CommandRunner::is_watch_mode]
    fn is_watch_mode(&self) -> bool {
        false
    }

    /// Alias of [CommandRunner::minimal_scan_kind]
    fn minimal_scan_kind(&self) -> Option<ScanKind>;

    /// Alias of [CommandRunner::get_execution]
    fn get_execution(
        &self,
        cli_options: &CliOptions,
        console: &mut dyn Console,
        workspace: &dyn Workspace,
    ) -> Result<Box<dyn Execution>, CliDiagnostic>;

    /// Alias of [CommandRunner::configuration_overrides]
    fn configuration_overrides(
        &mut self,
        loaded_configuration: &Configuration,
        loaded_directory: Option<Utf8PathBuf>,
        loaded_file: Option<Utf8PathBuf>,
    ) -> Result<Configuration, WorkspaceError>;

    /// Alias of [CommanderRunner::get_files_to_process]
    fn get_files_to_process(
        &self,
        fs: &dyn FileSystem,
        configuration: &Configuration,
    ) -> Result<Vec<OsString>, CliDiagnostic>;

    /// Alias of [CommandRunner::check_incompatible_arguments]
    fn check_incompatible_arguments(&self) -> Result<(), CliDiagnostic> {
        Ok(())
    }
}

impl<C, P> CommandRunner for TraversalCommandImpl<C, P>
where
    P: ProcessFile,
    C: TraversalCommand<ProcessFile = P>,
{
    type CrawlerOutput = TraverseResult;
    type Collector = DefaultCollector;
    type Crawler = DefaultCrawler<Self::ProcessFile>;
    type Finalizer = DefaultFinalizer;
    type Handler = DefaultHandler;
    type ProcessFile = P;

    /// The name of the command that will appear in the diagnostics
    fn command_name(&self) -> &'static str {
        self.deref().command_name()
    }

    fn requires_crawling(&self) -> bool {
        true
    }

    fn is_watch_mode(&self) -> bool {
        self.deref().is_watch_mode()
    }

    /// The [ScanKind] to use for this command
    fn minimal_scan_kind(&self) -> Option<ScanKind> {
        self.deref().minimal_scan_kind()
    }

    fn collector(
        &self,
        fs: &dyn FileSystem,
        execution: &dyn Execution,
        cli_options: &CliOptions,
    ) -> Self::Collector {
        DefaultCollector::new(fs.working_directory().as_deref())
            .with_verbose(cli_options.verbose)
            .with_diagnostic_level(cli_options.diagnostic_level)
            .with_max_diagnostics(execution.get_max_diagnostics(cli_options))
    }

    fn configuration_overrides(
        &mut self,
        loaded_configuration: &Configuration,
        loaded_directory: Option<Utf8PathBuf>,
        loaded_file: Option<Utf8PathBuf>,
    ) -> Result<Configuration, WorkspaceError> {
        self.deref_mut().configuration_overrides(
            loaded_configuration,
            loaded_directory,
            loaded_file,
        )
    }

    fn get_files_to_process(
        &self,
        fs: &dyn FileSystem,
        configuration: &Configuration,
    ) -> Result<Vec<OsString>, CliDiagnostic> {
        self.deref().get_files_to_process(fs, configuration)
    }

    fn get_execution(
        &self,
        cli_options: &CliOptions,
        console: &mut dyn Console,
        workspace: &dyn Workspace,
    ) -> Result<Box<dyn Execution>, CliDiagnostic> {
        self.deref().get_execution(cli_options, console, workspace)
    }

    fn check_incompatible_arguments(&self) -> Result<(), CliDiagnostic> {
        self.deref().check_incompatible_arguments()
    }
}

pub(crate) struct TraverseResult {
    pub(crate) summary: TraversalSummary,
    pub(crate) evaluated_paths: Vec<EvaluatedPath>,
    pub(crate) diagnostics: Vec<Error>,
    pub(crate) traversal_errors: u32,
}
