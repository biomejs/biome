//! A [Model Context Protocol](https://modelcontextprotocol.io) (MCP) server
//! that gives coding agents access to Biome.
//!
//! The daemon hands each agent's connection to a [BiomeServer], which answers
//! that one session. The daemon counts the session towards its lifetime
//! through the [TrackedConnection] that the server holds.
//!
//! Each session works on the [Project] of its working directory, in the
//! workspace that the daemon shares with every client. When the configuration
//! has errors, the tools report them until the configuration is fixed.

mod diagnostics;
mod project;
mod search;
#[cfg(test)]
mod server_test_utils;

pub use project::Project;
pub use search::{PatternLanguage, SearchOutput, SearchParams};

use crate::diagnostics::{McpDiagnostic, diagnostic_to_mcp_error};
use biome_service::db::DbState;
use biome_service::{TrackedConnection, WorkspaceServer};
use camino::{Utf8Path, Utf8PathBuf};
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, Implementation, ServerCapabilities, ServerConfig};
use rmcp::service::QuitReason;
use rmcp::{ServerHandler, ServiceExt, tool, tool_handler, tool_router};
use std::io;
use std::sync::Arc;
use tokio::io::{AsyncRead, AsyncWrite};

/// Text that clients receive when a session starts. Clients usually pass it to
/// the model to explain what the server is for.
const INSTRUCTIONS: &str = "Biome indexes the files of the current project. Use the `search` tool to find code by its syntax, such as the calls of a function, the uses of an import, or the JSX elements with a given prop: it matches the code whatever its formatting, comments, or line breaks, and skips the files that the project's Biome configuration ignores. Prefer a text search, such as `rg`, for words, comments, and file names. To check, lint, or format files, run the `biome` CLI, for example `biome check --write <path>`.";

/// The MCP server of one agent's session.
#[derive(Clone)]
pub struct BiomeServer {
    connection: Arc<TrackedConnection>,
    /// The project that the tools work on.
    project: Arc<Project>,
    tool_router: ToolRouter<Self>,
}

#[tool_router]
impl BiomeServer {
    /// Creates the server of a session that started in `working_directory`.
    pub fn new(
        workspace: Arc<WorkspaceServer>,
        db_state: Arc<DbState>,
        working_directory: Utf8PathBuf,
        connection: TrackedConnection,
    ) -> Self {
        let client = workspace.allocate_client_id();
        Self {
            connection: Arc::new(connection),
            project: Arc::new(Project::new(workspace, db_state, client, working_directory)),
            tool_router: Self::tool_router(),
        }
    }

    /// Returns the directory that the agent started in, which the daemon
    /// received when the session connected.
    pub fn working_directory(&self) -> &Utf8Path {
        self.project.root()
    }

    /// Serves the session over `read` and `write` until the client closes the
    /// connection.
    ///
    /// The project is loaded after the session started, so a large project
    /// doesn't delay the handshake. Tool calls that arrive meanwhile wait for
    /// it. When the session ends, the session stops being a client of the
    /// project.
    ///
    /// ## Errors
    ///
    /// Returns an error when the session can't start, for example because the
    /// client's first message isn't a valid MCP request, or when one of the
    /// session's tasks panics or is aborted.
    pub async fn serve<R, W>(self, read: R, write: W) -> io::Result<()>
    where
        R: AsyncRead + Send + Unpin + 'static,
        W: AsyncWrite + Send + Unpin + 'static,
    {
        let connection = self.connection.clone();
        let project = self.project.clone();
        let service = ServiceExt::serve(self, (read, write))
            .await
            .map_err(io::Error::other)?;
        // The session is established once the client either completed the
        // `initialize` exchange or sent a first request that carries its
        // protocol version inline, which protocol versions from `2026-07-28`
        // allow instead of `initialize`. Neither lifecycle needs the client's
        // `notifications/initialized`.
        connection.mark_initialized();
        // Configuration errors are reported by the tools, which also retry
        // loading.
        let loading_project = project.clone();
        tokio::task::spawn_blocking(move || {
            let _ = loading_project.ensure_loaded();
        });
        let quit_reason = service.waiting().await;
        // Closing the project can unload it, which blocks.
        let _ = tokio::task::spawn_blocking(move || project.close()).await;
        match quit_reason.map_err(io::Error::other)? {
            QuitReason::JoinError(error) => Err(io::Error::other(error)),
            // The client closing the connection, or the session being
            // cancelled, ends the session normally.
            _ => Ok(()),
        }
    }

    #[tool(
        annotations(read_only_hint = true),
        description = "Finds code by its syntax with a GritQL pattern, in the whole project or in the given paths. Write the code to find between backticks, with `$name` variables for the parts that vary, for example `console.log($message)` or `useEffect($callback, [])` between backticks. Matches are grouped by file: the path, then `line:column: source line` for each match, and the report ends with the number of matches. Set `output` to `files` to list only the files with their number of matches, to `matches` to see the whole code of each match, or to `captures` to see only the code that each `$name` variable captured. Prefer it to a text search when you look for a syntax shape rather than a word."
    )]
    async fn search(&self, params: Parameters<SearchParams>) -> Result<String, CallToolResult> {
        let project = self.project.clone();
        tokio::task::spawn_blocking(move || search::search(&project, params.0))
            .await
            .unwrap_or_else(|_| Err(McpDiagnostic::tool_failed()))
            .map_err(diagnostic_to_mcp_error)
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for BiomeServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("biome", biome_configuration::VERSION))
            .with_instructions(INSTRUCTIONS)
    }
}

#[cfg(test)]
#[path = "lib.tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tools.tests.rs"]
mod tools_tests;
