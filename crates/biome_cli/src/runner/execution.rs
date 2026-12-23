use crate::cli_options::{CliOptions, CliReporter};
use biome_configuration::analyzer::AnalyzerSelector;
use biome_console::MarkupBuf;
use biome_diagnostics::Category;
use biome_flags::{CiProvider, Environment};
use biome_fs::FileSystem;
use biome_service::configuration::ProjectScanComputer;
use biome_service::workspace::{
    FixFileMode, ScanKind, TraversalMode, TraversalOptions, TraversalPlan,
};
use biome_service::{Workspace, WorkspaceError};
use camino::{Utf8Path, Utf8PathBuf};
use std::time::Duration;
use tracing::info;

pub(crate) trait Execution: Send + Sync + std::panic::RefUnwindSafe {
    fn traversal_mode(&self) -> TraversalMode {
        if self.is_format() {
            TraversalMode::Format
        } else if self.is_lint() {
            TraversalMode::Lint
        } else if self.is_ci() {
            TraversalMode::Ci
        } else {
            TraversalMode::Check
        }
    }

    fn traversal_plan(&self, options: &CliOptions) -> TraversalPlan {
        let AnalyzerSelectors { only, skip } = self.analyzer_selectors();
        TraversalPlan::Process(TraversalOptions {
            mode: self.traversal_mode(),
            only,
            skip,
            fix_file_mode: self.as_fix_file_mode(),
            suppression_reason: if self.is_lint() {
                self.fix_suppression_reason()
            } else {
                None
            },
            write: self.requires_write_access(),
            max_diagnostics: self.get_max_diagnostics(options),
            diagnostic_level: options.diagnostic_level,
            enforce_assist: self.should_enforce_assist(),
            skip_parse_errors: self.should_skip_parse_errors(),
        })
    }

    /// Hook used after the crawling, and before processing the final output.
    fn on_post_crawl(&self, _workspace: &dyn Workspace) -> Result<(), WorkspaceError> {
        Ok(())
    }

    fn get_max_diagnostics(&self, cli_options: &CliOptions) -> u32 {
        if cli_options
            .cli_reporter
            .iter()
            .any(|reporter| !reporter.is_default())
        {
            info!(
                "Removing the limit of --max-diagnostics, because of a reporter list contains a reporter different from the default one."
            );
            u32::MAX
        } else {
            cli_options.max_diagnostics.into()
        }
    }

    /// Whether this command should be aware of the VCS integration
    fn is_vcs_targeted(&self) -> bool;

    /// Returns the value of `--stdin-file-path` for commands that support standard input.
    fn get_stdin_file_path(&self) -> Option<&str>;

    /// Derives the [ScanKind] for this execution
    fn scan_kind_computer(&self, computer: ProjectScanComputer) -> ScanKind {
        computer.compute()
    }

    fn compute_scan_kind(
        &self,
        target_known_paths: &[String],
        fs: &dyn FileSystem,
        scan_kind: ScanKind,
    ) -> ScanKind {
        let target_paths = || {
            target_known_paths
                .iter()
                .map(|path| fs.biome_path(Utf8Path::new(path)))
                .collect()
        };
        match scan_kind {
            ScanKind::KnownFiles => ScanKind::TargetedKnownFiles {
                target_paths: target_paths(),
                descend_from_targets: true,
            },
            ScanKind::ReferencedFiles => ScanKind::TargetedReferencedFiles {
                target_paths: target_paths(),
                descend_from_targets: true,
            },
            _ => scan_kind,
        }
    }

    /// If the execution is running in CI mode, it will return true.
    /// Otherwise, it will return false.
    ///
    /// At the moment, CI is equal to `biome ci`
    fn is_ci(&self) -> bool {
        false
    }

    /// `biome check` command
    fn is_check(&self) -> bool {
        false
    }

    /// `biome lint` command
    fn is_lint(&self) -> bool {
        false
    }

    fn is_rule_profiling_enabled(&self) -> bool {
        false
    }

    fn is_type_inference_profiling_enabled(&self) -> bool {
        false
    }

    /// Drains the type-inference profile owned by this execution.
    fn take_type_inference_profile(
        &self,
    ) -> Option<biome_module_graph::type_inference::profiling::TypeInferenceProfileSnapshot> {
        None
    }

    /// The [Category] that should be used when running the command.
    fn as_diagnostic_category(&self) -> &'static Category;

    /// Whether the execution should apply safe fixes
    fn is_safe_fixes_enabled(&self) -> bool {
        false
    }

    /// `biome search` command
    fn is_search(&self) -> bool {
        false
    }

    /// The kind of fix mode to apply
    fn as_fix_file_mode(&self) -> Option<FixFileMode> {
        None
    }

    /// The value of `--skip-parse-errors`
    fn should_skip_parse_errors(&self) -> bool {
        false
    }

    /// The value of `--suppress`
    fn suppress(&self) -> bool {
        false
    }

    /// The value of `--suppression-reason`
    fn suppression_reason(&self) -> Option<&str> {
        None
    }

    /// Whether this command needs to write on the file system
    fn requires_write_access(&self) -> bool;

    /// Values of `--only` and `--skip`
    fn analyzer_selectors(&self) -> AnalyzerSelectors;

    /// Whether assists should be enforced
    fn should_enforce_assist(&self) -> bool {
        false
    }

    /// `biome format` command
    fn is_format(&self) -> bool {
        false
    }

    fn fix_suppression_reason(&self) -> Option<String> {
        self.as_fix_file_mode().map(|_| {
            self.suppression_reason()
                .unwrap_or_else(|| {
                    if self.suppress() {
                        "ignored using `--suppress`"
                    } else {
                        "<explanation>"
                    }
                })
                .to_string()
        })
    }

    /// Used when printing summary
    fn summary_phrase(&self, files: usize, duration: &Duration) -> MarkupBuf;

    /// Uses additional reporters based on the environment execution
    fn environment_to_reporter(&self) -> Option<CliReporter> {
        None
    }
}

#[derive(Debug, Default, Clone)]
pub(crate) struct AnalyzerSelectors {
    pub(crate) only: Vec<AnalyzerSelector>,
    pub(crate) skip: Vec<AnalyzerSelector>,
}

/// A type that holds the information to execute the CLI via `stdin
#[derive(Debug, Clone)]
pub struct Stdin(
    /// The virtual path to the file
    Utf8PathBuf,
    /// The content of the file
    String,
);

impl Stdin {
    pub(crate) fn into_parts(self) -> (Utf8PathBuf, String) {
        (self.0, self.1)
    }
}

impl From<(Utf8PathBuf, String)> for Stdin {
    fn from((path, content): (Utf8PathBuf, String)) -> Self {
        Self(path, content)
    }
}

#[derive(Default, Debug, Clone)]
pub struct VcsTargeted {
    pub staged: bool,
    pub changed: bool,
}

impl From<(bool, bool)> for VcsTargeted {
    fn from((staged, changed): (bool, bool)) -> Self {
        Self { staged, changed }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum ExecutionEnvironment {
    GitHub,
}

impl ExecutionEnvironment {
    /// Returns the CI environment whose reporter `biome ci` enables
    /// automatically, or `None` when no such environment is detected.
    pub(crate) fn from_environment(environment: &dyn Environment) -> Option<Self> {
        match CiProvider::from_environment(environment)? {
            CiProvider::GithubActions => Some(Self::GitHub),
            CiProvider::Gitlab
            | CiProvider::Circleci
            | CiProvider::AzurePipelines
            | CiProvider::Buildkite
            | CiProvider::Jenkins
            | CiProvider::Other => None,
        }
    }
}
