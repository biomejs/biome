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

fn file_url(uri: lsp::Uri) -> url::Url {
    url::Url::from_file_path(to_utf8_file_path_buf(uri))
        .expect("the test URI should contain a file path")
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

/// A documented value annotated with an alias of another type. Its use is on
/// line 4, and `Palette` is declared on line 1.
const PALETTE: &str = "type Theme = { dark: boolean };\ntype Palette = Theme;\n/** The colors in use. */\nconst colors: Palette = { dark: true };\ncolors;\n";

#[tokio::test]
async fn links_the_written_type_without_enabling_type_definition() -> Result<()> {
    let mut client = TestClient::start(
        ServerFactory::default(),
        client_capabilities(true, vec![MarkupKind::Markdown]),
        settings_with_hover(true),
    )
    .await?;
    wait_for_notification(&mut client.notifications, is_hover_registration).await;

    client
        .server
        .open_named_document(PALETTE, uri!("document.ts"), "typescript")
        .await?;

    // The link selects `Palette` at line 2, column 6 counted from 1, and
    // doesn't name `Theme`, the type `Palette` stands for.
    assert_eq!(
        content(client.hover(uri!("document.ts"), position(4, 2)).await?),
        (
            MarkupKind::Markdown,
            format!(
                "```ts\nconst colors: Palette\n```\n\nType: [Palette]({}#L2,6)\n\nThe colors in use.",
                uri!("document.ts").as_str()
            )
        )
    );

    client.shutdown().await
}

#[tokio::test]
async fn keeps_the_written_type_without_a_link_in_plaintext() -> Result<()> {
    let mut client = TestClient::start(
        ServerFactory::default(),
        client_capabilities(true, vec![MarkupKind::PlainText]),
        settings_with_hover(true),
    )
    .await?;
    wait_for_notification(&mut client.notifications, is_hover_registration).await;

    client
        .server
        .open_named_document(PALETTE, uri!("document.ts"), "typescript")
        .await?;

    assert_eq!(
        content(client.hover(uri!("document.ts"), position(4, 2)).await?),
        (
            MarkupKind::PlainText,
            String::from("const colors: Palette\n\nThe colors in use.")
        )
    );

    client.shutdown().await
}

#[tokio::test]
async fn links_an_imported_type_when_only_hover_is_enabled() -> Result<()> {
    let source = "import type { Palette } from './theme';\nconst colors: Palette = { dark: true };\ncolors;\n";
    let fs = MemoryFileSystem::default();
    fs.insert(
        to_utf8_file_path_buf(uri!("theme.ts")),
        "export type Palette = { dark: boolean };\n",
    );
    fs.insert(to_utf8_file_path_buf(uri!("document.ts")), source);
    let mut client = TestClient::start(
        ServerFactory::new_with_fs(Arc::new(fs)),
        client_capabilities(true, vec![MarkupKind::Markdown]),
        settings_with_hover(true),
    )
    .await?;
    client.server.load_configuration().await?;

    client
        .server
        .open_named_document(source, uri!("document.ts"), "typescript")
        .await?;

    assert_eq!(
        content(client.hover(uri!("document.ts"), position(2, 2)).await?),
        (
            MarkupKind::Markdown,
            format!(
                "```ts\nconst colors: Palette\n```\n\nType: [Palette]({}#L1,13)",
                file_url(uri!("theme.ts"))
            )
        )
    );

    client.shutdown().await
}

#[tokio::test]
async fn links_a_type_from_a_package_without_type_declarations() -> Result<()> {
    let source =
        "import { Canvas } from 'plain-pkg';\nconst canvas: Canvas = new Canvas();\ncanvas;\n";
    let fs = MemoryFileSystem::default();
    fs.insert(
        to_utf8_file_path_buf(uri!("node_modules/plain-pkg/package.json")),
        r#"{ "name": "plain-pkg", "main": "index.js" }"#,
    );
    // The workspace doesn't index the runtime file of a package, so the
    // destination of the link is read from disk.
    fs.insert(
        to_utf8_file_path_buf(uri!("node_modules/plain-pkg/index.js")),
        "export class Canvas {}\n",
    );
    fs.insert(to_utf8_file_path_buf(uri!("document.ts")), source);
    let mut client = TestClient::start(
        ServerFactory::new_with_fs(Arc::new(fs)),
        client_capabilities(true, vec![MarkupKind::Markdown]),
        settings_with_hover(true),
    )
    .await?;
    client.server.load_configuration().await?;

    client
        .server
        .open_named_document(source, uri!("document.ts"), "typescript")
        .await?;

    assert_eq!(
        content(client.hover(uri!("document.ts"), position(2, 2)).await?),
        (
            MarkupKind::Markdown,
            format!(
                "```ts\nconst canvas: Canvas\n```\n\nType: [Canvas]({}#L1,14)",
                uri!("node_modules/plain-pkg/index.js").as_str()
            )
        )
    );

    client.shutdown().await
}

#[tokio::test]
async fn escapes_the_markdown_of_the_type_link() -> Result<()> {
    let mut client = TestClient::start(
        ServerFactory::default(),
        client_capabilities(true, vec![MarkupKind::Markdown]),
        settings_with_hover(true),
    )
    .await?;
    wait_for_notification(&mut client.notifications, is_hover_registration).await;

    // Unescaped, `__Palette__` renders as a bold `Palette`, and the
    // parentheses of the folder end the link early.
    client
        .server
        .open_named_document(
            "type __Palette__ = { dark: boolean };\nconst colors: __Palette__ = { dark: true };\ncolors;\n",
            uri!("(app)/document.ts"),
            "typescript",
        )
        .await?;

    let (_, value) = content(
        client
            .hover(uri!("(app)/document.ts"), position(2, 2))
            .await?,
    );
    let link = value
        .lines()
        .find(|line| line.starts_with("Type: "))
        .context("the hover should link the written type")?;
    assert_eq!(
        link,
        format!(
            "Type: [\\_\\_Palette\\_\\_]({}#L1,6)",
            uri!("(app)/document.ts")
                .as_str()
                .replace('(', "%28")
                .replace(')', "%29")
        )
    );

    client.shutdown().await
}

#[tokio::test]
async fn labels_the_type_link_with_the_written_name() -> Result<()> {
    let source = "import type { Palette } from './theme';\nconst colors: Palette = { dark: true };\ncolors;\n";
    let fs = MemoryFileSystem::default();
    fs.insert(
        to_utf8_file_path_buf(uri!("theme.ts")),
        "type Theme = { dark: boolean };\nexport type { Theme as Palette };\n",
    );
    fs.insert(to_utf8_file_path_buf(uri!("document.ts")), source);
    let mut client = TestClient::start(
        ServerFactory::new_with_fs(Arc::new(fs)),
        client_capabilities(true, vec![MarkupKind::Markdown]),
        settings_with_hover(true),
    )
    .await?;
    client.server.load_configuration().await?;

    client
        .server
        .open_named_document(source, uri!("document.ts"), "typescript")
        .await?;

    // The link opens `Theme`, the declaration exported as `Palette`.
    assert_eq!(
        content(client.hover(uri!("document.ts"), position(2, 2)).await?),
        (
            MarkupKind::Markdown,
            format!(
                "```ts\nconst colors: Palette\n```\n\nType: [Palette]({}#L1,6)",
                file_url(uri!("theme.ts"))
            )
        )
    );

    client.shutdown().await
}

#[tokio::test]
async fn describes_the_declaration_that_an_import_names() -> Result<()> {
    let source = "import type { Palette as P } from './theme';\nlet colors: P;\n";
    let theme = "/** The palette in use. */\nexport type Palette = Theme;\nexport type Theme = { dark: boolean };\n";
    for (content_format, expected) in [
        (
            MarkupKind::Markdown,
            format!(
                "```ts\ntype Palette = Theme\n```\n\nDeclared in: [theme\\.ts]({}#L2,13)\n\nThe palette in use.",
                file_url(uri!("theme.ts"))
            ),
        ),
        (
            MarkupKind::PlainText,
            String::from("type Palette = Theme\n\nThe palette in use."),
        ),
    ] {
        let fs = MemoryFileSystem::default();
        fs.insert(to_utf8_file_path_buf(uri!("theme.ts")), theme);
        fs.insert(to_utf8_file_path_buf(uri!("document.ts")), source);
        let mut client = TestClient::start(
            ServerFactory::new_with_fs(Arc::new(fs)),
            client_capabilities(true, vec![content_format.clone()]),
            settings_with_hover(true),
        )
        .await?;
        client.server.load_configuration().await?;
        client
            .server
            .open_named_document(source, uri!("document.ts"), "typescript")
            .await?;

        // `P` in the import and `P` in the annotation describe the same
        // declaration.
        for position in [position(0, 25), position(1, 12)] {
            assert_eq!(
                content(client.hover(uri!("document.ts"), position).await?),
                (content_format.clone(), expected.clone()),
                "{position:?}"
            );
        }

        client.shutdown().await?;
    }
    Ok(())
}
