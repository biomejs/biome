use biome_configuration::Configuration;
use biome_fs::FileSystem;
use biome_service::workspace::ScanKind;
use camino::Utf8Path;

/// Returns a forced scan kind based on the given `execution`.
///
/// `scan_kind` is the scan kind that the execution uses when none is forced.
fn get_forced_scan_kind(
    stdin_file_path: Option<&Utf8Path>,
    root_configuration_dir: &Utf8Path,
    fs: &dyn FileSystem,
    maybe_scan_kind: Option<ScanKind>,
    scan_kind: &ScanKind,
) -> Option<ScanKind> {
    if let Some(stdin_file_path) = stdin_file_path {
        let target_paths = vec![fs.biome_path(stdin_file_path)];
        // A command that sets its own scan kind, such as `biome format`,
        // doesn't run the rules that read the referenced files.
        if maybe_scan_kind.is_none() && scan_kind.indexes_referenced_files() {
            return Some(ScanKind::TargetedReferencedFiles {
                target_paths,
                descend_from_targets: false,
            });
        } else if stdin_file_path
            .parent()
            .is_some_and(|dir| dir == root_configuration_dir)
        {
            return Some(ScanKind::NoScanner);
        } else {
            return Some(ScanKind::TargetedKnownFiles {
                target_paths,
                descend_from_targets: false,
            });
        }
    }

    maybe_scan_kind
}

/// Figures out the best (as in, most efficient) scan kind for the given execution.
///
/// Rules:
/// - When processing from `stdin`, we only scan towards the stdin file path.
///   We return [ScanKind::TargetedReferencedFiles] if the requested scan kind
///   indexes the files that the configuration references. Otherwise, we
///   return [ScanKind::NoScanner] if the stdin file path is in the directory
///   of the root configuration, and [ScanKind::TargetedKnownFiles] if it
///   isn't.
/// - Returns [ScanKind::KnownFiles] for `biome format`, `biome migrate`, and
///   `biome search`, because we know there is no use for project analysis with
///   these commands.
/// - If the linter is disabled, we don't ever return [ScanKind::Project], because
///   we don't need to scan the project in that case.
/// - Otherwise, we return the requested scan kind.
pub(crate) fn derive_best_scan_kind(
    requested_scan_kind: ScanKind,
    stdin: Option<&Utf8Path>,
    root_configuration_dir: &Utf8Path,
    fs: &dyn FileSystem,
    configuration: &Configuration,
    command_scan_kind: Option<ScanKind>,
) -> ScanKind {
    let required_minimum_scan_kind = if configuration.is_root() || configuration.use_ignore_file() {
        ScanKind::KnownFiles
    } else {
        ScanKind::NoScanner
    };
    let scan_kind = if requested_scan_kind == ScanKind::NoScanner
        || (requested_scan_kind == ScanKind::Project && !configuration.is_linter_enabled())
    {
        // If we're here, it means we're executing `check`, `lint` or `ci`
        // and the linter is disabled or no projects rules have been enabled.
        // We scan known files if the configuration is a root or if the VCS integration is enabled
        required_minimum_scan_kind
    } else {
        requested_scan_kind
    };

    get_forced_scan_kind(
        stdin,
        root_configuration_dir,
        fs,
        command_scan_kind,
        &scan_kind,
    )
    .unwrap_or(scan_kind)
}
