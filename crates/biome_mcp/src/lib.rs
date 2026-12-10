//! A [Model Context Protocol](https://modelcontextprotocol.io) (MCP) server
//! that gives coding agents access to Biome.
//!
//! The daemon hands each agent's connection to a [BiomeServer], which answers
//! that one session. The daemon counts the session towards its lifetime
//! through the [TrackedConnection] that the server holds.

use biome_service::db::DbState;
use biome_service::{TrackedConnection, WorkspaceServer};
use camino::{Utf8Path, Utf8PathBuf};
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::model::{Implementation, ServerCapabilities, ServerConfig};
use rmcp::service::QuitReason;
use rmcp::{ServerHandler, ServiceExt, tool_handler, tool_router};
use std::io;
use std::sync::Arc;
use tokio::io::{AsyncRead, AsyncWrite};

/// Text that clients receive when a session starts. Clients usually pass it to
/// the model to explain what the server is for.
const INSTRUCTIONS: &str = "Biome formats and lints the files of the current project.";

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
    tool_router: ToolRouter<Self>,
}

#[tool_router(allow_empty)]
impl BiomeServer {
    pub fn new(
        workspace: Arc<WorkspaceServer>,
        db_state: Arc<DbState>,
        working_directory: Utf8PathBuf,
        connection: TrackedConnection,
    ) -> Self {
        Self {
            workspace,
            db_state,
            working_directory,
            connection: Arc::new(connection),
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
        let service = ServiceExt::serve(self, (read, write))
            .await
            .map_err(io::Error::other)?;
        // The session is established once the client either completed the
        // `initialize` exchange or sent a first request that carries its
        // protocol version inline, which protocol versions from `2026-07-28`
        // allow instead of `initialize`. Neither lifecycle needs the client's
        // `notifications/initialized`.
        connection.mark_initialized();
        match service.waiting().await.map_err(io::Error::other)? {
            QuitReason::JoinError(error) => Err(io::Error::other(error)),
            // The client closing the connection, or the session being
            // cancelled, ends the session normally.
            _ => Ok(()),
        }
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
