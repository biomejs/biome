use crate::capabilities::{DEFAULT_CODE_ACTION_CAPABILITIES, server_capabilities};
use crate::diagnostics::{LspError, handle_lsp_error};
use crate::requests::syntax_tree::{SYNTAX_TREE_REQUEST, SyntaxTreePayload};
use crate::session::{
    CapabilitySet, CapabilityStatus, ClientInformation, Session, SessionHandle, SessionKey,
};
use crate::utils::{
    cancelled_to_lsp_error, into_lsp_error, panic_to_lsp_error, workspace_cancelled_to_lsp_error,
    workspace_error_to_lsp,
};
use crate::{handlers, requests};
use biome_console::markup;
use biome_diagnostics::panic::PanicError;
use biome_fs::{ConfigName, MemoryFileSystem, OsFileSystem};
use biome_resolver::FsWithResolverProxy;
use biome_service::db::DbState;
use biome_service::workspace::{
    CloseProjectParams, GritSearchQuery, RageEntry, RageParams, RageResult, ServiceNotification,
};
use biome_service::{WatcherInstruction, Workspace, WorkspaceServer};
use crossbeam::channel::{Sender, bounded};
use futures::FutureExt;
use futures::future::ready;
use rustc_hash::FxHashMap;
use serde_json::json;
use std::panic::{AssertUnwindSafe, RefUnwindSafe};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::{Notify, watch};
use tokio::task::spawn_blocking;
use tower::Service;
use tower_lsp_server::jsonrpc::{Request as JsonRpcRequest, Result as LspResult};
use tower_lsp_server::{ClientSocket, ls_types::*};
use tower_lsp_server::{LanguageServer, LspService, Server};
use tracing::{debug, error, info, instrument, warn};

pub struct LSPServer {
    pub(crate) session: SessionHandle,
    /// Map of all sessions connected to the same [ServerFactory] as this [LSPServer].
    sessions: Sessions,
    lifecycle: Arc<SessionLifecycle>,
}

impl RefUnwindSafe for LSPServer {}

fn catch_lsp_operation<F, T>(operation: F) -> Result<Result<T, salsa::Cancelled>, PanicError>
where
    F: FnOnce() -> T,
{
    biome_diagnostics::panic::catch_unwind(AssertUnwindSafe(move || {
        salsa::Cancelled::catch(AssertUnwindSafe(operation))
    }))
}

const WATCHED_FILE_PATTERNS: [&str; 6] = [
    "**/biome.{json,jsonc}",
    "**/.biome.{json,jsonc}",
    ".editorconfig",
    "pnpm-workspace.yaml",
    "**/.gitignore",
    "**/.ignore",
];

/// Escapes a filesystem path before embedding it in an LSP string glob.
///
/// A [`RelativePattern`] keeps its base URI separate from its glob, but clients
/// without relative-pattern support receive one string containing both. Glob
/// metacharacters in the base path must therefore be represented as
/// single-character ranges, and Windows separators must be converted to `/`.
/// See the [LSP glob syntax] and [VS Code's escaping rules].
///
/// [LSP glob syntax]: https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/#globPattern
/// [VS Code's escaping rules]: https://code.visualstudio.com/docs/editor/glob-patterns#_common-questions
fn escape_string_glob_base(path: &str) -> String {
    let mut escaped = String::with_capacity(path.len());
    for char in path.chars() {
        match char {
            '\\' if cfg!(windows) => escaped.push('/'),
            '[' => escaped.push_str("[[]"),
            ']' => escaped.push_str("[]]"),
            '*' | '?' | '{' | '}' => {
                escaped.push('[');
                escaped.push(char);
                escaped.push(']');
            }
            _ => escaped.push(char),
        }
    }
    escaped
}

fn watched_file_watchers(
    base_uri: OneOf<WorkspaceFolder, Uri>,
    relative_pattern_support: bool,
) -> Option<Vec<FileSystemWatcher>> {
    if relative_pattern_support {
        return Some(
            WATCHED_FILE_PATTERNS
                .into_iter()
                .map(|pattern| FileSystemWatcher {
                    glob_pattern: GlobPattern::Relative(RelativePattern {
                        base_uri: base_uri.clone(),
                        pattern: pattern.to_string(),
                    }),
                    kind: Some(WatchKind::all()),
                })
                .collect(),
        );
    }

    let uri = match &base_uri {
        OneOf::Left(folder) => &folder.uri,
        OneOf::Right(uri) => uri,
    };
    if !uri.scheme().as_str().eq_ignore_ascii_case("file") {
        warn!("Unable to register file watchers for non-file URI {uri:?}.");
        return None;
    }
    let Some(path) = uri.to_file_path() else {
        warn!("Unable to convert {uri:?} to a file path for file watchers.");
        return None;
    };
    let base_path = escape_string_glob_base(&path.to_string_lossy());
    let separator = if base_path.ends_with('/') || base_path.ends_with('\\') {
        ""
    } else {
        "/"
    };

    Some(
        WATCHED_FILE_PATTERNS
            .into_iter()
            .map(|pattern| FileSystemWatcher {
                glob_pattern: GlobPattern::String(format!("{base_path}{separator}{pattern}")),
                kind: Some(WatchKind::all()),
            })
            .collect(),
    )
}

