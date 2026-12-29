use super::{FileStatus, Traversal, TraversalMode, TraversalOptions, WorkspaceFile};
use crate::workspace::{
    FeaturesSupported, FileContent, GetFileContentParams, OpenFileParams, OpenProjectParams,
    OpenProjectResult, TraversalDiagnosticOptions, server,
};
use biome_diagnostics::Severity;
use biome_fs::{BiomePath, FileSystemExt, MemoryFileSystem};
use camino::Utf8PathBuf;
use std::sync::Arc;

#[test]
fn workspace_file_borrows_existing_document() {
    const SOURCE: &str = "const value = 1;";

    let file_path = Utf8PathBuf::from("/project/file.js");
    let fs = Arc::new(MemoryFileSystem::default());
    fs.insert(file_path.clone(), SOURCE);

    let workspace = server(fs.clone(), None);
    let OpenProjectResult { project_key } = workspace
        .open_project(OpenProjectParams {
            path: BiomePath::new("/project"),
            open_uninitialized: true,
            skip_root_search: false,
        })
        .unwrap();
    let path = BiomePath::new(&file_path);
    workspace
        .open_file(OpenFileParams {
            project_key,
            path: path.clone(),
            content: FileContent::from_client(SOURCE),
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    {
        let _workspace_file =
            WorkspaceFile::new(workspace.as_ref(), project_key, path.clone(), false).unwrap();
    }

    let content = workspace
        .get_file_content(GetFileContentParams { project_key, path })
        .unwrap();

    assert_eq!(content, SOURCE);
}

#[test]
fn workspace_file_writes_without_updating_document() {
    const SOURCE: &str = "const value = 1;";
    const UPDATED: &str = "const value = 2;";

    let file_path = Utf8PathBuf::from("/project/file.js");
    let fs = Arc::new(MemoryFileSystem::default());
    fs.insert(file_path.clone(), SOURCE);

    let workspace = server(fs.clone(), None);
    let OpenProjectResult { project_key } = workspace
        .open_project(OpenProjectParams {
            path: BiomePath::new("/project"),
            open_uninitialized: true,
            skip_root_search: false,
        })
        .unwrap();
    let path = BiomePath::new(&file_path);

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: path.clone(),
            content: FileContent::from_client(SOURCE),
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let mut workspace_file =
        WorkspaceFile::new(workspace.as_ref(), project_key, path.clone(), true).unwrap();
    assert_eq!(workspace_file.input().unwrap(), SOURCE);

    let changed = workspace_file
        .write_to_disk(UPDATED.into())
        .unwrap()
        .unwrap();
    assert_eq!(changed.path, path);
    assert_eq!(changed.content.as_str(), UPDATED);
    assert_eq!(changed.version, 1);
    assert_eq!(workspace_file.input().unwrap(), SOURCE);
    drop(workspace_file);

    let mut disk_content = String::new();
    fs.open(&file_path)
        .unwrap()
        .read_to_string(&mut disk_content)
        .unwrap();
    assert_eq!(disk_content, UPDATED);
}

#[test]
fn process_file_uses_cached_file_features() {
    let file_path = Utf8PathBuf::from("/project/missing.js");
    let fs = Arc::new(MemoryFileSystem::default());
    let workspace = server(fs.clone(), None);
    let OpenProjectResult { project_key } = workspace
        .open_project(OpenProjectParams {
            path: BiomePath::new("/project"),
            open_uninitialized: true,
            skip_root_search: false,
        })
        .unwrap();
    let path = BiomePath::new(&file_path);
    let options = TraversalOptions {
        mode: TraversalMode::Check,
        only: vec![],
        skip: vec![],
        fix_file_mode: None,
        suppression_reason: None,
        write: false,
        enforce_assist: false,
        skip_parse_errors: false,
    };
    let diagnostics = TraversalDiagnosticOptions {
        max_diagnostics: u32::MAX,
        diagnostic_level: Severity::Hint,
        verbose: false,
    };
    let ctx = Traversal::new(workspace.as_ref(), project_key, options, diagnostics, false);
    let mut file_features = FeaturesSupported::default();
    file_features.set_ignored_for_all_features();
    ctx.file_features.pin().insert(path.clone(), file_features);

    let result = ctx.execute(&path).unwrap();

    assert!(matches!(result, FileStatus::Ignored));
}
