use super::*;
use biome_fs::MemoryFileSystem;
use biome_service::ConnectionTracker;
use biome_service::workspace::{NoopQueryProvider, ServiceNotification};
use crossbeam::channel::bounded;
use std::pin::pin;
use std::task::{Context, Waker};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

fn new_server(tracker: &Arc<ConnectionTracker>) -> BiomeServer {
    let fs = Arc::new(MemoryFileSystem::default());
    let (watcher_tx, _) = bounded(0);
    let (service_tx, _) = tokio::sync::watch::channel(ServiceNotification::IndexUpdated);
    let workspace = WorkspaceServer::new(
        fs.clone(),
        watcher_tx,
        service_tx,
        Arc::new(NoopQueryProvider {}),
        None,
    );
    BiomeServer::new(
        Arc::new(workspace),
        Arc::new(DbState::lsp(fs)),
        Utf8PathBuf::from("/project"),
        tracker.connect(),
    )
}

fn is_cancelled(tracker: &ConnectionTracker) -> bool {
    let cancellation = tracker.cancellation();
    let notified = pin!(cancellation.notified());
    notified
        .poll(&mut Context::from_waker(Waker::noop()))
        .is_ready()
}

#[tokio::test]
async fn describes_itself_and_lists_no_tools() {
    let tracker = Arc::new(ConnectionTracker::new(false));
    let server = new_server(&tracker);
    assert_eq!(server.working_directory(), "/project");

    let (server_stream, client_stream) = tokio::io::duplex(4096);
    let (read, write) = tokio::io::split(server_stream);
    let session = tokio::spawn(server.serve(read, write));

    let client = ().serve(client_stream).await.expect("client should connect");
    let info = client.peer_info().expect("server should describe itself");
    let tools = client
        .list_tools(None)
        .await
        .expect("server should list its tools");
    client.cancel().await.expect("client should disconnect");
    session
        .await
        .expect("session task should finish")
        .expect("session should end cleanly");

    let server_info = info
        .server_info
        .as_ref()
        .expect("server should name itself");
    assert_eq!(server_info.name, "biome");
    assert_eq!(server_info.version, biome_configuration::VERSION);
    assert_eq!(info.instructions.as_deref(), Some(INSTRUCTIONS));
    assert!(
        tools.tools.is_empty(),
        "unexpected tools: {:?}",
        tools.tools
    );
}

#[tokio::test]
async fn the_session_stops_the_daemon_once_it_initialized() {
    let tracker = Arc::new(ConnectionTracker::new(true));
    let server = new_server(&tracker);

    let (server_stream, client_stream) = tokio::io::duplex(4096);
    let (read, write) = tokio::io::split(server_stream);
    let session = tokio::spawn(server.serve(read, write));

    let client = ().serve(client_stream).await.expect("client should connect");
    client.list_tools(None).await.expect("server should answer");
    assert!(!is_cancelled(&tracker));

    client.cancel().await.expect("client should disconnect");
    session
        .await
        .expect("session task should finish")
        .expect("session should end cleanly");
    assert!(is_cancelled(&tracker));
}

#[tokio::test]
async fn a_session_that_never_initialized_does_not_stop_the_daemon() {
    let tracker = Arc::new(ConnectionTracker::new(true));
    let server = new_server(&tracker);

    let (server_stream, client_stream) = tokio::io::duplex(4096);
    let (read, write) = tokio::io::split(server_stream);
    let session = tokio::spawn(server.serve(read, write));
    drop(client_stream);

    // The session can't start without the client's `initialize` request.
    assert!(session.await.expect("session task should finish").is_err());
    assert!(!is_cancelled(&tracker));
}

#[tokio::test]
async fn a_session_that_starts_inline_stops_the_daemon() {
    let tracker = Arc::new(ConnectionTracker::new(true));
    let server = new_server(&tracker);

    let (server_stream, client_stream) = tokio::io::duplex(4096);
    let (read, write) = tokio::io::split(server_stream);
    let session = tokio::spawn(server.serve(read, write));

    // From protocol version `2026-07-28`, a client may skip `initialize` and
    // send its protocol version and capabilities with its first request.
    let (client_read, mut client_write) = tokio::io::split(client_stream);
    let request = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}}}}"#;
    client_write
        .write_all(format!("{request}\n").as_bytes())
        .await
        .unwrap();
    let mut response = String::new();
    BufReader::new(client_read)
        .read_line(&mut response)
        .await
        .unwrap();
    assert!(response.contains(r#""tools":[]"#), "{response}");

    drop(client_write);
    session
        .await
        .expect("session task should finish")
        .expect("session should end cleanly");
    assert!(is_cancelled(&tracker));
}
