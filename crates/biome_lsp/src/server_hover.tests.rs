use crate::WorkspaceSettings;
use crate::server_test_utils::*;
use anyhow::{Context, Result};
use biome_fs::MemoryFileSystem;
use serde_json::{Value, json};
use std::str::FromStr;
use std::sync::Arc;
use tokio::time::Duration;
use tower_lsp_server::ls_types::{
    self as lsp, ClientCapabilities, HoverClientCapabilities, MarkupKind, Position, Range,
    TextDocumentClientCapabilities, TextDocumentIdentifier, TextDocumentPositionParams,
};

const HOVER_REGISTRATION: &str = "biome_hover";

fn settings_with_hover(enabled: bool) -> WorkspaceSettings {
    WorkspaceSettings {
        hover: Some(enabled),
        ..WorkspaceSettings::default()
    }
}

/// Returns the capabilities of a client that can register hover dynamically,
/// or only accepts the capabilities announced in the response to
/// `initialize`, and that renders the hover content formats in
/// `content_format`.
fn client_capabilities(
    dynamic_registration: bool,
    content_format: Vec<MarkupKind>,
) -> ClientCapabilities {
    ClientCapabilities {
        text_document: Some(TextDocumentClientCapabilities {
            hover: Some(HoverClientCapabilities {
                dynamic_registration: Some(dynamic_registration),
                content_format: Some(content_format),
            }),
            ..TextDocumentClientCapabilities::default()
        }),
        ..ClientCapabilities::default()
    }
}

fn is_hover_registration(notification: &ServerNotification) -> bool {
    match notification {
        ServerNotification::RegisterCapability(params) => params
            .registrations
            .iter()
            .any(|registration| registration.id == HOVER_REGISTRATION),
        _ => false,
    }
}

fn is_hover_unregistration(notification: &ServerNotification) -> bool {
    match notification {
        ServerNotification::UnregisterCapability(params) => params
            .unregisterations
            .iter()
            .any(|unregistration| unregistration.id == HOVER_REGISTRATION),
        _ => false,
    }
}

impl TestClient {
    async fn hover(&mut self, uri: lsp::Uri, position: Position) -> Result<Option<lsp::Hover>> {
        self.server
            .request(
                "textDocument/hover",
                "hover",
                lsp::HoverParams {
                    text_document_position_params: TextDocumentPositionParams {
                        text_document: TextDocumentIdentifier { uri },
                        position,
                    },
                    work_done_progress_params: Default::default(),
                },
            )
            .await?
            .context("hover returned no response")
    }
}

fn position(line: u32, character: u32) -> Position {
    Position { line, character }
}

/// Returns the kind and the text of the content of `hover`.
fn content(hover: Option<lsp::Hover>) -> (MarkupKind, String) {
    match hover
        .expect("the server should answer with a hover")
        .contents
    {
        lsp::HoverContents::Markup(markup) => (markup.kind, markup.value),
        contents => panic!("expected markup content, got {contents:?}"),
    }
}

#[tokio::test]
async fn hovers_after_registering_hover_dynamically() -> Result<()> {
    let mut client = TestClient::start(
        ServerFactory::default(),
        client_capabilities(true, vec![MarkupKind::Markdown, MarkupKind::PlainText]),
        settings_with_hover(true),
    )
    .await?;
    let Some(ServerNotification::RegisterCapability(params)) =
        wait_for_notification(&mut client.notifications, is_hover_registration).await
    else {
        panic!("the server should register hover");
    };
    // A null `documentSelector` applies the registration to the documents the
    // client syncs.
    let options = params
        .registrations
        .into_iter()
        .find(|registration| registration.id == HOVER_REGISTRATION)
        .and_then(|registration| registration.register_options)
        .context("the hover registration should have options")?;
    assert_eq!(
        options.get("documentSelector"),
        Some(&Value::Null),
        "{options}"
    );

    client
        .server
        .open_named_document(
            "/** Paints a color. */\nfunction paint(color: string) {}\npaint('red');\n",
            uri!("document.ts"),
            "typescript",
        )
        .await?;
    let hover = client.hover(uri!("document.ts"), position(2, 2)).await?;

    assert_eq!(
        hover.as_ref().and_then(|hover| hover.range),
        Some(Range {
            start: position(2, 0),
            end: position(2, 5),
        }),
        "the hover should cover `paint`"
    );
    assert_eq!(
        content(hover),
        (
            MarkupKind::Markdown,
            String::from("```ts\nfunction paint(color: string)\n```\n\nPaints a color.")
        )
    );

    client.shutdown().await
}

