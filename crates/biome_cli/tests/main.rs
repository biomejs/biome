mod cases;
mod commands;
mod configs;
#[cfg(test)]
mod snap_test;

#[cfg(test)]
use snap_test::{CliRunResult, TestArgs, assert_cli_snapshot};

use biome_cli::{CliDiagnostic, CliSession, Watcher, biome_command};
use biome_console::{BufferConsole, Console, ConsoleExt, markup};
use biome_flags::MemoryEnvironment;
use biome_fs::MemoryFileSystem;
use biome_resolver::FsWithResolverProxy;
use biome_service::App;
use bpaf::ParseFailure;
use std::sync::Arc;

const UNFORMATTED: &str = "  statement(  )  ";
const FORMATTED: &str = "statement();\n";

const PARSE_ERROR: &str = "if\n";
const LINT_ERROR: &str = "for(;true;);\n";

const CUSTOM_FORMAT_BEFORE: &str = r#"
function f() {
return { something }
}
"#;

mod main {
    use super::*;
    use crate::TestArgs as Args;

    #[test]
    fn unknown_command() {
        let mut console = BufferConsole::default();
        let fs = MemoryFileSystem::default();

        let (_, result) = run_cli(fs, &mut console, Args::from(["unknown"].as_slice()));
        assert!(result.is_err(), "run_cli returned {result:?}");
    }

    #[test]
    fn unexpected_argument() {
        let mut console = BufferConsole::default();
        let fs = MemoryFileSystem::default();

        let (_, result) = run_cli(
            fs,
            &mut console,
            Args::from(["format", "--unknown", "file.js"].as_slice()),
        );

        assert!(result.is_err(), "run_cli returned {result:?}");
    }

    #[test]
    fn empty_arguments() {
        let mut console = BufferConsole::default();
        let fs = MemoryFileSystem::default();

        let (_, result) = run_cli(fs, &mut console, Args::from(["format"].as_slice()));

        assert!(result.is_err(), "run_cli returned {result:?}");
    }

    #[test]
    fn missing_argument() {
        let mut console = BufferConsole::default();
        let fs = MemoryFileSystem::default();

        let (_, result) = run_cli(
            fs,
            &mut console,
            Args::from(["format", "--write"].as_slice()),
        );
        assert!(result.is_err(), "run_cli returned {result:?}");
    }

    #[test]
    fn incorrect_value() {
        let mut console = BufferConsole::default();
        let fs = MemoryFileSystem::default();

        let (_, result) = run_cli(
            fs,
            &mut console,
            Args::from(["check", "--max-diagnostics=foo"].as_slice()),
        );

        assert!(result.is_err(), "run_cli returned {result:?}");
    }

    #[test]
    fn overflow_value() {
        let mut console = BufferConsole::default();
        let fs = MemoryFileSystem::default();

        let (_, result) = run_cli(
            fs,
            &mut console,
            Args::from(["check", "--max-diagnostics=500"].as_slice()),
        );

        assert!(result.is_err(), "run_cli returned {result:?}");
    }
    //
    // #[test]
    // fn no_colors() {
    //     let mut args = Args::from(["--colors=off"]);
    //     let result = color_from_arguments(&mut args);
    //
    //     assert!(result.is_ok(), "run_cli returned {result:?}");
    // }
    //
    // #[test]
    // fn force_colors() {
    //     let mut args = Args::from(["--colors=force"]);
    //     let result = color_from_arguments(&mut args);
    //
    //     assert!(result.is_ok(), "run_cli returned {result:?}");
    // }
    //
    // #[test]
    // fn invalid_colors() {
    //     let mut args = Args::from(["--colors=other"]);
    //     let result = color_from_arguments(&mut args);
    //     assert!(result.is_err(), "run_cli returned {result:?}");
    // }
}

mod configuration {
    use super::*;
    use crate::TestArgs as Args;
    use crate::configs::{
        CONFIG_ALL_FIELDS, CONFIG_BAD_LINE_WIDTH, CONFIG_INCORRECT_GLOBALS,
        CONFIG_INCORRECT_GLOBALS_V2, CONFIG_LINTER_WRONG_RULE,
    };
    use crate::snap_test::SnapshotPayload;
    use biome_console::BufferConsole;
    use biome_fs::MemoryFileSystem;
    use camino::Utf8Path;