impl LSPServer {
    fn new(session: SessionHandle, sessions: Sessions, lifecycle: Arc<SessionLifecycle>) -> Self {
        Self {
            session,
            sessions,
            lifecycle,
        }
    }

    async fn syntax_tree_request(&self, params: SyntaxTreePayload) -> LspResult<String> {
        let url = params.text_document.uri;
        let result =
            catch_lsp_operation(move || requests::syntax_tree::syntax_tree(&self.session, &url));
        match result {
            Ok(Ok(Ok(result))) => Ok(result.unwrap_or_default()),
            Ok(Ok(Err(err))) => Err(into_lsp_error(err)),
            Ok(Err(cancelled)) => Err(cancelled_to_lsp_error(cancelled)),
            Err(err) => Err(into_lsp_error(err)),
        }
    }

    #[tracing::instrument(skip(self), name = "biome/rage", level = "debug")]
    async fn rage(&self, params: RageParams) -> LspResult<RageResult> {
        let mut entries = vec![
            RageEntry::section("Server"),
            RageEntry::pair("Version", biome_configuration::VERSION),
            RageEntry::pair("Name", env!("CARGO_PKG_NAME")),
            RageEntry::pair("CPU Architecture", std::env::consts::ARCH),
            RageEntry::pair("OS", std::env::consts::OS),
        ];

        let RageResult {
            entries: workspace_entries,
        } = self.session.failsafe_rage(params);

        entries.extend(workspace_entries);

        if let Ok(sessions) = self.sessions.lock()
            && sessions.len() > 1
        {
            entries.push(RageEntry::markup(
                    markup!("\n"<Underline><Emphasis>"Other Active Server Workspaces:"</Emphasis></Underline>"\n"),
                ));

            for (key, session) in sessions.iter() {
                if &self.session.key == key {
                    // Already printed above
                    continue;
                }

                let RageResult {
                    entries: workspace_entries,
                } = session.failsafe_rage(params);

                entries.extend(workspace_entries);

                if let Some(information) = session.client_information() {
                    entries.push(RageEntry::pair("Client Name", &information.name));

                    if let Some(version) = &information.version {
                        entries.push(RageEntry::pair("Client Version", version))
                    }
                }
            }
        }

        Ok(RageResult { entries })
    }

