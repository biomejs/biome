use crate::WorkspaceSettings;
use crate::server_test_utils::*;
use anyhow::{Context, Result};
use biome_fs::MemoryFileSystem;
use futures::channel::mpsc::{Receiver, channel};
use serde_json::Value;
use serde_json::json;
use std::str::FromStr;
use std::sync::Arc;
use tokio::task::JoinHandle;
use tokio::time::Duration;
use tower_lsp_server::ls_types::{
    self as lsp, ClientCapabilities, CompletionClientCapabilities, InitializeParams,
    InitializeResult, Position, Range, TextDocumentClientCapabilities,
    TextDocumentContentChangeEvent, TextDocumentIdentifier, TextDocumentPositionParams,
};

const COMPLETION_REGISTRATION: &str = "biome_completion";

fn settings_with_completion(enabled: bool) -> WorkspaceSettings {
    WorkspaceSettings {
        completion: Some(enabled),
        ..WorkspaceSettings::default()
    }
}

/// Returns the capabilities of a client that can register completion
/// dynamically, or only accepts the capabilities announced in the response to
/// `initialize`.
fn client_capabilities(dynamic_registration: bool) -> ClientCapabilities {
    ClientCapabilities {
        text_document: Some(TextDocumentClientCapabilities {
            completion: Some(CompletionClientCapabilities {
                dynamic_registration: Some(dynamic_registration),
                ..CompletionClientCapabilities::default()
            }),
            ..TextDocumentClientCapabilities::default()
        }),
        ..ClientCapabilities::default()
    }
}

fn is_completion_registration(notification: &ServerNotification) -> bool {
    match notification {
        ServerNotification::RegisterCapability(params) => params
            .registrations
            .iter()
            .any(|registration| registration.id == COMPLETION_REGISTRATION),
        _ => false,
    }
}

fn is_completion_unregistration(notification: &ServerNotification) -> bool {
    match notification {
        ServerNotification::UnregisterCapability(params) => params
            .unregisterations
            .iter()
            .any(|unregistration| unregistration.id == COMPLETION_REGISTRATION),
        _ => false,
    }
}

/// A test client connected to a server that has been initialized.
struct TestClient {
    server: Server,
    notifications: Receiver<ServerNotification>,
    reader: JoinHandle<Result<()>>,
    initialize_result: InitializeResult,
}

impl TestClient {
    /// Initializes a server with `capabilities`. The client answers requests
    /// for its settings with `settings`.
    async fn start(
        factory: ServerFactory,
        capabilities: ClientCapabilities,
        settings: WorkspaceSettings,
    ) -> Result<Self> {
        Self::start_with_root(factory, capabilities, settings, Some(uri!(""))).await
    }

    #[expect(deprecated)]
    async fn start_with_root(
        factory: ServerFactory,
        capabilities: ClientCapabilities,
        settings: WorkspaceSettings,
        root_uri: Option<lsp::Uri>,
    ) -> Result<Self> {
        let (service, client) = factory.create().into_inner();
        let (stream, sink) = client.split();
        let mut server = Server::new(service);
        let (sender, notifications) = channel(CHANNEL_BUFFER_SIZE);
        let reader = tokio::spawn(client_handler_with_settings(stream, sink, sender, settings));

        let initialize_result = server
            .request(
                "initialize",
                "_init",
                InitializeParams {
                    process_id: None,
                    root_path: None,
                    root_uri,
                    initialization_options: None,
                    capabilities,
                    trace: None,
                    workspace_folders: None,
                    client_info: None,
                    locale: None,
                    work_done_progress_params: Default::default(),
                },
            )
            .await?
            .context("initialize returned None")?;
        server.initialized().await?;

        Ok(Self {
            server,
            notifications,
            reader,
            initialize_result,
        })
    }

