//! [`Watcher`] tests.
//!
//! These tests instantiate a real watcher, and test its functionality using a
//! mock workspace bridge.
//!
//! For tests involving both a real watcher and a real workspace, see
//! `crates/biome_lsp/src/server.tests.rs`.

use std::{
    fs,
    sync::Arc,
    thread::{self, sleep},
    time::Duration,
};

use biome_configuration::{Configuration, vcs::VcsClientKind, vcs::VcsConfiguration};
use biome_fs::{BiomePath, MemoryFileSystem, TemporaryFs};

use crate::{
    Workspace,
    projects::ProjectKey,
    scanner::ScanKind,
    scanner::test_utils::{MockWorkspaceWatcherBridge, StopSender},
    scanner::workspace_bridges::{ScannerWatcherBridge, WorkspaceScannerBridge},
    settings::ModuleGraphResolutionKind,
    test_utils::{
        setup_workspace_and_open_project,
        setup_workspace_and_open_project_and_get_watcher_instruction_receiver,
    },
    workspace::{
        FeatureName, IgnoreKind, OpenProjectParams, PathIsIgnoredParams, ScanProjectParams,
        UpdateSettingsParams,
    },
};

use super::*;

#[test]
#[cfg(target_os = "linux")]
fn inotify_accepts_registrations_while_events_are_queued() {
    use std::time::Instant;

    let mut fs = TemporaryFs::new("watcher_queued_events");
    fs.create_file("first/initial.js", "");
    fs.create_file("second/initial.js", "");
    let (mut watcher, channel) = Watcher::new(WatcherOptions::default()).unwrap();
    let backend = watcher.watcher.as_mut().unwrap();
    backend
        .watch(
            fs.working_directory.join("first").as_std_path(),
            RecursiveMode::NonRecursive,
        )
        .unwrap();

    for i in 0..200 {
        fs.create_file(&format!("first/{i}.js"), "");
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    while !watcher.notify_rx.is_full() {
        assert!(Instant::now() < deadline);
        sleep(Duration::from_millis(5));
    }

    let os = fs.create_os();
    let (bridge, events) =
        MockWorkspaceWatcherBridge::new(&os, ProjectKey::new(), ScanKind::Project);
    let second = fs.working_directory.join("second");
    // Registering the parent after the second folder confirms that the backend
    // has finished adding the second folder before we write to it.
    for path in [&second, &fs.working_directory] {
        channel
            .sender
            .send(WatcherInstruction::WatchFolders(FxHashSet::from_iter([
                path.clone(),
            ])))
            .unwrap();
    }
    thread::scope(|scope| {
        scope.spawn(|| watcher.run(&bridge));
        let _stop = StopSender(channel);
        let deadline = Instant::now() + Duration::from_secs(5);
        while !bridge.watched_folders.pin().contains(&fs.working_directory)
            || bridge.indexed_files.len() < 200
        {
            events
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .unwrap();
        }
        let new_file = fs.create_file("second/new.js", "statement();");
        while !bridge.indexed_files.pin().contains(&new_file) {
            events
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .unwrap();
        }
    });
    drop(watcher);
    fs::remove_dir_all(fs.working_directory).unwrap();
}

fn install(watcher: &mut Watcher, bridge: &impl WorkspaceWatcherBridge, path: &Utf8Path) {
    let mut pending = PendingWatches::default();
    let watch = WatcherInstruction::WatchFolders(FxHashSet::from_iter([path.to_path_buf()]));
    assert!(pending.apply(bridge, watch).is_continue());
    let changes = pending.take_changes(bridge);
    let added = changes.apply(watcher.watcher.as_mut().unwrap().paths_mut());
    pending.acknowledge(bridge, added);
}

#[test]
#[cfg(target_os = "linux")]
fn failed_registration_can_be_retried() {
    let mut fs = TemporaryFs::new("watcher_failed_registration");
    fs.create_file("project/file.js", "");
    let path = fs.working_directory.join("project/missing");
    let (workspace, _) = setup_workspace_and_open_project(fs.create_os(), fs.cli_path());
    let bridge = ScannerWatcherBridge::new((&workspace.scanner, &workspace));
    let (mut watcher, _channel) = Watcher::new(WatcherOptions::default()).unwrap();

    install(&mut watcher, &bridge, &path);
    assert!(!workspace.scanner.is_watched(&path));
    fs::create_dir(&path).unwrap();
    install(&mut watcher, &bridge, &path);
    assert!(workspace.scanner.is_watched(&path));
    let file = fs.create_file("project/missing/new.js", "");
    let event = watcher
        .notify_rx
        .recv_timeout(Duration::from_secs(5))
        .unwrap()
        .unwrap();
    assert!(event.paths.contains(&file.into_std_path_buf()));
    drop(watcher);
    drop(workspace);
    fs::remove_dir_all(fs.working_directory).unwrap();
}

#[test]
fn polling_keeps_watching_and_allows_retry_after_registration_errors() {
    let mut fs = TemporaryFs::new("watcher_missing_polled_folder");
    fs.create_file("project/file.js", "");
    let path = fs.working_directory.join("project/missing");
    let valid = fs.working_directory.join("project");
    #[cfg(unix)]
    std::os::unix::fs::symlink(".", valid.join("loop")).unwrap();
    let os = fs.create_os();
    let (bridge, events) =
        MockWorkspaceWatcherBridge::new(&os, ProjectKey::new(), ScanKind::Project);
    let (mut watcher, channel) = Watcher::new(WatcherOptions {
        watcher_kind: WatcherKind::Polling,
        polling_interval: 20,
    })
    .unwrap();
    let watch = |paths| WatcherInstruction::WatchFolders(FxHashSet::from_iter(paths));
    channel
        .sender
        .send(watch(vec![valid.clone(), path.clone()]))
        .unwrap();
    thread::scope(|scope| {
        scope.spawn(|| watcher.run(&bridge));
        let stop = StopSender(channel);
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let wait = || {
            events
                .recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
                .unwrap()
        };
        while !bridge.is_watching_folder(&valid) {
            wait();
        }
        assert!(!bridge.is_watching_folder(&path));
        let file = fs.create_file("project/new.js", "");
        while !bridge.indexed_files.pin().contains(&file) {
            wait();
        }
        fs::create_dir(&path).unwrap();
        stop.0.sender.send(watch(vec![path.clone()])).unwrap();
        while !bridge.is_watching_folder(&path) {
            wait();
        }
        let file = fs.create_file("project/missing/new.js", "");
        while !bridge.indexed_files.pin().contains(&file) {
            wait();
        }
    });
    drop(watcher);
    fs::remove_dir_all(fs.working_directory).unwrap();
}

#[test]
fn commit_failure_invalidates_previously_confirmed_watches() {
    struct FailedCommit;

    impl notify::PathsMut for FailedCommit {
        fn add(&mut self, _: &std::path::Path, _: RecursiveMode) -> NotifyResult<()> {
            Ok(())
        }

        fn remove(&mut self, _: &std::path::Path) -> NotifyResult<()> {
            unreachable!()
        }

        fn commit(self: Box<Self>) -> NotifyResult<()> {
            Err(NotifyError::generic("could not commit watches"))
        }
    }

    let changes = WatchChanges {
        add: FxHashSet::from_iter(["/first".into(), "/second".into()]),
        ..Default::default()
    };
    let fs = MemoryFileSystem::default();
    let (workspace, _) = setup_workspace_and_open_project(fs, "/project");
    let bridge = ScannerWatcherBridge::new((&workspace.scanner, &workspace));
    let project = Utf8Path::new("/project");
    bridge.register_watch_folders(FxHashSet::from_iter([project.to_path_buf()]));
    bridge.insert_watched_folder(project.to_path_buf());
    assert!(workspace.scanner.is_watched(project));
    let mut pending = PendingWatches::default();
    pending.acknowledge(&bridge, changes.apply(Box::new(FailedCommit)));
    assert!(!workspace.scanner.is_watched(project));
    assert!(!bridge.is_watching_folder(project));
    let cleanup = pending.take_changes(&bridge);
    assert_eq!(
        cleanup.remove,
        FxHashSet::from_iter([project.to_path_buf(), "/first".into(), "/second".into()])
    );
}

#[test]
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn removing_a_replaced_directory_preserves_the_existing_target_watch() {
    let mut fs = TemporaryFs::new("watcher_replaced_target");
    fs.create_file("target/file.js", "");
    let link = fs.working_directory.join("link");
    let target = fs.working_directory.join("target");
    fs::create_dir(&link).unwrap();
    let (workspace, _) = setup_workspace_and_open_project(fs.create_os(), fs.cli_path());
    let bridge = ScannerWatcherBridge::new((&workspace.scanner, &workspace));
    let (mut watcher, _channel) = Watcher::new(WatcherOptions::default()).unwrap();
    install(&mut watcher, &bridge, &target);
    let mut pending = PendingWatches::default();
    let watch = || WatcherInstruction::WatchFolders(FxHashSet::from_iter([link.clone()]));
    assert!(pending.apply(&bridge, watch()).is_continue());
    let dispatched = pending.take_changes(&bridge);

    // The backend follows the new symlink when it installs the old directory's watch.
    fs::remove_dir(&link).unwrap();
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let backend = watcher.watcher.as_mut().unwrap();
    let result = dispatched.apply(backend.paths_mut());
    assert!(pending.apply(&bridge, watch()).is_continue());
    pending.acknowledge(&bridge, result);
    // Polling watches have separate snapshots. Replacing the target's
    // snapshot would lose any changes since the last poll.
    let mut polling = PendingWatches {
        kind: WatcherKind::Polling,
        ..Default::default()
    };
    polling.changes.remove.insert(link.clone());
    let polled = polling.take_changes(&bridge);
    assert!(!polled.remove.contains(&target));
    assert!(bridge.is_watching_folder(&target));

    let changes = pending.take_changes(&bridge);
    assert!(changes.remove.contains(&target));
    assert!(changes.add.contains(&target));
    assert!(!workspace.scanner.is_watched(&link));
    assert!(!workspace.scanner.is_watched(&target));
    pending.acknowledge(&bridge, changes.apply(backend.paths_mut()));
    assert!(workspace.scanner.is_watched(&link));
    assert!(workspace.scanner.is_watched(&target));
    #[cfg(target_os = "linux")]
    {
        let file = fs.create_file("target/after.js", "").into_std_path_buf();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            let event = watcher.notify_rx.recv_deadline(deadline).unwrap().unwrap();
            if event.paths.contains(&file) {
                break;
            }
        }
    }
    drop(watcher);
    drop(workspace);
    fs::remove_dir_all(fs.working_directory).unwrap();
}

