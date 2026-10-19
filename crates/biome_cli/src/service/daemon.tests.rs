use super::*;
use biome_fs::MemoryFileSystem;
use biome_service::workspace::{GritSearchQuery, ServiceNotification};
use crossbeam::channel::bounded;
use rmcp::service::RunningService;
use rmcp::{RoleClient, ServiceExt};
use serde_json::{Value, json};
use std::pin::pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Waker};
use std::time::Duration;
use tokio::io::{DuplexStream, ReadHalf, WriteHalf, duplex, split};
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time::timeout;

fn new_daemon(stop_on_disconnect: bool) -> (Arc<Daemon>, Arc<ConnectionTracker>) {
    let fs = Arc::new(MemoryFileSystem::default());
    let (watcher_tx, _) = bounded(0);
    let (service_tx, _) = watch::channel(ServiceNotification::IndexUpdated);
    let workspace = WorkspaceServer::new(
        fs.clone(),
        watcher_tx,
        service_tx,
        Arc::new(GritSearchQuery::default()),
        None,
    );
    let tracker = Arc::new(ConnectionTracker::new(stop_on_disconnect));
    let daemon = Daemon::new(
        Arc::new(workspace),
        Arc::new(DbState::lsp(fs)),
        tracker.clone(),
    );
    (Arc::new(daemon), tracker)
}

/// Opens a connection to `daemon`, and returns the client's end with the task
/// that serves the connection.
fn connect(daemon: &Arc<Daemon>) -> (DuplexStream, JoinHandle<()>) {
    let (client, server) = duplex(64 * 1024);
    // As in the daemon's accept loop, the connection is counted before the
    // task that serves it starts.
    let connection = daemon.connect();
    let daemon = daemon.clone();
    let task = tokio::spawn(async move {
        let (read, write) = split(server);
        daemon.serve(connection, read, write).await;
    });
    (client, task)
}

/// Returns a new empty directory for an agent to start in. The session indexes
/// and watches its working directory, so each test gets its own directory with
/// nothing in it.
fn working_directory() -> Utf8PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!(
        "biome-daemon-tests-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&path).expect("the temporary directory should be writable");
    Utf8PathBuf::from_path_buf(path).expect("the temporary directory is UTF-8")
}

type Agent = RunningService<RoleClient, ()>;

/// Connects an agent to `daemon` and completes the MCP handshake.
async fn connect_agent(daemon: &Arc<Daemon>) -> (Agent, JoinHandle<()>) {
    let (client, task) = connect(daemon);
    let (read, mut write) = split(client);
    let mut read = BufReader::new(read);
    greet_daemon(&mut read, &mut write, &working_directory())
        .await
        .expect("the daemon should accept the agent");
    let agent = ().serve((read, write)).await.expect("the handshake should complete");
    (agent, task)
}

struct Editor {
    read: BufReader<ReadHalf<DuplexStream>>,
    write: WriteHalf<DuplexStream>,
}

impl Editor {
    fn new(stream: DuplexStream) -> Self {
        let (read, write) = split(stream);
        Self {
            read: BufReader::new(read),
            write,
        }
    }

    async fn send(&mut self, message: Value) {
        let body = message.to_string();
        let message = format!("Content-Length: {}\r\n\r\n{body}", body.len());
        self.write.write_all(message.as_bytes()).await.unwrap();
        self.write.flush().await.unwrap();
    }

    /// Sends a request and returns the result of its response, skipping the
    /// messages that the server sends meanwhile.
    async fn request(&mut self, id: u64, method: &str, params: Value) -> Value {
        self.send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))
            .await;
        loop {
            let message = self.receive().await;
            if message.get("id") == Some(&json!(id)) && message.get("method").is_none() {
                return message["result"].clone();
            }
        }
    }

    async fn receive(&mut self) -> Value {
        let mut length = None;
        loop {
            let mut line = String::new();
            self.read.read_line(&mut line).await.unwrap();
            if line == "\r\n" {
                break;
            }
            if let Some(value) = line.strip_prefix("Content-Length: ") {
                length = Some(value.trim().parse().unwrap());
            }
        }
        let mut body = vec![0; length.expect("the message should have a length")];
        self.read.read_exact(&mut body).await.unwrap();
        serde_json::from_slice(&body).unwrap()
    }

    async fn initialize(&mut self) -> Value {
        self.request(1, "initialize", json!({ "capabilities": {} }))
            .await
    }
}