    #[instrument(level = "info", skip(self))]
    async fn setup_capabilities(&self) {
        let mut capabilities = CapabilitySet::default();

        let is_linting_and_formatting_disabled = self.session.is_linting_and_formatting_disabled();
        debug!("Requires configuration: {is_linting_and_formatting_disabled}");

        capabilities.add_capability(
            "biome_did_change_extension_settings",
            "workspace/didChangeConfiguration",
            if self.session.can_register_did_change_configuration() {
                CapabilityStatus::Enable(None)
            } else {
                CapabilityStatus::Disable
            },
        );

        let watched_files_capability = if self.session.can_register_did_change_watched_files() {
            let base_uris: Vec<_> = match self.session.get_workspace_folders() {
                Some(folders) if !folders.is_empty() => {
                    folders.into_iter().map(OneOf::Left).collect()
                }
                _ => self
                    .session
                    .root_uri()
                    .map(OneOf::Right)
                    .into_iter()
                    .collect(),
            };
            let relative_pattern_support = self.session.supports_relative_watched_file_patterns();
            let mut watchers: Vec<_> = base_uris
                .into_iter()
                .filter_map(|base_uri| watched_file_watchers(base_uri, relative_pattern_support))
                .flatten()
                .collect();
            let mut vcs_watch_paths = self.session.vcs_watch_paths();
            vcs_watch_paths.sort_unstable();
            vcs_watch_paths.dedup();
            watchers.extend(vcs_watch_paths.into_iter().map(|path| FileSystemWatcher {
                glob_pattern: GlobPattern::String(escape_string_glob_base(path.as_str())),
                kind: Some(WatchKind::all()),
            }));

            if watchers.is_empty() {
                CapabilityStatus::Disable
            } else {
                CapabilityStatus::Enable(Some(json!(DidChangeWatchedFilesRegistrationOptions {
                    watchers
                })))
            }
        } else {
            CapabilityStatus::Disable
        };

        capabilities.add_capability(
            "biome_did_change_watched_files",
            "workspace/didChangeWatchedFiles",
            watched_files_capability,
        );

        capabilities.add_capability(
            "biome_formatting",
            "textDocument/formatting",
            if is_linting_and_formatting_disabled || !self.session.can_register_formatting() {
                CapabilityStatus::Disable
            } else {
                CapabilityStatus::Enable(None)
            },
        );
        capabilities.add_capability(
            "biome_range_formatting",
            "textDocument/rangeFormatting",
            if is_linting_and_formatting_disabled || !self.session.can_register_range_formatting() {
                CapabilityStatus::Disable
            } else {
                CapabilityStatus::Enable(None)
            },
        );
        capabilities.add_capability(
            "biome_on_type_formatting",
            "textDocument/onTypeFormatting",
            if is_linting_and_formatting_disabled || !self.session.can_register_on_type_formatting()
            {
                CapabilityStatus::Disable
            } else {
                CapabilityStatus::Enable(Some(json!(DocumentOnTypeFormattingRegistrationOptions {
                    document_selector: None,
                    first_trigger_character: String::from("}"),
                    more_trigger_character: Some(vec![String::from("]"), String::from(")")]),
                })))
            },
        );

        capabilities.add_capability(
            "biome_code_action",
            "textDocument/codeAction",
            if is_linting_and_formatting_disabled || !self.session.can_register_code_action() {
                CapabilityStatus::Disable
            } else {
                CapabilityStatus::Enable(Some(json!(CodeActionProviderCapability::from(
                    CodeActionOptions {
                        code_action_kinds: Some(
                            DEFAULT_CODE_ACTION_CAPABILITIES
                                .iter()
                                .map(|item| CodeActionKind::from(*item))
                                .collect::<Vec<_>>(),
                        ),
                        resolve_provider: Some(self.session.supports_code_action_resolve()),
                        ..Default::default()
                    }
                ))))
            },
        );

        capabilities.add_capability(
            "biome_go_to_definition",
            "textDocument/definition",
            if is_linting_and_formatting_disabled || !self.session.can_register_goto_definition() {
                CapabilityStatus::Disable
            } else {
                CapabilityStatus::Enable(None)
            },
        );

        #[cfg(feature = "lsp_language_features")]
        capabilities.add_capability(
            "biome_completion",
            "textDocument/completion",
            if is_linting_and_formatting_disabled || !self.session.can_register_completion() {
                CapabilityStatus::Disable
            } else {
                // The protocol defines registration options for completion, and
                // a client can ignore a registration without them.
                CapabilityStatus::Enable(Some(json!(CompletionRegistrationOptions {
                    text_document_registration_options: TextDocumentRegistrationOptions {
                        document_selector: None,
                    },
                    completion_options: CompletionOptions::default(),
                })))
            },
        );

        #[cfg(feature = "lsp_language_features")]
        capabilities.add_capability(
            "biome_hover",
            "textDocument/hover",
            if is_linting_and_formatting_disabled || !self.session.can_register_hover() {
                CapabilityStatus::Disable
            } else {
                // Like completion, hover defines registration options, which a
                // client can require.
                CapabilityStatus::Enable(Some(json!(HoverRegistrationOptions {
                    text_document_registration_options: TextDocumentRegistrationOptions {
                        document_selector: None,
                    },
                    hover_options: HoverOptions::default(),
                })))
            },
        );

        #[cfg(feature = "lsp_language_features")]
        capabilities.add_capability(
            "biome_type_definition",
            "textDocument/typeDefinition",
            if is_linting_and_formatting_disabled || !self.session.can_register_type_definition() {
                CapabilityStatus::Disable
            } else {
                CapabilityStatus::Enable(Some(json!(TextDocumentRegistrationOptions {
                    document_selector: None,
                })))
            },
        );

        self.session.register_capabilities(capabilities).await;
    }

    async fn map_op_error<T>(
        &self,
        result: Result<Result<Option<T>, LspError>, PanicError>,
    ) -> LspResult<Option<T>> {
        match result {
            Ok(result) => match result {
                Ok(result) => Ok(result),
                Err(err) => handle_lsp_error(err, &self.session.client).await,
            },

            Err(err) => Err(into_lsp_error(err)),
        }
    }

    async fn notify_error(&self, err: LspError) {
        if let Err(err) = handle_lsp_error::<()>(err, &self.session.client).await {
            self.session
                .client
                .log_message(MessageType::ERROR, err)
                .await;
        }
    }
}

impl LanguageServer for LSPServer {
    // The `root_path` field is deprecated, but we still read it so we can print a warning about it
    #[expect(deprecated)]
    #[tracing::instrument(level = "debug", skip_all)]
    async fn initialize(&self, params: InitializeParams) -> LspResult<InitializeResult> {
        info!("Starting Biome Language Server...");
        self.lifecycle.mark_initialized();

        let server_capabilities = server_capabilities(&params.capabilities);
        if params.root_path.is_some() {
            warn!(
                "The Biome Server was initialized with the deprecated `root_path` parameter: this is not supported, use `root_uri` instead"
            );
        }

        self.session.initialize(
            params.capabilities,
            params.client_info.map(|client_info| ClientInformation {
                name: client_info.name,
                version: client_info.version,
            }),
            params.root_uri,
            params.workspace_folders,
        );

        let init = InitializeResult {
            capabilities: server_capabilities,
            server_info: Some(ServerInfo {
                name: String::from(env!("CARGO_PKG_NAME")),
                version: Some(biome_configuration::VERSION.to_string()),
            }),
        };

        Ok(init)
    }

