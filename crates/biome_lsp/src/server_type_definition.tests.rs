use crate::WorkspaceSettings;
use crate::server_test_utils::*;
use anyhow::{Context, Result};
use biome_fs::MemoryFileSystem;
use serde_json::{Value, json};
use std::str::FromStr;
use std::sync::Arc;
use tokio::time::Duration;
use tower_lsp_server::ls_types::{
    self as lsp, ClientCapabilities, GotoCapability, Position, Range,
    TextDocumentClientCapabilities, TextDocumentIdentifier, TextDocumentPositionParams,
};

const TYPE_DEFINITION_REGISTRATION: &str = "biome_type_definition";

/// A value annotated with an alias of another type. Type-definition on the
/// use of `colors` on line 3 selects `Palette` on line 1, and from there
/// `Theme` on line 0.
const PALETTE: &str = "type Theme = { dark: boolean };\ntype Palette = Theme;\nconst colors: Palette = { dark: true };\ncolors;\n";

fn settings_with_type_definition(enabled: bool) -> WorkspaceSettings {
    WorkspaceSettings {
        type_definition: Some(enabled),
        ..WorkspaceSettings::default()
    }
}

/// Returns the capabilities of a client that can register type-definition
/// dynamically, or only accepts the capabilities announced in the response to
/// `initialize`.
fn client_capabilities(dynamic_registration: bool) -> ClientCapabilities {
    ClientCapabilities {
        text_document: Some(TextDocumentClientCapabilities {
            type_definition: Some(GotoCapability {
                dynamic_registration: Some(dynamic_registration),
                link_support: None,
            }),
            ..TextDocumentClientCapabilities::default()
        }),
        ..ClientCapabilities::default()
    }
}

fn is_type_definition_registration(notification: &ServerNotification) -> bool {
    match notification {
        ServerNotification::RegisterCapability(params) => params
            .registrations
            .iter()
            .any(|registration| registration.id == TYPE_DEFINITION_REGISTRATION),
        _ => false,
    }
}

fn is_type_definition_unregistration(notification: &ServerNotification) -> bool {
    match notification {
        ServerNotification::UnregisterCapability(params) => params
            .unregisterations
            .iter()
            .any(|unregistration| unregistration.id == TYPE_DEFINITION_REGISTRATION),
        _ => false,
    }
}

impl TestClient {
    async fn type_definition(
        &mut self,
        uri: lsp::Uri,
        position: Position,
    ) -> Result<Option<lsp::GotoDefinitionResponse>> {
        self.server
            .request(
                "textDocument/typeDefinition",
                "type_definition",
                lsp::GotoDefinitionParams {
                    text_document_position_params: TextDocumentPositionParams {
                        text_document: TextDocumentIdentifier { uri },
                        position,
                    },
                    work_done_progress_params: Default::default(),
                    partial_result_params: Default::default(),
                },
            )
            .await?
            .context("type_definition returned no response")
    }
}

fn position(line: u32, character: u32) -> Position {
    Position { line, character }
}

fn range(line: u32, start: u32, end: u32) -> Range {
    Range {
        start: position(line, start),
        end: position(line, end),
    }
}

/// Returns the only location of `response`.
fn location(response: Option<lsp::GotoDefinitionResponse>) -> lsp::Location {
    match response.expect("the server should answer with a location") {
        lsp::GotoDefinitionResponse::Scalar(location) => location,
        response => panic!("expected a single location, got {response:?}"),
    }
}

#[tokio::test]
async fn follows_the_written_type_after_registering_type_definition_dynamically() -> Result<()> {
    let mut client = TestClient::start(
        ServerFactory::default(),
        client_capabilities(true),
        settings_with_type_definition(true),
    )
    .await?;
    let Some(ServerNotification::RegisterCapability(params)) =
        wait_for_notification(&mut client.notifications, is_type_definition_registration).await
    else {
        panic!("the server should register type-definition");
    };
    // A null `documentSelector` applies the registration to the documents the
    // client syncs.
    let options = params
        .registrations
        .into_iter()
        .find(|registration| registration.id == TYPE_DEFINITION_REGISTRATION)
        .and_then(|registration| registration.register_options)
        .context("the type-definition registration should have options")?;
    assert_eq!(
        options.get("documentSelector"),
        Some(&Value::Null),
        "{options}"
    );

    client
        .server
        .open_named_document(PALETTE, uri!("document.ts"), "typescript")
        .await?;

    let palette = location(
        client
            .type_definition(uri!("document.ts"), position(3, 2))
            .await?,
    );
    assert_eq!(
        palette,
        lsp::Location {
            uri: uri!("document.ts"),
            range: range(1, 5, 12),
        },
        "the use of `colors` should select `Palette`"
    );
    assert_eq!(
        location(
            client
                .type_definition(uri!("document.ts"), palette.range.start)
                .await?
        ),
        lsp::Location {
            uri: uri!("document.ts"),
            range: range(0, 5, 10),
        },
        "`Palette` should select `Theme`, the type it stands for"
    );

    client.shutdown().await
}

