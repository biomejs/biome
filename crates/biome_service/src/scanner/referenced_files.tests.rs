//! Tests for the scans that index the files that the configuration
//! references.
//!
//! No real watcher is instantiated in these tests. They read the instructions
//! that a scan sends to the watcher, and they report file changes to the
//! watcher bridge the way the watcher does for an event in a watched folder.

use std::collections::BTreeSet;
use std::str::FromStr;
use std::sync::Arc;

use biome_analyze::RuleCategoriesBuilder;
use biome_configuration::analyzer::AnalyzerSelector;
use biome_configuration::vcs::{VcsClientKind, VcsConfiguration};
use biome_configuration::{Configuration, FilesConfiguration, TailwindConfiguration};
use biome_diagnostics::serde::Diagnostic;
use biome_diagnostics::{PrintDescription, Severity};
use biome_fs::{BiomePath, MemoryFileSystem, normalize_path};
use biome_glob::NormalizedGlob;
use camino::{Utf8Path, Utf8PathBuf};
use crossbeam::channel::{Receiver, unbounded};
use tokio::sync::watch;

use super::workspace_bridges::ScannerWatcherBridge;
use super::{ScanKind, WorkspaceScannerBridge, WorkspaceWatcherBridge};
use crate::projects::ProjectKey;
use crate::workspace::{
    FileContent, NoopQueryProvider, OpenFileParams, OpenProjectParams, ProjectConfiguration,
    PullDiagnosticsParams, ScanProjectParams, ServiceNotification,
};
use crate::{LocalWorkspace, WatcherInstruction, Workspace};

const STYLESHEET: &str = "/project/src/app.css";
const THEME: &str = "/project/src/theme.css";
const SOURCE: &str = "/project/src/app.jsx";

/// Defines the `brand` color and imports [THEME].
const STYLESHEET_CONTENT: &str = "@import \"./theme.css\";\n@theme { --color-brand: #00f; }\n";
/// Defines the `accent` color.
const THEME_CONTENT: &str = "@theme { --color-accent: #f00; }\n";
/// Sets the text color twice. `noTailwindConflictingClasses` reports it only
/// when the design system knows both colors.
const SOURCE_CONTENT: &str = "<div className=\"text-brand text-accent\" />;\n";

/// A project whose stylesheet imports a theme, next to files that no scan of
/// known or referenced files indexes.
const FILES: &[(&str, &str)] = &[
    ("/project/package.json", "{\"name\":\"project\"}"),
    (STYLESHEET, STYLESHEET_CONTENT),
    (THEME, THEME_CONTENT),
    ("/project/src/other.css", ".other {}\n"),
    ("/project/src/util.js", "export const util = 1;\n"),
    (SOURCE, SOURCE_CONTENT),
];

