//! A [Model Context Protocol](https://modelcontextprotocol.io) (MCP) server
//! that gives coding agents access to Biome.
//!
//! The daemon hands each agent's connection to a [BiomeServer], which answers
//! that one session. The daemon counts the session towards its lifetime
//! through the [TrackedConnection] that the server holds.
//!
//! Each session works on the [Project] of its working directory. Once the
//! session starts, the project loads the Biome configuration of that
//! directory, then indexes and watches the project's files, so the index stays
//! current while the agent edits files. When the configuration has errors,
//! the tools report them until the configuration is fixed.

mod project;
mod search;
#[cfg(test)]
mod server_test_utils;

pub use project::Project;
pub use search::{PatternLanguage, SearchOutput, SearchParams};

use biome_fs::OsFileSystem;
use biome_service::db::DbState;
use biome_service::{TrackedConnection, WatcherOptions, WorkspaceServer};
use camino::{Utf8Path, Utf8PathBuf};
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{Implementation, ServerCapabilities, ServerConfig};
use rmcp::service::QuitReason;
use rmcp::{ServerHandler, ServiceExt, tool, tool_handler, tool_router};
use std::io;
use std::sync::Arc;
use tokio::io::{AsyncRead, AsyncWrite};

/// Text that clients receive when a session starts. Clients usually pass it to
/// the model to explain what the server is for.
const INSTRUCTIONS: &str = "Biome formats and lints the files of the current project. Use the `search` tool to find code by its syntax, such as the calls of a function or the uses of an import, instead of searching text.";

/// The MCP server of one agent's session.
#[derive(Clone)]
pub struct BiomeServer {
    /// The workspace that the daemon shares with every client.
    workspace: Arc<WorkspaceServer>,
    db_state: Arc<DbState>,
    /// The directory that the agent started in, which the daemon received
    /// when the session connected.
    working_directory: Utf8PathBuf,
    connection: Arc<TrackedConnection>,
    /// The project that the tools work on, or the reason why it couldn't be
    /// created.
    project: Result<Arc<Project>, String>,
    tool_router: ToolRouter<Self>,
}

#[tool_router]
impl BiomeServer {
    /// Creates the server of a session that started in `working_directory`,
    /// and the project of that directory. When the project can't be created,
    /// the server still starts, and its tools return the reason as an error.
    pub fn new(
        workspace: Arc<WorkspaceServer>,
        db_state: Arc<DbState>,
        working_directory: Utf8PathBuf,
        connection: TrackedConnection,
    ) -> Self {
        let project = Project::new(
            Arc::new(OsFileSystem::new(working_directory.clone())),
            working_directory.clone(),
            WatcherOptions::default(),
        )
        .map(Arc::new)
        .map_err(|error| format!("Biome can't watch the files of the project: {error}"));
        Self::with_project(workspace, db_state, working_directory, connection, project)
    }

    /// Creates the server of a session whose tools work on `project`.
    pub(crate) fn with_project(
        workspace: Arc<WorkspaceServer>,
        db_state: Arc<DbState>,
        working_directory: Utf8PathBuf,
        connection: TrackedConnection,
        project: Result<Arc<Project>, String>,
    ) -> Self {
        Self {
            workspace,
            db_state,
            working_directory,
            connection: Arc::new(connection),
            project,
            tool_router: Self::tool_router(),
        }
    }

    pub fn workspace(&self) -> &Arc<WorkspaceServer> {
        &self.workspace
    }

    pub fn db_state(&self) -> &Arc<DbState> {
        &self.db_state
    }

    pub fn working_directory(&self) -> &Utf8Path {
        &self.working_directory
    }

    /// Serves the session over `read` and `write` until the client closes the
    /// connection.
    ///
    /// The project's configuration is loaded, and its files indexed, after the
    /// session started, so a large project doesn't delay the handshake. Tool
    /// calls that arrive meanwhile wait for it.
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
        if let Ok(project) = project {
            load_in_background(project);
        }
        match service.waiting().await.map_err(io::Error::other)? {
            QuitReason::JoinError(error) => Err(io::Error::other(error)),
            // The client closing the connection, or the session being
            // cancelled, ends the session normally.
            _ => Ok(()),
        }
    }

    #[tool(
        description = "Finds code by its syntax with a GritQL pattern, in the whole project or in the given paths. Write the code to find between backticks, with `$name` variables for the parts that vary, for example `console.log($message)` or `useEffect($callback, [])` between backticks. Matches are grouped by file: the path, then `line:column: source line` for each match, and the report ends with the number of matches. Set `output` to `files` to list only the files with their number of matches, to `matches` to see the whole code of each match, or to `captures` to see only the code that each `$name` variable captured. Prefer it to a text search when you look for a syntax shape rather than a word."
    )]
    async fn search(&self, params: Parameters<SearchParams>) -> Result<String, String> {
        let project = self.project.clone()?;
        tokio::task::spawn_blocking(move || search::search(&project, params.0))
            .await
            .map_err(|error| error.to_string())?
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

/// Loads the configuration of `project`, and indexes and watches its files, on
/// a blocking thread. Configuration errors are reported by the tools, which
/// also retry loading.
fn load_in_background(project: Arc<Project>) {
    tokio::task::spawn_blocking(move || {
        let _ = project.ensure_loaded();
    });
}

#[cfg(test)]
#[path = "lib.tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tools.tests.rs"]
mod tools_tests;