fn is_cancelled(tracker: &ConnectionTracker) -> bool {
    let cancellation = tracker.cancellation();
    let notified = pin!(cancellation.notified());
    notified
        .poll(&mut Context::from_waker(Waker::noop()))
        .is_ready()
}

#[tokio::test]
async fn an_agent_completes_the_handshake_through_the_daemon() {
    let (daemon, _) = new_daemon(false);
    let (agent, task) = connect_agent(&daemon).await;

    let info = agent
        .peer_info()
        .expect("the server should describe itself");
    let server_info = info
        .server_info
        .as_ref()
        .expect("the server should name itself");
    assert_eq!(server_info.name, "biome");
    assert_eq!(server_info.version, biome_configuration::VERSION);
    assert!(info.instructions.is_some());
    let tools = agent.list_tools(None).await.unwrap();
    let names: Vec<_> = tools.tools.iter().map(|tool| tool.name.as_ref()).collect();
    assert_eq!(names, ["search"]);

    agent.cancel().await.unwrap();
    task.await.unwrap();
}

#[tokio::test]
async fn an_editor_works_while_an_agent_is_connected() {
    let (daemon, _) = new_daemon(false);
    let (agent, agent_task) = connect_agent(&daemon).await;

    let (stream, editor_task) = connect(&daemon);
    let mut editor = Editor::new(stream);
    let result = editor.initialize().await;
    assert_eq!(result["serverInfo"]["name"], "biome_lsp");
    assert_eq!(
        editor.request(2, "shutdown", Value::Null).await,
        Value::Null
    );

    assert!(agent.list_tools(None).await.is_ok());

    agent.cancel().await.unwrap();
    agent_task.await.unwrap();
    drop(editor);
    editor_task.await.unwrap();
}

#[tokio::test]
async fn the_daemon_stops_after_the_last_session_of_either_kind() {
    let (daemon, tracker) = new_daemon(true);
    let (agent, agent_task) = connect_agent(&daemon).await;
    // The agent sends `notifications/initialized` without waiting for an
    // answer, so a request makes sure the session has handled it.
    agent.list_tools(None).await.unwrap();

    let (stream, editor_task) = connect(&daemon);
    let mut editor = Editor::new(stream);
    editor.initialize().await;

    agent.cancel().await.unwrap();
    agent_task.await.unwrap();
    assert!(!is_cancelled(&tracker));

    drop(editor);
    editor_task.await.unwrap();
    timeout(Duration::from_secs(5), tracker.cancellation().notified())
        .await
        .expect("the daemon should stop once the editor leaves");
}

#[tokio::test]
async fn a_connection_keeps_the_daemon_running_before_its_first_line() {
    let (daemon, tracker) = new_daemon(true);
    let (stream, first_task) = connect(&daemon);
    let mut first = Editor::new(stream);
    first.initialize().await;

    // The second editor connects, but sends nothing before the first leaves.
    let (stream, second_task) = connect(&daemon);
    drop(first);
    first_task.await.unwrap();
    assert!(!is_cancelled(&tracker));

    let mut second = Editor::new(stream);
    second.initialize().await;
    drop(second);
    second_task.await.unwrap();
    timeout(Duration::from_secs(5), tracker.cancellation().notified())
        .await
        .expect("the daemon should stop once the second editor leaves");
}

#[tokio::test]
async fn connections_that_never_initialized_do_not_stop_the_daemon() {
    let (daemon, tracker) = new_daemon(true);

    // A client that checks whether the daemon is running.
    let (probe, task) = connect(&daemon);
    drop(probe);
    task.await.unwrap();

    // An agent that leaves before the MCP handshake.
    let (client, task) = connect(&daemon);
    let (read, mut write) = split(client);
    greet_daemon(&mut BufReader::new(read), &mut write, &working_directory())
        .await
        .unwrap();
    drop(write);
    task.await.unwrap();

    assert!(!is_cancelled(&tracker));
}