#[test]
#[cfg(unix)]
fn a_directory_recreated_before_dispatch_needs_a_new_watch() {
    let mut fs = TemporaryFs::new("watcher_recreated_before_dispatch");
    fs.create_file("target/file.js", "");
    let link = fs.working_directory.join("link");
    let target = fs.working_directory.join("target");
    fs::create_dir(&link).unwrap();
    let (workspace, _) = setup_workspace_and_open_project(fs.create_os(), fs.cli_path());
    let bridge = ScannerWatcherBridge::new((&workspace.scanner, &workspace));
    let mut pending = PendingWatches::default();
    let watch = || WatcherInstruction::WatchFolders(FxHashSet::from_iter([link.clone()]));
    let initial =
        WatcherInstruction::WatchFolders(FxHashSet::from_iter([link.clone(), target.clone()]));
    assert!(pending.apply(&bridge, initial).is_continue());
    let changes = pending.take_changes(&bridge);
    pending.acknowledge(&bridge, WatchResult::Committed(changes.add));

    fs::remove_dir(&link).unwrap();
    std::os::unix::fs::symlink(&target, &link).unwrap();
    assert!(pending.apply(&bridge, watch()).is_continue());
    assert!(!bridge.is_watching_folder(&link));
    assert!(
        pending
            .apply(&bridge, WatcherInstruction::UnwatchFolder(link.clone()))
            .is_continue()
    );
    fs::remove_file(&link).unwrap();
    fs::create_dir(&link).unwrap();
    assert!(pending.apply(&bridge, watch()).is_continue());
    let replacement = pending.take_changes(&bridge);
    assert!(replacement.remove.contains(&link));
    assert!(replacement.add.contains(&link));
    assert!(!workspace.scanner.is_watched(&link));
    drop(workspace);
    fs::remove_dir_all(fs.working_directory).unwrap();
}