#[tokio::test]
async fn hover_is_disabled_by_default() -> Result<()> {
    let mut client = TestClient::start(
        ServerFactory::default(),
        client_capabilities(true, vec![MarkupKind::Markdown]),
        WorkspaceSettings::default(),
    )
    .await?;
    wait_for_no_notification(
        &mut client.notifications,
        Duration::from_millis(250),
        is_hover_registration,
    )
    .await;
    client
        .server
        .open_document("const size = 1;\nsize;")
        .await?;
    assert!(
        client
            .hover(uri!("document.js"), position(1, 2))
            .await?
            .is_none()
    );

    client.shutdown().await
}

#[tokio::test]
async fn hover_registration_follows_the_setting_while_the_server_runs() -> Result<()> {
    let mut client = TestClient::start(
        ServerFactory::default(),
        client_capabilities(true, vec![MarkupKind::Markdown]),
        WorkspaceSettings::default(),
    )
    .await?;
    client
        .server
        .open_document("const size = 1;\nsize;")
        .await?;

    client
        .server
        .load_configuration_with_settings(json!({ "biome": { "hover": true } }))
        .await?;
    wait_for_notification(&mut client.notifications, is_hover_registration).await;
    assert_eq!(
        content(client.hover(uri!("document.js"), position(1, 2)).await?),
        (
            MarkupKind::Markdown,
            String::from("```jsx\nconst size\n```")
        )
    );

    client
        .server
        .load_configuration_with_settings(json!({ "biome": { "hover": false } }))
        .await?;
    wait_for_notification(&mut client.notifications, is_hover_unregistration).await;
    assert!(
        client
            .hover(uri!("document.js"), position(1, 2))
            .await?
            .is_none()
    );

    client.shutdown().await
}

#[tokio::test]
async fn announces_hover_at_startup_and_answers_while_the_setting_enables_it() -> Result<()> {
    let mut client = TestClient::start(
        ServerFactory::default(),
        client_capabilities(false, vec![MarkupKind::Markdown]),
        WorkspaceSettings::default(),
    )
    .await?;
    // A client that can't register hover dynamically learns about it only
    // from the response to `initialize`, before it sends its settings.
    assert!(
        client
            .initialize_result
            .capabilities
            .hover_provider
            .is_some()
    );
    client
        .server
        .open_document("const size = 1;\nsize;")
        .await?;
    assert!(
        client
            .hover(uri!("document.js"), position(1, 2))
            .await?
            .is_none(),
        "the settings don't enable hover"
    );

    client
        .server
        .load_configuration_with_settings(json!({ "biome": { "hover": true } }))
        .await?;
    assert!(
        client
            .hover(uri!("document.js"), position(1, 2))
            .await?
            .is_some()
    );

    client.shutdown().await
}

#[tokio::test]
async fn describes_in_plaintext_for_a_client_without_markdown() -> Result<()> {
    let mut client = TestClient::start(
        ServerFactory::default(),
        client_capabilities(true, vec![MarkupKind::PlainText]),
        settings_with_hover(true),
    )
    .await?;
    wait_for_notification(&mut client.notifications, is_hover_registration).await;

    client
        .server
        .open_named_document(
            "/** The color scheme. */\nconst theme: 'light' | 'dark' = 'light';\ntheme;\n",
            uri!("document.ts"),
            "typescript",
        )
        .await?;

    assert_eq!(
        content(client.hover(uri!("document.ts"), position(2, 2)).await?),
        (
            MarkupKind::PlainText,
            String::from("const theme: 'light' | 'dark'\n\nThe color scheme.")
        )
    );

    client.shutdown().await
}

#[tokio::test]
async fn hovers_with_linting_formatting_and_assists_disabled() -> Result<()> {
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
        client_capabilities(true, vec![MarkupKind::Markdown]),
        settings_with_hover(true),
    )
    .await?;
    client.server.load_configuration().await?;

    client
        .server
        .open_document("function paint(color) {}\npaint('red');")
        .await?;

    assert_eq!(
        content(client.hover(uri!("document.js"), position(1, 2)).await?),
        (
            MarkupKind::Markdown,
            String::from("```jsx\nfunction paint(color)\n```")
        )
    );

    client.shutdown().await
}