#[tokio::test]
async fn the_daemon_refuses_an_unknown_first_line() {
    let (daemon, _) = new_daemon(false);
    let (mut client, task) = connect(&daemon);

    client.write_all(b"hello\n").await.unwrap();
    let mut reply = String::new();
    client.read_to_string(&mut reply).await.unwrap();
    task.await.unwrap();

    assert_eq!(
        serde_json::from_str::<Reply>(&reply).unwrap(),
        Reply::Refused {
            reason: "The daemon doesn't recognise the protocol of the connection.".into()
        }
    );
    assert!(
        reply.ends_with('\n') && reply.lines().count() == 1,
        "{reply:?}"
    );
}

#[tokio::test]
async fn an_agent_reports_a_daemon_built_without_mcp() {
    let (client, daemon) = duplex(1024);
    let daemon = tokio::spawn(async move {
        let (read, mut write) = split(daemon);
        let mut greeting = String::new();
        BufReader::new(read).read_line(&mut greeting).await.unwrap();
        assert!(matches!(
            FirstLine::parse(greeting.as_bytes()),
            FirstLine::Mcp { .. }
        ));
        refuse_mcp(&mut write).await;
    });
    let (read, mut write) = split(client);

    let error = greet_daemon(&mut BufReader::new(read), &mut write, &working_directory())
        .await
        .unwrap_err();

    assert_eq!(
        error.to_string(),
        "The Biome daemon refused the connection: This Biome daemon was built without MCP support."
    );
    daemon.await.unwrap();
}

#[tokio::test]
async fn greeting_the_daemon_fails_when_it_closes_the_connection() {
    let (client, daemon) = duplex(1024);
    let (read, mut write) = split(client);
    drop(daemon);

    let error = greet_daemon(&mut BufReader::new(read), &mut write, &working_directory())
        .await
        .unwrap_err();

    assert!(
        matches!(
            error.kind(),
            io::ErrorKind::UnexpectedEof | io::ErrorKind::BrokenPipe
        ),
        "{error:?}"
    );
}

fn greeting_v1(cwd: impl Into<Utf8PathBuf>) -> McpGreeting {
    McpGreeting::V1(McpGreetingV1 { cwd: cwd.into() })
}

#[test]
fn the_greeting_is_a_header_and_the_payload_of_its_version() {
    assert_eq!(
        greeting_v1("/project").to_line().unwrap(),
        b"biome-mcp/1 {\"cwd\":\"/project\"}\n"
    );
}

#[test]
fn the_reply_is_a_line_of_json() {
    assert_eq!(
        serde_json::to_value(Reply::Accepted).unwrap(),
        json!({ "status": "accepted" })
    );
    let refused = Reply::Refused {
        reason: "No.".into(),
    };
    assert_eq!(
        serde_json::to_value(&refused).unwrap(),
        json!({ "status": "refused", "reason": "No." })
    );
}

#[test]
fn the_greeting_carries_the_working_directory() {
    let cwd = working_directory();
    let line = greeting_v1(cwd.clone()).to_line().unwrap();

    assert_eq!(FirstLine::parse(&line), FirstLine::Mcp(greeting_v1(cwd)));
}

#[test]
fn the_greeting_needs_an_absolute_working_directory() {
    let line = greeting_v1("project").to_line().unwrap();

    assert_eq!(
        FirstLine::parse(&line),
        FirstLine::Refused("The working directory must be an absolute path.".into())
    );
}

#[test]
fn a_greeting_of_a_version_the_daemon_does_not_support_is_refused() {
    assert_eq!(
        FirstLine::parse(b"biome-mcp/2 {\"cwd\":\"/project\",\"features\":[]}\n"),
        FirstLine::Refused("The daemon doesn't support version 2 of biome-mcp.".into())
    );
}

#[test]
fn a_greeting_whose_payload_does_not_match_its_version_is_refused() {
    let FirstLine::Refused(reason) = FirstLine::parse(b"biome-mcp/1 {\"features\":[]}\n") else {
        panic!("the greeting should be refused");
    };
    assert!(
        reason.starts_with("The greeting of biome-mcp/1 is invalid"),
        "{reason}"
    );
}

#[test]
fn a_first_line_without_a_known_header_is_refused() {
    for line in [&b"hello\n"[..], b"biome-mcp/one {}\n", b"other/1 {}\n"] {
        assert_eq!(
            FirstLine::parse(line),
            FirstLine::Refused(
                "The daemon doesn't recognise the protocol of the connection.".into()
            ),
            "{}",
            String::from_utf8_lossy(line)
        );
    }
}