#[test]
#[cfg(unix)]
fn replacing_a_directory_with_a_symlink_requires_a_new_watch() {
    use std::os::unix::fs::symlink;
    let mut fs = TemporaryFs::new("watcher_replaced_directory");
    fs.create_file("target/file.js", "");
    let link = fs.working_directory.join("link");
    let target = fs.working_directory.join("target");
    fs::create_dir(&link).unwrap();
    let (workspace, _) = setup_workspace_and_open_project(fs.create_os(), fs.cli_path());
    let bridge = ScannerWatcherBridge::new((&workspace.scanner, &workspace));
    let mut pending = PendingWatches::default();
    let watch = || WatcherInstruction::WatchFolders(FxHashSet::from_iter([link.clone()]));
    assert!(pending.apply(&bridge, watch()).is_continue());
    let initial = pending.take_changes(&bridge);
    pending.acknowledge(&bridge, WatchResult::Committed(initial.add));
    assert!(workspace.scanner.is_watched(&link));

    fs::remove_dir(&link).unwrap();
    symlink(&target, &link).unwrap();
    assert!(pending.apply(&bridge, watch()).is_continue());
    assert!(!workspace.scanner.is_watched(&link));
    let replacement = pending.take_changes(&bridge);
    assert!(replacement.remove.contains(&link));
    assert!(replacement.add.contains(&target));
    pending.rejected.insert(target.clone());
    assert!(pending.apply(&bridge, watch()).is_continue());
    pending.acknowledge(&bridge, WatchResult::Committed(replacement.add));
    assert!(!workspace.scanner.is_watched(&link));
    let retry = pending.take_changes(&bridge);
    assert!(retry.remove.contains(&target));
    assert!(retry.add.contains(&target));
    pending.acknowledge(&bridge, WatchResult::Committed(retry.add));
    assert!(workspace.scanner.is_watched(&link));

    fs::remove_file(&link).unwrap();
    fs::create_dir(&link).unwrap();
    assert!(pending.apply(&bridge, watch()).is_continue());
    let direct = pending.take_changes(&bridge);
    assert!(direct.remove.contains(&target));
    assert!(direct.add.contains(&link));
    assert!(!workspace.scanner.is_watched(&link));
    drop(workspace);
    fs::remove_dir_all(fs.working_directory).unwrap();
}

#[test]
#[cfg(unix)]
fn retargeting_an_alias_uses_the_new_targets_watch_status() {
    use std::os::unix::fs::symlink;

    let mut fs = TemporaryFs::new("watcher_retarget_status");
    fs.create_file("first/sub/file.js", "");
    fs.create_file("third/child/sub/file.js", "");
    let link = fs.working_directory.join("link");
    let first = fs.working_directory.join("first");
    let third = fs.working_directory.join("third");
    let second = third.join("child");
    symlink(&first, &link).unwrap();
    let (workspace, _) = setup_workspace_and_open_project(fs.create_os(), fs.cli_path());
    let bridge = ScannerWatcherBridge::new((&workspace.scanner, &workspace));
    let mut pending = PendingWatches::default();
    let register = |pending: &mut PendingWatches, paths| {
        assert!(
            pending
                .apply(&bridge, WatcherInstruction::WatchFolders(paths))
                .is_continue()
        );
        pending.take_changes(&bridge)
    };
    let initial = register(
        &mut pending,
        FxHashSet::from_iter([
            link.clone(),
            second.clone(),
            link.join("sub"),
            second.join("sub"),
        ]),
    );
    pending.acknowledge(&bridge, WatchResult::Committed(initial.add));
    assert!(workspace.scanner.is_watched(&link));

    fs::remove_file(&link).unwrap();
    symlink(&second, &link).unwrap();
    let reused = register(
        &mut pending,
        FxHashSet::from_iter([link.clone(), second.join("sub")]),
    );
    assert!(workspace.scanner.is_watched(&link.join("sub")));
    assert!(reused.add.is_empty());
    assert!(workspace.scanner.is_watched(&link));

    fs::remove_file(&link).unwrap();
    symlink(&third, &link).unwrap();
    let new = register(&mut pending, FxHashSet::from_iter([link.clone()]));
    assert!(!workspace.scanner.is_watched(&link));
    assert!(workspace.scanner.is_watched(&second));
    let projected = bridge.logical_paths_for_watcher_event(&second.join("file.js"));
    assert!(!projected.contains(&link.join("file.js")));
    assert!(projected.contains(&link.join("child/file.js")));
    pending.acknowledge(&bridge, WatchResult::Committed(new.add));
    assert!(workspace.scanner.is_watched(&link));
    drop(workspace);
    fs::remove_dir_all(fs.working_directory).unwrap();
}

#[test]
fn delayed_release_preserves_a_renewed_watch() {
    let mut fs = TemporaryFs::new("watcher_renewed_watch");
    fs.create_file("project/file.js", "");
    let path = fs.working_directory.join("project");
    let (workspace, _) = setup_workspace_and_open_project(fs.create_os(), path.as_str());
    let bridge = ScannerWatcherBridge::new((&workspace.scanner, &workspace));
    let (mut watcher, _channel) = Watcher::new(WatcherOptions::default()).unwrap();
    install(&mut watcher, &bridge, &path);
    let mut pending = PendingWatches::default();
    let paths = || FxHashSet::from_iter([path.clone()]);
    let release = || WatcherInstruction::UnwatchExactFolders(paths());
    let renew = || WatcherInstruction::WatchFolders(paths());

    assert!(pending.apply(&bridge, release()).is_continue());
    assert!(pending.apply(&bridge, renew()).is_continue());
    assert!(pending.take_changes(&bridge).is_empty());
    assert!(workspace.scanner.is_watched(&path));

    // Once dispatched, a removal cannot be cancelled. A renewal must wait for a new watch.
    assert!(pending.apply(&bridge, release()).is_continue());
    let removal = pending.take_changes(&bridge);
    assert_eq!(removal.remove, paths());
    assert!(pending.apply(&bridge, renew()).is_continue());
    assert!(!workspace.scanner.is_watched(&path));
    let backend = watcher.watcher.as_mut().unwrap();
    pending.acknowledge(&bridge, removal.apply(backend.paths_mut()));
    let changes = pending.take_changes(&bridge);
    assert_eq!(changes.add, paths());
    pending.acknowledge(&bridge, changes.apply(backend.paths_mut()));
    assert!(workspace.scanner.is_watched(&path));

    drop(watcher);
    drop(workspace);
    fs::remove_dir_all(fs.working_directory).unwrap();
}

