//! A test harness that runs [BiomeServer] in a stand-in for the daemon and
//! talks to it through a real MCP client, so tests exercise the protocol end to
//! end on a shared workspace.

use crate::BiomeServer;
use biome_fs::{FileSystem, MemoryFileSystem};
use biome_service::db::DbState;
use biome_service::workspace::{
    ClientId, GritSearchQuery, ServiceNotification, WorkspaceServerWithDb,
};
use biome_service::{
    ConnectionTracker, Watcher, WatcherInstruction, WatcherKind, WatcherOptions, WorkspaceServer,
};
use camino::{Utf8Path, Utf8PathBuf};
use crossbeam::channel::Sender;
use rmcp::model::{CallToolRequestParams, CallToolResult, JsonObject, ServerPeerInfo, Tool};
use rmcp::serde_json;
use rmcp::service::RunningService;
use rmcp::{RoleClient, ServiceExt};
use std::future::Future;
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time::timeout;

/// The directory that contains the files of a [TestServer] created with
/// [TestServer::new].
pub(crate) const ROOT: &str = "/project";

/// How long a test waits for the server before failing.
const TIMEOUT: Duration = Duration::from_secs(10);

/// What the daemon holds for its clients: the workspace they share. Its
/// watcher sees no file events, so tests change files with
/// [TestServer::write_file].
pub(crate) struct TestDaemon {
    workspace: Arc<WorkspaceServer>,
    db_state: Arc<DbState>,
    tracker: Arc<ConnectionTracker>,
    /// The client of [Self::editor].
    editor: ClientId,
    memory_fs: Arc<MemoryFileSystem>,
    watcher: Sender<WatcherInstruction>,
}

impl TestDaemon {
    /// Creates a daemon whose files are `files`, given as paths relative to
    /// [ROOT] and their content. The files are kept in memory and aren't
    /// watched.
    pub(crate) fn new(files: &[(&str, &str)]) -> Arc<Self> {
        Self::in_memory(memory_fs(files))
    }

    fn in_memory(fs: Arc<MemoryFileSystem>) -> Arc<Self> {
        let watcher_options = WatcherOptions {
            watcher_kind: WatcherKind::None,
            ..WatcherOptions::default()
        };
        let (watcher, instructions) =
            Watcher::new(watcher_options).expect("the watcher should start");
        let (notification_tx, _) = watch::channel(ServiceNotification::IndexUpdated);
        let workspace = WorkspaceServer::new(
            fs.clone(),
            instructions.sender.clone(),
            notification_tx,
            Arc::new(GritSearchQuery::default()),
            None,
        );
        let db_state = DbState::lsp(fs.clone());
        Self::start(workspace, db_state, fs, watcher, instructions.sender.clone())
    }

    fn start(
        workspace: WorkspaceServer,
        db_state: DbState,
        memory_fs: Arc<MemoryFileSystem>,
        watcher: Watcher,
        watcher_sender: Sender<WatcherInstruction>,
    ) -> Arc<Self> {
        let workspace = Arc::new(workspace);
        let db_state = Arc::new(db_state);
        let watched_workspace = workspace.clone();
        let watched_db_state = db_state.clone();
        thread::Builder::new()
            .name(String::from("biome::mcp::test_watcher"))
            .spawn(move || watched_workspace.start_watcher(&watched_db_state, watcher))
            .expect("the watcher thread should start");
        Arc::new(Self {
            editor: workspace.allocate_client_id(),
            workspace,
            db_state,
            tracker: Arc::new(ConnectionTracker::new(false)),
            memory_fs,
            watcher: watcher_sender,
        })
    }

    /// Returns the shared workspace as seen by another client of the daemon,
    /// such as an editor.
    pub(crate) fn editor(&self) -> WorkspaceServerWithDb<'_> {
        self.workspace.with_client(&self.db_state, self.editor)
    }

    /// Starts a session whose agent started in `working_directory`, and
    /// connects an MCP client to it.
    pub(crate) async fn connect(self: &Arc<Self>, working_directory: &str) -> TestServer {
        let server = BiomeServer::new(
            self.workspace.clone(),
            self.db_state.clone(),
            Utf8PathBuf::from(working_directory),
            self.tracker.connect(),
        );
        let (server_transport, client_transport) = tokio::io::duplex(64 * 1024);
        let (read, write) = tokio::io::split(server_transport);
        let server = tokio::spawn(async move {
            server
                .serve(read, write)
                .await
                .expect("the server should stop cleanly");
        });
        let client = within_timeout(().serve(client_transport))
            .await
            .expect("the client should connect");

        TestServer {
            client,
            server,
            daemon: self.clone(),
        }
    }
}

impl Drop for TestDaemon {
    fn drop(&mut self) {
        let _ = self.watcher.send(WatcherInstruction::Stop);
    }
}

/// A [BiomeServer] that serves one session in a [TestDaemon], with a connected
/// MCP client.
pub(crate) struct TestServer {
    client: RunningService<RoleClient, ()>,
    server: JoinHandle<()>,
    daemon: Arc<TestDaemon>,
}