    async fn complete(
        &mut self,
        uri: lsp::Uri,
        position: Position,
    ) -> Result<Option<lsp::CompletionResponse>> {
        self.server
            .request(
                "textDocument/completion",
                "completion",
                lsp::CompletionParams {
                    text_document_position: TextDocumentPositionParams {
                        text_document: TextDocumentIdentifier { uri },
                        position,
                    },
                    work_done_progress_params: Default::default(),
                    partial_result_params: Default::default(),
                    context: None,
                },
            )
            .await?
            .context("completion returned no response")
    }

    async fn shutdown(mut self) -> Result<()> {
        self.server.shutdown().await?;
        self.reader.abort();
        Ok(())
    }
}

fn completion_items(response: Option<lsp::CompletionResponse>) -> Vec<lsp::CompletionItem> {
    match response.expect("the server should answer with completions") {
        lsp::CompletionResponse::Array(items) => items,
        lsp::CompletionResponse::List(list) => list.items,
    }
}

fn labels(items: &[lsp::CompletionItem]) -> Vec<&str> {
    let mut labels: Vec<_> = items.iter().map(|item| item.label.as_str()).collect();
    labels.sort_unstable();
    labels
}

fn position(line: u32, character: u32) -> Position {
    Position { line, character }
}

#[tokio::test]
async fn completes_values_after_registering_completion_dynamically() -> Result<()> {
    let mut client = TestClient::start(
        ServerFactory::default(),
        client_capabilities(true),
        settings_with_completion(true),
    )
    .await?;
    let Some(ServerNotification::RegisterCapability(params)) =
        wait_for_notification(&mut client.notifications, is_completion_registration).await
    else {
        panic!("the server should register completion");
    };
    // A client can ignore a completion registration without options, because
    // the protocol defines them for this method. A null `documentSelector`
    // applies the registration to the documents the client syncs.
    let options = params
        .registrations
        .into_iter()
        .find(|registration| registration.id == COMPLETION_REGISTRATION)
        .and_then(|registration| registration.register_options)
        .context("the completion registration should have options")?;
    assert_eq!(
        options.get("documentSelector"),
        Some(&Value::Null),
        "{options}"
    );
    serde_json::from_value::<lsp::CompletionRegistrationOptions>(options)
        .context("the completion registration options should be valid")?;

    client
        .server
        .open_document("const theme = 1;\nconst color = 2;\nthme;\n")
        .await?;
    let items = completion_items(client.complete(uri!("document.js"), position(2, 2)).await?);

    assert_eq!(labels(&items), ["color", "theme"]);
    let theme = items
        .iter()
        .find(|item| item.label == "theme")
        .expect("`theme` should be a candidate");
    assert_eq!(
        theme.text_edit,
        Some(lsp::CompletionTextEdit::Edit(lsp::TextEdit {
            range: Range {
                start: position(2, 0),
                end: position(2, 4),
            },
            new_text: String::from("theme"),
        })),
        "accepting `theme` should replace the whole of `thme`"
    );

    client.shutdown().await
}

#[tokio::test]
async fn completion_is_disabled_by_default() -> Result<()> {
    let mut client = TestClient::start(
        ServerFactory::default(),
        client_capabilities(true),
        WorkspaceSettings::default(),
    )
    .await?;
    wait_for_no_notification(
        &mut client.notifications,
        Duration::from_millis(250),
        is_completion_registration,
    )
    .await;
    client.server.open_document("const theme = 1;\nth").await?;
    assert!(
        client
            .complete(uri!("document.js"), position(1, 2))
            .await?
            .is_none()
    );
    client.shutdown().await
}

#[tokio::test]
async fn completion_registration_follows_the_setting_while_the_server_runs() -> Result<()> {
    let mut client = TestClient::start(
        ServerFactory::default(),
        client_capabilities(true),
        WorkspaceSettings::default(),
    )
    .await?;
    client.server.open_document("const theme = 1;\nth").await?;

    client
        .server
        .load_configuration_with_settings(json!({ "biome": { "completion": true } }))
        .await?;
    wait_for_notification(&mut client.notifications, is_completion_registration).await;
    let items = completion_items(client.complete(uri!("document.js"), position(1, 2)).await?);
    assert_eq!(labels(&items), ["theme"]);

    client
        .server
        .load_configuration_with_settings(json!({ "biome": { "completion": false } }))
        .await?;
    wait_for_notification(&mut client.notifications, is_completion_unregistration).await;
    assert!(
        client
            .complete(uri!("document.js"), position(1, 2))
            .await?
            .is_none()
    );

    client.shutdown().await
}