    #[test]
    fn correct_root() {
        let fs = MemoryFileSystem::default();
        let mut console = BufferConsole::default();
        let file_path = Utf8Path::new("biome.json");
        fs.insert(file_path.into(), CONFIG_ALL_FIELDS.as_bytes());

        let (fs, result) = run_cli(
            fs,
            &mut console,
            Args::from(["format", "file.js"].as_slice()),
        );

        assert!(result.is_err(), "run_cli returned {result:?}");

        assert_cli_snapshot(SnapshotPayload::new(
            module_path!(),
            "correct_root",
            fs,
            console,
            result,
        ));
    }

    #[test]
    fn line_width_error() {
        let fs = MemoryFileSystem::default();
        let mut console = BufferConsole::default();

        let file_path = Utf8Path::new("biome.json");
        fs.insert(file_path.into(), CONFIG_BAD_LINE_WIDTH.as_bytes());

        let (fs, result) = run_cli(
            fs,
            &mut console,
            Args::from(["format", "file.js"].as_slice()),
        );

        assert!(result.is_err(), "run_cli returned {result:?}");

        assert_cli_snapshot(SnapshotPayload::new(
            module_path!(),
            "line_width_error",
            fs,
            console,
            result,
        ));
    }

    #[test]
    fn incorrect_rule_name() {
        let fs = MemoryFileSystem::default();
        let mut console = BufferConsole::default();

        let file_path = Utf8Path::new("biome.json");
        fs.insert(file_path.into(), CONFIG_LINTER_WRONG_RULE.as_bytes());

        let (fs, result) = run_cli(
            fs,
            &mut console,
            Args::from(["check", "file.js"].as_slice()),
        );

        assert!(result.is_err(), "run_cli returned {result:?}");

        assert_cli_snapshot(SnapshotPayload::new(
            module_path!(),
            "incorrect_rule_name",
            fs,
            console,
            result,
        ));
    }

    #[test]
    fn incorrect_globals() {
        let fs = MemoryFileSystem::default();
        let mut console = BufferConsole::default();

        let file_path = Utf8Path::new("biome.json");
        fs.insert(file_path.into(), CONFIG_INCORRECT_GLOBALS.as_bytes());

        let (fs, result) = run_cli(
            fs,
            &mut console,
            Args::from(["check", "file.js"].as_slice()),
        );

        assert!(result.is_err(), "run_cli returned {result:?}");

        assert_cli_snapshot(SnapshotPayload::new(
            module_path!(),
            "incorrect_globals",
            fs,
            console,
            result,
        ));
    }

    #[test]
    fn ignore_globals() {
        let fs = MemoryFileSystem::default();
        let mut console = BufferConsole::default();

        fs.insert(
            Utf8Path::new("biome.json").into(),
            CONFIG_INCORRECT_GLOBALS_V2.as_bytes(),
        );
        fs.insert(Utf8Path::new("file.js").into(), UNFORMATTED.as_bytes());

        let (_, result) = run_cli(fs, &mut console, Args::from(&["check", "file.js"]));

        assert!(result.is_err(), "run_cli returned {result:?}");
    }

    #[test]
    fn override_globals() {
        let fs = MemoryFileSystem::default();
        let mut console = BufferConsole::default();

        fs.insert(
            Utf8Path::new("biome.json").into(),
            r#"{
                "linter": {
                    "enabled": true,
                    "rules": {
                        "correctness": {
                            "noUndeclaredVariables": "error"
                        }
                    }
                },
                "javascript": {
                    "globals": ["React"]
                },
                "overrides": [{
                    "includes": ["tests/**"],
                    "javascript": {
                        "globals": ["test", "it"]
                    }
                }]
            }"#
            .as_bytes(),
        );
        fs.insert(
            Utf8Path::new("tests/test.js").into(),
            r#"test("globals", () => {
    it("uses React", () => {
        React.useMemo();
    });
});"#
                .as_bytes(),
        );

        let (fs, result) = run_cli(fs, &mut console, Args::from(&["lint", "tests/test.js"]));

        assert!(result.is_err(), "run_cli returned {result:?}");

        assert_cli_snapshot(SnapshotPayload::new(
            module_path!(),
            "override_globals",
            fs,
            console,
            result,
        ));
    }
}