    #[tracing::instrument(level = "debug", skip_all)]
    async fn initialized(&self, _params: InitializedParams) {
        info!("Attempting to load the configuration from 'biome.json' file");
        self.session.load_extension_settings(None).await;
        self.session.load_workspace_settings(false).await;

        self.session.set_initialized();
        let msg = format!("Server initialized with PID: {}", std::process::id());
        self.session
            .client
            .log_message(MessageType::INFO, msg)
            .await;

        self.setup_capabilities().await;

        // Diagnostics are disabled by default, so update them after fetching workspace config
        self.session.update_all_diagnostics().await;
    }

    async fn shutdown(&self) -> LspResult<()> {
        Ok(())
    }

    #[tracing::instrument(level = "debug", skip(self))]
    async fn did_change_configuration(&self, params: DidChangeConfigurationParams) {
        let settings = params.settings;
        self.session.load_extension_settings(Some(settings)).await;
        // Reload the workspace configuration so that settings such as
        // `configurationPath` take effect immediately without requiring the
        // user to restart the server or open a new file.
        self.session.load_workspace_settings(true).await;
        self.setup_capabilities().await;
        self.session.update_all_diagnostics().await;
    }

    #[tracing::instrument(level = "debug", skip_all)]
    async fn did_change_watched_files(&self, params: DidChangeWatchedFilesParams) {
        let file_paths = params
            .changes
            .iter()
            .filter_map(|change| Session::filesystem_path(&change.uri))
            .collect::<Vec<_>>();
        for file_path in file_paths {
            let is_watched_file = ConfigName::file_names()
                .iter()
                .any(|file_name| file_path.ends_with(file_name))
                || file_path.ends_with(".editorconfig")
                || file_path.ends_with("pnpm-workspace.yaml")
                || file_path.ends_with(".gitignore")
                || file_path.ends_with(".ignore")
                || self.session.is_vcs_watch_path(&file_path);
            if is_watched_file {
                info!(
                    path = %file_path,
                    "Received watched file change notification"
                );
                self.session
                    .client
                    .log_message(
                        MessageType::INFO,
                        format!("Received watched file change notification: {}", file_path),
                    )
                    .await;
                self.session.load_extension_settings(None).await;
                self.session.load_workspace_settings(true).await;
                self.setup_capabilities().await;
                self.session.update_all_diagnostics().await;
                break;
            }
        }
    }

    async fn did_open(&self, params: DidOpenTextDocumentParams) {
        // With no workspace root, opening a standalone file can discover
        // the first project that satisfies `requireConfiguration`.
        #[cfg(feature = "lsp_language_features")]
        let was_disabled = self.session.is_linting_and_formatting_disabled();

        handlers::text_document::did_open(&self.session, params)
            .await
            .ok();

        #[cfg(feature = "lsp_language_features")]
        if was_disabled != self.session.is_linting_and_formatting_disabled() {
            self.setup_capabilities().await;
        }
    }

    async fn did_change(&self, params: DidChangeTextDocumentParams) {
        handlers::text_document::did_change(&self.session, params)
            .await
            .ok();
    }

    async fn did_save(&self, params: DidSaveTextDocumentParams) {
        handlers::text_document::did_save(&self.session, params)
            .await
            .ok();
    }

    async fn did_close(&self, params: DidCloseTextDocumentParams) {
        handlers::text_document::did_close(&self.session, params)
            .await
            .ok();
    }

    #[instrument(level = "debug", skip_all)]
    async fn did_change_workspace_folders(&self, params: DidChangeWorkspaceFoldersParams) {
        let mut removed_projects = Vec::new();
        for removed in &params.event.removed {
            if let Some(project_path) = Session::filesystem_path(&removed.uri)
                && let Some(project_key) = self.session.project_for_path(&project_path)
                && !removed_projects.contains(&project_key)
            {
                removed_projects.push(project_key);
            }
        }

        self.session
            .update_workspace_folders(params.event.added, params.event.removed);
        for project_key in &removed_projects {
            self.session.unregister_project(*project_key);
        }
        self.session.clear_configuration_cache().await;
        self.session.load_workspace_settings(true).await;

        for project_key in removed_projects {
            if self.session.is_project_registered(project_key) {
                continue;
            }
            if self.session.has_documents_for_project(project_key) {
                self.session.detach_project(project_key);
                continue;
            }

            let result = self
                .session
                .workspace()
                .close_project(CloseProjectParams { project_key })
                .map_err(LspError::from);
            if let Err(err) = result {
                error!("Failed to remove project from the workspace: {}", err);
                self.notify_error(err).await;
            }
        }

        let replacement_project = self
            .session
            .primary_project_path()
            .as_deref()
            .and_then(|path| self.session.project_for_path(path));
        if let Some(replacement_project) = replacement_project {
            for project_key in self.session.detached_project_keys() {
                if let Err(err) = self
                    .session
                    .rebind_virtual_documents(project_key, replacement_project)
                {
                    error!("Failed to rebind virtual documents: {err}");
                    self.notify_error(err.into()).await;
                    continue;
                }
                if self.session.has_documents_for_project(project_key) {
                    continue;
                }
                let result = self
                    .session
                    .workspace()
                    .close_project(CloseProjectParams { project_key })
                    .map_err(LspError::from);
                match result {
                    Ok(()) => {
                        self.session.forget_detached_project(project_key);
                    }
                    Err(err) => {
                        error!("Failed to remove project from the workspace: {}", err);
                        self.notify_error(err).await;
                    }
                }
            }
        }

        self.setup_capabilities().await;
        self.session.update_all_diagnostics().await;
    }