#[test]
fn a_deleted_folder_cannot_be_confirmed_by_an_earlier_registration() {
    let mut fs = TemporaryFs::new("watcher_late_registration");
    fs.create_file("project/file.js", "");
    let path = fs.working_directory.join("project");
    let (workspace, _) = setup_workspace_and_open_project(fs.create_os(), path.as_str());
    let bridge = ScannerWatcherBridge::new((&workspace.scanner, &workspace));
    let mut pending = PendingWatches::default();
    let watch = || WatcherInstruction::WatchFolders(FxHashSet::from_iter([path.clone()]));
    assert!(pending.apply(&bridge, watch()).is_continue());
    let first = pending.take_changes(&bridge);
    assert!(
        pending
            .apply(&bridge, WatcherInstruction::UnwatchFolder(path.clone()))
            .is_continue()
    );
    assert!(pending.apply(&bridge, watch()).is_continue());
    pending.acknowledge(&bridge, WatchResult::Committed(first.add));
    assert!(!workspace.scanner.is_watched(&path));

    let next = pending.take_changes(&bridge);
    assert!(next.remove.contains(&path));
    assert!(next.add.contains(&path));
    pending.acknowledge(&bridge, WatchResult::Committed(next.add));
    assert!(workspace.scanner.is_watched(&path));
    drop(workspace);
    fs::remove_dir_all(fs.working_directory).unwrap();
}

#[test]
#[cfg(unix)]
fn queued_alias_is_registered_before_projecting_a_file_event() {
    use std::os::unix::fs::symlink;

    let mut fs = TemporaryFs::new("queued_watcher_alias");
    fs.create_file("project/root.js", "");
    fs.create_file("external/initial.js", "");
    let project = fs.working_directory.join("project");
    let physical = fs.working_directory.join("external");
    let first = project.join("first");
    let second = project.join("second");
    symlink(&physical, &first).unwrap();
    symlink(&physical, &second).unwrap();

    let (workspace, project_key) =
        setup_workspace_and_open_project(fs.create_os(), project.as_str());
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: false,
        })
        .unwrap();
    let bridge = ScannerWatcherBridge::new((&workspace.scanner, &workspace));
    let (mut watcher, channel) = Watcher::new(WatcherOptions::default()).unwrap();
    install(&mut watcher, &bridge, &first);

    // Both channels are ready when the watcher resumes. Disconnect the event
    // channel after the edit so the loop exits as soon as it processes it.
    let (tx, rx) = unbounded();
    watcher.notify_rx = rx;
    for alias in [&first, &second] {
        channel
            .sender
            .send(WatcherInstruction::WatchFolders(FxHashSet::from_iter([
                alias.clone(),
            ])))
            .unwrap();
    }
    fs.create_file("external/new.js", "statement();");
    tx.send(Ok(NotifyEvent {
        kind: EventKind::Create(CreateKind::File),
        paths: vec![physical.join("new.js").into_std_path_buf()],
        attrs: Default::default(),
    }))
    .unwrap();
    drop(tx);
    watcher.run(&bridge);

    assert!(workspace.is_indexed(&first.join("new.js")));
    assert!(workspace.is_indexed(&second.join("new.js")));
    drop(watcher);
    drop(workspace);
    fs::remove_dir_all(fs.working_directory).unwrap();
}

#[test]
fn ignore_file_events_rescan_parent_directory() {
    let mut fs = TemporaryFs::new("ignore_file_events_rescan_parent_directory");
    fs.create_file("nested/.gitignore", "generated.js\n");

    let os_fs = fs.create_os();
    let project_path = Utf8Path::new(fs.cli_path());
    let ignore_directory = project_path.join("nested");
    let ignore_path = ignore_directory.join(".gitignore");
    let renamed_path = ignore_directory.join(".ignore");
    let (mut mock_bridge, _bridge_rx) =
        MockWorkspaceWatcherBridge::new(&os_fs, ProjectKey::new(), ScanKind::Project);
    mock_bridge.ignored_paths.insert(ignore_path.clone());
    mock_bridge.ignored_paths.insert(renamed_path.clone());

    for event in [
        NotifyEvent {
            kind: EventKind::Create(CreateKind::File),
            paths: vec![ignore_path.clone().into_std_path_buf()],
            attrs: Default::default(),
        },
        NotifyEvent {
            kind: EventKind::Modify(ModifyKind::Any),
            paths: vec![ignore_path.clone().into_std_path_buf()],
            attrs: Default::default(),
        },
        NotifyEvent {
            kind: EventKind::Remove(RemoveKind::File),
            paths: vec![ignore_path.clone().into_std_path_buf()],
            attrs: Default::default(),
        },
        NotifyEvent {
            kind: EventKind::Modify(ModifyKind::Name(RenameMode::Both)),
            paths: vec![
                ignore_path.clone().into_std_path_buf(),
                renamed_path.clone().into_std_path_buf(),
            ],
            attrs: Default::default(),
        },
    ] {
        mock_bridge.indexed_folders.pin().clear();
        Watcher::handle_notify_event(&mock_bridge, event);
        assert!(
            mock_bridge
                .indexed_folders
                .pin()
                .contains(&ignore_directory)
        );
        assert!(mock_bridge.indexed_files.is_empty());
    }
}

