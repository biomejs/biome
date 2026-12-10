//! Hands each connection to the daemon to the server of its protocol.
//!
//! Editors, and the CLI with `--use-server`, speak the Language Server
//! Protocol, so their first line is the header of a message. `biome mcp` starts
//! its connection with an [McpGreeting] instead, which carries the agent's
//! working directory, because the working directory of the daemon belongs to
//! whoever started it. The daemon answers the greeting with a [Reply], one line
//! of JSON, and `biome mcp` forwards the agent's messages only once the daemon
//! accepted it.

use biome_lsp::ServerFactory;
use biome_service::db::DbState;
use biome_service::{ConnectionTracker, TrackedConnection, WorkspaceServer};
use camino::{Utf8Path, Utf8PathBuf};
use serde::{Deserialize, Serialize};
use std::fmt::{self, Display, Formatter};
use std::io::{self, Cursor};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tracing::debug;

/// The longest first line that the daemon reads, newline included.
const MAX_FIRST_LINE: u64 = 64 * 1024;

/// Names the protocol of an agent's connection in the [Header] of its greeting.
const MCP_PROTOCOL: &str = "biome-mcp";

/// Starts a greeting: the name of a protocol and its version, such as
/// `biome-mcp/1`.
#[derive(Debug, Eq, PartialEq)]
struct Header<'a> {
    protocol: &'a str,
    version: u32,
}

impl<'a> Header<'a> {
    /// Returns `None` unless `text` is a name, a slash and a version number.
    fn parse(text: &'a str) -> Option<Self> {
        let (protocol, version) = text.split_once('/')?;
        Some(Self {
            protocol,
            version: version.parse().ok()?,
        })
    }
}

impl Display for Header<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.protocol, self.version)
    }
}

/// The first line of an agent's connection: the header `biome-mcp/<version>`,
/// a space, and the JSON payload of that version.
///
/// Each version that the daemon accepts is a variant with its own payload, so
/// a version can change the payload while the daemon keeps accepting the
/// versions before it.
#[derive(Debug, Eq, PartialEq)]
enum McpGreeting {
    V1(McpGreetingV1),
}

#[derive(Debug, Deserialize, Eq, PartialEq, Serialize)]
struct McpGreetingV1 {
    /// The working directory of the agent, as an absolute path.
    cwd: Utf8PathBuf,
}

impl McpGreeting {
    fn version(&self) -> u32 {
        match self {
            Self::V1(_) => 1,
        }
    }

    fn working_directory(&self) -> &Utf8Path {
        match self {
            Self::V1(greeting) => &greeting.cwd,
        }
    }

    /// Reads the payload of a greeting of `version`.
    ///
    /// ## Errors
    ///
    /// Returns the reason to refuse the connection when the daemon doesn't
    /// accept `version`, or when `payload` isn't a payload of that version.
    fn from_payload(version: u32, payload: &str) -> Result<Self, String> {
        let invalid = |error: serde_json::Error| {
            format!("The greeting of {MCP_PROTOCOL}/{version} is invalid: {error}")
        };
        match version {
            1 => serde_json::from_str(payload).map(Self::V1).map_err(invalid),
            _ => Err(format!(
                "The daemon doesn't support version {version} of {MCP_PROTOCOL}."
            )),
        }
    }

    #[cfg_attr(not(any(feature = "mcp", test)), expect(dead_code))]
    fn to_line(&self) -> serde_json::Result<Vec<u8>> {
        let header = Header {
            protocol: MCP_PROTOCOL,
            version: self.version(),
        };
        let payload = match self {
            Self::V1(greeting) => serde_json::to_string(greeting)?,
        };
        Ok(format!("{header} {payload}\n").into_bytes())
    }
}

/// The daemon's answer to an [McpGreeting].
#[derive(Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "lowercase")]
enum Reply {
    Accepted,
    /// The daemon closes the connection after this reply.
    Refused {
        reason: String,
    },
}

