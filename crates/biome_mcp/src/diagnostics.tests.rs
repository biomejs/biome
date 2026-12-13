use super::{McpDiagnostic, diagnostic_to_mcp_error};
use biome_configuration::ConfigurationPathHint;
use biome_diagnostics::{DiagnosticExt, Error};
use biome_fs::MemoryFileSystem;
use biome_service::WorkspaceError;
use biome_service::configuration::load_configuration;
use camino::Utf8PathBuf;

/// Snapshots the text that an agent receives when a tool call fails with
/// `diagnostic`.
fn assert_diagnostic_snapshot(name: &str, diagnostic: McpDiagnostic) {
    let result = diagnostic_to_mcp_error(diagnostic);
    assert_eq!(result.is_error, Some(true));
    let text = result
        .content
        .iter()
        .filter_map(|content| content.as_text())
        .map(|content| content.text.clone())
        .collect::<Vec<_>>()
        .join("\n");

    let mut settings = insta::Settings::clone_current();
    settings.set_snapshot_path("snapshots/diagnostics");
    settings.set_prepend_module_to_snapshot(false);
    settings.bind(|| insta::assert_snapshot!(name, text));
}

/// Returns the errors that loading `content` as `/project/biome.json` reports,
/// with the configuration file as their path.
fn configuration_errors(content: &str) -> Vec<Error> {
    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from("/project/biome.json"), content);
    let loaded = load_configuration(
        &fs,
        ConfigurationPathHint::FromWorkspace(Utf8PathBuf::from("/project")),
    )
    .expect("the configuration file is readable");
    assert!(loaded.has_errors(), "{content} has no errors");
    loaded
        .diagnostics
        .into_iter()
        .map(|error| error.with_file_path("/project/biome.json"))
        .collect()
}

#[test]
fn session_ended() {
    assert_diagnostic_snapshot("session_ended", McpDiagnostic::session_ended());
}

#[test]
fn configuration_error_shows_the_code_of_each_error() {
    assert_diagnostic_snapshot(
        "configuration_error_with_code",
        McpDiagnostic::configuration_error(configuration_errors(
            r#"{ "files": { "includes": 42 }, "formatter": { "indentWidth": "wide" } }"#,
        )),
    );
}

#[test]
fn configuration_error_names_the_file_of_an_error_without_code() {
    let error = Error::from(WorkspaceError::cant_read_file(
        "/project/biome.json".to_string(),
    ));
    assert_diagnostic_snapshot(
        "configuration_error_with_file",
        McpDiagnostic::configuration_error(vec![error]),
    );
}

#[test]
fn configuration_error_without_a_location() {
    assert_diagnostic_snapshot(
        "configuration_error_without_location",
        McpDiagnostic::configuration_error(vec![Error::from(WorkspaceError::no_project())]),
    );
}

#[test]
fn invalid_pattern() {
    assert_diagnostic_snapshot(
        "invalid_pattern",
        McpDiagnostic::invalid_pattern(WorkspaceError::invalid_pattern()),
    );
}

#[test]
fn path_outside_project() {
    assert_diagnostic_snapshot(
        "path_outside_project",
        McpDiagnostic::path_outside_project("../other", "/project"),
    );
}

#[test]
fn path_not_found() {
    assert_diagnostic_snapshot(
        "path_not_found",
        McpDiagnostic::path_not_found("src/missing.ts"),
    );
}

#[test]
fn tool_failed() {
    assert_diagnostic_snapshot("tool_failed", McpDiagnostic::tool_failed());
}

#[test]
fn workspace_error() {
    assert_diagnostic_snapshot(
        "workspace_error",
        McpDiagnostic::from(WorkspaceError::no_project()),
    );
}