#[tokio::test]
async fn announces_completion_at_startup_and_answers_while_the_setting_enables_it() -> Result<()> {
    let mut client = TestClient::start(
        ServerFactory::default(),
        client_capabilities(false),
        WorkspaceSettings::default(),
    )
    .await?;
    // A client that can't register completion dynamically learns about it
    // only from the response to `initialize`, before it sends its settings.
    assert!(
        client
            .initialize_result
            .capabilities
            .completion_provider
            .is_some()
    );
    client.server.open_document("const theme = 1;\nth").await?;
    assert!(
        client
            .complete(uri!("document.js"), position(1, 2))
            .await?
            .is_none(),
        "the settings don't enable completion"
    );

    client
        .server
        .load_configuration_with_settings(json!({ "biome": { "completion": true } }))
        .await?;
    let items = completion_items(client.complete(uri!("document.js"), position(1, 2)).await?);
    assert_eq!(labels(&items), ["theme"]);

    client.shutdown().await
}

#[tokio::test]
async fn announces_completion_when_the_client_omits_completion_capabilities() -> Result<()> {
    let client = TestClient::start(
        ServerFactory::default(),
        ClientCapabilities::default(),
        settings_with_completion(true),
    )
    .await?;

    assert!(
        client
            .initialize_result
            .capabilities
            .completion_provider
            .is_some()
    );

    client.shutdown().await
}

#[tokio::test]
async fn completes_from_the_unsaved_content_of_the_document() -> Result<()> {
    let mut client = TestClient::start(
        ServerFactory::default(),
        client_capabilities(true),
        settings_with_completion(true),
    )
    .await?;
    client.server.open_document("const colors = 1;\nco").await?;
    client
        .server
        .change_document(
            1,
            vec![TextDocumentContentChangeEvent {
                range: Some(Range {
                    start: position(0, 6),
                    end: position(0, 12),
                }),
                range_length: None,
                text: String::from("palette"),
            }],
        )
        .await?;

    let items = completion_items(client.complete(uri!("document.js"), position(1, 2)).await?);
    assert_eq!(labels(&items), ["palette"]);

    client.shutdown().await
}

#[tokio::test]
async fn completes_with_linting_formatting_and_assists_disabled() -> Result<()> {
    let fs = MemoryFileSystem::default();
    fs.insert(
        to_utf8_file_path_buf(uri!("biome.json")),
        r#"{
            "linter": { "enabled": false },
            "formatter": { "enabled": false },
            "assist": { "enabled": false }
        }"#,
    );
    let mut client = TestClient::start(
        ServerFactory::new_with_fs(Arc::new(fs)),
        client_capabilities(true),
        settings_with_completion(true),
    )
    .await?;
    client.server.load_configuration().await?;

    client
        .server
        .open_document("const theme = 1;\ntheme;\nth")
        .await?;
    // Go-to-definition, unlike completion, still depends on linting or
    // assists, so it has no answer when the configuration disables them.
    let definition: Option<lsp::GotoDefinitionResponse> = client
        .server
        .request(
            "textDocument/definition",
            "definition",
            lsp::GotoDefinitionParams {
                text_document_position_params: TextDocumentPositionParams {
                    text_document: TextDocumentIdentifier {
                        uri: uri!("document.js"),
                    },
                    position: position(1, 1),
                },
                work_done_progress_params: Default::default(),
                partial_result_params: Default::default(),
            },
        )
        .await?
        .context("definition returned no response")?;
    assert!(definition.is_none(), "the configuration should be loaded");

    let items = completion_items(client.complete(uri!("document.js"), position(2, 2)).await?);
    assert_eq!(labels(&items), ["theme"]);

    client.shutdown().await
}