#[test]
fn rename_events_preserve_unequal_alias_groups() {
    let fs = MemoryFileSystem::default();
    let physical_from = Utf8PathBuf::from("/physical/from.js");
    let physical_to = Utf8PathBuf::from("/physical/to.js");
    let from = Utf8PathBuf::from("/project/from.js");
    let ignored_from = Utf8PathBuf::from("/project/ignored-from.js");
    let first_to = Utf8PathBuf::from("/project/first-to.js");
    let second_to = Utf8PathBuf::from("/project/second-to.js");
    let (mut mock_bridge, _bridge_rx) =
        MockWorkspaceWatcherBridge::new(&fs, ProjectKey::new(), ScanKind::Project);
    mock_bridge.ignored_paths.insert(ignored_from.clone());
    mock_bridge
        .logical_paths_by_physical_path
        .insert(physical_from.clone(), vec![from.clone(), ignored_from]);
    mock_bridge.logical_paths_by_physical_path.insert(
        physical_to.clone(),
        vec![first_to.clone(), second_to.clone()],
    );
    mock_bridge.indexed_files.pin().insert(from.clone());

    Watcher::handle_notify_event(
        &mock_bridge,
        NotifyEvent {
            kind: EventKind::Modify(ModifyKind::Name(RenameMode::Both)),
            paths: vec![
                physical_from.into_std_path_buf(),
                physical_to.into_std_path_buf(),
            ],
            attrs: Default::default(),
        },
    );

    let indexed_files = mock_bridge.indexed_files.pin();
    assert!(!indexed_files.contains(&from));
    assert!(indexed_files.contains(&first_to));
    assert!(indexed_files.contains(&second_to));
}

#[test]
fn rename_events_index_the_destination_when_the_source_refresh_fails() {
    let fs = MemoryFileSystem::default();
    let physical_from = Utf8PathBuf::from("/physical/a/.gitignore");
    let physical_to = Utf8PathBuf::from("/physical/b/rules.js");
    let from = Utf8PathBuf::from("/project/a/.gitignore");
    let to = Utf8PathBuf::from("/project/b/rules.js");
    let (mut mock_bridge, _bridge_rx) =
        MockWorkspaceWatcherBridge::new(&fs, ProjectKey::new(), ScanKind::Project);
    mock_bridge
        .failing_ignore_refreshes
        .insert(Utf8PathBuf::from("/project/a"));
    mock_bridge
        .logical_paths_by_physical_path
        .insert(physical_from.clone(), vec![from]);
    mock_bridge
        .logical_paths_by_physical_path
        .insert(physical_to.clone(), vec![to.clone()]);

    Watcher::handle_notify_event(
        &mock_bridge,
        NotifyEvent {
            kind: EventKind::Modify(ModifyKind::Name(RenameMode::Both)),
            paths: vec![
                physical_from.into_std_path_buf(),
                physical_to.into_std_path_buf(),
            ],
            attrs: Default::default(),
        },
    );

    assert!(mock_bridge.indexed_files.pin().contains(&to));
}

#[test]
fn modify_events_keep_existing_aliases_indexed_next_to_stale_aliases() {
    let mut fs = TemporaryFs::new("modify_events_keep_existing_aliases_indexed");
    fs.create_file("b/file.js", "statement();");
    let physical_path = fs.working_directory.join("physical/file.js");
    let stale_alias = fs.working_directory.join("a/file.js");
    let existing_alias = fs.working_directory.join("b/file.js");
    let os = fs.create_os();
    let (mut mock_bridge, _bridge_rx) =
        MockWorkspaceWatcherBridge::new(&os, ProjectKey::new(), ScanKind::Project);
    mock_bridge.logical_paths_by_physical_path.insert(
        physical_path.clone(),
        vec![stale_alias.clone(), existing_alias.clone()],
    );
    mock_bridge.indexed_files.pin().insert(stale_alias.clone());
    mock_bridge
        .indexed_files
        .pin()
        .insert(existing_alias.clone());

    Watcher::handle_notify_event(
        &mock_bridge,
        NotifyEvent {
            kind: EventKind::Modify(ModifyKind::Data(notify::event::DataChange::Content)),
            paths: vec![physical_path.into_std_path_buf()],
            attrs: Default::default(),
        },
    );

    let indexed_files = mock_bridge.indexed_files.pin();
    assert!(!indexed_files.contains(&stale_alias));
    assert!(indexed_files.contains(&existing_alias));
    drop(indexed_files);
    fs::remove_dir_all(fs.working_directory).unwrap();
}

#[test]
fn nested_ignore_file_events_refresh_matchers() {
    let file_path = Utf8PathBuf::from("/project/nested/generated/file.js");
    let ignore_path = Utf8PathBuf::from("/project/nested/.gitignore");
    let renamed_path = Utf8PathBuf::from("/project/nested/renamed.txt");
    let fs = Arc::new(MemoryFileSystem::default());
    fs.insert(Utf8PathBuf::from("/project/.gitignore"), "");
    fs.insert(ignore_path.clone(), "generated/\n");
    fs.insert(
        Utf8PathBuf::from("/project/nested/generated/.gitignore"),
        "!file.js\n",
    );
    fs.insert(file_path.clone(), "statement();");
    let fs_handle = fs.clone();

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/project");
    workspace
        .update_settings(UpdateSettingsParams {
            project_key,
            workspace_directory: Some(BiomePath::new("/project")),
            configuration: Configuration {
                vcs: Some(VcsConfiguration {
                    use_ignore_file: Some(true.into()),
                    enabled: Some(true.into()),
                    client_kind: Some(VcsClientKind::Git),
                    ..Default::default()
                }),
                ..Default::default()
            },
            extended_configurations: Default::default(),
            module_graph_resolution_kind: ModuleGraphResolutionKind::ModulesAndTypes,
        })
        .expect("can update settings");
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: false,
        })
        .expect("can scan the project");

    let is_ignored = || {
        workspace
            .is_path_ignored(PathIsIgnoredParams {
                project_key,
                path: BiomePath::new(&file_path),
                is_dir: false,
                features: FeatureName::default(),
                ignore_kind: IgnoreKind::Ancestors,
            })
            .unwrap()
    };
    let bridge = ScannerWatcherBridge::new((&workspace.scanner, &workspace));
    let send_event = |kind, paths: Vec<Utf8PathBuf>| {
        Watcher::handle_notify_event(
            &bridge,
            NotifyEvent {
                kind,
                paths: paths
                    .into_iter()
                    .map(Utf8PathBuf::into_std_path_buf)
                    .collect(),
                attrs: Default::default(),
            },
        );
    };

    assert!(is_ignored());
    assert!(!workspace.is_indexed(&file_path));

    fs_handle.insert(ignore_path.clone(), "");
    send_event(
        EventKind::Modify(ModifyKind::Any),
        vec![ignore_path.clone()],
    );
    assert!(!is_ignored());
    assert!(workspace.is_indexed(&file_path));

    fs_handle.insert(ignore_path.clone(), "generated/\n");
    send_event(
        EventKind::Create(CreateKind::File),
        vec![ignore_path.clone()],
    );
    assert!(is_ignored());
    assert!(!workspace.is_indexed(&file_path));

    fs_handle.remove(&ignore_path);
    send_event(
        EventKind::Remove(RemoveKind::File),
        vec![ignore_path.clone()],
    );
    assert!(!is_ignored());
    assert!(workspace.is_indexed(&file_path));

    fs_handle.insert(ignore_path.clone(), "generated/\n");
    send_event(
        EventKind::Create(CreateKind::File),
        vec![ignore_path.clone()],
    );
    assert!(is_ignored());
    assert!(!workspace.is_indexed(&file_path));

    fs_handle.remove(&ignore_path);
    fs_handle.insert(renamed_path.clone(), "generated/\n");
    send_event(
        EventKind::Modify(ModifyKind::Name(RenameMode::Both)),
        vec![ignore_path, renamed_path],
    );
    assert!(!is_ignored());
    assert!(workspace.is_indexed(&file_path));
}