/// Serves the connections to the daemon.
pub(crate) struct Daemon {
    language_server: ServerFactory,
    #[cfg(feature = "mcp")]
    workspace: Arc<WorkspaceServer>,
    #[cfg(feature = "mcp")]
    db_state: Arc<DbState>,
    tracker: Arc<ConnectionTracker>,
}

impl Daemon {
    /// Creates a daemon whose clients share `workspace` and `db_state`, and
    /// whose connections `tracker` counts.
    pub(crate) fn new(
        workspace: Arc<WorkspaceServer>,
        db_state: Arc<DbState>,
        tracker: Arc<ConnectionTracker>,
    ) -> Self {
        Self {
            language_server: ServerFactory::new(
                workspace.clone(),
                db_state.clone(),
                tracker.clone(),
            ),
            #[cfg(feature = "mcp")]
            workspace,
            #[cfg(feature = "mcp")]
            db_state,
            tracker,
        }
    }

    /// Counts a connection that the daemon accepted.
    ///
    /// Call it before the connection's first line arrives: a daemon that stops
    /// on disconnect must not stop while it waits for that line.
    pub(crate) fn connect(&self) -> TrackedConnection {
        self.tracker.connect()
    }

    /// Reads the first line of a connection, and serves the connection with
    /// the protocol that the line names until it closes. The protocol takes
    /// over `connection`, the count of the connection from [Self::connect].
    pub(crate) async fn serve<R, W>(&self, connection: TrackedConnection, read: R, mut write: W)
    where
        R: AsyncRead + Send + Unpin + 'static,
        W: AsyncWrite + Send + Unpin + 'static,
    {
        let mut read = BufReader::new(read);
        let mut line = Vec::new();
        match (&mut read)
            .take(MAX_FIRST_LINE)
            .read_until(b'\n', &mut line)
            .await
        {
            // A client that only checks whether the daemon is running closes
            // the connection without sending anything.
            Ok(0) => return,
            Ok(_) => {}
            Err(error) => {
                debug!(%error, "Failed to read the first line of a connection");
                return;
            }
        }

        match FirstLine::parse(&line) {
            FirstLine::LanguageServer => {
                let read = Cursor::new(line).chain(read);
                self.language_server
                    .create_with_connection(connection)
                    .accept(read, write)
                    .await;
            }
            FirstLine::Mcp(greeting) => {
                self.serve_mcp(greeting, connection, read, write).await;
            }
            FirstLine::Refused(reason) => {
                debug!(reason, "Refused a connection");
                let _ = refuse(&mut write, &reason).await;
            }
        }
    }

    #[cfg(feature = "mcp")]
    async fn serve_mcp<R, W>(
        &self,
        greeting: McpGreeting,
        connection: TrackedConnection,
        read: R,
        mut write: W,
    ) where
        R: AsyncRead + Send + Unpin + 'static,
        W: AsyncWrite + Send + Unpin + 'static,
    {
        if accept(&mut write).await.is_err() {
            return;
        }
        let working_directory = match greeting {
            McpGreeting::V1(McpGreetingV1 { cwd }) => cwd,
        };
        let server = biome_mcp::BiomeServer::new(
            self.workspace.clone(),
            self.db_state.clone(),
            working_directory,
            connection,
        );
        if let Err(error) = server.serve(read, write).await {
            debug!(%error, "An MCP session ended with an error");
        }
    }

    #[cfg(not(feature = "mcp"))]
    async fn serve_mcp<R, W>(
        &self,
        _greeting: McpGreeting,
        _connection: TrackedConnection,
        _read: R,
        mut write: W,
    ) where
        W: AsyncWrite + Unpin,
    {
        refuse_mcp(&mut write).await;
    }
}

/// Refuses an agent's connection in a daemon built without the `mcp` feature.
// The tests of this crate always enable `mcp`, so they call this directly.
#[cfg_attr(all(feature = "mcp", not(test)), expect(dead_code))]
async fn refuse_mcp<W: AsyncWrite + Unpin>(write: &mut W) {
    let _ = refuse(write, "This Biome daemon was built without MCP support.").await;
}