#[tokio::test]
async fn type_definition_is_disabled_by_default() -> Result<()> {
    let mut client = TestClient::start(
        ServerFactory::default(),
        client_capabilities(true),
        WorkspaceSettings::default(),
    )
    .await?;
    wait_for_no_notification(
        &mut client.notifications,
        Duration::from_millis(250),
        is_type_definition_registration,
    )
    .await;
    client
        .server
        .open_named_document(PALETTE, uri!("document.ts"), "typescript")
        .await?;
    assert!(
        client
            .type_definition(uri!("document.ts"), position(3, 2))
            .await?
            .is_none()
    );

    client.shutdown().await
}

#[tokio::test]
async fn type_definition_registration_follows_the_setting_while_the_server_runs() -> Result<()> {
    let mut client = TestClient::start(
        ServerFactory::default(),
        client_capabilities(true),
        WorkspaceSettings::default(),
    )
    .await?;
    client
        .server
        .open_named_document(PALETTE, uri!("document.ts"), "typescript")
        .await?;

    client
        .server
        .load_configuration_with_settings(json!({ "biome": { "typeDefinition": true } }))
        .await?;
    wait_for_notification(&mut client.notifications, is_type_definition_registration).await;
    assert!(
        client
            .type_definition(uri!("document.ts"), position(3, 2))
            .await?
            .is_some()
    );

    client
        .server
        .load_configuration_with_settings(json!({ "biome": { "typeDefinition": false } }))
        .await?;
    wait_for_notification(&mut client.notifications, is_type_definition_unregistration).await;
    assert!(
        client
            .type_definition(uri!("document.ts"), position(3, 2))
            .await?
            .is_none()
    );

    client.shutdown().await
}

#[tokio::test]
async fn announces_type_definition_at_startup_and_answers_while_the_setting_enables_it()
-> Result<()> {
    let mut client = TestClient::start(
        ServerFactory::default(),
        client_capabilities(false),
        WorkspaceSettings::default(),
    )
    .await?;
    // A client that can't register type-definition dynamically learns about
    // it only from the response to `initialize`, before it sends its
    // settings.
    assert!(
        client
            .initialize_result
            .capabilities
            .type_definition_provider
            .is_some()
    );
    client
        .server
        .open_named_document(PALETTE, uri!("document.ts"), "typescript")
        .await?;
    assert!(
        client
            .type_definition(uri!("document.ts"), position(3, 2))
            .await?
            .is_none(),
        "the settings don't enable type-definition"
    );

    client
        .server
        .load_configuration_with_settings(json!({ "biome": { "typeDefinition": true } }))
        .await?;
    assert!(
        client
            .type_definition(uri!("document.ts"), position(3, 2))
            .await?
            .is_some()
    );

    client.shutdown().await
}

#[tokio::test]
async fn follows_the_written_type_with_linting_formatting_and_assists_disabled() -> Result<()> {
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
        settings_with_type_definition(true),
    )
    .await?;
    client.server.load_configuration().await?;

    client
        .server
        .open_named_document(PALETTE, uri!("document.ts"), "typescript")
        .await?;

    assert_eq!(
        location(
            client
                .type_definition(uri!("document.ts"), position(3, 2))
                .await?
        ),
        lsp::Location {
            uri: uri!("document.ts"),
            range: range(1, 5, 12),
        }
    );

    client.shutdown().await
}

#[tokio::test]
async fn follows_an_imported_type_in_the_project_the_setting_scans() -> Result<()> {
    let source = "import type { Palette } from './theme';\nconst colors: Palette = { dark: true };\ncolors;\n";
    let fs = MemoryFileSystem::default();
    fs.insert(
        to_utf8_file_path_buf(uri!("theme.ts")),
        "export type Palette = { dark: boolean };\n",
    );
    fs.insert(to_utf8_file_path_buf(uri!("document.ts")), source);
    let mut client = TestClient::start(
        ServerFactory::new_with_fs(Arc::new(fs)),
        client_capabilities(true),
        settings_with_type_definition(true),
    )
    .await?;
    client.server.load_configuration().await?;

    client
        .server
        .open_named_document(source, uri!("document.ts"), "typescript")
        .await?;

    let palette = location(
        client
            .type_definition(uri!("document.ts"), position(2, 2))
            .await?,
    );
    assert_eq!(
        palette.uri.to_file_path(),
        uri!("theme.ts").to_file_path(),
        "{palette:?}"
    );
    assert_eq!(palette.range, range(0, 12, 19));

    client.shutdown().await
}