fn git_configuration(root: Option<&str>) -> Configuration {
    Configuration {
        vcs: Some(VcsConfiguration {
            use_ignore_file: Some(true.into()),
            enabled: Some(true.into()),
            client_kind: Some(VcsClientKind::Git),
            root: root.map(String::from),
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[test]
fn shared_ignore_file_refreshes_every_project_when_one_project_fails() {
    let fs = Arc::new(MemoryFileSystem::default());
    fs.insert(Utf8PathBuf::from("/repo/.gitignore"), "");
    fs.insert(Utf8PathBuf::from("/repo/a/file.js"), "statement();");
    fs.insert(Utf8PathBuf::from("/repo/b/ignored.js"), "statement();");
    let fs_handle = fs.clone();

    let (workspace, first_key) = setup_workspace_and_open_project(fs, "/repo/a");
    let second_key = workspace
        .open_project(OpenProjectParams {
            path: BiomePath::new("/repo/b"),
            open_uninitialized: true,
        })
        .unwrap()
        .project_key;
    for (project_key, path) in [(first_key, "/repo/a"), (second_key, "/repo/b")] {
        workspace
            .update_settings(UpdateSettingsParams {
                project_key,
                workspace_directory: Some(BiomePath::new(path)),
                configuration: git_configuration(Some("..")),
                extended_configurations: Default::default(),
                module_graph_resolution_kind: ModuleGraphResolutionKind::ModulesAndTypes,
            })
            .expect("can update settings");
        workspace
            .scan_project(ScanProjectParams {
                project_key,
                watch: false,
                force: false,
                scan_kind: ScanKind::Project,
                verbose: false,
            })
            .expect("can scan the project");
    }

    // The nested ignore file of the first project becomes unreadable after the scan.
    fs_handle.insert(
        Utf8PathBuf::from("/repo/a/pkg/.gitignore"),
        [0xff].as_slice(),
    );
    fs_handle.insert(Utf8PathBuf::from("/repo/.gitignore"), "ignored.js\n");
    let bridge = ScannerWatcherBridge::new((&workspace.scanner, &workspace));
    let result = bridge.refresh_vcs_watch_path(Utf8Path::new("/repo/.gitignore"));

    assert!(
        !result
            .expect("a failing project doesn't abort the refresh")
            .is_empty()
    );
    assert!(
        workspace
            .is_path_ignored(PathIsIgnoredParams {
                project_key: second_key,
                path: BiomePath::new("/repo/b/ignored.js"),
                is_dir: false,
                features: FeatureName::default(),
                ignore_kind: IgnoreKind::Path,
            })
            .unwrap()
    );
}

#[test]
fn ignore_file_events_do_not_rescan_projects_without_vcs_ignores() {
    let file_path = Utf8PathBuf::from("/project/nested/file.js");
    let ignore_path = Utf8PathBuf::from("/project/nested/.gitignore");
    let fs = Arc::new(MemoryFileSystem::default());
    fs.insert(ignore_path.clone(), "file.js\n");
    fs.insert(file_path.clone(), "statement();");
    let fs_handle = fs.clone();

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/project");
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: false,
        })
        .expect("can scan the project");
    assert!(workspace.is_indexed(&file_path));

    // Removing the file without an event exposes a rescan of its folder.
    fs_handle.remove(&file_path);
    let bridge = ScannerWatcherBridge::new((&workspace.scanner, &workspace));
    Watcher::handle_notify_event(
        &bridge,
        NotifyEvent {
            kind: EventKind::Modify(ModifyKind::Any),
            paths: vec![ignore_path.into_std_path_buf()],
            attrs: Default::default(),
        },
    );

    assert!(workspace.is_indexed(&file_path));
}

#[test]
fn root_ignore_file_events_refresh_matcher() {
    let file_path = Utf8PathBuf::from("/project/generated.js");
    let ignore_path = Utf8PathBuf::from("/project/.gitignore");
    let fs = Arc::new(MemoryFileSystem::default());
    fs.insert(ignore_path.clone(), "generated.js\n");
    fs.insert(file_path.clone(), "statement();");
    let fs_handle = fs.clone();

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/project");
    workspace
        .update_settings(UpdateSettingsParams {
            project_key,
            workspace_directory: Some(BiomePath::new("/project")),
            configuration: Configuration {
                vcs: Some(VcsConfiguration {
                    use_ignore_file: Some(true.into()),
                    enabled: Some(true.into()),
                    client_kind: Some(VcsClientKind::Git),
                    ..Default::default()
                }),
                ..Default::default()
            },
            extended_configurations: Default::default(),
            module_graph_resolution_kind: ModuleGraphResolutionKind::ModulesAndTypes,
        })
        .expect("can update settings");
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: false,
        })
        .expect("can scan the project");

    let is_ignored = || {
        workspace
            .is_path_ignored(PathIsIgnoredParams {
                project_key,
                path: BiomePath::new(&file_path),
                is_dir: false,
                features: FeatureName::default(),
                ignore_kind: IgnoreKind::Path,
            })
            .unwrap()
    };
    let bridge = ScannerWatcherBridge::new((&workspace.scanner, &workspace));
    let send_event = |kind| {
        Watcher::handle_notify_event(
            &bridge,
            NotifyEvent {
                kind,
                paths: vec![ignore_path.clone().into_std_path_buf()],
                attrs: Default::default(),
            },
        );
    };

    assert!(is_ignored());
    assert!(!workspace.is_indexed(&file_path));

    fs_handle.insert(ignore_path.clone(), "");
    send_event(EventKind::Modify(ModifyKind::Any));
    assert!(!is_ignored());
    assert!(workspace.is_indexed(&file_path));

    fs_handle.insert(ignore_path.clone(), "generated.js\n");
    send_event(EventKind::Create(CreateKind::File));
    assert!(is_ignored());
    assert!(!workspace.is_indexed(&file_path));

    fs_handle.remove(&ignore_path);
    send_event(EventKind::Remove(RemoveKind::File));
    assert!(!is_ignored());
    assert!(workspace.is_indexed(&file_path));
}

