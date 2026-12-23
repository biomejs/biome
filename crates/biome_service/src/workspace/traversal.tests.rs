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
        TraversalDiagnosticOptions {
            verbose: true,
            ..diagnostics(2)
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
        }) = ctx.report().messages.pop()
        else {
            panic!("expected a protected file diagnostic");
        };
        assert_eq!(use_relative_path, interned);
    }
}

fn diagnostics(max_diagnostics: u32) -> TraversalDiagnosticOptions {
    TraversalDiagnosticOptions {
        max_diagnostics,
        diagnostic_level: Severity::Hint,
        verbose: false,
    }
}

fn process_plan(mode: TraversalMode) -> TraversalPlan {
    TraversalPlan::Process(TraversalOptions {
        mode,
        only: vec![],
        skip: vec![],
        fix_file_mode: None,
        suppression_reason: None,
        write: false,
        enforce_assist: false,
        skip_parse_errors: false,
    })
}

#[test]
fn format_retains_only_the_requested_diffs_across_files() {
    let fs = MemoryFileSystem::default();
    for path in ["/project/a.js", "/project/b.js", "/project/c.js"] {
        fs.insert(path.into(), "statement(  );");
    }
    let (workspace, project_key) =
        crate::test_utils::setup_workspace_and_open_project(fs, "/project");

    for max_diagnostics in [1, 0, 3] {
        let result = workspace
            .traverse(TraverseParams {
                project_key,
                paths: vec![BiomePath::new("/project")],
                plan: process_plan(TraversalMode::Format),
                diagnostics: diagnostics(max_diagnostics),
                synchronize_workspace: false,
            })
            .unwrap();

        assert_eq!(result.evaluated_paths.len(), 3);
        assert_eq!(result.stats.unchanged, 3);
        assert_eq!(result.stats.errors, 3);
        assert_eq!(result.stats.diagnostics_not_printed, 3 - max_diagnostics);
        assert_eq!(result.messages.len(), max_diagnostics as usize);
        assert!(
            result
                .messages
                .iter()
                .all(|message| matches!(message, TraversalMessage::Diff { .. }))
        );
    }
}

#[test]
fn format_releases_storage_for_omitted_parse_errors() {
    let fs = MemoryFileSystem::default();
    fs.insert("/project/a.js".into(), "const = ;\n".repeat(128));
    let (workspace, project_key) =
        crate::test_utils::setup_workspace_and_open_project(fs, "/project");

    let result = workspace
        .traverse(TraverseParams {
            project_key,
            paths: vec![BiomePath::new("/project/a.js")],
            plan: process_plan(TraversalMode::Format),
            diagnostics: diagnostics(1),
            synchronize_workspace: false,
        })
        .unwrap();

    let [TraversalMessage::Diagnostics { diagnostics, .. }] = result.messages.as_slice() else {
        panic!("expected a batch of parse errors");
    };
    assert!(result.stats.diagnostics_not_printed > 1);
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics.capacity(), 1);
}

#[test]
fn diagnostic_limit_keeps_partial_batches_and_all_severity_totals() {
    let fs = MemoryFileSystem::default();
    for path in ["/project/a.js", "/project/b.js"] {
        fs.insert(path.into(), "debugger;\ndebugger;\n");
    }
    let (workspace, project_key) =
        crate::test_utils::setup_workspace_and_open_project(fs, "/project");

    for (mode, expected) in [(TraversalMode::Lint, 3), (TraversalMode::Ci, 4)] {
        let result = workspace
            .traverse(TraverseParams {
                project_key,
                paths: vec![BiomePath::new("/project")],
                plan: process_plan(mode),
                diagnostics: diagnostics(3),
                synchronize_workspace: false,
            })
            .unwrap();

        let retained = result
            .messages
            .iter()
            .map(|message| {
                let TraversalMessage::Diagnostics { diagnostics, .. } = message else {
                    panic!("unexpected message: {message:?}");
                };
                diagnostics.len()
            })
            .sum::<usize>();
        assert_eq!(retained, expected);
        assert_eq!(result.stats.errors + result.stats.warnings, 4);
        assert_eq!(result.stats.diagnostics_not_printed, 1);
    }
}

#[test]
fn filtered_errors_do_not_use_the_search_budget() {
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
        diagnostics(1),
        false,
    );
    ctx.push_diagnostic(WorkspaceError::protected_file("/project/package-lock.json").into());
    let first = TextRange::new(0.into(), 1.into());
    let second = TextRange::new(2.into(), 3.into());
    ctx.record_matches(
        &BiomePath::new("/project/a.js"),
        "a;b".into(),
        vec![first, second],
    );
    ctx.push_diagnostic(WorkspaceError::not_found("/project/b.js").into());

    let report = ctx.report();
    let [TraversalMessage::SearchMatches { matches, .. }] = report.messages.as_slice() else {
        panic!("expected only a batch of search matches");
    };
    assert_eq!(matches, &[first]);
    assert_eq!(report.stats.matches, 2);
    assert_eq!(report.stats.errors, 1);
    assert_eq!(report.stats.traversal_errors, 1);
    assert_eq!(report.stats.infos, 0);
    assert_eq!(report.stats.diagnostics_not_printed, 2);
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
        plan: process_plan(TraversalMode::Format),
        diagnostics: diagnostics(20),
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

#[test]
fn serialized_paths_follow_processing_priority() {
    let result = TraverseResult {
        duration: Duration::ZERO,
        evaluated_paths: vec![
            EvaluatedPath::new(BiomePath::new("/z.js"), false),
            EvaluatedPath::new(BiomePath::new("/a.js"), true),
            EvaluatedPath::new(BiomePath::new("/package.json"), false),
        ],
        stats: TraversalStats::default(),
        messages: vec![],
    };

    assert_eq!(
        serde_json::to_value(result).unwrap()["evaluatedPaths"],
        serde_json::json!([
            {"path": "/package.json", "wasWritten": false},
            {"path": "/a.js", "wasWritten": true},
            {"path": "/z.js", "wasWritten": false},
        ])
    );
}