    async fn code_action(&self, params: CodeActionParams) -> LspResult<Option<CodeActionResponse>> {
        let result =
            catch_lsp_operation(move || handlers::analysis::code_actions(&self.session, params));

        match result {
            Ok(Ok(result)) => self.map_op_error(Ok(result)).await,
            Ok(Err(cancelled)) => Err(cancelled_to_lsp_error(cancelled)),
            Err(err) => Err(into_lsp_error(err)),
        }
    }

    async fn code_action_resolve(&self, params: CodeAction) -> LspResult<CodeAction> {
        let result = catch_lsp_operation(move || {
            handlers::analysis::code_action_resolve(&self.session, params)
        });

        match result {
            Ok(Ok(action)) => action.map_err(into_lsp_error),
            Ok(Err(cancelled)) => Err(cancelled_to_lsp_error(cancelled)),
            Err(err) => Err(into_lsp_error(err)),
        }
    }

    async fn formatting(
        &self,
        params: DocumentFormattingParams,
    ) -> LspResult<Option<Vec<TextEdit>>> {
        let result =
            catch_lsp_operation(move || handlers::formatting::format(&self.session, params));

        match result {
            Ok(Ok(result)) => self.map_op_error(Ok(result)).await,
            Ok(Err(cancelled)) => Err(cancelled_to_lsp_error(cancelled)),
            Err(err) => Err(into_lsp_error(err)),
        }
    }

    async fn range_formatting(
        &self,
        params: DocumentRangeFormattingParams,
    ) -> LspResult<Option<Vec<TextEdit>>> {
        let result =
            catch_lsp_operation(move || handlers::formatting::format_range(&self.session, params));
        match result {
            Ok(Ok(result)) => self.map_op_error(Ok(result)).await,
            Ok(Err(cancelled)) => Err(cancelled_to_lsp_error(cancelled)),
            Err(err) => Err(into_lsp_error(err)),
        }
    }

    async fn on_type_formatting(
        &self,
        params: DocumentOnTypeFormattingParams,
    ) -> LspResult<Option<Vec<TextEdit>>> {
        let result = catch_lsp_operation(move || {
            handlers::formatting::format_on_type(&self.session, params)
        });

        match result {
            Ok(Ok(result)) => self.map_op_error(Ok(result)).await,
            Ok(Err(cancelled)) => Err(cancelled_to_lsp_error(cancelled)),
            Err(err) => Err(into_lsp_error(err)),
        }
    }

    #[cfg(feature = "lsp_language_features")]
    async fn completion(&self, params: CompletionParams) -> LspResult<Option<CompletionResponse>> {
        let result =
            catch_lsp_operation(move || handlers::completion::completion(&self.session, params));

        match result {
            Ok(Ok(result)) => self.map_op_error(Ok(result)).await,
            Ok(Err(cancelled)) => Err(cancelled_to_lsp_error(cancelled)),
            Err(err) => Err(into_lsp_error(err)),
        }
    }

    #[cfg(feature = "lsp_language_features")]
    async fn hover(&self, params: HoverParams) -> LspResult<Option<Hover>> {
        let result = catch_lsp_operation(move || handlers::hover::hover(&self.session, params));

        match result {
            Ok(Ok(result)) => self.map_op_error(Ok(result)).await,
            Ok(Err(cancelled)) => Err(cancelled_to_lsp_error(cancelled)),
            Err(err) => Err(into_lsp_error(err)),
        }
    }

    #[cfg(feature = "lsp_language_features")]
    async fn goto_type_definition(
        &self,
        params: request::GotoTypeDefinitionParams,
    ) -> LspResult<Option<request::GotoTypeDefinitionResponse>> {
        let result = catch_lsp_operation(move || {
            handlers::navigation::goto_type_definition(&self.session, params)
        });

        match result {
            Ok(Ok(result)) => self.map_op_error(Ok(result)).await,
            Ok(Err(cancelled)) => Err(cancelled_to_lsp_error(cancelled)),
            Err(err) => Err(into_lsp_error(err)),
        }
    }