#[test]
fn root_ignore_file_events_preserve_coexisting_ignore_files() {
    let git_ignored_path = Utf8PathBuf::from("/project/git-ignored.js");
    let ignored_path = Utf8PathBuf::from("/project/ignored.js");
    let updated_path = Utf8PathBuf::from("/project/updated.js");
    let gitignore_path = Utf8PathBuf::from("/project/.gitignore");
    let ignore_path = Utf8PathBuf::from("/project/.ignore");
    let fs = Arc::new(MemoryFileSystem::default());
    fs.insert(gitignore_path.clone(), "git-ignored.js\n");
    fs.insert(ignore_path.clone(), "ignored.js\n");
    for path in [&git_ignored_path, &ignored_path, &updated_path] {
        fs.insert(path.clone(), "statement();");
    }
    let fs_handle = fs.clone();

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/project");
    workspace
        .update_settings(UpdateSettingsParams {
            project_key,
            workspace_directory: Some(BiomePath::new("/project")),
            configuration: Configuration {
                vcs: Some(VcsConfiguration {
                    use_ignore_file: Some(true.into()),
                    enabled: Some(true.into()),
                    client_kind: Some(VcsClientKind::Git),
                    ..Default::default()
                }),
                ..Default::default()
            },
            extended_configurations: Default::default(),
            module_graph_resolution_kind: ModuleGraphResolutionKind::ModulesAndTypes,
        })
        .expect("can update settings");
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: false,
        })
        .expect("can scan the project");

    let is_ignored = |path: &Utf8Path| {
        workspace
            .is_path_ignored(PathIsIgnoredParams {
                project_key,
                path: BiomePath::new(path),
                is_dir: false,
                features: FeatureName::default(),
                ignore_kind: IgnoreKind::Path,
            })
            .unwrap()
    };
    let bridge = ScannerWatcherBridge::new((&workspace.scanner, &workspace));
    let send_event = |kind, path: &Utf8Path| {
        Watcher::handle_notify_event(
            &bridge,
            NotifyEvent {
                kind,
                paths: vec![path.to_path_buf().into_std_path_buf()],
                attrs: Default::default(),
            },
        );
    };

    assert!(is_ignored(&git_ignored_path));
    assert!(is_ignored(&ignored_path));
    assert!(!is_ignored(&updated_path));

    fs_handle.insert(ignore_path.clone(), "updated.js\n");
    send_event(EventKind::Modify(ModifyKind::Any), &ignore_path);
    assert!(is_ignored(&git_ignored_path));
    assert!(!is_ignored(&ignored_path));
    assert!(is_ignored(&updated_path));

    fs_handle.remove(&gitignore_path);
    send_event(EventKind::Remove(RemoveKind::File), &gitignore_path);
    assert!(!is_ignored(&git_ignored_path));
    assert!(is_ignored(&updated_path));
}