#[derive(Debug, Eq, PartialEq)]
enum FirstLine {
    LanguageServer,
    Mcp(McpGreeting),
    /// The connection is refused for the given reason.
    Refused(String),
}

impl FirstLine {
    fn parse(line: &[u8]) -> Self {
        if !line.ends_with(b"\n") {
            let reason = if line.len() as u64 >= MAX_FIRST_LINE {
                "The first line of the connection is too long."
            } else {
                "The connection ended before its first line did."
            };
            return Self::Refused(reason.into());
        }

        let is_header = |name: &str| {
            line.get(..name.len())
                .is_some_and(|start| start.eq_ignore_ascii_case(name.as_bytes()))
        };
        if is_header("Content-Length:") || is_header("Content-Type:") {
            return Self::LanguageServer;
        }

        let Ok(line) = std::str::from_utf8(line) else {
            return Self::Refused("The first line of the connection isn't valid UTF-8.".into());
        };
        let line = line.trim_end_matches(['\r', '\n']);
        let greeting = line.split_once(' ').and_then(|(header, payload)| {
            let header = Header::parse(header)?;
            (header.protocol == MCP_PROTOCOL).then_some((header.version, payload))
        });
        let Some((version, payload)) = greeting else {
            return Self::Refused(
                "The daemon doesn't recognise the protocol of the connection.".into(),
            );
        };

        match McpGreeting::from_payload(version, payload) {
            Ok(greeting) if greeting.working_directory().is_absolute() => Self::Mcp(greeting),
            Ok(_) => Self::Refused("The working directory must be an absolute path.".into()),
            Err(reason) => Self::Refused(reason),
        }
    }
}

/// Writes `reply` as one line of JSON.
async fn write_reply<W: AsyncWrite + Unpin>(write: &mut W, reply: &Reply) -> io::Result<()> {
    let mut line = serde_json::to_vec(reply)?;
    line.push(b'\n');
    write.write_all(&line).await?;
    write.flush().await
}

#[cfg(feature = "mcp")]
async fn accept<W: AsyncWrite + Unpin>(write: &mut W) -> io::Result<()> {
    write_reply(write, &Reply::Accepted).await
}

async fn refuse<W: AsyncWrite + Unpin>(write: &mut W, reason: &str) -> io::Result<()> {
    let reply = Reply::Refused {
        reason: reason.into(),
    };
    write_reply(write, &reply).await?;
    write.shutdown().await
}

/// Greets the daemon on behalf of an agent that started in
/// `working_directory`, and waits for the daemon to accept the connection.
///
/// ## Errors
///
/// Returns an error with the daemon's reason when it refuses the connection,
/// and an error when the connection fails or closes before the daemon answers.
#[cfg(feature = "mcp")]
pub(crate) async fn greet_daemon<R, W>(
    read: &mut R,
    write: &mut W,
    working_directory: &Utf8Path,
) -> io::Result<()>
where
    R: tokio::io::AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let greeting = McpGreeting::V1(McpGreetingV1 {
        cwd: working_directory.to_path_buf(),
    });
    write.write_all(&greeting.to_line()?).await?;
    write.flush().await?;

    let mut reply = String::new();
    if read.read_line(&mut reply).await? == 0 {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "The Biome daemon closed the connection before accepting it.",
        ));
    }
    match serde_json::from_str(&reply) {
        Ok(Reply::Accepted) => Ok(()),
        Ok(Reply::Refused { reason }) => Err(io::Error::other(format!(
            "The Biome daemon refused the connection: {reason}"
        ))),
        Err(error) => Err(io::Error::other(format!(
            "The Biome daemon answered with an unexpected line: {error}"
        ))),
    }
}

#[cfg(test)]
#[path = "daemon.tests.rs"]
mod tests;