    async fn goto_definition(
        &self,
        params: GotoDefinitionParams,
    ) -> LspResult<Option<GotoDefinitionResponse>> {
        let result = catch_lsp_operation(move || {
            handlers::navigation::goto_definition(&self.session, params)
        });

        match result {
            Ok(Ok(result)) => self.map_op_error(Ok(result)).await,
            Ok(Err(cancelled)) => Err(cancelled_to_lsp_error(cancelled)),
            Err(err) => Err(into_lsp_error(err)),
        }
    }
}

impl Drop for LSPServer {
    fn drop(&mut self) {
        self.lifecycle.disconnect();
    }
}

/// Map of active sessions connected to a [ServerFactory].
type Sessions = Arc<Mutex<FxHashMap<SessionKey, SessionHandle>>>;

struct SessionLifecycle {
    session_key: SessionKey,
    sessions: Sessions,
    cancellation: Arc<Notify>,
    stop_on_disconnect: bool,
    is_initialized: Arc<AtomicBool>,
    is_disconnected: AtomicBool,
}

impl SessionLifecycle {
    fn mark_initialized(&self) {
        self.is_initialized.store(true, Ordering::Release);
    }

    fn disconnect(&self) {
        if self.is_disconnected.swap(true, Ordering::AcqRel) {
            return;
        }

        let (removed, is_last) = {
            let Ok(mut sessions) = self.sessions.lock() else {
                return;
            };
            let removed = sessions.remove(&self.session_key);
            debug_assert!(removed.is_some(), "Session did not exist.");
            (removed, sessions.is_empty())
        };
        let is_removed = removed.is_some();
        // Closing the files of the session runs after the lock of the sessions
        // is released, so that other connections can start or end meanwhile.
        // It waits for the reads of the database to end, so it runs on the
        // blocking thread pool rather than on the async runtime.
        if let Some(session) = removed {
            match tokio::runtime::Handle::try_current() {
                Ok(runtime) => {
                    runtime.spawn_blocking(move || session.close_files());
                }
                Err(_) => session.close_files(),
            }
        }

        if is_removed
            && self.stop_on_disconnect
            && is_last
            && self.is_initialized.load(Ordering::Acquire)
        {
            self.cancellation.notify_one();
        }
    }
}

struct DisconnectOnExit<S> {
    inner: S,
    lifecycle: Arc<SessionLifecycle>,
}

impl<S> DisconnectOnExit<S> {
    fn new(inner: S, lifecycle: Arc<SessionLifecycle>) -> Self {
        Self { inner, lifecycle }
    }
}

impl<S> Service<JsonRpcRequest> for DisconnectOnExit<S>
where
    S: Service<JsonRpcRequest>,
{
    type Response = S::Response;
    type Error = S::Error;
    type Future = S::Future;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, request: JsonRpcRequest) -> Self::Future {
        let should_disconnect = request.method() == "exit";
        let response = self.inner.call(request);

        if should_disconnect {
            self.lifecycle.disconnect();
        }

        response
    }
}

struct DisconnectOnEof<R> {
    inner: R,
    lifecycle: Arc<SessionLifecycle>,
}

impl<R> DisconnectOnEof<R> {
    fn new(inner: R, lifecycle: Arc<SessionLifecycle>) -> Self {
        Self { inner, lifecycle }
    }
}

impl<R> AsyncRead for DisconnectOnEof<R>
where
    R: AsyncRead + Unpin,
{
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let this = self.get_mut();
        let remaining = buffer.remaining();
        let filled = buffer.filled().len();
        let result = Pin::new(&mut this.inner).poll_read(cx, buffer);

        match &result {
            Poll::Ready(Ok(())) if remaining > 0 && buffer.filled().len() == filled => {
                this.lifecycle.disconnect();
            }
            Poll::Ready(Err(_)) => this.lifecycle.disconnect(),
            Poll::Pending | Poll::Ready(Ok(())) => {}
        }

        result
    }
}

impl<R> Drop for DisconnectOnEof<R> {
    fn drop(&mut self) {
        self.lifecycle.disconnect();
    }
}

/// Helper method for wrapping a [Workspace] method in a `custom_method` for
/// the [LSPServer]
macro_rules! workspace_method {
    ( $builder:ident, $method:ident ) => {
        $builder = $builder.custom_method(
            concat!("biome/", stringify!($method)),
            |server: &LSPServer, params| {
                let span = tracing::trace_span!(concat!("biome/", stringify!($method)), params = ?params).or_current();

                let session = server.session.clone();
                let result = spawn_blocking(move || {
                    let _guard = span.entered();
                    catch_lsp_operation(|| session.workspace_for_request().$method(params))
                });

                result.map(move |result| {
                    // The outer result comes from `spawn_blocking`, the middle result is
                    // Salsa cancellation, and the inner result is the workspace method.
                    match result {
                        Ok(Ok(Ok(Ok(result)))) => Ok(result),
                        Ok(Ok(Ok(Err(err)))) => Err(workspace_error_to_lsp(err)),
                        Ok(Ok(Err(cancelled))) => Err(workspace_cancelled_to_lsp_error(cancelled)),
                        Ok(Err(err)) => Err(into_lsp_error(err)),
                        Err(err) => match err.try_into_panic() {
                            Ok(err) => Err(panic_to_lsp_error(err)),
                            Err(err) => Err(into_lsp_error(err)),
                        },
                    }
                })
            },
        );
    };
}