#[test]
fn git_info_exclude_events_refresh_root_matcher() {
    let file_path = Utf8PathBuf::from("/project/generated.js");
    let exclude_path = Utf8PathBuf::from("/project/.git/info/exclude");
    let renamed_path = Utf8PathBuf::from("/project/.git/info/renamed");
    let fs = Arc::new(MemoryFileSystem::default());
    fs.insert(
        Utf8PathBuf::from("/project/.git/HEAD"),
        "ref: refs/heads/main\n",
    );
    fs.insert(exclude_path.clone(), "generated.js\n");
    fs.insert(file_path.clone(), "statement();");
    let fs_handle = fs.clone();

    let (workspace, project_key, watcher_rx) =
        setup_workspace_and_open_project_and_get_watcher_instruction_receiver(fs, "/project");
    workspace
        .update_settings(UpdateSettingsParams {
            project_key,
            workspace_directory: Some(BiomePath::new("/project")),
            configuration: Configuration {
                vcs: Some(VcsConfiguration {
                    use_ignore_file: Some(true.into()),
                    enabled: Some(true.into()),
                    client_kind: Some(VcsClientKind::Git),
                    ..Default::default()
                }),
                ..Default::default()
            },
            extended_configurations: Default::default(),
            module_graph_resolution_kind: ModuleGraphResolutionKind::ModulesAndTypes,
        })
        .expect("can update settings");
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: true,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: false,
        })
        .expect("can scan the project");
    assert!(watcher_rx.try_iter().any(|instruction| {
        matches!(
            instruction,
            WatcherInstruction::WatchFolders(paths)
                if paths.contains(Utf8Path::new("/project/.git/info"))
        )
    }));

    let is_ignored = || {
        workspace
            .is_path_ignored(PathIsIgnoredParams {
                project_key,
                path: BiomePath::new(&file_path),
                is_dir: false,
                features: FeatureName::default(),
                ignore_kind: IgnoreKind::Path,
            })
            .unwrap()
    };
    let bridge = ScannerWatcherBridge::new((&workspace.scanner, &workspace));
    let send_event = |kind, paths: Vec<Utf8PathBuf>| {
        Watcher::handle_notify_event(
            &bridge,
            NotifyEvent {
                kind,
                paths: paths
                    .into_iter()
                    .map(Utf8PathBuf::into_std_path_buf)
                    .collect(),
                attrs: Default::default(),
            },
        );
    };

    assert!(is_ignored());
    assert!(!workspace.is_indexed(&file_path));

    fs_handle.insert(exclude_path.clone(), "");
    send_event(
        EventKind::Modify(ModifyKind::Any),
        vec![exclude_path.clone()],
    );
    assert!(!is_ignored());
    assert!(workspace.is_indexed(&file_path));

    fs_handle.insert(exclude_path.clone(), "generated.js\n");
    send_event(
        EventKind::Create(CreateKind::File),
        vec![exclude_path.clone()],
    );
    assert!(is_ignored());
    assert!(!workspace.is_indexed(&file_path));

    fs_handle.remove(&exclude_path);
    send_event(
        EventKind::Remove(RemoveKind::File),
        vec![exclude_path.clone()],
    );
    assert!(!is_ignored());
    assert!(workspace.is_indexed(&file_path));

    fs_handle.insert(exclude_path.clone(), "generated.js\n");
    send_event(
        EventKind::Create(CreateKind::File),
        vec![exclude_path.clone()],
    );
    assert!(is_ignored());
    assert!(!workspace.is_indexed(&file_path));

    fs_handle.remove(&exclude_path);
    fs_handle.insert(renamed_path.clone(), "generated.js\n");
    send_event(
        EventKind::Modify(ModifyKind::Name(RenameMode::Both)),
        vec![exclude_path, renamed_path],
    );
    assert!(!is_ignored());
    assert!(workspace.is_indexed(&file_path));
}

#[test]
#[cfg_attr(target_os = "macos", ignore = "flaky on macOS")]
fn should_index_on_write_but_not_on_read() {
    let file_path = Utf8Path::new("foo.js");

    let mut fs = TemporaryFs::new("should_index_on_write_but_not_on_read");
    fs.create_file(file_path.as_str(), "import 'foo';");

    let os_fs = fs.create_os();
    let project_path = Utf8Path::new(fs.cli_path());
    let file_path = project_path.join(file_path);

    let scan_kind = ScanKind::Project;
    let (mock_bridge, bridge_rx) =
        MockWorkspaceWatcherBridge::new(&os_fs, ProjectKey::new(), scan_kind.clone());

    let (mut watcher, instruction_channel) =
        Watcher::new(WatcherOptions::default()).expect("can create watcher");
    thread::scope(|s| {
        s.spawn(|| watcher.run(&mock_bridge));

        instruction_channel
            .sender
            .send(WatcherInstruction::WatchFolders(FxHashSet::from_iter([
                project_path.to_path_buf(),
            ])))
            .expect("can send watch instruction");

        let _stop_sender = StopSender(instruction_channel);

        bridge_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("watcher should've sent notification");

        assert!(mock_bridge.watched_folders.pin().contains(project_path));

        // It will take a while before the watcher become able to see events on Windows and macOS.
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        sleep(Duration::from_secs(1));

        fs::read(&file_path).expect("can read file");

        // We'll try to test that a notification has _not_ been sent, so we need to
        // wait first to avoid false positives where the notification arrives
        // _after_ we tested for it.
        sleep(Duration::from_millis(200));

        assert!(
            mock_bridge.indexed_files.is_empty(),
            "no request to index should be received yet"
        );
        assert!(
            bridge_rx.try_recv().is_err(),
            "watcher shouldn't have sent notification"
        );

        fs::write(&file_path, "import 'fooo';").expect("can write file");

        bridge_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("watcher should've sent notification");

        assert_eq!(
            mock_bridge.indexed_files.len(),
            1,
            "watcher should've requested one file to be indexed"
        );
        assert!(
            mock_bridge.indexed_files.pin().contains(&file_path),
            "watcher should've requested the right file to be indexed"
        );
    });
}

#[test]
#[cfg_attr(target_os = "macos", ignore = "flaky on macOS")]
fn should_index_on_create_and_unload_on_delete() {
    let fs = TemporaryFs::new("should_index_on_create_and_unload_on_delete");

    let os_fs = fs.create_os();
    let project_path = Utf8Path::new(fs.cli_path());
    let file_path = project_path.join("foo.js");

    let scan_kind = ScanKind::Project;
    let (mock_bridge, bridge_rx) =
        MockWorkspaceWatcherBridge::new(&os_fs, ProjectKey::new(), scan_kind.clone());

    let (mut watcher, instruction_channel) =
        Watcher::new(WatcherOptions::default()).expect("can create watcher");
    thread::scope(|s| {
        s.spawn(|| watcher.run(&mock_bridge));

        instruction_channel
            .sender
            .send(WatcherInstruction::WatchFolders(FxHashSet::from_iter([
                project_path.to_path_buf(),
            ])))
            .expect("can send watch instruction");

        let _stop_sender = StopSender(instruction_channel);

        bridge_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("watcher should've sent notification");

        assert!(mock_bridge.watched_folders.pin().contains(project_path));

        sleep(Duration::from_secs(1));

        fs::write(&file_path, "import 'foo';").expect("can create file");

        bridge_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("watcher should've sent notification");

        assert_eq!(
            mock_bridge.indexed_files.len(),
            1,
            "watcher should've requested one file to be indexed"
        );
        assert!(
            mock_bridge.indexed_files.pin().contains(&file_path),
            "watcher should've requested the right file to be indexed"
        );

        fs::remove_file(&file_path).expect("can delete file");

        bridge_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("watcher should've sent notification");

        sleep(Duration::from_millis(30)); // Give the hash set a moment to clean up.

        assert!(
            mock_bridge.indexed_files.is_empty(),
            "watcher should've requested to unload the indexed file"
        );
    });
}