impl TestServer {
    /// Starts a session in [ROOT], in a daemon whose files are `files`. See
    /// [TestDaemon::new].
    pub(crate) async fn new(files: &[(&str, &str)]) -> Self {
        TestDaemon::new(files).connect(ROOT).await
    }

    /// Starts a server like [TestServer::new], with `configuration` as the
    /// content of `biome.json` in the user's configuration folder.
    pub(crate) async fn new_with_user_configuration(
        files: &[(&str, &str)],
        configuration: &str,
    ) -> Self {
        let fs = memory_fs(files);
        let configuration_path = fs
            .user_config_dir()
            .expect("the platform should have a user configuration folder")
            .join("biome.json");
        fs.insert(configuration_path, configuration.as_bytes());
        TestDaemon::in_memory(fs).connect(ROOT).await
    }

    /// Replaces the content of the file at `path`, relative to [ROOT], in the
    /// files of a server created with [TestServer::new]. The change isn't
    /// watched, so only reads from disk, such as loading the configuration,
    /// see it.
    pub(crate) fn write_file(&self, path: &str, content: &str) {
        self.daemon
            .memory_fs
            .insert(Utf8Path::new(ROOT).join(path), content.as_bytes());
    }

    /// Returns what the server reported about itself when the session started.
    pub(crate) fn server_info(&self) -> Arc<ServerPeerInfo> {
        self.client
            .peer_info()
            .expect("the server should describe itself")
    }

    pub(crate) async fn list_tools(&self) -> Vec<Tool> {
        within_timeout(self.client.list_tools(None))
            .await
            .expect("the server should list its tools")
            .tools
    }

    /// Calls the tool `name` with `arguments`, a JSON object as an agent
    /// sends it.
    pub(crate) async fn call_tool(&self, name: &str, arguments: &str) -> CallToolResult {
        let arguments: JsonObject =
            serde_json::from_str(arguments).expect("the arguments should be a JSON object");
        within_timeout(
            self.client
                .call_tool(CallToolRequestParams::new(name.to_string()).with_arguments(arguments)),
        )
        .await
        .expect("the tool call should get a response")
    }

    /// Closes the session and waits for the server to stop.
    pub(crate) async fn shutdown(self) {
        within_timeout(self.client.cancel())
            .await
            .expect("the client should disconnect");
        within_timeout(self.server)
            .await
            .expect("the server task should finish");
    }
}

/// Returns a file system that contains `files`, given as paths relative to
/// [ROOT] and their content.
fn memory_fs(files: &[(&str, &str)]) -> Arc<MemoryFileSystem> {
    let fs = Arc::new(MemoryFileSystem::default());
    for (path, content) in files {
        fs.insert(Utf8Path::new(ROOT).join(path), content.as_bytes());
    }
    fs
}

/// Returns the text content of `result`, which is what the agent reads.
pub(crate) fn text_of(result: &CallToolResult) -> String {
    result
        .content
        .iter()
        .filter_map(|content| content.as_text())
        .map(|content| content.text.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Calls the tool `name` once for each of `calls`, the arguments as an agent
/// sends them, checks that every call succeeds, and snapshots the calls and the
/// text that the agent receives, as a Markdown document with an `Input` and an
/// `Output` section per call. The snapshot is stored as
/// `snapshots/<name>/<snapshot_name>.snap`.
pub(crate) async fn assert_tool_snapshot(
    snapshot_name: &str,
    server: &TestServer,
    name: &str,
    calls: &[&str],
) {
    snapshot_tool_calls(snapshot_name, server, name, calls, false).await;
}

/// Like [assert_tool_snapshot], for calls that must fail with an MCP error
/// result.
pub(crate) async fn assert_tool_error_snapshot(
    snapshot_name: &str,
    server: &TestServer,
    name: &str,
    calls: &[&str],
) {
    snapshot_tool_calls(snapshot_name, server, name, calls, true).await;
}

async fn snapshot_tool_calls(
    snapshot_name: &str,
    server: &TestServer,
    name: &str,
    calls: &[&str],
    is_error: bool,
) {
    let mut sections = Vec::with_capacity(calls.len());
    for arguments in calls {
        let result = server.call_tool(name, arguments).await;
        let output = text_of(&result);
        assert_eq!(
            result.is_error == Some(true),
            is_error,
            "unexpected `isError` for `{name} {arguments}`: {output}"
        );
        sections.push(format!(
            "## Input\n\n```text\n{name} {arguments}\n```\n\n## Output\n\n```text\n{output}\n```\n"
        ));
    }
    let snapshot = sections.join("\n");

    let mut settings = insta::Settings::clone_current();
    settings.set_snapshot_path(format!("snapshots/{name}"));
    settings.set_prepend_module_to_snapshot(false);
    settings.bind(|| insta::assert_snapshot!(snapshot_name, snapshot));
}

async fn within_timeout<T>(future: impl Future<Output = T>) -> T {
    timeout(TIMEOUT, future)
        .await
        .expect("the server should answer in time")
}