#[tokio::test]
async fn completes_an_empty_expression_through_the_protocol() -> Result<()> {
    let mut client = TestClient::start(
        ServerFactory::default(),
        client_capabilities(true),
        settings_with_completion(true),
    )
    .await?;
    wait_for_notification(&mut client.notifications, is_completion_registration).await;

    client
        .server
        .open_named_document(
            "import type { Theme } from './theme';\nimport { paint } from './ui';\nconst color = 1;\nfunction pick(color: number) {\n  return \n}\n",
            uri!("document.ts"),
            "typescript",
        )
        .await?;
    let items = completion_items(client.complete(uri!("document.ts"), position(4, 9)).await?);

    assert_eq!(
        labels(&items),
        ["color", "paint", "pick"],
        "the shadowed `color` appears once and the type-only `Theme` not at all"
    );
    for item in &items {
        let Some(lsp::CompletionTextEdit::Edit(edit)) = &item.text_edit else {
            panic!("{} should have a text edit", item.label);
        };
        assert_eq!(
            edit.range,
            Range {
                start: position(4, 9),
                end: position(4, 9),
            },
            "{} should be inserted at the cursor",
            item.label
        );
    }

    client.shutdown().await
}

#[tokio::test]
async fn registers_completion_when_opening_a_configured_standalone_file() -> Result<()> {
    let fs = MemoryFileSystem::default();
    fs.insert(to_utf8_file_path_buf(uri!("standalone/biome.json")), "{}");
    let mut client = TestClient::start_with_root(
        ServerFactory::new_with_fs(Arc::new(fs)),
        client_capabilities(true),
        WorkspaceSettings {
            completion: Some(true),
            require_configuration: Some(true),
            ..WorkspaceSettings::default()
        },
        None,
    )
    .await?;
    wait_for_no_notification(
        &mut client.notifications,
        Duration::from_millis(250),
        is_completion_registration,
    )
    .await;

    let uri = uri!("standalone/document.js");
    client
        .server
        .open_named_document("const theme = 1;\nth", uri.clone(), "javascript")
        .await?;
    wait_for_notification(&mut client.notifications, is_completion_registration)
        .await
        .context("opening a configured project should register completion")?;
    let items = completion_items(client.complete(uri, position(1, 2)).await?);
    assert_eq!(labels(&items), ["theme"]);

    client.shutdown().await
}

#[tokio::test]
async fn stops_completing_when_an_open_document_loses_its_required_configuration() -> Result<()> {
    let fs = Arc::new(MemoryFileSystem::default());
    let config = to_utf8_file_path_buf(uri!("biome.json"));
    fs.insert(config.clone(), "{}");
    let mut client = TestClient::start(
        ServerFactory::new_with_fs(fs.clone()),
        client_capabilities(false),
        WorkspaceSettings {
            completion: Some(true),
            require_configuration: Some(true),
            ..WorkspaceSettings::default()
        },
    )
    .await?;
    client.server.open_document("const theme = 1;\nth").await?;
    let items = completion_items(client.complete(uri!("document.js"), position(1, 2)).await?);
    assert_eq!(labels(&items), ["theme"]);

    fs.remove(&config);
    client
        .server
        .load_configuration_with_settings(json!({
            "biome": { "completion": true, "requireConfiguration": true }
        }))
        .await?;
    assert!(
        client
            .complete(uri!("document.js"), position(1, 2))
            .await?
            .is_none()
    );

    client.shutdown().await
}

#[tokio::test]
async fn answers_nothing_while_a_required_configuration_is_missing() -> Result<()> {
    let mut client = TestClient::start(
        ServerFactory::default(),
        client_capabilities(false),
        WorkspaceSettings {
            completion: Some(true),
            require_configuration: Some(true),
            ..WorkspaceSettings::default()
        },
    )
    .await?;

    client.server.open_document("const theme = 1;\nth").await?;
    assert!(
        client
            .complete(uri!("document.js"), position(1, 2))
            .await?
            .is_none()
    );

    client.shutdown().await
}