/// A configuration that references `stylesheet`.
fn configuration_with_stylesheet(stylesheet: &str) -> Configuration {
    Configuration {
        tailwind: Some(TailwindConfiguration {
            stylesheet: Some(stylesheet.into()),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// The client of a workspace, which decides the mode of its database.
#[derive(Clone, Copy, Debug)]
enum Client {
    /// The database of a command, which doesn't follow the file system after
    /// the scan.
    Cli,
    /// The database of the language server, which the watcher keeps up to
    /// date.
    Editor,
}

/// A project in an in-memory file system, with the instructions that its
/// scans send to the watcher.
struct Project {
    fs: Arc<MemoryFileSystem>,
    workspace: LocalWorkspace,
    project_key: ProjectKey,
    watcher_rx: Receiver<WatcherInstruction>,
}

impl Project {
    /// Opens the project `/project` with `files`, for `client`. A path that
    /// `files` lists again gets its last content.
    fn new(files: &[(&str, &str)], client: Client) -> Self {
        let fs = Arc::new(MemoryFileSystem::default());
        for (path, content) in files {
            fs.insert(Utf8PathBuf::from(path), *content);
        }
        let (watcher_tx, watcher_rx) = unbounded();
        let (service_tx, _) = watch::channel(ServiceNotification::IndexUpdated);
        let mut workspace = LocalWorkspace::new(
            fs.clone(),
            watcher_tx,
            service_tx,
            Arc::new(NoopQueryProvider {}),
            None,
        );
        if matches!(client, Client::Editor) {
            workspace.use_lsp_database();
        }
        let project_key = workspace
            .open_project(OpenProjectParams {
                path: BiomePath::new("/project"),
                open_uninitialized: true,
            })
            .expect("can open the project")
            .project_key;
        Self {
            fs,
            workspace,
            project_key,
            watcher_rx,
        }
    }

    /// Sets the root configuration, and returns the diagnostics of the
    /// update.
    fn configure(&self, configuration: Configuration) -> Vec<Diagnostic> {
        self.workspace
            .scan_project(ScanProjectParams {
                project_key: self.project_key,
                watch: false,
                force: false,
                scan_kind: ScanKind::NoScanner,
                verbose: false,
                load_configuration_only: false,
                configuration: Some(ProjectConfiguration::Inline(Box::new(configuration))),
                inline_configuration: None,
            })
            .expect("can update settings")
            .diagnostics
    }

    fn scan(&self, scan_kind: ScanKind, watch: bool) {
        self.workspace
            .scan_project(ScanProjectParams {
                project_key: self.project_key,
                watch,
                force: false,
                scan_kind,
                verbose: false,
                load_configuration_only: false,
                configuration: None,
                inline_configuration: None,
            })
            .expect("can scan the project");
    }

    /// Returns the folders that the scanner asked the watcher to watch since
    /// the last call, and registers them as watched, as the watcher does.
    fn take_watched_folders(&self) -> BTreeSet<Utf8PathBuf> {
        let mut folders = BTreeSet::new();
        while let Ok(instruction) = self.watcher_rx.try_recv() {
            if let WatcherInstruction::WatchFolders(paths) = instruction {
                for path in paths {
                    self.workspace.scanner.insert_watched_folder(path.clone());
                    folders.insert(path);
                }
            }
        }
        folders
    }

    fn is_indexed(&self, path: &str) -> bool {
        self.workspace.is_indexed(Utf8Path::new(path))
    }

    /// Returns the paths among `files` that are indexed.
    fn indexed_paths(&self, files: &[(&str, &str)]) -> BTreeSet<String> {
        files
            .iter()
            .filter(|(path, _)| self.is_indexed(path))
            .map(|(path, _)| (*path).to_string())
            .collect()
    }

    fn watcher_bridge(&self) -> ScannerWatcherBridge<'_, LocalWorkspace> {
        ScannerWatcherBridge::new((&self.workspace.scanner, &self.workspace))
    }

    /// Returns whether the watcher handles an event for `path`.
    fn is_accepted_by_watcher(&self, path: &Utf8Path) -> bool {
        let bridge = self.watcher_bridge();
        let (project_key, scan_kind) = bridge
            .find_project_with_scan_kind_for_path(path)
            .expect("the project is scanned");
        !bridge
            .is_ignored(project_key, &scan_kind, path, None)
            .unwrap_or(true)
    }

    /// Writes `content` to `path`, and reports the change to the watcher
    /// bridge. Returns whether the watcher indexed the file.
    fn write_and_report(&self, path: &str, content: &str) -> bool {
        self.fs.insert(Utf8PathBuf::from(path), content);
        let path = Utf8Path::new(path);
        if !self.is_accepted_by_watcher(path) {
            return false;
        }
        self.watcher_bridge()
            .index_file(self.project_key, BiomePath::new(path))
            .expect("can index the file");
        true
    }

    /// Removes `path`, and reports the removal to the watcher bridge. Returns
    /// whether the watcher unloaded the file.
    fn remove_and_report(&self, path: &str) -> bool {
        let path = Utf8Path::new(path);
        self.fs.remove(path);
        if !self.is_accepted_by_watcher(path) {
            return false;
        }
        self.watcher_bridge()
            .unload_file(path, self.project_key)
            .expect("can unload the file");
        true
    }

    /// Opens [SOURCE] as an editor does.
    fn open_source(&self) {
        self.workspace
            .open_file(OpenFileParams {
                project_key: self.project_key,
                path: BiomePath::new(SOURCE),
                content: FileContent::FromClient {
                    content: SOURCE_CONTENT.to_string(),
                    version: 1,
                },
                document_file_source: None,
                persist_node_cache: false,
                inline_config: None,
                editor_features: None,
            })
            .expect("can open the source file");
    }

    /// Returns whether `noTailwindConflictingClasses` reports the open
    /// [SOURCE], which it does only when the design system knows the `brand`
    /// and the `accent` colors.
    fn source_has_conflict(&self) -> bool {
        let rule = AnalyzerSelector::from_str("lint/nursery/noTailwindConflictingClasses").unwrap();
        let diagnostics = self
            .workspace
            .pull_diagnostics(PullDiagnosticsParams {
                project_key: self.project_key,
                path: BiomePath::new(SOURCE),
                categories: RuleCategoriesBuilder::default().with_lint().build(),
                only: vec![rule],
                skip: vec![],
                enabled_rules: vec![rule],
                include_code_fix: false,
                inline_config: None,
                max_diagnostics: None,
                diagnostic_level: Severity::Hint,
                enforce_assist: false,
            })
            .expect("can pull diagnostics")
            .diagnostics;
        !diagnostics.is_empty()
    }

    /// Scans the project of [FILES] with [ScanKind::ReferencedFiles], as an
    /// editor does: watched, and with [SOURCE] open.
    fn scanned_in_editor() -> Self {
        let project = Self::new(FILES, Client::Editor);
        project.configure(configuration_with_stylesheet("./src/app.css"));
        project.scan(ScanKind::ReferencedFiles, true);
        project.take_watched_folders();
        project.open_source();
        project
    }
}

/// Returns a set of the given paths.
fn paths<T: From<&'static str> + Ord>(paths: &[&'static str]) -> BTreeSet<T> {
    paths.iter().copied().map(T::from).collect()
}

#[test]
fn scan_without_referenced_files_indexes_and_watches_like_known_files() {
    // The VCS integration makes a watched scan watch the folders of the
    // ignore files, when the scan watches the folders that it traverses.
    let files = [
        FILES,
        &[
            ("/project/.git/HEAD", "ref: refs/heads/main\n"),
            ("/project/.gitignore", "dist\n"),
        ],
    ]
    .concat();
    for client in [Client::Cli, Client::Editor] {
        let scan = |scan_kind, watch| {
            let project = Project::new(&files, client);
            project.configure(Configuration {
                vcs: Some(VcsConfiguration {
                    enabled: Some(true.into()),
                    client_kind: Some(VcsClientKind::Git),
                    use_ignore_file: Some(true.into()),
                    ..Default::default()
                }),
                ..Default::default()
            });
            project.scan(scan_kind, watch);
            (
                project.indexed_paths(&files),
                project.take_watched_folders(),
            )
        };

        let known_files = scan(ScanKind::KnownFiles, false);
        let referenced_files = scan(ScanKind::ReferencedFiles, true);

        assert_eq!(referenced_files, known_files, "{client:?}");
        assert_eq!(
            referenced_files,
            (paths(&["/project/package.json"]), BTreeSet::new()),
            "{client:?}"
        );
    }
}

#[test]
fn scan_indexes_the_referenced_file_with_its_imports_and_watches_their_folders() {
    let files = [
        FILES,
        &[
            (
                THEME,
                "@import \"./tokens/accent.css\";\n@theme { --color-other: #0f0; }\n",
            ),
            ("/project/src/tokens/accent.css", THEME_CONTENT),
            ("/project/docs/readme.css", ".readme {}\n"),
        ],
    ]
    .concat();
    for client in [Client::Cli, Client::Editor] {
        let project = Project::new(&files, client);
        project.configure(configuration_with_stylesheet("./src/app.css"));

        project.scan(ScanKind::ReferencedFiles, true);

        assert_eq!(
            project.indexed_paths(&files),
            paths(&[
                "/project/package.json",
                STYLESHEET,
                THEME,
                "/project/src/tokens/accent.css",
            ]),
            "{client:?}"
        );
        // Only the folders of the stylesheet and of its imports are watched,
        // and not the other folders that the scan traversed.
        assert_eq!(
            project.take_watched_folders(),
            paths(&["/project/src", "/project/src/tokens"]),
            "{client:?}"
        );
        project.open_source();
        assert!(project.source_has_conflict(), "{client:?}");
    }
}

#[test]
fn scan_of_known_files_does_not_index_the_referenced_file() {
    let project = Project::new(FILES, Client::Cli);
    project.configure(configuration_with_stylesheet("./src/app.css"));

    project.scan(ScanKind::KnownFiles, true);

    assert_eq!(
        project.indexed_paths(FILES),
        paths(&["/project/package.json"])
    );
    project.open_source();
    assert!(!project.source_has_conflict());
}

#[test]
fn targeted_scan_indexes_the_referenced_file_outside_its_targets() {
    let project = Project::new(FILES, Client::Cli);
    project.configure(configuration_with_stylesheet("./src/app.css"));

    project.scan(
        ScanKind::TargetedReferencedFiles {
            target_paths: vec![BiomePath::new("/project/docs/readme.md")],
            descend_from_targets: false,
        },
        false,
    );

    assert_eq!(
        project.indexed_paths(FILES),
        paths(&["/project/package.json", STYLESHEET, THEME])
    );
}

#[test]
fn scan_indexes_the_file_that_a_nested_configuration_references() {
    const NESTED_STYLESHEET: &str = "/project/packages/app/styles/app.css";
    let files = [
        (
            "/project/packages/app/biome.json",
            r#"{ "root": false, "tailwind": { "stylesheet": "./styles/app.css" } }"#,
        ),
        (NESTED_STYLESHEET, "@theme { --color-brand: #00f; }\n"),
    ];
    for client in [Client::Cli, Client::Editor] {
        let project = Project::new(&files, client);
        project.configure(Configuration::default());

        project.scan(ScanKind::ReferencedFiles, true);

        assert!(project.is_indexed(NESTED_STYLESHEET), "{client:?}");
        assert_eq!(
            project.take_watched_folders(),
            paths(&[
                "/project/packages",
                "/project/packages/app",
                "/project/packages/app/styles",
            ]),
            "{client:?}"
        );
    }
}

#[test]
fn scan_indexes_the_referenced_file_in_an_ignored_folder() {
    for scan_kind in [ScanKind::ReferencedFiles, ScanKind::Project] {
        let project = Project::new(FILES, Client::Cli);
        project.configure(Configuration {
            files: Some(FilesConfiguration {
                includes: Some(vec![
                    NormalizedGlob::from_str("**").unwrap(),
                    NormalizedGlob::from_str("!src").unwrap(),
                ]),
                ..Default::default()
            }),
            ..configuration_with_stylesheet("./src/app.css")
        });

        project.scan(scan_kind.clone(), false);

        assert!(project.is_indexed(STYLESHEET), "{scan_kind:?}");
        assert!(project.is_indexed(THEME), "{scan_kind:?}");
        assert!(!project.is_indexed("/project/src/util.js"), "{scan_kind:?}");
    }
}

#[test]
fn referenced_file_outside_the_project_is_reported_and_not_indexed() {
    const OUTSIDE: &str = "/shared/app.css";
    let project = Project::new(&[(OUTSIDE, STYLESHEET_CONTENT)], Client::Cli);

    let diagnostics = project.configure(configuration_with_stylesheet("../shared/app.css"));
    project.scan(ScanKind::ReferencedFiles, true);

    let descriptions: Vec<_> = diagnostics
        .iter()
        .map(|diagnostic| PrintDescription(diagnostic).to_string())
        .collect();
    let outside = normalize_path(Utf8Path::new(OUTSIDE));
    assert_eq!(
        descriptions,
        [format!(
            "The Tailwind CSS stylesheet {outside} set in `tailwind.stylesheet` is outside the project folder /project, so Biome doesn't read it."
        )]
    );
    assert!(!project.is_indexed(OUTSIDE));
    assert!(project.take_watched_folders().is_empty());
}

#[test]
fn scan_watches_the_project_folder_for_the_referenced_file_that_it_holds() {
    const ROOT_STYLESHEET: &str = "/project/app.css";
    let files = [FILES, &[(ROOT_STYLESHEET, STYLESHEET_CONTENT)]].concat();
    let project = Project::new(&files, Client::Editor);
    project.configure(configuration_with_stylesheet("./app.css"));

    project.scan(ScanKind::ReferencedFiles, true);

    // The stylesheet imports `./theme.css`, which doesn't exist next to it.
    assert_eq!(project.take_watched_folders(), paths(&["/project"]));
    project.open_source();
    assert!(!project.source_has_conflict());
    assert!(project.write_and_report("/project/theme.css", THEME_CONTENT));
    assert!(project.source_has_conflict());
    assert!(!project.write_and_report("/project/README.md", "# Project\n"));
}

#[test]
fn watched_scan_is_not_skipped_by_the_next_scan() {
    const NEW_MANIFEST: &str = "/project/packages/new/package.json";
    // The project folder holds the stylesheet, so the scan watches it.
    let files = [FILES, &[("/project/app.css", STYLESHEET_CONTENT)]].concat();
    let project = Project::new(&files, Client::Editor);
    project.configure(configuration_with_stylesheet("./app.css"));
    project.scan(ScanKind::ReferencedFiles, true);
    assert_eq!(project.take_watched_folders(), paths(&["/project"]));

    // No watched folder reports this manifest.
    project.fs.insert(NEW_MANIFEST.into(), "{\"name\":\"new\"}");
    project.scan(ScanKind::ReferencedFiles, true);

    assert!(project.is_indexed(NEW_MANIFEST));
}

#[test]
fn watcher_refreshes_the_referenced_file_and_its_imports() {
    let project = Project::scanned_in_editor();
    assert!(project.source_has_conflict());

    // An imported file changes.
    assert!(project.write_and_report(THEME, "@theme {}\n"));
    assert!(!project.source_has_conflict());
    assert!(project.write_and_report(THEME, THEME_CONTENT));
    assert!(project.source_has_conflict());

    // The referenced file loses its import.
    assert!(project.write_and_report(STYLESHEET, "@theme { --color-brand: #00f; }\n"));
    assert!(!project.source_has_conflict());

    // The referenced file imports a file that no scan indexed, in a folder
    // that isn't watched.
    project
        .fs
        .insert("/project/tokens/accent.css".into(), THEME_CONTENT);
    assert!(project.write_and_report(
        STYLESHEET,
        "@import \"../tokens/accent.css\";\n@theme { --color-brand: #00f; }\n"
    ));
    assert!(project.source_has_conflict());
    assert_eq!(project.take_watched_folders(), paths(&["/project/tokens"]));
}

#[test]
fn watcher_indexes_the_referenced_file_and_its_imports_when_they_are_created_again() {
    let project = Project::scanned_in_editor();
    assert!(project.source_has_conflict());

    assert!(project.remove_and_report(THEME));
    assert!(!project.is_indexed(THEME));
    assert!(!project.source_has_conflict());
    assert!(project.write_and_report(THEME, THEME_CONTENT));
    assert!(project.source_has_conflict());

    assert!(project.remove_and_report(STYLESHEET));
    assert!(!project.is_indexed(STYLESHEET));
    assert!(!project.source_has_conflict());
    assert!(project.write_and_report(STYLESHEET, STYLESHEET_CONTENT));
    assert!(project.source_has_conflict());
}

#[test]
fn watcher_indexes_an_import_that_is_created_after_the_scan() {
    let files = [FILES, &[(THEME, "@import \"./late.css\";\n")]].concat();
    let project = Project::new(&files, Client::Editor);
    project.configure(configuration_with_stylesheet("./src/app.css"));
    project.scan(ScanKind::ReferencedFiles, true);
    project.open_source();
    assert!(!project.source_has_conflict());

    assert!(project.write_and_report("/project/src/late.css", THEME_CONTENT));

    assert!(project.source_has_conflict());
}

#[test]
fn watcher_ignores_the_other_files_of_a_watched_folder() {
    let project = Project::scanned_in_editor();

    // Files that the scan found and didn't index.
    assert!(!project.write_and_report("/project/src/other.css", ".changed {}\n"));
    assert!(!project.write_and_report("/project/src/util.js", "export const util = 2;\n"));
    // A file that didn't exist during the scan.
    assert!(!project.write_and_report("/project/src/new.css", ".new {}\n"));
    assert!(!project.is_indexed("/project/src/other.css"));
    assert!(!project.is_indexed("/project/src/util.js"));
    assert!(!project.is_indexed("/project/src/new.css"));

    // A known file is indexed, like in the scan.
    assert!(project.write_and_report("/project/src/package.json", "{\"name\":\"src\"}"));
    assert!(project.is_indexed("/project/src/package.json"));
}

#[test]
fn watcher_of_a_known_files_scan_only_indexes_known_files() {
    let project = Project::new(FILES, Client::Editor);
    project.configure(configuration_with_stylesheet("./src/app.css"));
    project.scan(ScanKind::KnownFiles, true);

    assert!(!project.write_and_report("/project/src/util.js", "export const util = 2;\n"));
    assert!(!project.write_and_report(STYLESHEET, STYLESHEET_CONTENT));
    assert!(project.write_and_report("/project/src/package.json", "{\"name\":\"src\"}"));
}

#[test]
fn scan_kinds_are_ordered_by_what_they_index() {
    let targeted_known_files = ScanKind::TargetedKnownFiles {
        target_paths: vec![BiomePath::new("/project/src")],
        descend_from_targets: true,
    };
    let targeted_referenced_files = ScanKind::TargetedReferencedFiles {
        target_paths: vec![BiomePath::new("/project/src")],
        descend_from_targets: true,
    };
    let kinds = [
        ScanKind::NoScanner,
        ScanKind::KnownFiles,
        targeted_known_files,
        ScanKind::ReferencedFiles,
        targeted_referenced_files,
        ScanKind::Project,
        ScanKind::TypeAware,
    ];

    assert!(kinds.is_sorted());
    // Only the kinds from `ReferencedFiles` on index the referenced files,
    // and only they need a watcher.
    let indexes_referenced_files = [false, false, false, true, true, true, true];
    for (kind, expected) in kinds.iter().zip(indexes_referenced_files) {
        assert_eq!(kind.indexes_referenced_files(), expected, "{kind:?}");
        assert_eq!(kind.needs_watching(), expected, "{kind:?}");
    }
    assert_eq!(
        kinds[4].clone_without_targeting_info(),
        ScanKind::ReferencedFiles
    );
}