fn run_cli_session(session: CliSession<'_>, args: TestArgs) -> CliRunResult {
    let arguments = args.into_arguments();
    let command = biome_command().run_inner(bpaf::Args::from(arguments.as_slice()));
    let result = match command {
        Ok(command) => session.run(command),
        Err(failure) => {
            if let ParseFailure::Stdout(help, _) = &failure {
                session.app.console.log(markup! {{help.to_string()}});
                Ok(())
            } else {
                Err(CliDiagnostic::parse_error_bpaf(failure))
            }
        }
    };
    CliRunResult::new(arguments, result)
}

/// Create an [App] instance using the provided [FileSystem] and [Console]
/// instance, and using an in-process "remote" instance of the workspace
pub(crate) fn run_cli(
    fs: MemoryFileSystem,
    console: &mut dyn Console,
    args: TestArgs,
) -> (MemoryFileSystem, CliRunResult) {
    let files = fs.files.clone();

    let result = run_cli_with_dyn_fs(Box::new(fs), console, args);

    // This is a little bit of a workaround to allow us to easily create
    // a snapshot of the files even though the original file system was
    // consumed by the workspace.
    let fs = MemoryFileSystem::from_files(files);

    (fs, result)
}

/// Create an [App] instance using the provided [FileSystem] and [Console]
/// instance, and using an in-process "remote" instance of the workspace
pub(crate) fn run_cli_with_dyn_fs(
    fs: Box<impl FsWithResolverProxy + 'static>,
    console: &mut dyn Console,
    args: TestArgs,
) -> CliRunResult {
    run_cli_with_session_options(fs, console, args, MemoryEnvironment::default())
}

/// Like [run_cli], with commands reading environment variables from
/// `environment` instead of an empty environment.
pub(crate) fn run_cli_with_environment(
    fs: MemoryFileSystem,
    console: &mut dyn Console,
    args: TestArgs,
    environment: MemoryEnvironment,
) -> (MemoryFileSystem, CliRunResult) {
    let files = fs.files.clone();

    let result = run_cli_with_session_options(Box::new(fs), console, args, environment);

    let fs = MemoryFileSystem::from_files(files);

    (fs, result)
}

fn socket_transport(fs: Arc<dyn FsWithResolverProxy>) -> biome_cli::SocketTransport {
    use biome_cli::SocketTransport;
    use biome_lsp::ServerFactory;
    use tokio::io::{duplex, split};

    let factory = ServerFactory::new_cli_test_with_fs(fs);
    let connection = factory.create();

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("failed to create runtime");

    let (client, server) = duplex(4096);
    let (stdin, stdout) = split(server);
    runtime.spawn(connection.accept(stdin, stdout));

    let (client_read, client_write) = split(client);
    SocketTransport::open(runtime, client_read, client_write)
}

#[test]
fn format_traverses_and_writes_on_the_server_in_one_request() {
    use biome_service::workspace::{TransportRequest, WorkspaceTransport};
    use biome_service::{TransportError, WorkspaceRef, workspace};
    use std::sync::Mutex;

    struct RecordingTransport {
        socket: biome_cli::SocketTransport,
        methods: Arc<Mutex<Vec<&'static str>>>,
    }

    impl WorkspaceTransport for RecordingTransport {
        fn request<P, R>(&self, request: TransportRequest<P>) -> Result<R, TransportError>
        where
            P: serde::Serialize,
            R: serde::de::DeserializeOwned,
        {
            self.methods.lock().unwrap().push(request.method);
            self.socket.request(request)
        }
    }

    let fs = MemoryFileSystem::default();
    fs.insert("src/a.js".into(), UNFORMATTED);
    fs.insert("src/sub/b.js".into(), UNFORMATTED);
    fs.insert("other.js".into(), "other( )");
    let files = fs.files.clone();
    let methods = Arc::new(Mutex::new(Vec::new()));
    let transport = RecordingTransport {
        socket: socket_transport(Arc::new(fs)),
        methods: methods.clone(),
    };
    let workspace = workspace::client(transport, Box::new(MemoryFileSystem::default())).unwrap();
    let mut console = BufferConsole::default();
    let session = CliSession {
        app: App::new(&mut console, WorkspaceRef::Owned(workspace)),
        watcher_factory: None,
        environment: Arc::new(MemoryEnvironment::default()),
    };
    let result = run_cli_session(
        session,
        TestArgs::from(&["format", "--use-server", "--write", "src"]),
    );

    let methods = methods.lock().unwrap();
    let traversal = methods
        .splitn(2, |&method| method == "biome/scan_project")
        .nth(1)
        .unwrap();
    assert_eq!(traversal, ["biome/traverse"]);
    assert!(result.is_ok(), "{result:?}");
    let fs = MemoryFileSystem::from_files(files);
    for path in ["src/a.js", "src/sub/b.js"] {
        snap_test::assert_file_contents(&fs, path.as_ref(), FORMATTED);
    }
    snap_test::assert_file_contents(&fs, "other.js".as_ref(), "other( )");
    assert_cli_snapshot(snap_test::SnapshotPayload::new(
        module_path!(),
        "format_traverses_and_writes_on_the_server_in_one_request",
        fs,
        console,
        result,
    ));
}