/// Factory data structure responsible for creating [ServerConnection] handles
/// for each incoming connection accepted by the server
pub struct ServerFactory {
    /// Synchronization primitive used to broadcast a shutdown signal to all
    /// active connections
    cancellation: Arc<Notify>,

    /// Workspace server state shared between all clients.
    workspace: Arc<WorkspaceServer>,

    /// Database state shared by LSP sessions and the watcher.
    db_state: Arc<DbState>,

    /// The sessions of the connected clients indexed by session key.
    sessions: Sessions,

    /// Session key generator. Stores the key of the next session.
    next_session_key: AtomicU64,

    /// If this is true the server will broadcast a shutdown signal once the
    /// last client disconnected
    stop_on_disconnect: bool,

    /// This shared flag is set to true once at least one sessions has been
    /// initialized on this server instance
    is_initialized: Arc<AtomicBool>,

    /// Receiver for service notifications.
    ///
    /// If we receive a notification here, diagnostics for open documents are
    /// all refreshed.
    service_rx: watch::Receiver<ServiceNotification>,

    /// The sender of the service notifications, which tests use to count
    /// their receivers.
    #[cfg(test)]
    service_tx: watch::Sender<ServiceNotification>,
}

impl Default for ServerFactory {
    fn default() -> Self {
        Self::new_with_fs(Arc::new(MemoryFileSystem::default()))
    }
}

impl ServerFactory {
    /// Regular constructor for use in the daemon.
    pub fn new(stop_on_disconnect: bool, instruction_tx: Sender<WatcherInstruction>) -> Self {
        let (service_tx, service_rx) = watch::channel(ServiceNotification::IndexUpdated);
        let fs: Arc<dyn FsWithResolverProxy> = Arc::new(OsFileSystem::default());
        Self {
            cancellation: Arc::default(),
            db_state: Arc::new(DbState::lsp(fs.clone())),
            #[cfg(test)]
            service_tx: service_tx.clone(),
            workspace: Arc::new(WorkspaceServer::new(
                fs,
                instruction_tx,
                service_tx,
                Arc::new(biome_service::workspace::GritSearchQuery::default()),
                None,
            )),
            sessions: Sessions::default(),
            next_session_key: AtomicU64::new(0),
            stop_on_disconnect,
            is_initialized: Arc::default(),
            service_rx,
        }
    }

    /// Constructor for use in tests.
    pub fn new_with_fs(fs: Arc<dyn FsWithResolverProxy>) -> Self {
        Self::new_with_fs_and_db_state(fs.clone(), Arc::new(DbState::lsp(fs)))
    }

    /// Constructor for CLI socket tests.
    ///
    /// These tests exercise CLI traversal through the socket transport, but
    /// should keep the CLI database update strategy.
    pub fn new_cli_test_with_fs(fs: Arc<dyn FsWithResolverProxy>) -> Self {
        Self::new_with_fs_and_db_state(fs.clone(), Arc::new(DbState::new(fs)))
    }

    fn new_with_fs_and_db_state(fs: Arc<dyn FsWithResolverProxy>, db_state: Arc<DbState>) -> Self {
        let (watcher_tx, _) = bounded(0);
        let (service_tx, service_rx) = watch::channel(ServiceNotification::IndexUpdated);
        Self {
            cancellation: Arc::default(),
            #[cfg(test)]
            service_tx: service_tx.clone(),
            workspace: Arc::new(WorkspaceServer::new(
                fs,
                watcher_tx,
                service_tx,
                Arc::new(GritSearchQuery::default()),
                None,
            )),
            db_state,
            sessions: Sessions::default(),
            next_session_key: AtomicU64::new(0),
            stop_on_disconnect: true,
            is_initialized: Arc::default(),
            service_rx,
        }
    }

