//! The diagnostics that the tools return to the agent when a call fails.
//!
//! A tool call that fails returns an MCP error result whose text is the
//! diagnostic, printed as plain text.

use biome_console::markup;
use biome_diagnostics::{
    Advices, Diagnostic, Error, LogCategory, PrintDescription, Resource, Visit,
    print_diagnostic_to_string,
};
use biome_service::WorkspaceError;
use rmcp::model::{CallToolResult, ContentBlock};
use std::io;

/// Why a tool call failed.
#[derive(Debug, Diagnostic)]
pub(crate) enum McpDiagnostic {
    /// The session ended while a tool call was still running.
    SessionEnded(SessionEndedDiagnostic),
    /// The configuration of the session's project has errors.
    ConfigurationError(ConfigurationErrorDiagnostic),
    /// The search pattern can't be parsed.
    InvalidPattern(InvalidPatternDiagnostic),
    /// A path in the arguments of a tool leaves the directory that the tool
    /// resolves paths against.
    PathOutsideProject(PathOutsideProjectDiagnostic),
    /// A path in the arguments of a tool doesn't exist.
    PathNotFound(PathNotFoundDiagnostic),
    /// The task that ran the tool panicked or was cancelled.
    ToolFailed(ToolFailedDiagnostic),
    /// An operation of the workspace failed.
    Workspace(WorkspaceError),
}

impl McpDiagnostic {
    pub(crate) fn session_ended() -> Self {
        Self::SessionEnded(SessionEndedDiagnostic)
    }

    /// Returns a diagnostic that reports `errors`, the errors found while
    /// loading the configuration.
    pub(crate) fn configuration_error(errors: Vec<Error>) -> Self {
        Self::ConfigurationError(ConfigurationErrorDiagnostic {
            errors: ConfigurationErrors(errors),
        })
    }

    /// Returns a diagnostic for a pattern that the parser rejected with
    /// `source`.
    pub(crate) fn invalid_pattern(source: WorkspaceError) -> Self {
        Self::InvalidPattern(InvalidPatternDiagnostic {
            source: Some(Error::from(source)),
        })
    }

    pub(crate) fn path_outside_project(path: impl Into<String>, root: impl Into<String>) -> Self {
        Self::PathOutsideProject(PathOutsideProjectDiagnostic {
            path: path.into(),
            root: root.into(),
        })
    }

    pub(crate) fn path_not_found(path: impl Into<String>) -> Self {
        Self::PathNotFound(PathNotFoundDiagnostic { path: path.into() })
    }

    pub(crate) fn tool_failed() -> Self {
        Self::ToolFailed(ToolFailedDiagnostic)
    }
}

impl From<WorkspaceError> for McpDiagnostic {
    fn from(error: WorkspaceError) -> Self {
        Self::Workspace(error)
    }
}

/// Returns the result of a failed tool call: an MCP error result whose text is
/// `diagnostic`, printed without markup.
///
/// The error is a tool result rather than a JSON-RPC error, so the agent reads
/// the diagnostic and can correct its call.
pub(crate) fn diagnostic_to_mcp_error(diagnostic: McpDiagnostic) -> CallToolResult {
    let text = print_diagnostic_to_string(&Error::from(diagnostic));
    CallToolResult::error(vec![ContentBlock::text(text.trim_end())])
}

#[derive(Debug, Diagnostic)]
#[diagnostic(
    category = "mcp",
    severity = Error,
    message = "The session has ended.",
    advice = "Start a new session to keep using the tools."
)]
pub(crate) struct SessionEndedDiagnostic;

#[derive(Debug, Diagnostic)]
#[diagnostic(
    category = "configuration",
    severity = Error,
    message = "Biome stopped because the configuration of the project has errors."
)]
pub(crate) struct ConfigurationErrorDiagnostic {
    #[advice]
    errors: ConfigurationErrors,
}

/// Records each error of a configuration as a group of advices, titled with
/// the error's description, then how to resume.
#[derive(Debug)]
struct ConfigurationErrors(Vec<Error>);

impl Advices for ConfigurationErrors {
    fn record(&self, visitor: &mut dyn Visit) -> io::Result<()> {
        for error in &self.0 {
            let description = PrintDescription(error).to_string();
            visitor.record_group(&description, &ErrorAdvices(error))?;
        }
        visitor.record_log(
            LogCategory::Info,
            &"Fix the configuration; the next call loads it again.",
        )
    }
}

/// Records the file and the code that a configuration error points to, then
/// the error's own advices.
struct ErrorAdvices<'a>(&'a Error);

impl Advices for ErrorAdvices<'_> {
    fn record(&self, visitor: &mut dyn Visit) -> io::Result<()> {
        let location = self.0.location();
        // A code frame doesn't print its file, and the project can have
        // several configuration files.
        if let Some(Resource::File(path)) = location.resource {
            visitor.record_log(LogCategory::Info, &markup! { "In "{path}"." })?;
        }
        if location.span.is_some() && location.source_code.is_some() {
            visitor.record_frame(location)?;
        }
        self.0.advices(visitor)
    }
}

#[derive(Debug, Diagnostic)]
#[diagnostic(
    category = "mcp",
    severity = Error,
    message = "The pattern is invalid.",
    advice = "Fix the GritQL pattern. Write the code to find between backticks, with `$name` variables for the parts that vary."
)]
pub(crate) struct InvalidPatternDiagnostic {
    #[source]
    source: Option<Error>,
}

#[derive(Debug, Diagnostic)]
#[diagnostic(
    category = "mcp",
    severity = Error,
    message(
        description = "The path {path} is outside the project root {root}.",
        message("The path "<Emphasis>{self.path}</Emphasis>" is outside the project root "<Emphasis>{self.root}</Emphasis>".")
    ),
    advice = "Pass paths inside the project, or no path to search the whole project."
)]
pub(crate) struct PathOutsideProjectDiagnostic {
    path: String,
    root: String,
}

#[derive(Debug, Diagnostic)]
#[diagnostic(
    category = "mcp",
    severity = Error,
    message(
        description = "The path {path} doesn't exist.",
        message("The path "<Emphasis>{self.path}</Emphasis>" doesn't exist.")
    ),
    advice = "Pass paths relative to the working directory of the session, or no path to search the whole project."
)]
pub(crate) struct PathNotFoundDiagnostic {
    path: String,
}

#[derive(Debug, Diagnostic)]
#[diagnostic(
    category = "internalError/panic",
    severity = Error,
    message = "Biome failed unexpectedly while running the tool.",
    advice = "Call the tool again. If it keeps failing, report the problem to the Biome team.",
    tags(INTERNAL)
)]
pub(crate) struct ToolFailedDiagnostic;

#[cfg(test)]
#[path = "diagnostics.tests.rs"]
mod tests;