// The rootless memory fixtures contain standalone inputs, including configuration
// files outside the project. Walking the empty path as a project would index all
// of them as nested configurations. Project tests provide a working directory.
struct RootlessTransport(biome_cli::SocketTransport);

impl biome_service::workspace::WorkspaceTransport for RootlessTransport {
    fn request<P, R>(
        &self,
        request: biome_service::workspace::TransportRequest<P>,
    ) -> Result<R, biome_service::TransportError>
    where
        P: serde::Serialize,
        R: serde::de::DeserializeOwned,
    {
        use biome_service::workspace::{ScanKind, ScanProjectParams, TransportRequest};

        if request.method == "biome/scan_project" {
            let mut params: ScanProjectParams =
                serde_json::from_value(serde_json::to_value(request.params).unwrap()).unwrap();
            params.scan_kind = ScanKind::NoScanner;
            return self.0.request(TransportRequest {
                id: request.id,
                method: request.method,
                params,
            });
        }
        self.0.request(request)
    }
}

fn run_cli_with_session_options<F: FsWithResolverProxy + 'static>(
    fs: Box<F>,
    console: &mut dyn Console,
    args: TestArgs,
    environment: MemoryEnvironment,
) -> CliRunResult {
    use biome_service::{WorkspaceRef, workspace};

    let fs = Arc::<F>::from(fs);
    let transport = socket_transport(fs.clone());
    let workspace = if fs.working_directory().is_some() {
        workspace::client(transport, Box::new(fs))
    } else {
        workspace::client(RootlessTransport(transport), Box::new(fs))
    }
    .unwrap();
    let app = App::new(console, WorkspaceRef::Owned(workspace));

    let session = CliSession {
        app,
        watcher_factory: None,
        environment: Arc::new(environment),
    };
    run_cli_session(session, args)
}

/// Create an [App] instance with an in-process workspace and an injected
/// watcher factory. Used by watch-mode tests to feed a scripted
/// [`biome_cli::MockWatcher`] into the runner.
pub(crate) fn run_cli_with_watcher_factory(
    fs: Box<dyn FsWithResolverProxy>,
    console: &mut dyn Console,
    args: TestArgs,
    watcher_factory: Box<dyn Fn() -> Box<dyn Watcher> + Send + Sync>,
) -> CliRunResult {
    use biome_service::{WorkspaceRef, workspace};

    let workspace = workspace::server(Arc::from(fs), None);
    let app = App::new(console, WorkspaceRef::Owned(workspace));

    let session = CliSession {
        app,
        watcher_factory: Some(watcher_factory),
        environment: Arc::new(MemoryEnvironment::default()),
    };
    run_cli_session(session, args)
}

/// Create an [App] instance using the provided [FileSystem] and [Console]
/// instance, and using an in-process server instance of the workspace
pub(crate) fn run_cli_with_server_workspace(
    fs: MemoryFileSystem,
    console: &mut dyn Console,
    args: TestArgs,
) -> (MemoryFileSystem, CliRunResult) {
    use biome_service::{WorkspaceRef, workspace};

    let files = fs.files.clone();

    let workspace = workspace::server(Arc::new(fs), None);
    let app = App::new(console, WorkspaceRef::Owned(workspace));

    let session = CliSession {
        app,
        watcher_factory: None,
        environment: Arc::new(MemoryEnvironment::default()),
    };
    let result = run_cli_session(session, args);

    // This is a little bit of a workaround to allow us to easily create
    // a snapshot of the files even though the original file system was
    // consumed by the workspace.
    let fs = MemoryFileSystem::from_files(files);

    (fs, result)
}
