use crate::CliDiagnostic;
use crate::cli_options::CliOptions;
use crate::diagnostics::StdinDiagnostic;
use crate::runner::execution::{AnalyzerSelectors, Execution};
use biome_analyze::RuleCategoriesBuilder;
use biome_console::{Console, ConsoleExt, markup};
use biome_diagnostics::{Diagnostic, DiagnosticExt, Error, PrintDiagnostic};
use biome_fs::BiomePath;
use biome_service::projects::ProjectKey;
use biome_service::workspace::{
    FileContent, FileFeaturesResult, IgnoreKind, ProcessFileParams, SupportsFeatureParams,
};
use biome_service::{Workspace, WorkspaceError};

pub(crate) struct ProcessStdinFilePayload<'a> {
    pub(crate) biome_path: &'a BiomePath,
    pub(crate) content: &'a str,
    pub(crate) project_key: ProjectKey,
    pub(crate) workspace: &'a dyn Workspace,
    pub(crate) console: &'a mut dyn Console,
    pub(crate) cli_options: &'a CliOptions,
    pub(crate) execution: &'a dyn Execution,
    pub(crate) skip_ignore_check: bool,
}

fn print_stdin_diagnostics(
    console: &mut dyn Console,
    cli_options: &CliOptions,
    biome_path: &BiomePath,
    source: &str,
    diagnostics: Vec<biome_diagnostics::serde::Diagnostic>,
) {
    for diagnostic in diagnostics {
        let diagnostic = Error::from(diagnostic)
            .with_file_path(biome_path.to_string())
            .with_file_source_code(source);
        if diagnostic.tags().is_verbose() {
            if cli_options.verbose {
                console.error(biome_console::markup! {{PrintDiagnostic::verbose(&diagnostic)}});
            }
        } else {
            console.error(biome_console::markup! {{PrintDiagnostic::simple(&diagnostic)}});
        }
    }
}

pub(crate) fn process_stdin(payload: ProcessStdinFilePayload) -> Result<(), CliDiagnostic> {
    if payload.execution.is_search() {
        return Ok(());
    }

    let ProcessStdinFilePayload {
        workspace,
        content,
        project_key,
        biome_path,
        console,
        cli_options,
        execution,
        skip_ignore_check,
    } = payload;

    let (features, not_requested_features) = execution.traversal_mode().features();
    let FileFeaturesResult {
        features_supported: file_features,
    } = workspace.file_features(SupportsFeatureParams {
        project_key,
        path: biome_path.clone(),
        features,
        inline_config: None,
        skip_ignore_check,
        not_requested_features,
        ignore_kind: IgnoreKind::Ancestors,
    })?;

    if file_features.is_ignored() {
        console.append_raw(content);
        let action = if execution.is_format() {
            "formatted"
        } else {
            "fixed"
        };
        console.error(markup! {
            <Warn>"The content was not "{action}" because the path `"{biome_path.as_str()}"` is ignored."</Warn>
        });
        return Ok(());
    }

    if file_features.is_protected() {
        let protected_diagnostic = WorkspaceError::protected_file(biome_path.to_string());
        if protected_diagnostic.tags().is_verbose() {
            if cli_options.verbose {
                console.error(markup! {{PrintDiagnostic::verbose(&protected_diagnostic)}})
            }
        } else {
            console.error(markup! {{PrintDiagnostic::simple(&protected_diagnostic)}})
        }
        console.append_raw(content);
        return Ok(());
    }

    if execution.is_format() {
        if !file_features.supports_format() {
            console.append_raw(content);
            console.error(markup! {
                <Warn>"The content was not formatted because the formatter is currently disabled."</Warn>
            });
            return Err(StdinDiagnostic::new_not_formatted().into());
        }

        let result = workspace.process_file(ProcessFileParams {
            project_key,
            path: biome_path.clone(),
            content: FileContent::from_client(content),
            categories: RuleCategoriesBuilder::default().with_syntax().build(),
            only: vec![],
            skip: vec![],
            enabled_rules: vec![],
            fix_file_mode: None,
            suppression_reason: None,
            format: true,
            write: true,
            include_code_fix: false,
            max_diagnostics: Some(execution.get_max_diagnostics(cli_options)),
            diagnostic_level: cli_options.diagnostic_level,
            enforce_assist: false,
            skip_parse_errors: execution.should_skip_parse_errors(),
        })?;
        let source = result.output.as_deref().unwrap_or(content);
        print_stdin_diagnostics(console, cli_options, biome_path, source, result.diagnostics);
        if result.format_with_errors_disabled {
            return Err(WorkspaceError::format_with_errors_disabled().into());
        }
        console.append_raw(source);
        return Ok(());
    }

    let AnalyzerSelectors { only, skip } = execution.analyzer_selectors();
    let mut categories = RuleCategoriesBuilder::default().with_syntax();
    if file_features.supports_lint() {
        categories = categories.with_lint();
    }
    if file_features.supports_assist() && (execution.is_check() || execution.is_ci()) {
        categories = categories.with_assist();
    }
    let fix_file_mode = execution.as_fix_file_mode();
    let suppression_reason = execution.fix_suppression_reason();
    let result = workspace.process_file(ProcessFileParams {
        project_key,
        path: biome_path.clone(),
        content: FileContent::from_client(content),
        categories: categories.build(),
        only,
        skip,
        enabled_rules: vec![],
        fix_file_mode,
        suppression_reason,
        format: execution.is_check()
            && execution.requires_write_access()
            && file_features.supports_format(),
        write: execution.requires_write_access(),
        include_code_fix: true,
        max_diagnostics: Some(execution.get_max_diagnostics(cli_options)),
        diagnostic_level: cli_options.diagnostic_level,
        enforce_assist: execution.should_enforce_assist(),
        skip_parse_errors: execution.should_skip_parse_errors(),
    })?;
    let source = result.output.as_deref().unwrap_or(content);
    console.append_raw(source);

    if result.output.is_none() && !execution.requires_write_access() {
        Err(StdinDiagnostic::new_not_formatted().into())
    } else {
        Ok(())
    }
}
