use crate::CliDiagnostic;
use crate::commands::daemon::forward;
use crate::logging::LogOptions;
use crate::service::{ensure_daemon, greet_daemon, open_socket};
use biome_service::WatcherOptions;
use camino::Utf8PathBuf;
use std::{env, process};
use tokio::io::{self, BufReader};
use tokio::runtime::Runtime;

/// Serves the Model Context Protocol (MCP) to an agent over standard input and
/// output, through a session in the daemon. The daemon is started when it
/// isn't running, and the command fails when the daemon can't be reached:
/// sessions only run in the daemon, so that every agent and editor share one
/// index of the project.
pub(crate) fn mcp(
    watcher_options: WatcherOptions,
    log_options: LogOptions,
) -> Result<(), CliDiagnostic> {
    let runtime = Runtime::new()?;
    runtime.block_on(start_mcp_proxy(watcher_options, log_options))
}

async fn start_mcp_proxy(
    watcher_options: WatcherOptions,
    log_options: LogOptions,
) -> Result<(), CliDiagnostic> {
    let working_directory = Utf8PathBuf::from_path_buf(env::current_dir()?).map_err(|path| {
        io::Error::other(format!(
            "The working directory {} isn't valid UTF-8.",
            path.display()
        ))
    })?;

    ensure_daemon(true, watcher_options, log_options).await?;
    let Some((read, mut write)) = open_socket().await? else {
        return Err(CliDiagnostic::server_not_running());
    };
    let mut read = BufReader::new(read);
    greet_daemon(&mut read, &mut write, &working_directory).await?;

    forward(io::stdin(), io::stdout(), read, write).await;

    // Tokio standard I/O uses blocking reads that cannot be cancelled.
    // Exit so a pending read cannot keep a disconnected proxy alive.
    process::exit(0);
}