#[tokio::test]
async fn completes_references_outside_expressions_through_the_protocol() -> Result<()> {
    let mut client = TestClient::start(
        ServerFactory::default(),
        client_capabilities(true),
        settings_with_completion(true),
    )
    .await?;
    wait_for_notification(&mut client.notifications, is_completion_registration).await;

    client
        .server
        .open_named_document(
            "type Theme = {};\n\
             const colors = 1;\n\
             function isTheme(value: unknown): val is Theme { return true; }\n\
             type Colors = typeof col;\n\
             export { col };\n",
            uri!("document.ts"),
            "typescript",
        )
        .await?;

    for (position, expected, reference) in [
        (position(2, 37), &["value"][..], "a type predicate"),
        (
            position(3, 24),
            &["colors", "isTheme"],
            "`typeof` in a type",
        ),
        (
            position(4, 12),
            &["Colors", "Theme", "colors", "isTheme"],
            "an export specifier",
        ),
    ] {
        let items = completion_items(client.complete(uri!("document.ts"), position).await?);
        assert_eq!(labels(&items), expected, "{reference}");
        for item in &items {
            let Some(lsp::CompletionTextEdit::Edit(edit)) = &item.text_edit else {
                panic!("{} should have a text edit in {reference}", item.label);
            };
            assert_eq!(
                edit.range,
                Range {
                    start: lsp::Position {
                        character: position.character - 3,
                        ..position
                    },
                    end: position,
                },
                "{} should replace the name in {reference}",
                item.label
            );
        }
    }

    client.shutdown().await
}

#[tokio::test]
async fn completes_a_jsx_component_through_the_protocol() -> Result<()> {
    let mut client = TestClient::start(
        ServerFactory::default(),
        client_capabilities(true),
        settings_with_completion(true),
    )
    .await?;
    wait_for_notification(&mut client.notifications, is_completion_registration).await;

    client
        .server
        .open_named_document(
            "import { Palette } from './palette';\n\
             function Panel() { return null; }\n\
             <Palte />;\n",
            uri!("document.tsx"),
            "typescriptreact",
        )
        .await?;
    let items = completion_items(
        client
            .complete(uri!("document.tsx"), position(2, 3))
            .await?,
    );

    assert_eq!(labels(&items), ["Palette", "Panel"]);
    let palette = items
        .iter()
        .find(|item| item.label == "Palette")
        .expect("`Palette` should be a candidate");
    assert_eq!(
        palette.text_edit,
        Some(lsp::CompletionTextEdit::Edit(lsp::TextEdit {
            range: Range {
                start: position(2, 1),
                end: position(2, 6),
            },
            new_text: String::from("Palette"),
        })),
        "accepting `Palette` should replace the whole of `Palte`"
    );

    client.shutdown().await
}

#[tokio::test]
async fn completes_types_through_the_protocol() -> Result<()> {
    let mut client = TestClient::start(
        ServerFactory::default(),
        client_capabilities(true),
        settings_with_completion(true),
    )
    .await?;
    wait_for_notification(&mut client.notifications, is_completion_registration).await;

    client
        .server
        .open_named_document(
            "type Palette = {};\n\
             const palette = 1;\n\
             let theme: Pa;\n\
             let other: \n",
            uri!("document.ts"),
            "typescript",
        )
        .await?;

    for (start, end, reference) in [
        (position(2, 11), position(2, 13), "a name in a type"),
        (position(3, 11), position(3, 11), "an empty type position"),
    ] {
        let items = completion_items(client.complete(uri!("document.ts"), end).await?);
        assert_eq!(labels(&items), ["Palette"], "{reference}");
        assert_eq!(
            items[0].text_edit,
            Some(lsp::CompletionTextEdit::Edit(lsp::TextEdit {
                range: Range { start, end },
                new_text: String::from("Palette"),
            })),
            "{reference}"
        );
    }

    client.shutdown().await
}
