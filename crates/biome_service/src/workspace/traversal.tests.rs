use super::*;
use crate::WorkspaceServer;
use crate::db::DbState;
use crate::workspace::{ClientId, NoopQueryProvider, OpenProjectParams, ServiceNotification};
use biome_fs::MemoryFileSystem;
use std::sync::Arc;

#[test]
fn daemon_retries_only_the_interrupted_operation() {
    let calls = std::cell::Cell::new(0);
    let result = crate::workspace::retry_on_cancellation(true, || {
        calls.set(calls.get() + 1);
        match calls.get() {
            1 => std::panic::resume_unwind(Box::new(salsa::Cancelled::PendingWrite)),
            2 => std::panic::resume_unwind(Box::new(salsa::Cancelled::PropagatedPanic)),
            _ => calls.get(),
        }
    });
    assert_eq!(result, 3);
}

#[test]
fn rejected_paths_keep_their_original_location_until_interned() {
    let (workspace, project_key) = crate::test_utils::setup_workspace_and_open_project(
        MemoryFileSystem::default(),
        "/project",
    );
    let ctx = Traversal::new(
        &workspace,
        project_key,
        Search {
            pattern: "pattern".into(),
            language: SearchLanguage::Js,
        },
        false,
    );
    let path = "/project/package-lock.json";
    for interned in [false, true] {
        if interned {
            ctx.interner().intern_path(path.into());
        }
        ctx.push_diagnostic(WorkspaceError::protected_file(path).into());
        let Some(TraversalMessage::Error {
            use_relative_path, ..
        }) = ctx.messages.pop()
        else {
            panic!("expected a protected file diagnostic");
        };
        assert_eq!(use_relative_path, interned);
    }
}

#[test]
fn traversal_waiting_for_a_setter_does_not_block_the_scanner() {
    const TIMEOUT: Duration = Duration::from_secs(5);

    let fs = Arc::new(MemoryFileSystem::default());
    fs.insert("/project/file.js".into(), "statement();\n");
    let db = DbState::lsp(fs.clone());
    let (watcher, _) = crossbeam::channel::unbounded();
    let (notifications, _) = tokio::sync::watch::channel(ServiceNotification::IndexUpdated);
    let server = WorkspaceServer::new(
        fs,
        watcher,
        notifications,
        Arc::new(NoopQueryProvider {}),
        None,
    );
    let workspace = server.with_client(&db, ClientId::new(1));
    let project = workspace
        .open_project(OpenProjectParams {
            path: BiomePath::new("/project"),
            open_uninitialized: true,
        })
        .unwrap();
    let params = TraverseParams {
        project_key: project.project_key,
        paths: vec![BiomePath::new("/project/file.js")],
        plan: TraversalPlan::Process(TraversalOptions {
            mode: TraversalMode::Format,
            only: vec![],
            skip: vec![],
            fix_file_mode: None,
            suppression_reason: None,
            write: false,
            max_diagnostics: 20,
            diagnostic_level: Severity::Hint,
            enforce_assist: false,
            skip_parse_errors: false,
        }),
        synchronize_workspace: true,
    };

    let scan = db.scan_session();
    let attempts = db.setter_gate_attempts();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap();
    std::thread::scope(|scope| {
        let traversal = scope.spawn(|| pool.install(|| workspace.traverse(params)));
        let start = Instant::now();
        while db.setter_gate_attempts() == attempts && start.elapsed() < TIMEOUT {
            std::thread::yield_now();
        }
        let queued = db.setter_gate_attempts() > attempts;

        // The scan holds the setter gate until its remaining Rayon work finishes.
        let (send, receive) = crossbeam::channel::bounded(1);
        pool.spawn(move || {
            let _ = send.send(());
        });
        let progressed = receive.recv_timeout(TIMEOUT).is_ok();
        drop(scan);

        let result = traversal.join().unwrap().unwrap();
        assert_eq!(result.evaluated_paths.len(), 1);
        assert!(
            queued,
            "opening the unindexed file must reach the setter gate"
        );
        assert!(
            progressed,
            "the scanner must still be able to run its tasks"
        );
    });
}