    /// Creates a new [ServerConnection] from this factory.
    pub fn create(&self) -> ServerConnection {
        let workspace = self.workspace.clone();
        let db_state = self.db_state.clone();

        let session_key = SessionKey(self.next_session_key.fetch_add(1, Ordering::Relaxed));
        let lifecycle = Arc::new(SessionLifecycle {
            session_key,
            sessions: self.sessions.clone(),
            cancellation: self.cancellation.clone(),
            stop_on_disconnect: self.stop_on_disconnect,
            is_initialized: self.is_initialized.clone(),
            is_disconnected: AtomicBool::new(false),
        });
        let server_lifecycle = lifecycle.clone();

        let mut builder = LspService::build(move |client| {
            let session = Session::new(
                session_key,
                client,
                workspace,
                db_state,
                self.cancellation.clone(),
                self.service_rx.clone(),
            );
            let handle = Arc::new(session);

            let mut sessions = self.sessions.lock().unwrap();
            sessions.insert(session_key, handle.clone());

            LSPServer::new(handle, self.sessions.clone(), server_lifecycle)
        });

        builder = builder.custom_method(SYNTAX_TREE_REQUEST, LSPServer::syntax_tree_request);

        // "shutdown" is not part of the Workspace API
        builder = builder.custom_method("biome/shutdown", |server: &LSPServer, (): ()| {
            info!("Sending shutdown signal");
            server.session.broadcast_shutdown();
            ready(Ok(Some(())))
        });

        builder = builder.custom_method("biome/rage", LSPServer::rage);

        workspace_method!(builder, file_features);
        workspace_method!(builder, is_path_ignored);
        workspace_method!(builder, update_settings);
        workspace_method!(builder, open_project);
        workspace_method!(builder, scan_project);
        workspace_method!(builder, close_project);
        workspace_method!(builder, open_file);
        workspace_method!(builder, file_exists);
        workspace_method!(builder, get_syntax_tree);
        workspace_method!(builder, get_control_flow_graph);
        workspace_method!(builder, get_formatter_ir);
        workspace_method!(builder, get_semantic_model);
        workspace_method!(builder, get_module_graph);
        workspace_method!(builder, get_type_info);
        workspace_method!(builder, change_file);
        workspace_method!(builder, process_file);
        workspace_method!(builder, check_file_size);
        workspace_method!(builder, get_file_content);
        workspace_method!(builder, close_file);
        workspace_method!(builder, pull_diagnostics);
        workspace_method!(builder, pull_actions);
        workspace_method!(builder, format_file);
        workspace_method!(builder, format_range);
        workspace_method!(builder, format_on_type);
        workspace_method!(builder, fix_file);
        workspace_method!(builder, rename);
        workspace_method!(builder, go_to_definition);
        workspace_method!(builder, completions);
        workspace_method!(builder, hover);
        workspace_method!(builder, type_definition);
        workspace_method!(builder, inspect_dependency);
        workspace_method!(builder, parse_pattern);
        workspace_method!(builder, search_pattern);
        workspace_method!(builder, drop_pattern);

        let (service, socket) = builder.finish();
        ServerConnection {
            socket,
            service,
            lifecycle,
        }
    }

    /// Return a handle to the cancellation token for this server process
    pub fn cancellation(&self) -> Arc<Notify> {
        self.cancellation.clone()
    }

    /// Returns the workspace used by this server.
    pub fn workspace(&self) -> Arc<WorkspaceServer> {
        self.workspace.clone()
    }

    pub fn db_state(&self) -> Arc<DbState> {
        self.db_state.clone()
    }
}

/// Handle type created by the server for each incoming connection
pub struct ServerConnection {
    socket: ClientSocket,
    service: LspService<LSPServer>,
    lifecycle: Arc<SessionLifecycle>,
}

impl ServerConnection {
    /// Destructure a connection into its inner service instance and socket
    pub fn into_inner(self) -> (LspService<LSPServer>, ClientSocket) {
        (self.service, self.socket)
    }

    /// Accept an incoming connection and run the server async I/O loop to
    /// completion
    pub async fn accept<I, O>(self, stdin: I, stdout: O)
    where
        I: AsyncRead + Unpin,
        O: AsyncWrite,
    {
        let stdin = DisconnectOnEof::new(stdin, self.lifecycle.clone());
        let service = DisconnectOnExit::new(self.service, self.lifecycle);
        // Workspace methods run on the blocking thread pool, so this limit
        // decides how many cores a single client can keep busy. The default of
        // 4 starves `--use-server` runs, which send one request per file.
        let concurrency = std::thread::available_parallelism().map_or(4, |n| n.get().max(4));
        Server::new(stdin, stdout, self.socket)
            .concurrency_level(concurrency)
            .serve(service)
            .await;
    }
}

#[cfg(test)]
#[path = "server_lifecycle.tests.rs"]
mod server_lifecycle;

#[cfg(test)]
#[path = "server.tests.rs"]
mod tests;

#[cfg(test)]
#[path = "server_astro.tests.rs"]
mod server_astro;

#[cfg(all(test, feature = "lsp_language_features"))]
#[path = "server_completion.tests.rs"]
mod server_completion;

#[cfg(test)]
#[path = "server_goto.tests.rs"]
mod server_goto;

#[cfg(all(test, feature = "lsp_language_features"))]
#[path = "server_hover.tests.rs"]
mod server_hover;

#[cfg(test)]
#[path = "server_svelte.tests.rs"]
mod server_svelte;

#[cfg(all(test, feature = "lsp_language_features"))]
#[path = "server_type_definition.tests.rs"]
mod server_type_definition;

#[cfg(test)]
#[path = "server_type_on_format.tests.rs"]
mod server_type_on_format;
