use crate::WorkspaceSettings;
use crate::capabilities::DEFAULT_CODE_ACTION_CAPABILITIES;
use crate::server_test_utils::*;
use anyhow::{Context, Result};
use biome_analyze::RuleCategories;
use biome_configuration::analyzer::RuleSelector;
use biome_configuration::analyzer::assist::AssistConfiguration;
use biome_configuration::{Configuration, FormatterConfiguration, LinterConfiguration};
use biome_diagnostics::PrintDescription;
use biome_fs::{BiomePath, MemoryFileSystem, TemporaryFs};
use biome_service::workspace::{
    ClientId, FeatureName, FeaturesBuilder, FileContent, FileExistsParams, GetFileContentParams,
    GetModuleGraphParams, GetModuleGraphResult, GetSyntaxTreeParams, GetSyntaxTreeResult,
    IgnoreKind, OpenFileParams, OpenFileResult, OpenProjectParams, OpenProjectResult,
    PathIsIgnoredParams, PullDiagnosticsParams, PullDiagnosticsResult, ScanKind, ScanProjectParams,
    ScanProjectResult, SupportsFeatureParams,
};
use biome_service::{Watcher, WatcherOptions, Workspace};
use futures::channel::mpsc::channel;
use serde_json::from_value;
use std::collections::{BTreeMap, HashMap};
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;
use tokio::task::spawn_blocking;
use tokio::time::sleep;
use tower_lsp_server::ls_types::{
    self as lsp, ClientCapabilities, CodeAction, CodeActionCapabilityResolveSupport,
    CodeActionClientCapabilities, CodeActionContext, CodeActionKind, CodeActionOrCommand,
    CodeActionParams, CodeActionResponse, CodeDescription, Diagnostic,
    DiagnosticRelatedInformation, DiagnosticSeverity, DidChangeConfigurationParams,
    DidChangeTextDocumentParams, DidChangeWorkspaceFoldersParams, DidCloseTextDocumentParams,
    DidOpenTextDocumentParams, DidSaveTextDocumentParams, DocumentFormattingParams,
    DocumentRangeFormattingParams, FormattingOptions, InitializeParams, InitializeResult, Location,
    MessageType, NumberOrString, PartialResultParams, Position, PublishDiagnosticsParams, Range,
    ShowMessageParams, TextDocumentClientCapabilities, TextDocumentContentChangeEvent,
    TextDocumentIdentifier, TextDocumentItem, TextEdit, Uri, VersionedTextDocumentIdentifier,
    WorkDoneProgressParams, WorkspaceEdit, WorkspaceFolder, WorkspaceFoldersChangeEvent,
};

#[test]
fn catches_regular_panics_as_panic_errors() {
    let result: std::result::Result<
        std::result::Result<(), salsa::Cancelled>,
        biome_diagnostics::panic::PanicError,
    > = super::catch_lsp_operation(|| panic!("boom"));

    let error = result.expect_err("regular panic should be caught as a panic error");
    assert!(error.info.contains("boom"), "{error:?}");
}

fn fixable_diagnostic(line: u32) -> Result<lsp::Diagnostic> {
    Ok(lsp::Diagnostic {
        range: Range {
            start: Position { line, character: 3 },
            end: Position {
                line,
                character: 11,
            },
        },
        severity: Some(lsp::DiagnosticSeverity::ERROR),
        code: Some(lsp::NumberOrString::String(String::from(
            "lint/suspicious/noCompareNegZero",
        ))),
        code_description: None,
        source: Some(String::from("biome")),
        message: String::from("Do not use the === operator to compare against -0."),
        related_information: None,
        tags: None,
        data: None,
    })
}

#[tokio::test]
async fn basic_lifecycle() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

fn create_document_content_change_event() -> Vec<TextDocumentContentChangeEvent> {
    vec![
        TextDocumentContentChangeEvent {
            range: Some(Range {
                start: Position {
                    line: 2,
                    character: 6,
                },
                end: Position {
                    line: 2,
                    character: 10,
                },
            }),
            range_length: None,
            text: String::from("statement"),
        },
        TextDocumentContentChangeEvent {
            range: Some(Range {
                start: Position {
                    line: 1,
                    character: 7,
                },
                end: Position {
                    line: 1,
                    character: 11,
                },
            }),
            range_length: None,
            text: String::from("statement"),
        },
        TextDocumentContentChangeEvent {
            range: Some(Range {
                start: Position {
                    line: 0,
                    character: 6,
                },
                end: Position {
                    line: 0,
                    character: 10,
                },
            }),
            range_length: None,
            text: String::from("statement"),
        },
    ]
}

fn full_document_change(text: impl Into<String>) -> Vec<TextDocumentContentChangeEvent> {
    vec![TextDocumentContentChangeEvent {
        range: None,
        range_length: None,
        text: text.into(),
    }]
}

const EXPECTED_CST: &str = "0: JS_MODULE@0..57
  0: (empty)
  1: (empty)
  2: JS_DIRECTIVE_LIST@0..0
  3: JS_MODULE_ITEM_LIST@0..57
    0: JS_EXPRESSION_STATEMENT@0..18
      0: JS_CALL_EXPRESSION@0..17
        0: JS_IDENTIFIER_EXPRESSION@0..15
          0: JS_REFERENCE_IDENTIFIER@0..15
            0: IDENT@0..15 \"first_statement\" [] []
        1: (empty)
        2: (empty)
        3: JS_CALL_ARGUMENTS@15..17
          0: L_PAREN@15..16 \"(\" [] []
          1: JS_CALL_ARGUMENT_LIST@16..16
          2: R_PAREN@16..17 \")\" [] []
      1: SEMICOLON@17..18 \";\" [] []
    1: JS_EXPRESSION_STATEMENT@18..38
      0: JS_CALL_EXPRESSION@18..37
        0: JS_IDENTIFIER_EXPRESSION@18..35
          0: JS_REFERENCE_IDENTIFIER@18..35
            0: IDENT@18..35 \"second_statement\" [Newline(\"\\n\")] []
        1: (empty)
        2: (empty)
        3: JS_CALL_ARGUMENTS@35..37
          0: L_PAREN@35..36 \"(\" [] []
          1: JS_CALL_ARGUMENT_LIST@36..36
          2: R_PAREN@36..37 \")\" [] []
      1: SEMICOLON@37..38 \";\" [] []
    2: JS_EXPRESSION_STATEMENT@38..57
      0: JS_CALL_EXPRESSION@38..56
        0: JS_IDENTIFIER_EXPRESSION@38..54
          0: JS_REFERENCE_IDENTIFIER@38..54
            0: IDENT@38..54 \"third_statement\" [Newline(\"\\n\")] []
        1: (empty)
        2: (empty)
        3: JS_CALL_ARGUMENTS@54..56
          0: L_PAREN@54..55 \"(\" [] []
          1: JS_CALL_ARGUMENT_LIST@55..55
          2: R_PAREN@55..56 \")\" [] []
      1: SEMICOLON@56..57 \";\" [] []
  4: EOF@57..57 \"\" [] []
";

#[tokio::test]
async fn document_lifecycle() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server
        .open_document("first_line();\nsecond_line();\nthird_line();")
        .await?;

    server
        .change_document(1, create_document_content_change_event())
        .await?;

    // `open_project()` will return an existing key if called with a path
    // for an existing project.
    let OpenProjectResult { project_key } = server
        .request(
            "biome/open_project",
            "open_project",
            OpenProjectParams {
                path: BiomePath::new(""),
                open_uninitialized: true,
            },
        )
        .await?
        .expect("open_project returned an error");

    let res: GetSyntaxTreeResult = server
        .request(
            "biome/get_syntax_tree",
            "get_syntax_tree",
            GetSyntaxTreeParams {
                project_key,
                path: BiomePath::from_platform_path(uri!("document.js").to_file_path().unwrap())
                    .unwrap(),
            },
        )
        .await?
        .expect("get_syntax_tree returned None");

    assert_eq!(res.cst, EXPECTED_CST);

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn lifecycle_with_multiple_connections() -> Result<()> {
    let factory = ServerFactory::default();

    // First connection:
    {
        let (service, client) = factory.create().into_inner();
        let (stream, sink) = client.split();
        let mut server = Server::new(service);

        let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
        let reader = tokio::spawn(client_handler(stream, sink, sender));

        server.initialize().await?;
        server.initialized().await?;

        server
            .open_document("first_line();\nsecond_line();\nthird_line();")
            .await?;

        server
            .change_document(1, create_document_content_change_event())
            .await?;

        // `open_project()` will return an existing key if called with a path
        // for an existing project.
        let OpenProjectResult { project_key } = server
            .request(
                "biome/open_project",
                "open_project",
                OpenProjectParams {
                    path: BiomePath::new(""),
                    open_uninitialized: true,
                },
            )
            .await?
            .expect("open_project returned an error");

        let res: GetSyntaxTreeResult = server
            .request(
                "biome/get_syntax_tree",
                "get_syntax_tree",
                GetSyntaxTreeParams {
                    project_key,
                    path: BiomePath::from_platform_path(
                        uri!("document.js").to_file_path().unwrap(),
                    )
                    .unwrap(),
                },
            )
            .await?
            .expect("get_syntax_tree returned None");

        assert_eq!(res.cst, EXPECTED_CST);

        server.shutdown().await?;
        reader.abort();
    }

    // Second connection: the first one disconnected without closing its
    // document, so the document was closed for it.
    {
        let (service, client) = factory.create().into_inner();
        let (stream, sink) = client.split();
        let mut server = Server::new(service);

        let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
        let reader = tokio::spawn(client_handler(stream, sink, sender));

        server.initialize().await?;
        server.initialized().await?;

        // `open_project()` will return an existing key if called with a path
        // for an existing project.
        let OpenProjectResult { project_key } = server
            .request(
                "biome/open_project",
                "open_project",
                OpenProjectParams {
                    path: BiomePath::new(""),
                    open_uninitialized: true,
                },
            )
            .await?
            .expect("open_project returned an error");

        let result = server
            .request::<_, GetSyntaxTreeResult>(
                "biome/get_syntax_tree",
                "get_syntax_tree",
                GetSyntaxTreeParams {
                    project_key,
                    path: BiomePath::from_platform_path(
                        uri!("document.js").to_file_path().unwrap(),
                    )
                    .unwrap(),
                },
            )
            .await;

        assert!(result.is_err(), "the document was closed: {result:?}");

        server.shutdown().await?;
        reader.abort();
    }

    Ok(())
}

#[tokio::test]
async fn document_no_extension() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server
        .notify(
            "textDocument/didOpen",
            DidOpenTextDocumentParams {
                text_document: TextDocumentItem {
                    uri: uri!("document"),
                    language_id: String::from("javascript"),
                    version: 0,
                    text: String::from("statement()"),
                },
            },
        )
        .await?;

    let res: Option<Vec<TextEdit>> = server
        .request(
            "textDocument/formatting",
            "formatting",
            DocumentFormattingParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("document"),
                },
                options: FormattingOptions {
                    tab_size: 4,
                    insert_spaces: false,
                    properties: HashMap::default(),
                    trim_trailing_whitespace: None,
                    insert_final_newline: None,
                    trim_final_newlines: None,
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
            },
        )
        .await?
        .context("formatting returned None")?;

    let edits = res.context("formatting did not return an edit list")?;
    assert!(!edits.is_empty(), "formatting returned an empty edit list");

    server
        .notify(
            "textDocument/didClose",
            DidCloseTextDocumentParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("document"),
                },
            },
        )
        .await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn document_range_formatting() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server
        .notify(
            "textDocument/didOpen",
            DidOpenTextDocumentParams {
                text_document: TextDocumentItem {
                    uri: uri!("document.js"),
                    language_id: String::from("javascript"),
                    version: 0,
                    text: String::from("doNotFormatHere()\nformatHere()\ndoNotFormatHere()\n"),
                },
            },
        )
        .await?;

    let res: Option<Vec<TextEdit>> = server
        .request(
            "textDocument/rangeFormatting",
            "formatting",
            DocumentRangeFormattingParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("document.js"),
                },
                range: Range::new(Position::new(1, 0), Position::new(2, 0)),
                options: FormattingOptions {
                    tab_size: 4,
                    insert_spaces: false,
                    properties: HashMap::default(),
                    trim_trailing_whitespace: None,
                    insert_final_newline: None,
                    trim_final_newlines: None,
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
            },
        )
        .await?
        .context("formatting returned None")?;

    assert_eq!(
        res.context("formatting did not return an edit list")?,
        vec![TextEdit::new(
            Range::new(Position::new(1, 12), Position::new(1, 12)),
            ";".to_string()
        )]
    );

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn legacy_embedded_range_formatting_maps_ranges_to_the_script() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server
        .notify(
            "textDocument/didOpen",
            DidOpenTextDocumentParams {
                text_document: TextDocumentItem {
                    uri: uri!("document.vue"),
                    language_id: String::from("vue"),
                    version: 0,
                    text: String::from(
                        "<template>\n  <div></div>\n</template>\n<script>\nformatHere()\n</script>\n",
                    ),
                },
            },
        )
        .await?;

    let format_range = |range| DocumentRangeFormattingParams {
        text_document: TextDocumentIdentifier {
            uri: uri!("document.vue"),
        },
        range,
        options: FormattingOptions {
            tab_size: 4,
            insert_spaces: false,
            properties: HashMap::default(),
            trim_trailing_whitespace: None,
            insert_final_newline: None,
            trim_final_newlines: None,
        },
        work_done_progress_params: WorkDoneProgressParams {
            work_done_token: None,
        },
    };

    let template_edits: Option<Vec<TextEdit>> = server
        .request(
            "textDocument/rangeFormatting",
            "formatting",
            format_range(Range::new(Position::new(1, 0), Position::new(2, 0))),
        )
        .await?
        .context("formatting returned None")?;
    assert!(
        template_edits.as_ref().is_none_or(Vec::is_empty),
        "a selection before the script must not format it: {template_edits:?}"
    );

    let script_edits: Option<Vec<TextEdit>> = server
        .request(
            "textDocument/rangeFormatting",
            "formatting",
            format_range(Range::new(Position::new(4, 0), Position::new(5, 0))),
        )
        .await?
        .context("formatting returned None")?;
    assert_eq!(
        script_edits.context("formatting did not return an edit list")?,
        vec![TextEdit::new(
            Range::new(Position::new(4, 12), Position::new(4, 12)),
            ";".to_string()
        )]
    );

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn range_and_on_type_formatting_return_no_edits_without_handler_support() -> Result<()> {
    let fs = MemoryFileSystem::default();
    fs.insert(
        to_utf8_file_path_buf(uri!("biome.json")),
        r#"{ "html": { "experimentalFullSupportEnabled": true, "formatter": { "enabled": true } } }"#,
    );
    let factory = ServerFactory::new_with_fs(Arc::new(fs));
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);
    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    let documents = [
        (uri!("document.html"), "html", "<div><p>text</p></div>\n"),
        (
            uri!("document.vue"),
            "vue",
            "<script>\nstatement()\n</script>\n<template><div></div></template>\n",
        ),
        (
            uri!("document.svelte"),
            "svelte",
            "<script>\nstatement()\n</script>\n{#if a}<div></div>{/if}\n",
        ),
        (
            uri!("document.astro"),
            "astro",
            "---\nstatement()\n---\n<div>{value}</div>\n",
        ),
    ];
    let options = FormattingOptions {
        tab_size: 4,
        insert_spaces: false,
        properties: HashMap::default(),
        trim_trailing_whitespace: None,
        insert_final_newline: None,
        trim_final_newlines: None,
    };

    for (uri, language_id, text) in documents {
        server
            .open_named_document(text, uri.clone(), language_id)
            .await?;

        let range_edits: Option<Vec<TextEdit>> = server
            .request(
                "textDocument/rangeFormatting",
                "range_formatting",
                DocumentRangeFormattingParams {
                    text_document: TextDocumentIdentifier { uri: uri.clone() },
                    range: Range::new(Position::new(0, 0), Position::new(1, 0)),
                    options: options.clone(),
                    work_done_progress_params: WorkDoneProgressParams::default(),
                },
            )
            .await
            .with_context(|| format!("range formatting failed for {language_id}"))?
            .context("range formatting returned no response")?;
        assert_eq!(range_edits, None, "{language_id}");

        let on_type_edits: Option<Vec<TextEdit>> = server
            .request(
                "textDocument/onTypeFormatting",
                "on_type_formatting",
                lsp::DocumentOnTypeFormattingParams {
                    text_document_position: lsp::TextDocumentPositionParams {
                        text_document: TextDocumentIdentifier { uri: uri.clone() },
                        position: Position::new(1, 0),
                    },
                    ch: "}".to_string(),
                    options: options.clone(),
                },
            )
            .await
            .with_context(|| format!("on-type formatting failed for {language_id}"))?
            .context("on-type formatting returned no response")?;
        assert_eq!(on_type_edits, None, "{language_id}");
    }

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn pull_diagnostics() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, mut receiver) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server.open_document("const a = 1; a = 2;").await?;

    let notification = wait_for_notification(&mut receiver, |n| n.is_publish_diagnostics()).await;

    assert_eq!(
        notification,
        Some(ServerNotification::PublishDiagnostics(
            PublishDiagnosticsParams {
                uri: uri!("document.js"),
                version: Some(0),
                diagnostics: vec![
                    lsp::Diagnostic {
                        range: Range {
                            start: Position {
                                line: 0,
                                character: 6,
                            },
                            end: Position {
                                line: 0,
                                character: 7,
                            },
                        },
                        severity: Some(lsp::DiagnosticSeverity::WARNING),
                        code: Some(lsp::NumberOrString::String(String::from(
                            "lint/correctness/noUnusedVariables",
                        ))),
                        code_description: Some(lsp::CodeDescription {
                            href: "https://biomejs.dev/linter/rules/no-unused-variables"
                                .parse()
                                .unwrap(),
                        }),
                        source: Some(String::from("biome")),
                        message: String::from("This variable a is unused.",),
                        related_information: None,
                        tags: None,
                        data: None,
                    },
                    lsp::Diagnostic {
                        range: Range {
                            start: Position {
                                line: 0,
                                character: 13,
                            },
                            end: Position {
                                line: 0,
                                character: 14,
                            },
                        },
                        severity: Some(lsp::DiagnosticSeverity::ERROR),
                        code: Some(lsp::NumberOrString::String(String::from(
                            "lint/correctness/noConstAssign",
                        ))),
                        code_description: Some(CodeDescription {
                            href: "https://biomejs.dev/linter/rules/no-const-assign".parse()?
                        }),
                        source: Some(String::from("biome")),
                        message: String::from("Can't assign a because it's a constant.",),
                        related_information: Some(vec![lsp::DiagnosticRelatedInformation {
                            location: lsp::Location {
                                uri: uri!("document.js"),
                                range: Range {
                                    start: Position {
                                        line: 0,
                                        character: 6,
                                    },
                                    end: Position {
                                        line: 0,
                                        character: 7,
                                    },
                                },
                            },
                            message: "This is where the variable is defined as constant. "
                                .to_string(),
                        }]),
                        tags: None,
                        data: None,
                    }
                ],
            }
        ))
    );

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn debounces_diagnostics_after_rapid_changes() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, mut receiver) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server.open_document("const a = 1; a = 2;").await?;
    let _ = wait_for_notification(&mut receiver, |n| n.is_publish_diagnostics()).await;

    server
        .change_document(1, full_document_change("const b = 1; b = 2;"))
        .await?;
    server
        .change_document(2, full_document_change("const c = 1; c = 2;"))
        .await?;

    let notification = wait_for_notification(&mut receiver, |n| n.is_publish_diagnostics()).await;
    let Some(ServerNotification::PublishDiagnostics(params)) = notification else {
        panic!("expected publishDiagnostics notification");
    };

    assert_eq!(params.version, Some(2));

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn does_not_publish_debounced_diagnostics_after_close() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, mut receiver) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server.open_document("const a = 1; a = 2;").await?;
    let _ = wait_for_notification(&mut receiver, |n| n.is_publish_diagnostics()).await;

    server
        .change_document(1, full_document_change("const b = 1; b = 2;"))
        .await?;
    server.close_document().await?;

    let notification = wait_for_notification(&mut receiver, |n| n.is_publish_diagnostics()).await;
    assert_eq!(
        notification,
        Some(ServerNotification::PublishDiagnostics(
            PublishDiagnosticsParams {
                uri: uri!("document.js"),
                version: None,
                diagnostics: vec![],
            }
        ))
    );

    wait_for_no_notification(&mut receiver, Duration::from_millis(750), |n| {
        n.is_publish_diagnostics()
    })
    .await;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn pull_diagnostics_of_syntax_rules() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, mut receiver) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server.open_document("class A { #foo; #foo }").await?;

    let notification = wait_for_notification(&mut receiver, |n| n.is_publish_diagnostics()).await;

    assert_eq!(
        notification,
        Some(ServerNotification::PublishDiagnostics(
            PublishDiagnosticsParams {
                uri: uri!("document.js"),
                version: Some(0),
                diagnostics: vec![
                    lsp::Diagnostic {
                        range: Range {
                            start: Position {
                                line: 0,
                                character: 16,
                            },
                            end: Position {
                                line: 0,
                                character: 20,
                            },
                        },
                        severity: Some(lsp::DiagnosticSeverity::ERROR),
                        code: Some(lsp::NumberOrString::String(String::from(
                            "syntax/correctness/noDuplicatePrivateClassMembers",
                        ))),
                        code_description: None,
                        source: Some(String::from("biome")),
                        message: String::from("Duplicate private class member \"#foo\"",),
                        related_information: None,
                        tags: None,
                        data: None,
                    },
                    lsp::Diagnostic {
                        range: Range {
                            start: Position {
                                line: 0,
                                character: 10,
                            },
                            end: Position {
                                line: 0,
                                character: 14,
                            },
                        },
                        severity: Some(lsp::DiagnosticSeverity::WARNING),
                        code: Some(lsp::NumberOrString::String(String::from(
                            "lint/correctness/noUnusedPrivateClassMembers",
                        ))),
                        code_description: Some(lsp::CodeDescription {
                            href:
                                "https://biomejs.dev/linter/rules/no-unused-private-class-members"
                                    .parse()
                                    .unwrap(),
                        }),
                        source: Some(String::from("biome")),
                        message: String::from(
                            "This private class member is defined but never used.",
                        ),
                        related_information: None,
                        tags: None,
                        data: None,
                    },
                    lsp::Diagnostic {
                        range: Range {
                            start: Position {
                                line: 0,
                                character: 16,
                            },
                            end: Position {
                                line: 0,
                                character: 20,
                            },
                        },
                        severity: Some(lsp::DiagnosticSeverity::WARNING),
                        code: Some(lsp::NumberOrString::String(String::from(
                            "lint/correctness/noUnusedPrivateClassMembers",
                        ))),
                        code_description: Some(lsp::CodeDescription {
                            href:
                                "https://biomejs.dev/linter/rules/no-unused-private-class-members"
                                    .parse()
                                    .unwrap(),
                        }),
                        source: Some(String::from("biome")),
                        message: String::from(
                            "This private class member is defined but never used.",
                        ),
                        related_information: None,
                        tags: None,
                        data: None,
                    },
                    lsp::Diagnostic {
                        range: Range {
                            start: Position {
                                line: 0,
                                character: 6,
                            },
                            end: Position {
                                line: 0,
                                character: 7,
                            },
                        },
                        severity: Some(lsp::DiagnosticSeverity::WARNING),
                        code: Some(lsp::NumberOrString::String(String::from(
                            "lint/correctness/noUnusedVariables",
                        ))),
                        code_description: Some(lsp::CodeDescription {
                            href: "https://biomejs.dev/linter/rules/no-unused-variables"
                                .parse()
                                .unwrap(),
                        }),
                        source: Some(String::from("biome")),
                        message: String::from("This class A is unused.",),
                        related_information: None,
                        tags: None,
                        data: None,
                    }
                ],
            }
        ))
    );

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn untitled_document_uses_workspace_project() -> Result<()> {
    let mut fs = TemporaryFs::new("untitled_document_uses_workspace_project");
    fs.create_file(
        "project/biome.json",
        r#"{
            "formatter": { "enabled": false },
            "vcs": {
                "enabled": true,
                "clientKind": "git",
                "useIgnoreFile": true
            }
        }"#,
    );
    fs.create_file("project/.gitignore", "dist/\n");

    let project_path = fs.working_directory.join("project");
    let project_uri = Uri::from_str(
        url::Url::from_file_path(&project_path)
            .expect("project path should convert to a URL")
            .as_str(),
    )?;
    let untitled_uri = Uri::from_str("untitled:Untitled-1")?;

    let factory = ServerFactory::new_with_fs(Arc::new(fs.create_os()));
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize_with_root(project_uri).await?;
    server.initialized().await?;
    server
        .notify(
            "textDocument/didOpen",
            DidOpenTextDocumentParams {
                text_document: TextDocumentItem {
                    uri: untitled_uri.clone(),
                    language_id: String::from("javascript"),
                    version: 0,
                    text: String::from("statement(   );"),
                },
            },
        )
        .await?;

    let edits: Option<Vec<TextEdit>> = server
        .request(
            "textDocument/formatting",
            "formatting",
            DocumentFormattingParams {
                text_document: TextDocumentIdentifier { uri: untitled_uri },
                options: FormattingOptions {
                    tab_size: 4,
                    insert_spaces: false,
                    properties: HashMap::default(),
                    trim_trailing_whitespace: None,
                    insert_final_newline: None,
                    trim_final_newlines: None,
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
            },
        )
        .await?
        .context("formatting returned no response")?;

    assert!(
        edits.is_none(),
        "the untitled document should use the workspace configuration"
    );

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
#[expect(deprecated)]
async fn non_file_root_uri_does_not_create_project() -> Result<()> {
    let fs = TemporaryFs::new("non_file_root_uri_does_not_create_project");
    let root_uri = Uri::from_str("untitled:Workspace")?;
    let document_uri = Uri::from_str("untitled:Untitled-1")?;

    let factory = ServerFactory::new_with_fs(Arc::new(fs.create_os()));
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    let _result: InitializeResult = server
        .request(
            "initialize",
            "_init",
            InitializeParams {
                process_id: None,
                root_path: None,
                root_uri: Some(root_uri),
                initialization_options: None,
                capabilities: ClientCapabilities::default(),
                trace: None,
                workspace_folders: None,
                client_info: None,
                locale: None,
                work_done_progress_params: Default::default(),
            },
        )
        .await?
        .context("initialize returned no response")?;
    server.initialized().await?;
    server
        .open_named_document("statement();", document_uri.clone(), "javascript")
        .await?;

    let session = factory
        .sessions
        .lock()
        .unwrap()
        .values()
        .next()
        .expect("the session should be registered")
        .clone();
    assert!(session.primary_project_path().is_none());
    assert!(session.document(&document_uri).is_none());

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn virtual_framework_documents_use_full_html_support() -> Result<()> {
    for (language, invalid, valid) in [
        (
            "astro",
            "<div>",
            "---\nconst value=1\n---\n<div>marker</div>",
        ),
        (
            "vue",
            "<template><div></template>",
            "<template><div>marker</div></template><script>const value=1</script>",
        ),
        (
            "svelte",
            "<div>",
            "<div>marker</div><script>const value=1</script>",
        ),
    ] {
        let fs = MemoryFileSystem::default();
        fs.insert(
            to_utf8_file_path_buf(uri!("biome.json")),
            r#"{
                "html": {
                    "experimentalFullSupportEnabled": true,
                    "formatter": { "enabled": true }
                },
                "linter": { "enabled": false }
            }"#,
        );

        let factory = ServerFactory::new_with_fs(Arc::new(fs));
        let (service, client) = factory.create().into_inner();
        let (stream, sink) = client.split();
        let mut server = Server::new(service);
        let (sender, mut receiver) = channel(CHANNEL_BUFFER_SIZE);
        let reader = tokio::spawn(client_handler(stream, sink, sender));

        server.initialize().await?;
        server.initialized().await?;
        server.load_configuration().await?;

        let document_uri = Uri::from_str(&format!("untitled:{language}-1"))?;
        server
            .open_named_document(invalid, document_uri.clone(), language)
            .await?;

        let notification = wait_for_notification(&mut receiver, |notification| {
            matches!(
                notification,
                ServerNotification::PublishDiagnostics(params) if params.uri == document_uri
            )
        })
        .await;
        let Some(ServerNotification::PublishDiagnostics(params)) = notification else {
            panic!("expected diagnostics for virtual {language} document");
        };
        assert!(
            !params.diagnostics.is_empty(),
            "expected full HTML diagnostics for virtual {language} document"
        );

        server
            .notify(
                "textDocument/didChange",
                DidChangeTextDocumentParams {
                    text_document: VersionedTextDocumentIdentifier {
                        uri: document_uri.clone(),
                        version: 1,
                    },
                    content_changes: vec![TextDocumentContentChangeEvent {
                        range: None,
                        range_length: None,
                        text: valid.to_string(),
                    }],
                },
            )
            .await?;

        let edits: Option<Vec<TextEdit>> = server
            .request(
                "textDocument/formatting",
                "formatting",
                DocumentFormattingParams {
                    text_document: TextDocumentIdentifier {
                        uri: document_uri.clone(),
                    },
                    options: FormattingOptions {
                        tab_size: 4,
                        insert_spaces: true,
                        properties: HashMap::default(),
                        trim_trailing_whitespace: None,
                        insert_final_newline: None,
                        trim_final_newlines: None,
                    },
                    work_done_progress_params: WorkDoneProgressParams {
                        work_done_token: None,
                    },
                },
            )
            .await?
            .context("formatting returned no response")?;
        let edits =
            edits.with_context(|| format!("formatting returned no edits for {language}"))?;
        let changes = edits
            .into_iter()
            .rev()
            .map(|edit| TextDocumentContentChangeEvent {
                range: Some(edit.range),
                range_length: None,
                text: edit.new_text,
            })
            .collect();
        let output = crate::utils::apply_document_changes(
            biome_lsp_converters::negotiated_encoding(&ClientCapabilities::default()),
            valid.to_string(),
            changes,
        );
        assert!(output.contains("marker"), "{language}: {output}");
        assert!(output.contains("const value = 1;"), "{language}: {output}");

        server
            .notify(
                "textDocument/didClose",
                DidCloseTextDocumentParams {
                    text_document: TextDocumentIdentifier { uri: document_uri },
                },
            )
            .await?;
        server.shutdown().await?;
        reader.abort();
    }

    Ok(())
}

#[tokio::test]
async fn virtual_svg_document_uses_uri_extension() -> Result<()> {
    let fs = MemoryFileSystem::default();
    fs.insert(
        to_utf8_file_path_buf(uri!("biome.json")),
        r#"{ "html": { "experimentalFullSupportEnabled": true } }"#,
    );

    let factory = ServerFactory::new_with_fs(Arc::new(fs));
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);
    let (sender, mut receiver) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;
    server.load_configuration().await?;

    let document_uri = Uri::from_str("untitled:image.svg")?;
    server
        .open_named_document("<svg><path></svg>", document_uri.clone(), "xml")
        .await?;

    let notification = wait_for_notification(&mut receiver, |notification| {
        matches!(
            notification,
            ServerNotification::PublishDiagnostics(params) if params.uri == document_uri
        )
    })
    .await;
    let Some(ServerNotification::PublishDiagnostics(params)) = notification else {
        panic!("expected diagnostics for virtual SVG document");
    };
    assert!(!params.diagnostics.is_empty());

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
#[expect(deprecated)]
async fn untitled_document_uses_standalone_file_project() -> Result<()> {
    let mut fs = TemporaryFs::new("untitled_document_uses_standalone_file_project");
    fs.create_file(
        "project/biome.json",
        r#"{
            "formatter": { "enabled": false }
        }"#,
    );
    let file_path = fs.create_file("project/file.js", "statement();");
    let file_uri = Uri::from_str(
        url::Url::from_file_path(file_path)
            .expect("file path should convert to a URL")
            .as_str(),
    )?;
    let untitled_uri = Uri::from_str("untitled:Untitled-1")?;

    let factory = ServerFactory::new_with_fs(Arc::new(fs.create_os()));
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    let _result: InitializeResult = server
        .request(
            "initialize",
            "_init",
            InitializeParams {
                process_id: None,
                root_path: None,
                root_uri: None,
                initialization_options: None,
                capabilities: ClientCapabilities::default(),
                trace: None,
                workspace_folders: None,
                client_info: None,
                locale: None,
                work_done_progress_params: Default::default(),
            },
        )
        .await?
        .context("initialize returned no response")?;
    server.initialized().await?;
    server
        .open_named_document("statement();", file_uri.clone(), "javascript")
        .await?;
    server
        .open_named_document("statement(   );", untitled_uri.clone(), "javascript")
        .await?;

    let session = factory
        .sessions
        .lock()
        .unwrap()
        .values()
        .next()
        .expect("the session should be registered")
        .clone();
    let file_document = session
        .document(&file_uri)
        .expect("the standalone file should be open");
    let untitled_document = session
        .document(&untitled_uri)
        .expect("the untitled document should be open");
    assert_eq!(untitled_document.project_key, file_document.project_key);

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
#[expect(deprecated)]
async fn untitled_document_survives_workspace_folder_remove_and_readd() -> Result<()> {
    let mut fs = TemporaryFs::new("untitled_document_survives_workspace_folder_remove_and_readd");
    fs.create_file("project/biome.json", r#"{"formatter":{"enabled":true}}"#);
    let project_path = fs.working_directory.join("project");
    let project_uri = Uri::from_str(
        url::Url::from_file_path(&project_path)
            .expect("project path should convert to a URL")
            .as_str(),
    )?;
    let untitled_uri = Uri::from_str("untitled:Untitled-1")?;

    let factory = ServerFactory::new_with_fs(Arc::new(fs.create_os()));
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);
    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    let _result: InitializeResult = server
        .request(
            "initialize",
            "_init",
            InitializeParams {
                process_id: None,
                root_path: None,
                root_uri: None,
                initialization_options: None,
                capabilities: ClientCapabilities::default(),
                trace: None,
                workspace_folders: Some(vec![WorkspaceFolder {
                    uri: project_uri.clone(),
                    name: String::from("project"),
                }]),
                client_info: None,
                locale: None,
                work_done_progress_params: Default::default(),
            },
        )
        .await?
        .context("initialize returned no response")?;
    server.initialized().await?;
    server
        .open_named_document("statement();", untitled_uri.clone(), "javascript")
        .await?;

    let session = factory
        .sessions
        .lock()
        .unwrap()
        .values()
        .next()
        .expect("the session should be registered")
        .clone();
    let project_key = session
        .document(&untitled_uri)
        .expect("the untitled document should be open")
        .project_key;

    server
        .notify(
            "workspace/didChangeWorkspaceFolders",
            DidChangeWorkspaceFoldersParams {
                event: WorkspaceFoldersChangeEvent {
                    added: Vec::new(),
                    removed: vec![WorkspaceFolder {
                        uri: project_uri.clone(),
                        name: String::from("project"),
                    }],
                },
            },
        )
        .await?;
    assert!(session.detached_project_keys().contains(&project_key));

    server
        .notify(
            "workspace/didChangeWorkspaceFolders",
            DidChangeWorkspaceFoldersParams {
                event: WorkspaceFoldersChangeEvent {
                    added: vec![WorkspaceFolder {
                        uri: project_uri,
                        name: String::from("project"),
                    }],
                    removed: Vec::new(),
                },
            },
        )
        .await?;
    assert!(session.is_project_registered(project_key));
    assert!(!session.detached_project_keys().contains(&project_key));

    server
        .notify(
            "textDocument/didClose",
            DidCloseTextDocumentParams {
                text_document: TextDocumentIdentifier { uri: untitled_uri },
            },
        )
        .await?;
    session.workspace().scan_project(ScanProjectParams {
        project_key,
        watch: false,
        force: true,
        scan_kind: ScanKind::KnownFiles,
        verbose: false,
    })?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
#[expect(deprecated)]
async fn untitled_document_rebinds_after_workspace_folder_removal() -> Result<()> {
    let mut fs = TemporaryFs::new("untitled_document_rebinds_after_workspace_folder_removal");
    fs.create_file(
        "first/biome.json",
        r#"{
            "formatter": { "enabled": false },
            "linter": { "enabled": true, "rules": { "recommended": true } }
        }"#,
    );
    fs.create_file(
        "second/biome.json",
        r#"{
            "formatter": { "enabled": true },
            "html": {
                "experimentalFullSupportEnabled": true,
                "formatter": { "enabled": true }
            },
            "linter": { "enabled": true, "rules": { "recommended": true } }
        }"#,
    );

    let first_path = fs.working_directory.join("first");
    let second_path = fs.working_directory.join("second");
    let first_uri = Uri::from_str(
        url::Url::from_file_path(&first_path)
            .expect("first project path should convert to a URL")
            .as_str(),
    )?;
    let second_uri = Uri::from_str(
        url::Url::from_file_path(&second_path)
            .expect("second project path should convert to a URL")
            .as_str(),
    )?;
    let untitled_uri = Uri::from_str("untitled:Untitled-1")?;
    let vue_uri = Uri::from_str("untitled:Component-1")?;

    let factory = ServerFactory::new_with_fs(Arc::new(fs.create_os()));
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, mut receiver) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    let _result: InitializeResult = server
        .request(
            "initialize",
            "_init",
            InitializeParams {
                process_id: None,
                root_path: None,
                root_uri: None,
                initialization_options: None,
                capabilities: ClientCapabilities {
                    text_document: Some(TextDocumentClientCapabilities {
                        code_action: Some(CodeActionClientCapabilities {
                            resolve_support: Some(CodeActionCapabilityResolveSupport {
                                properties: vec!["edit".to_string()],
                            }),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                trace: None,
                workspace_folders: Some(vec![
                    WorkspaceFolder {
                        uri: first_uri.clone(),
                        name: String::from("first"),
                    },
                    WorkspaceFolder {
                        uri: second_uri.clone(),
                        name: String::from("second"),
                    },
                ]),
                client_info: None,
                locale: None,
                work_done_progress_params: Default::default(),
            },
        )
        .await?
        .context("initialize returned no response")?;
    server.initialized().await?;
    server
        .open_named_document("if(a === -0) {}", untitled_uri.clone(), "javascript")
        .await?;
    let vue_source = "<template><div>marker</div></template><script>const value=1</script>";
    server
        .open_named_document(vue_source, vue_uri.clone(), "vue")
        .await?;

    let actions: CodeActionResponse = server
        .request(
            "textDocument/codeAction",
            "code-actions-before-removal",
            CodeActionParams {
                text_document: TextDocumentIdentifier {
                    uri: untitled_uri.clone(),
                },
                range: Range {
                    start: Position {
                        line: 0,
                        character: 6,
                    },
                    end: Position {
                        line: 0,
                        character: 6,
                    },
                },
                context: CodeActionContext {
                    diagnostics: vec![fixable_diagnostic(0)?],
                    only: Some(vec![CodeActionKind::QUICKFIX]),
                    ..Default::default()
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
                partial_result_params: PartialResultParams {
                    partial_result_token: None,
                },
            },
        )
        .await?
        .context("codeAction returned no response before removal")?;
    let unresolved_action = match actions.into_iter().next() {
        Some(CodeActionOrCommand::CodeAction(action)) => action,
        _ => anyhow::bail!("expected an unresolved code action"),
    };
    assert!(unresolved_action.edit.is_none());

    let edits: Option<Vec<TextEdit>> = server
        .request(
            "textDocument/formatting",
            "formatting-before-removal",
            DocumentFormattingParams {
                text_document: TextDocumentIdentifier {
                    uri: untitled_uri.clone(),
                },
                options: FormattingOptions {
                    tab_size: 4,
                    insert_spaces: false,
                    properties: HashMap::default(),
                    trim_trailing_whitespace: None,
                    insert_final_newline: None,
                    trim_final_newlines: None,
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
            },
        )
        .await?
        .context("formatting returned no response before removal")?;
    assert!(edits.is_none());

    server
        .notify(
            "workspace/didChangeWorkspaceFolders",
            DidChangeWorkspaceFoldersParams {
                event: WorkspaceFoldersChangeEvent {
                    added: Vec::new(),
                    removed: vec![WorkspaceFolder {
                        uri: first_uri,
                        name: String::from("first"),
                    }],
                },
            },
        )
        .await?;
    server
        .notify(
            "textDocument/didChange",
            DidChangeTextDocumentParams {
                text_document: VersionedTextDocumentIdentifier {
                    uri: untitled_uri.clone(),
                    version: 1,
                },
                content_changes: vec![TextDocumentContentChangeEvent {
                    range: None,
                    range_length: None,
                    text: String::from("if(a === -0) {}"),
                }],
            },
        )
        .await?;

    let session = factory
        .sessions
        .lock()
        .unwrap()
        .values()
        .next()
        .expect("the session should be registered")
        .clone();
    let vue_document = session
        .document(&vue_uri)
        .expect("the Vue document should be open");
    let vue_features = session.workspace().file_features(SupportsFeatureParams {
        project_key: vue_document.project_key,
        path: vue_document.path.clone(),
        features: FeaturesBuilder::new().with_formatter().build(),
        inline_config: session.inline_config(),
        skip_ignore_check: true,
        not_requested_features: FeaturesBuilder::new().with_search().build(),
        ignore_kind: IgnoreKind::Ancestors,
    })?;
    assert!(
        vue_features.features_supported.supports_full_html_support(),
        "the rebound Vue document should use full HTML support"
    );
    assert!(
        vue_features.features_supported.supports_format(),
        "the rebound Vue document should support formatting"
    );

    let vue_edits: Option<Vec<TextEdit>> = server
        .request(
            "textDocument/formatting",
            "vue-formatting-after-removal",
            DocumentFormattingParams {
                text_document: TextDocumentIdentifier {
                    uri: vue_uri.clone(),
                },
                options: FormattingOptions {
                    tab_size: 4,
                    insert_spaces: true,
                    properties: HashMap::default(),
                    trim_trailing_whitespace: None,
                    insert_final_newline: None,
                    trim_final_newlines: None,
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
            },
        )
        .await?
        .context("Vue formatting returned no response after removal")?;
    let vue_edits = vue_edits.context("Vue formatting returned no edits after removal")?;
    let vue_changes = vue_edits
        .into_iter()
        .rev()
        .map(|edit| TextDocumentContentChangeEvent {
            range: Some(edit.range),
            range_length: None,
            text: edit.new_text,
        })
        .collect();
    let vue_output = crate::utils::apply_document_changes(
        biome_lsp_converters::negotiated_encoding(&ClientCapabilities::default()),
        vue_source.to_string(),
        vue_changes,
    );
    assert!(vue_output.contains("<script>"), "{vue_output}");
    assert!(vue_output.contains("const value = 1;"), "{vue_output}");

    let resolved_action: CodeAction = server
        .request(
            "codeAction/resolve",
            "resolve-code-action-after-removal",
            unresolved_action,
        )
        .await?
        .context("codeAction/resolve returned no response after removal")?;
    assert!(resolved_action.edit.is_some());

    let edits: Option<Vec<TextEdit>> = server
        .request(
            "textDocument/formatting",
            "formatting-after-removal",
            DocumentFormattingParams {
                text_document: TextDocumentIdentifier {
                    uri: untitled_uri.clone(),
                },
                options: FormattingOptions {
                    tab_size: 4,
                    insert_spaces: false,
                    properties: HashMap::default(),
                    trim_trailing_whitespace: None,
                    insert_final_newline: None,
                    trim_final_newlines: None,
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
            },
        )
        .await?
        .context("formatting returned no response after removal")?;
    assert!(edits.is_some_and(|edits| !edits.is_empty()));

    server
        .notify(
            "workspace/didChangeWorkspaceFolders",
            DidChangeWorkspaceFoldersParams {
                event: WorkspaceFoldersChangeEvent {
                    added: Vec::new(),
                    removed: vec![WorkspaceFolder {
                        uri: second_uri,
                        name: String::from("second"),
                    }],
                },
            },
        )
        .await?;
    server
        .notify(
            "textDocument/didChange",
            DidChangeTextDocumentParams {
                text_document: VersionedTextDocumentIdentifier {
                    uri: untitled_uri.clone(),
                    version: 2,
                },
                content_changes: vec![TextDocumentContentChangeEvent {
                    range: None,
                    range_length: None,
                    text: String::from("if(a === -0) { }"),
                }],
            },
        )
        .await?;
    let notification = wait_for_notification(&mut receiver, |notification| {
        matches!(
            notification,
            ServerNotification::PublishDiagnostics(params)
                if params.uri == untitled_uri && params.version == Some(2)
        )
    })
    .await;
    let Some(ServerNotification::PublishDiagnostics(params)) = notification else {
        panic!("expected diagnostics for the detached untitled document");
    };
    assert!(params.diagnostics.iter().any(|diagnostic| {
        matches!(
            &diagnostic.code,
            Some(NumberOrString::String(code)) if code == "lint/suspicious/noCompareNegZero"
        )
    }));

    let edits: Option<Vec<TextEdit>> = server
        .request(
            "textDocument/formatting",
            "formatting-after-all-removals",
            DocumentFormattingParams {
                text_document: TextDocumentIdentifier {
                    uri: untitled_uri.clone(),
                },
                options: FormattingOptions {
                    tab_size: 4,
                    insert_spaces: false,
                    properties: HashMap::default(),
                    trim_trailing_whitespace: None,
                    insert_final_newline: None,
                    trim_final_newlines: None,
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
            },
        )
        .await?
        .context("formatting returned no response after all removals")?;
    assert!(edits.is_some_and(|edits| !edits.is_empty()));

    server
        .notify(
            "textDocument/didClose",
            DidCloseTextDocumentParams {
                text_document: TextDocumentIdentifier { uri: untitled_uri },
            },
        )
        .await?;
    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
#[expect(deprecated)]
async fn removing_one_workspace_folder_keeps_shared_project_loaded() -> Result<()> {
    let mut fs = TemporaryFs::new("removing_one_workspace_folder_keeps_shared_project_loaded");
    fs.create_file(
        "project/biome.json",
        r#"{
            "formatter": { "enabled": true }
        }"#,
    );
    fs.create_file("project/first/placeholder.js", "statement();");
    let file_path = fs.create_file("project/second/file.js", "statement(   );");
    let first_path = fs.working_directory.join("project/first");
    let second_path = fs.working_directory.join("project/second");
    let first_uri = Uri::from_str(
        url::Url::from_file_path(&first_path)
            .expect("first workspace path should convert to a URL")
            .as_str(),
    )?;
    let second_uri = Uri::from_str(
        url::Url::from_file_path(&second_path)
            .expect("second workspace path should convert to a URL")
            .as_str(),
    )?;
    let file_uri = Uri::from_str(
        url::Url::from_file_path(file_path)
            .expect("file path should convert to a URL")
            .as_str(),
    )?;

    let factory = ServerFactory::new_with_fs(Arc::new(fs.create_os()));
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);
    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    let _result: InitializeResult = server
        .request(
            "initialize",
            "_init",
            InitializeParams {
                process_id: None,
                root_path: None,
                root_uri: None,
                initialization_options: None,
                capabilities: ClientCapabilities::default(),
                trace: None,
                workspace_folders: Some(vec![
                    WorkspaceFolder {
                        uri: first_uri.clone(),
                        name: String::from("first"),
                    },
                    WorkspaceFolder {
                        uri: second_uri,
                        name: String::from("second"),
                    },
                ]),
                client_info: None,
                locale: None,
                work_done_progress_params: Default::default(),
            },
        )
        .await?
        .context("initialize returned no response")?;
    server.initialized().await?;
    let session = factory
        .sessions
        .lock()
        .unwrap()
        .values()
        .next()
        .cloned()
        .context("server session not found")?;
    let project_key = session
        .project_for_path(second_path.as_path())
        .context("shared project not found")?;

    server
        .notify(
            "workspace/didChangeWorkspaceFolders",
            DidChangeWorkspaceFoldersParams {
                event: WorkspaceFoldersChangeEvent {
                    added: Vec::new(),
                    removed: vec![WorkspaceFolder {
                        uri: first_uri,
                        name: String::from("first"),
                    }],
                },
            },
        )
        .await?;
    assert!(session.is_project_registered(project_key));
    server
        .open_named_document("statement(   );", file_uri.clone(), "javascript")
        .await?;
    assert_eq!(
        session
            .document(&file_uri)
            .context("document not open")?
            .project_key,
        project_key
    );

    let edits: Option<Vec<TextEdit>> = server
        .request(
            "textDocument/formatting",
            "formatting-after-shared-folder-removal",
            DocumentFormattingParams {
                text_document: TextDocumentIdentifier { uri: file_uri },
                options: FormattingOptions {
                    tab_size: 4,
                    insert_spaces: false,
                    properties: HashMap::default(),
                    trim_trailing_whitespace: None,
                    insert_final_newline: None,
                    trim_final_newlines: None,
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
            },
        )
        .await?
        .context("formatting returned no response after shared folder removal")?;
    assert!(edits.is_some_and(|edits| !edits.is_empty()));

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
#[expect(deprecated)]
async fn filesystem_document_survives_workspace_folder_removal_across_clients() -> Result<()> {
    let mut fs =
        TemporaryFs::new("filesystem_document_survives_workspace_folder_removal_across_clients");
    fs.create_file(
        "project/biome.json",
        r#"{
            "formatter": { "enabled": true }
        }"#,
    );
    let file_path = fs.create_file("project/file.js", "statement(   );");
    let project_path = fs.working_directory.join("project");
    let project_uri = Uri::from_str(
        url::Url::from_file_path(&project_path)
            .expect("project path should convert to a URL")
            .as_str(),
    )?;
    let file_uri = Uri::from_str(
        url::Url::from_file_path(file_path)
            .expect("file path should convert to a URL")
            .as_str(),
    )?;

    let factory = ServerFactory::new_with_fs(Arc::new(fs.create_os()));
    let (first_service, first_client) = factory.create().into_inner();
    let (first_stream, first_sink) = first_client.split();
    let mut first_server = Server::new(first_service);
    let (first_sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let first_reader = tokio::spawn(client_handler(first_stream, first_sink, first_sender));

    let (second_service, second_client) = factory.create().into_inner();
    let (second_stream, second_sink) = second_client.split();
    let mut second_server = Server::new(second_service);
    let (second_sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let second_reader = tokio::spawn(client_handler(second_stream, second_sink, second_sender));

    for server in [&mut first_server, &mut second_server] {
        let _result: InitializeResult = server
            .request(
                "initialize",
                "_init",
                InitializeParams {
                    process_id: None,
                    root_path: None,
                    root_uri: None,
                    initialization_options: None,
                    capabilities: ClientCapabilities::default(),
                    trace: None,
                    workspace_folders: Some(vec![WorkspaceFolder {
                        uri: project_uri.clone(),
                        name: String::from("project"),
                    }]),
                    client_info: None,
                    locale: None,
                    work_done_progress_params: Default::default(),
                },
            )
            .await?
            .context("initialize returned no response")?;
        server.initialized().await?;
    }

    second_server
        .open_named_document("statement(   );", file_uri.clone(), "javascript")
        .await?;

    first_server
        .notify(
            "workspace/didChangeWorkspaceFolders",
            DidChangeWorkspaceFoldersParams {
                event: WorkspaceFoldersChangeEvent {
                    added: Vec::new(),
                    removed: vec![WorkspaceFolder {
                        uri: project_uri.clone(),
                        name: String::from("project"),
                    }],
                },
            },
        )
        .await?;
    second_server
        .notify(
            "textDocument/didChange",
            DidChangeTextDocumentParams {
                text_document: VersionedTextDocumentIdentifier {
                    uri: file_uri.clone(),
                    version: 1,
                },
                content_changes: vec![TextDocumentContentChangeEvent {
                    range: None,
                    range_length: None,
                    text: String::from("statement(   );"),
                }],
            },
        )
        .await?;
    let edits: Option<Vec<TextEdit>> = second_server
        .request(
            "textDocument/formatting",
            "formatting-after-other-client-removal",
            DocumentFormattingParams {
                text_document: TextDocumentIdentifier {
                    uri: file_uri.clone(),
                },
                options: FormattingOptions {
                    tab_size: 4,
                    insert_spaces: false,
                    properties: HashMap::default(),
                    trim_trailing_whitespace: None,
                    insert_final_newline: None,
                    trim_final_newlines: None,
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
            },
        )
        .await?
        .context("formatting returned no response after other client removal")?;
    assert!(edits.is_some_and(|edits| !edits.is_empty()));

    second_server
        .notify(
            "workspace/didChangeWorkspaceFolders",
            DidChangeWorkspaceFoldersParams {
                event: WorkspaceFoldersChangeEvent {
                    added: Vec::new(),
                    removed: vec![WorkspaceFolder {
                        uri: project_uri,
                        name: String::from("project"),
                    }],
                },
            },
        )
        .await?;
    second_server
        .notify(
            "textDocument/didChange",
            DidChangeTextDocumentParams {
                text_document: VersionedTextDocumentIdentifier {
                    uri: file_uri.clone(),
                    version: 2,
                },
                content_changes: vec![TextDocumentContentChangeEvent {
                    range: None,
                    range_length: None,
                    text: String::from("statement(    );"),
                }],
            },
        )
        .await?;
    let edits: Option<Vec<TextEdit>> = second_server
        .request(
            "textDocument/formatting",
            "formatting-after-own-removal",
            DocumentFormattingParams {
                text_document: TextDocumentIdentifier {
                    uri: file_uri.clone(),
                },
                options: FormattingOptions {
                    tab_size: 4,
                    insert_spaces: false,
                    properties: HashMap::default(),
                    trim_trailing_whitespace: None,
                    insert_final_newline: None,
                    trim_final_newlines: None,
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
            },
        )
        .await?
        .context("formatting returned no response after own removal")?;
    assert!(edits.is_some_and(|edits| !edits.is_empty()));

    second_server
        .notify(
            "textDocument/didClose",
            DidCloseTextDocumentParams {
                text_document: TextDocumentIdentifier { uri: file_uri },
            },
        )
        .await?;
    first_server.shutdown().await?;
    second_server.shutdown().await?;
    first_reader.abort();
    second_reader.abort();

    Ok(())
}

#[tokio::test]
async fn pull_diagnostics_from_new_file() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, mut receiver) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server.open_untitled_document("const a = 1; a = 2;").await?;

    let notification = wait_for_notification(&mut receiver, |n| n.is_publish_diagnostics()).await;

    assert_eq!(
        notification,
        Some(ServerNotification::PublishDiagnostics(
            PublishDiagnosticsParams {
                uri: uri!("untitled-1"),
                version: Some(0),
                diagnostics: vec![
                    lsp::Diagnostic {
                        range: Range {
                            start: Position {
                                line: 0,
                                character: 6,
                            },
                            end: Position {
                                line: 0,
                                character: 7,
                            },
                        },
                        severity: Some(lsp::DiagnosticSeverity::WARNING),
                        code: Some(lsp::NumberOrString::String(String::from(
                            "lint/correctness/noUnusedVariables",
                        ))),
                        code_description: Some(lsp::CodeDescription {
                            href: "https://biomejs.dev/linter/rules/no-unused-variables"
                                .parse()
                                .unwrap(),
                        }),
                        source: Some(String::from("biome")),
                        message: String::from("This variable a is unused.",),
                        related_information: None,
                        tags: None,
                        data: None,
                    },
                    lsp::Diagnostic {
                        range: Range {
                            start: Position {
                                line: 0,
                                character: 13,
                            },
                            end: Position {
                                line: 0,
                                character: 14,
                            },
                        },
                        severity: Some(lsp::DiagnosticSeverity::ERROR),
                        code: Some(lsp::NumberOrString::String(String::from(
                            "lint/correctness/noConstAssign",
                        ))),
                        code_description: Some(CodeDescription {
                            href: "https://biomejs.dev/linter/rules/no-const-assign".parse()?
                        }),
                        source: Some(String::from("biome")),
                        message: String::from("Can't assign a because it's a constant.",),
                        related_information: Some(vec![lsp::DiagnosticRelatedInformation {
                            location: lsp::Location {
                                uri: uri!("untitled-1"),
                                range: Range {
                                    start: Position {
                                        line: 0,
                                        character: 6,
                                    },
                                    end: Position {
                                        line: 0,
                                        character: 7,
                                    },
                                },
                            },
                            message: "This is where the variable is defined as constant. "
                                .to_string(),
                        }]),
                        tags: None,
                        data: None,
                    }
                ],
            }
        ))
    );

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn pull_quick_fixes() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server.open_document("if(a === -0) {}").await?;

    let res: CodeActionResponse = server
        .request(
            "textDocument/codeAction",
            "pull_code_actions",
            CodeActionParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("document.js"),
                },
                range: Range {
                    start: Position {
                        line: 0,
                        character: 6,
                    },
                    end: Position {
                        line: 0,
                        character: 6,
                    },
                },
                context: CodeActionContext {
                    diagnostics: vec![fixable_diagnostic(0)?],
                    only: Some(vec![CodeActionKind::QUICKFIX]),
                    ..Default::default()
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
                partial_result_params: PartialResultParams {
                    partial_result_token: None,
                },
            },
        )
        .await?
        .context("codeAction returned None")?;

    let mut changes = HashMap::default();
    changes.insert(
        uri!("document.js"),
        vec![TextEdit {
            range: Range {
                start: Position {
                    line: 0,
                    character: 9,
                },
                end: Position {
                    line: 0,
                    character: 10,
                },
            },
            new_text: String::new(),
        }],
    );

    let expected_code_action = CodeActionOrCommand::CodeAction(CodeAction {
        title: String::from("Replace -0 with 0"),
        kind: Some(CodeActionKind::new(
            "quickfix.biome.suspicious.noCompareNegZero",
        )),
        diagnostics: Some(vec![fixable_diagnostic(0)?]),
        edit: Some(WorkspaceEdit {
            changes: Some(changes),
            document_changes: None,
            change_annotations: None,
        }),
        command: None,
        is_preferred: Some(true),
        disabled: None,
        data: None,
    });

    let mut suppression_changes = HashMap::default();
    suppression_changes.insert(
        uri!("document.js"),
        vec![TextEdit {
            range: Range {
                start: Position {
                    line: 0,
                    character: 0,
                },
                end: Position {
                    line: 0,
                    character: 0,
                },
            },
            new_text: String::from(
                "// biome-ignore lint/suspicious/noCompareNegZero: <explanation>\n",
            ),
        }],
    );

    let expected_inline_suppression_action = CodeActionOrCommand::CodeAction(CodeAction {
        title: String::from("Suppress rule lint/suspicious/noCompareNegZero for this line."),
        kind: Some(CodeActionKind::new("quickfix.suppressRule.inline.biome")),
        diagnostics: Some(vec![fixable_diagnostic(0)?]),
        edit: Some(WorkspaceEdit {
            changes: Some(suppression_changes),
            document_changes: None,
            change_annotations: None,
        }),
        command: None,
        is_preferred: None,
        disabled: None,
        data: None,
    });

    let mut top_level_changes = HashMap::default();
    top_level_changes.insert(
        uri!("document.js"),
        vec![TextEdit {
            range: Range {
                start: Position {
                    line: 0,
                    character: 0,
                },
                end: Position {
                    line: 0,
                    character: 0,
                },
            },
            new_text: String::from(
                "/** biome-ignore-all lint/suspicious/noCompareNegZero: <explanation> */\n",
            ),
        }],
    );

    let expected_top_level_suppression_action = CodeActionOrCommand::CodeAction(CodeAction {
        title: String::from("Suppress rule lint/suspicious/noCompareNegZero for the whole file."),
        kind: Some(CodeActionKind::new("quickfix.suppressRule.topLevel.biome")),
        diagnostics: Some(vec![fixable_diagnostic(0)?]),
        edit: Some(WorkspaceEdit {
            changes: Some(top_level_changes),
            document_changes: None,
            change_annotations: None,
        }),
        command: None,
        is_preferred: None,
        disabled: None,
        data: None,
    });

    assert_eq!(
        res,
        vec![
            expected_code_action,
            expected_inline_suppression_action,
            expected_top_level_suppression_action,
        ]
    );

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn pull_suppressions_when_query_and_signal_ranges_are_disjoint() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server
        .open_document("import * as foo from \"foo\";\nconst key = \"bar\";\nfoo[key];")
        .await?;

    let diagnostic = Diagnostic {
        range: Range {
            start: Position {
                line: 2,
                character: 0,
            },
            end: Position {
                line: 2,
                character: 8,
            },
        },
        severity: Some(DiagnosticSeverity::WARNING),
        code: Some(NumberOrString::String(String::from(
            "lint/performance/noDynamicNamespaceImportAccess",
        ))),
        source: Some(String::from("biome")),
        message: String::from("Avoid accessing namespace imports dynamically."),
        ..Default::default()
    };

    let res: CodeActionResponse = server
        .request(
            "textDocument/codeAction",
            "pull_code_actions",
            CodeActionParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("document.js"),
                },
                range: Range {
                    start: Position {
                        line: 2,
                        character: 4,
                    },
                    end: Position {
                        line: 2,
                        character: 4,
                    },
                },
                context: CodeActionContext {
                    diagnostics: vec![diagnostic.clone()],
                    only: Some(vec![CodeActionKind::QUICKFIX]),
                    ..Default::default()
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
                partial_result_params: PartialResultParams {
                    partial_result_token: None,
                },
            },
        )
        .await?
        .context("codeAction returned None")?;

    let action_kinds: Vec<_> = res
        .iter()
        .map(|action| match action {
            CodeActionOrCommand::CodeAction(action) => {
                assert_eq!(
                    action.diagnostics.as_deref(),
                    Some(std::slice::from_ref(&diagnostic))
                );
                assert!(action.edit.is_some());
                action.kind.clone().unwrap()
            }
            CodeActionOrCommand::Command(_) => panic!("expected code action"),
        })
        .collect();
    assert_eq!(
        action_kinds,
        [
            CodeActionKind::new("quickfix.suppressRule.inline.biome"),
            CodeActionKind::new("quickfix.suppressRule.topLevel.biome"),
        ]
    );

    server.close_document().await?;
    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn pull_quick_fixes_with_resolve() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize_with_resolve_support().await?;
    server.initialized().await?;

    server.open_document("if(a === -0) {}").await?;

    // Phase 1: request code actions — should return unresolved actions (no edit)
    let res: CodeActionResponse = server
        .request(
            "textDocument/codeAction",
            "pull_code_actions",
            CodeActionParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("document.js"),
                },
                range: Range {
                    start: Position {
                        line: 0,
                        character: 6,
                    },
                    end: Position {
                        line: 0,
                        character: 6,
                    },
                },
                context: CodeActionContext {
                    diagnostics: vec![fixable_diagnostic(0)?],
                    only: Some(vec![CodeActionKind::QUICKFIX]),
                    ..Default::default()
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
                partial_result_params: PartialResultParams {
                    partial_result_token: None,
                },
            },
        )
        .await?
        .context("codeAction returned None")?;

    // All actions should have data (resolve token) and no edit
    assert!(!res.is_empty(), "expected at least one code action");
    for action_or_command in &res {
        let CodeActionOrCommand::CodeAction(action) = action_or_command else {
            panic!("expected CodeAction, got Command");
        };
        assert!(
            action.edit.is_none(),
            "expected no edit in unresolved action, got edit in: {}",
            action.title
        );
        assert!(
            action.data.is_some(),
            "expected resolve data in action: {}",
            action.title
        );
    }

    // Phase 2: resolve the first action (the quickfix)
    let first_action = match &res[0] {
        CodeActionOrCommand::CodeAction(action) => action.clone(),
        _ => panic!("expected CodeAction"),
    };

    let resolved: CodeAction = server
        .request("codeAction/resolve", "resolve_code_action", first_action)
        .await?
        .context("codeAction/resolve returned None")?;

    // The resolved action should now have an edit
    assert!(resolved.edit.is_some(), "expected edit in resolved action");

    // Verify it's the correct fix (replace -0 with 0)
    let edit = resolved.edit.unwrap();
    let changes = edit.changes.unwrap();
    let edits = &changes[&uri!("document.js")];
    assert_eq!(edits.len(), 1);
    assert_eq!(edits[0].new_text, "");

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn pull_biome_quick_fixes() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server.open_document("if(a === -0) {}").await?;

    let res: CodeActionResponse = server
        .request(
            "textDocument/codeAction",
            "pull_code_actions",
            CodeActionParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("document.js"),
                },
                range: Range {
                    start: Position {
                        line: 0,
                        character: 6,
                    },
                    end: Position {
                        line: 0,
                        character: 10,
                    },
                },
                context: CodeActionContext {
                    diagnostics: vec![fixable_diagnostic(0)?],
                    only: Some(vec![CodeActionKind::new(
                        "quickfix.biome.suspicious.noCompareNegZero",
                    )]),
                    ..Default::default()
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
                partial_result_params: PartialResultParams {
                    partial_result_token: None,
                },
            },
        )
        .await?
        .context("codeAction returned None")?;

    let mut changes = HashMap::default();
    changes.insert(
        uri!("document.js"),
        vec![TextEdit {
            range: Range {
                start: Position {
                    line: 0,
                    character: 9,
                },
                end: Position {
                    line: 0,
                    character: 10,
                },
            },
            new_text: String::new(),
        }],
    );

    let expected_code_action = CodeActionOrCommand::CodeAction(CodeAction {
        title: String::from("Replace -0 with 0"),
        kind: Some(CodeActionKind::new(
            "quickfix.biome.suspicious.noCompareNegZero",
        )),
        diagnostics: Some(vec![fixable_diagnostic(0)?]),
        edit: Some(WorkspaceEdit {
            changes: Some(changes),
            document_changes: None,
            change_annotations: None,
        }),
        command: None,
        is_preferred: Some(true),
        disabled: None,
        data: None,
    });

    assert_eq!(res, vec![expected_code_action]);

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn pull_quick_fixes_include_unsafe() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let unsafe_fixable = Diagnostic {
        range: Range {
            start: Position {
                line: 0,
                character: 6,
            },
            end: Position {
                line: 0,
                character: 9,
            },
        },
        severity: Some(DiagnosticSeverity::ERROR),
        code: Some(NumberOrString::String(String::from(
            "lint/suspicious/noDoubleEquals",
        ))),
        code_description: None,
        source: Some(String::from("biome")),
        message: String::from("Use === instead of ==."),
        related_information: None,
        tags: None,
        data: None,
    };

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server.open_document("if(a == 0) {}").await?;

    let res: CodeActionResponse = server
        .request(
            "textDocument/codeAction",
            "pull_code_actions",
            CodeActionParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("document.js"),
                },
                range: Range {
                    start: Position {
                        line: 0,
                        character: 6,
                    },
                    end: Position {
                        line: 0,
                        character: 6,
                    },
                },
                context: CodeActionContext {
                    diagnostics: vec![unsafe_fixable.clone()],
                    only: Some(
                        DEFAULT_CODE_ACTION_CAPABILITIES
                            .iter()
                            .map(|s| CodeActionKind::from(*s))
                            .collect::<Vec<_>>(),
                    ),
                    ..Default::default()
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
                partial_result_params: PartialResultParams {
                    partial_result_token: None,
                },
            },
        )
        .await?
        .context("codeAction returned None")?;

    let mut changes = HashMap::<Uri, Vec<TextEdit>>::default();
    changes.insert(
        uri!("document.js"),
        vec![TextEdit {
            range: Range {
                start: Position {
                    line: 0,
                    character: 7,
                },
                end: Position {
                    line: 0,
                    character: 7,
                },
            },
            new_text: "=".to_string(),
        }],
    );

    let mut suppression_changes = HashMap::<Uri, Vec<TextEdit>>::default();
    suppression_changes.insert(
        uri!("document.js"),
        vec![TextEdit {
            range: Range {
                start: Position {
                    line: 0,
                    character: 0,
                },
                end: Position {
                    line: 0,
                    character: 0,
                },
            },
            new_text: String::from(
                "// biome-ignore lint/suspicious/noDoubleEquals: <explanation>\n",
            ),
        }],
    );

    let expected_inline_suppression_action = CodeActionOrCommand::CodeAction(CodeAction {
        title: String::from("Suppress rule lint/suspicious/noDoubleEquals for this line."),
        kind: Some(CodeActionKind::new("quickfix.suppressRule.inline.biome")),
        diagnostics: Some(vec![unsafe_fixable.clone()]),
        edit: Some(WorkspaceEdit {
            changes: Some(suppression_changes),
            document_changes: None,
            change_annotations: None,
        }),
        command: None,
        is_preferred: None,
        disabled: None,
        data: None,
    });

    let mut top_level_changes = HashMap::default();
    top_level_changes.insert(
        uri!("document.js"),
        vec![TextEdit {
            range: Range {
                start: Position {
                    line: 0,
                    character: 0,
                },
                end: Position {
                    line: 0,
                    character: 0,
                },
            },
            new_text: String::from(
                "/** biome-ignore-all lint/suspicious/noDoubleEquals: <explanation> */\n",
            ),
        }],
    );

    let expected_toplevel_suppression_action = CodeActionOrCommand::CodeAction(CodeAction {
        title: String::from("Suppress rule lint/suspicious/noDoubleEquals for the whole file."),
        kind: Some(CodeActionKind::new("quickfix.suppressRule.topLevel.biome")),
        diagnostics: Some(vec![unsafe_fixable.clone()]),
        edit: Some(WorkspaceEdit {
            changes: Some(top_level_changes),
            document_changes: None,
            change_annotations: None,
        }),
        command: None,
        is_preferred: None,
        disabled: None,
        data: None,
    });

    let mut unsafe_action_changes = HashMap::default();
    unsafe_action_changes.insert(
        uri!("document.js"),
        vec![TextEdit {
            range: Range {
                start: Position {
                    line: 0,
                    character: 7,
                },
                end: Position {
                    line: 0,
                    character: 7,
                },
            },
            new_text: String::from("="),
        }],
    );
    let unsafe_action = CodeActionOrCommand::CodeAction(CodeAction {
        title: String::from("Use === instead."),
        kind: Some(CodeActionKind::new(
            "quickfix.biome.suspicious.noDoubleEquals",
        )),
        diagnostics: Some(vec![unsafe_fixable]),
        edit: Some(WorkspaceEdit {
            changes: Some(unsafe_action_changes),
            document_changes: None,
            change_annotations: None,
        }),
        command: None,
        is_preferred: None,
        disabled: None,
        data: None,
    });

    assert_eq!(
        res,
        vec![
            unsafe_action,
            expected_inline_suppression_action,
            expected_toplevel_suppression_action,
        ]
    );

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn pull_diagnostics_for_rome_json() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, mut receiver) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    let incorrect_config = r#"{
        "formatter": {
            "indentStyle": "magic"
        }
    }"#;
    server
        .open_named_document(incorrect_config, uri!("biome.json"), "json")
        .await?;

    let notification = wait_for_notification(&mut receiver, |n| n.is_publish_diagnostics()).await;

    assert_eq!(
        notification,
        Some(ServerNotification::PublishDiagnostics(
            PublishDiagnosticsParams {
                uri: uri!("biome.json"),
                version: Some(0),
                diagnostics: vec![Diagnostic {
                    range: Range {
                        start: Position {
                            line: 2,
                            character: 27,
                        },
                        end: Position {
                            line: 2,
                            character: 34,
                        },
                    },
                    severity: Some(DiagnosticSeverity::ERROR),
                    code: Some(NumberOrString::String(String::from("deserialize",))),
                    code_description: None,
                    source: Some(String::from("biome")),
                    message: String::from("Found an unknown value `magic`.",),
                    related_information: None,
                    tags: None,
                    data: None,
                }],
            }
        ))
    );

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn plugin_load_error_show_message() -> Result<()> {
    let fs = MemoryFileSystem::default();
    let config = r#"{
        "css": {
            "linter": { "enabled": true }
        },
        "plugins": ["./plugin"],
        "linter": {
            "rules": { "correctness": { "noUnknownProperty": "error" } }
        }
    }"#;

    const INVALID_PLUGIN_CONTENT: &[u8] = br#"foo"#;

    fs.insert(to_utf8_file_path_buf(uri!("biome.json")), config);
    fs.insert(
        to_utf8_file_path_buf(uri!("plugin")),
        INVALID_PLUGIN_CONTENT,
    );

    let factory = ServerFactory::new_with_fs(Arc::new(fs));
    let (service, client) = factory.create().into_inner();

    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, mut receiver) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server.load_configuration().await?;

    let incorrect_config = r#"a {colr: blue;}"#;
    server
        .open_named_document(incorrect_config, uri!("document.css"), "css")
        .await?;

    let notification = wait_for_notification(&mut receiver, |n| n.is_show_message()).await;

    assert_eq!(notification, Some(ServerNotification::ShowMessage(ShowMessageParams {
        typ: MessageType::WARNING,
        message: "The plugin loading has failed. Biome will report only parsing errors until the file is fixed or its usage is disabled.".to_string(),
    })));

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn configuration_parse_error_show_message() -> Result<()> {
    let fs = MemoryFileSystem::default();
    let config = r#"{
        "formatter": { "enabled": true },
    }"#;

    fs.insert(to_utf8_file_path_buf(uri!("biome.json")), config);

    let factory = ServerFactory::new_with_fs(Arc::new(fs));
    let (service, client) = factory.create().into_inner();

    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, mut receiver) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server.load_configuration().await?;

    server.open_document("let a = 1;").await?;

    let notification = wait_for_notification(&mut receiver, |n| n.is_show_message()).await;

    assert_eq!(notification, Some(ServerNotification::ShowMessage(ShowMessageParams {
        typ: MessageType::WARNING,
        message: "The configuration file has errors. Biome won't process files until the configuration is fixed.".to_string(),
    })));

    // The document isn't processed while the configuration is broken.
    let res: Option<Option<Vec<TextEdit>>> = server
        .request(
            "textDocument/formatting",
            "formatting",
            DocumentFormattingParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("document.js"),
                },
                options: FormattingOptions {
                    tab_size: 4,
                    insert_spaces: false,
                    properties: HashMap::default(),
                    trim_trailing_whitespace: None,
                    insert_final_newline: None,
                    trim_final_newlines: None,
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
            },
        )
        .await?;
    assert_eq!(res.flatten(), None);

    // Opening another document doesn't repeat the warning. `didOpen` returns once
    // the server has handled it, so the sleep only lets the client handler forward
    // anything the server already sent.
    server
        .open_named_document("let b = 2;", uri!("other.js"), "javascript")
        .await?;
    sleep(Duration::from_millis(300)).await;
    while let Ok(notification) = receiver.try_recv() {
        assert!(
            !notification.is_show_message(),
            "unexpected notification: {notification:?}"
        );
    }

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn editorconfig_parse_error_show_message() -> Result<()> {
    let fs = MemoryFileSystem::default();
    let config = r#"{
        "formatter": { "useEditorconfig": true }
    }"#;

    fs.insert(to_utf8_file_path_buf(uri!("biome.json")), config);
    fs.insert(
        to_utf8_file_path_buf(uri!(".editorconfig")),
        "[*]\nindent_style = banana\n",
    );

    let factory = ServerFactory::new_with_fs(Arc::new(fs));
    let (service, client) = factory.create().into_inner();

    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, mut receiver) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server.load_configuration().await?;

    server.open_document("let a = 1;").await?;

    let notification = wait_for_notification(&mut receiver, |n| n.is_show_message()).await;

    assert_eq!(notification, Some(ServerNotification::ShowMessage(ShowMessageParams {
        typ: MessageType::WARNING,
        message: "The .editorconfig file has errors. Biome won't process files until the file is fixed or its usage is disabled.".to_string(),
    })));

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn plugin_rewrite_pull_diagnostics() -> Result<()> {
    let fs = MemoryFileSystem::default();

    let config = r#"{
        "plugins": ["useConsoleInfo.grit"],
        "linter": {
            "rules": { "recommended": false }
        }
    }"#;

    let plugin = br#"language js

`console.log($msg)` as $call where {
    register_diagnostic(
        span = $call,
        message = "Use console.info instead of console.log.",
        severity = "warn"
    ),
    $call => `console.info($msg)`
}"#;

    fs.insert(to_utf8_file_path_buf(uri!("biome.json")), config);
    fs.insert(to_utf8_file_path_buf(uri!("useConsoleInfo.grit")), plugin);

    let factory = ServerFactory::new_with_fs(Arc::new(fs));
    let (service, client) = factory.create().into_inner();

    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, mut receiver) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server.load_configuration().await?;

    server
        .open_named_document("console.log(\"hello\");", uri!("document.js"), "javascript")
        .await?;

    let notification = wait_for_notification(&mut receiver, |n| n.is_publish_diagnostics()).await;

    // Verify that the plugin diagnostic is emitted
    if let Some(ServerNotification::PublishDiagnostics(params)) = &notification {
        assert!(
            !params.diagnostics.is_empty(),
            "Expected at least one diagnostic"
        );
        let diag = &params.diagnostics[0];
        assert_eq!(diag.severity, Some(lsp::DiagnosticSeverity::WARNING));
        assert_eq!(
            diag.code,
            Some(lsp::NumberOrString::String(String::from("plugin")))
        );
        assert!(
            diag.message.contains("console.info"),
            "Diagnostic message should mention console.info, got: {}",
            diag.message
        );
    } else {
        panic!("Expected PublishDiagnostics, got {notification:?}");
    }

    server.close_document().await?;
    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn pull_plugin_code_action_at_diagnostic_start() -> Result<()> {
    let fs = MemoryFileSystem::default();
    let config = r#"{
        "plugins": ["useConsoleInfo.grit"],
        "linter": {
            "rules": { "recommended": false }
        }
    }"#;
    let plugin = br#"language js

`console.log($msg)` as $call where {
    register_diagnostic(
        span = $call,
        message = "Use console.info instead of console.log.",
        severity = "warn"
    ),
    $call => `console.info($msg)`
}"#;

    fs.insert(to_utf8_file_path_buf(uri!("biome.json")), config);
    fs.insert(to_utf8_file_path_buf(uri!("useConsoleInfo.grit")), plugin);

    let factory = ServerFactory::new_with_fs(Arc::new(fs));
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, mut receiver) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;
    server.load_configuration().await?;
    server
        .open_named_document("console.log(\"hello\");", uri!("document.js"), "javascript")
        .await?;

    let notification = wait_for_notification(&mut receiver, |n| n.is_publish_diagnostics()).await;
    let Some(ServerNotification::PublishDiagnostics(params)) = notification else {
        panic!("expected plugin diagnostics");
    };
    let [diagnostic] = params.diagnostics.as_slice() else {
        panic!("expected one plugin diagnostic: {params:?}");
    };

    let res: CodeActionResponse = server
        .request(
            "textDocument/codeAction",
            "pull_code_actions",
            CodeActionParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("document.js"),
                },
                range: Range {
                    start: Position {
                        line: 0,
                        character: 0,
                    },
                    end: Position {
                        line: 0,
                        character: 0,
                    },
                },
                context: CodeActionContext {
                    diagnostics: vec![diagnostic.clone()],
                    only: Some(vec![CodeActionKind::QUICKFIX]),
                    ..Default::default()
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
                partial_result_params: PartialResultParams {
                    partial_result_token: None,
                },
            },
        )
        .await?
        .context("codeAction returned None")?;

    let plugin_kind = Some(CodeActionKind::new("quickfix.biome.plugin"));
    let [action] = res
        .iter()
        .filter_map(|action| match action {
            CodeActionOrCommand::CodeAction(action) if action.kind == plugin_kind => Some(action),
            _ => None,
        })
        .collect::<Vec<_>>()[..]
    else {
        panic!("expected one plugin code action: {res:?}");
    };
    assert_eq!(action.title, "Rewrite suggested by plugin `useConsoleInfo`");
    assert!(action.edit.is_some());

    server.close_document().await?;
    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn pull_js_plugin_code_action_when_query_and_diagnostic_ranges_are_disjoint() -> Result<()> {
    let fs = MemoryFileSystem::default();
    let config = r#"{
        "plugins": ["renameReference.js"],
        "linter": {
            "rules": { "recommended": false }
        }
    }"#;
    let plugin = br#"import { ast, createMutation, defineRule, factory, registerDiagnostic } from "@biomejs/runtime/plugin";

export const renameReference = defineRule({
    query: ast("JS_REFERENCE_IDENTIFIER", { semantic: true }),
    run(node, { model }) {
        const binding = model.binding(node);
        if (!binding) return;

        const mutation = createMutation(binding.syntax());
        mutation.replaceToken(node.token("valueToken"), factory.token("IDENT", "renamed"));
        registerDiagnostic(binding.syntax(), "warning", "Rename the reference.", {
            mutation,
            message: "Rename reference",
            kind: "safe",
        });
    },
});"#;

    fs.insert(to_utf8_file_path_buf(uri!("biome.json")), config);
    fs.insert(to_utf8_file_path_buf(uri!("renameReference.js")), plugin);

    let factory = ServerFactory::new_with_fs(Arc::new(fs));
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, mut receiver) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;
    server.load_configuration().await?;
    server
        .open_named_document("let value = 1;\nvalue;", uri!("document.js"), "javascript")
        .await?;

    let notification = wait_for_notification(&mut receiver, |n| n.is_publish_diagnostics()).await;
    let Some(ServerNotification::PublishDiagnostics(params)) = notification else {
        panic!("expected plugin diagnostics");
    };
    let [diagnostic] = params.diagnostics.as_slice() else {
        panic!("expected one plugin diagnostic: {params:?}");
    };

    let res: CodeActionResponse = server
        .request(
            "textDocument/codeAction",
            "pull_code_actions",
            CodeActionParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("document.js"),
                },
                range: diagnostic.range,
                context: CodeActionContext {
                    diagnostics: vec![diagnostic.clone()],
                    only: Some(vec![CodeActionKind::QUICKFIX]),
                    ..Default::default()
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
                partial_result_params: PartialResultParams {
                    partial_result_token: None,
                },
            },
        )
        .await?
        .context("codeAction returned None")?;

    let plugin_kind = Some(CodeActionKind::new("quickfix.biome.plugin"));
    let [action] = res
        .iter()
        .filter_map(|action| match action {
            CodeActionOrCommand::CodeAction(action) if action.kind == plugin_kind => Some(action),
            _ => None,
        })
        .collect::<Vec<_>>()[..]
    else {
        panic!("expected one JavaScript plugin code action: {res:?}");
    };
    assert_eq!(action.title, "Rename reference");
    assert!(action.edit.is_some());

    server.close_document().await?;
    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn reloads_js_plugin_when_its_files_change() -> Result<()> {
    let write_plugin = |fs: &MemoryFileSystem, message: &str| {
        fs.insert(
            to_utf8_file_path_buf(uri!("plugin.js")),
            format!(
                r#"import {{ ast, defineRule, registerDiagnostic }} from "@biomejs/runtime/plugin";
                import {{ suffix }} from "./helper.js";
                export default defineRule({{
                    query: ast("JS_MODULE"),
                    run: (node) => registerDiagnostic(node, "error", `{message} ${{suffix}}`),
                }});"#
            ),
        );
    };
    let write_helper = |fs: &MemoryFileSystem, suffix: &str| {
        fs.insert(
            to_utf8_file_path_buf(uri!("helper.js")),
            format!(r#"export const suffix = "{suffix}";"#),
        );
    };

    let fs = Arc::new(MemoryFileSystem::default());
    fs.insert(
        to_utf8_file_path_buf(uri!("biome.json")),
        r#"{ "plugins": ["./plugin.js"], "linter": { "rules": { "recommended": false } } }"#,
    );
    write_plugin(&fs, "one");
    write_helper(&fs, "a");

    let factory = ServerFactory::new_with_fs(fs.clone());
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);
    let (sender, mut receiver) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;
    server.load_configuration().await?;
    server.open_document("export {};").await?;

    let published_messages = |messages: &'static [&'static str]| {
        move |notification: &ServerNotification| {
            matches!(
                notification,
                ServerNotification::PublishDiagnostics(params)
                    if params.diagnostics.iter().map(|d| d.message.as_str()).eq(messages.iter().copied())
            )
        }
    };
    // Handles a change like the workspace watcher, which can't watch a file system in memory.
    let workspace = factory.workspace();
    let db_state = factory.db_state();
    let change = |uri: Uri| {
        let changed_path = to_utf8_file_path_buf(uri);
        workspace
            .with_client(&db_state, ClientId::new(0))
            .reload_plugins(|path| path == changed_path);
    };

    wait_for_notification(&mut receiver, published_messages(&["one a"]))
        .await
        .context("expected the diagnostic of the initial plugin")?;

    write_plugin(&fs, "two");
    change(uri!("plugin.js"));
    wait_for_notification(&mut receiver, published_messages(&["two a"]))
        .await
        .context("expected the diagnostic of the changed plugin")?;

    write_helper(&fs, "b");
    change(uri!("helper.js"));
    wait_for_notification(&mut receiver, published_messages(&["two b"]))
        .await
        .context("expected the diagnostic of the changed import")?;

    // A plugin that fails to load must be loaded again once its files are fixed.
    fs.remove(&to_utf8_file_path_buf(uri!("helper.js")));
    change(uri!("helper.js"));
    wait_for_notification(&mut receiver, published_messages(&[]))
        .await
        .context("expected no diagnostics while the plugin is broken")?;

    // The plugin stays broken because of another import.
    fs.insert(
        to_utf8_file_path_buf(uri!("plugin.js")),
        r#"import "./created-later.js";"#,
    );
    change(uri!("plugin.js"));
    write_plugin(&fs, "two");
    write_helper(&fs, "c");
    change(uri!("helper.js"));
    wait_for_notification(&mut receiver, published_messages(&["two c"]))
        .await
        .context("expected the diagnostic of the fixed plugin")?;

    server.close_document().await?;
    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn recovers_from_plugin_errors_outside_of_the_workspace_folders() -> Result<()> {
    let uri = |name: &str| Uri::from_str(&format!("{}/{name}", external_root())).unwrap();
    fn external_root() -> &'static str {
        if cfg!(windows) {
            "file:///z%3A/external"
        } else {
            "file:///external"
        }
    }
    let plugin_path = to_utf8_file_path_buf(uri("plugin.grit"));
    let write_plugin = |fs: &MemoryFileSystem, message: &str| {
        fs.insert(
            plugin_path.clone(),
            format!(
                "language js\n`foo()` as $call where {{ register_diagnostic(span=$call, message=\"{message}\") }}"
            ),
        );
    };

    let fs = Arc::new(MemoryFileSystem::default());
    fs.insert(to_utf8_file_path_buf(uri!("biome.json")), "{}");
    fs.insert(
        to_utf8_file_path_buf(uri("biome.json")),
        r#"{ "plugins": ["./plugin.grit"], "linter": { "rules": { "recommended": false } } }"#,
    );
    write_plugin(&fs, "one");

    let factory = ServerFactory::new_with_fs(fs.clone());
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);
    let (sender, mut receiver) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;
    server.load_configuration().await?;
    server
        .open_named_document("foo();", uri("file.js"), "javascript")
        .await?;

    let published_messages = |messages: &'static [&'static str]| {
        move |notification: &ServerNotification| {
            matches!(
                notification,
                ServerNotification::PublishDiagnostics(params)
                    if params.diagnostics.iter().map(|d| d.message.as_str()).eq(messages.iter().copied())
            )
        }
    };
    let workspace = factory.workspace();
    let db_state = factory.db_state();
    let reload = || {
        workspace
            .with_client(&db_state, ClientId::new(0))
            .reload_plugins(|path| path == plugin_path);
    };

    wait_for_notification(&mut receiver, published_messages(&["one"]))
        .await
        .context("expected the diagnostic of the initial plugin")?;

    fs.insert(plugin_path.clone(), "language js\n`");
    reload();
    wait_for_notification(&mut receiver, published_messages(&[]))
        .await
        .context("expected no diagnostics while the plugin is broken")?;

    write_plugin(&fs, "two");
    reload();
    wait_for_notification(&mut receiver, published_messages(&["two"]))
        .await
        .context("expected the diagnostic of the fixed plugin")?;

    server.shutdown().await?;
    reader.abort();
    Ok(())
}

#[tokio::test]
async fn pull_diagnostics_for_css_files() -> Result<()> {
    let fs = MemoryFileSystem::default();
    let config = r#"{
        "css": {
            "linter": { "enabled": true }
        },
        "linter": {
            "rules": { "correctness": { "noUnknownProperty": "error" } }
        }
    }"#;

    fs.insert(to_utf8_file_path_buf(uri!("biome.json")), config);

    let factory = ServerFactory::new_with_fs(Arc::new(fs));
    let (service, client) = factory.create().into_inner();

    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, mut receiver) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server.load_configuration().await?;

    let incorrect_config = r#"a {colr: blue;}"#;
    server
        .open_named_document(incorrect_config, uri!("document.css"), "css")
        .await?;

    let notification = wait_for_notification(&mut receiver, |n| n.is_publish_diagnostics()).await;

    assert_eq!(
        notification,
        Some(ServerNotification::PublishDiagnostics(
            PublishDiagnosticsParams {
                uri: uri!("document.css"),
                version: Some(0),
                diagnostics: vec![Diagnostic {
                    range: Range {
                        start: Position {
                            line: 0,
                            character: 3,
                        },
                        end: Position {
                            line: 0,
                            character: 7,
                        },
                    },
                    severity: Some(DiagnosticSeverity::ERROR),
                    code: Some(NumberOrString::String(String::from(
                        "lint/correctness/noUnknownProperty"
                    ))),
                    code_description: Some(CodeDescription {
                        href: "https://biomejs.dev/linter/rules/no-unknown-property".parse()?
                    }),
                    source: Some(String::from("biome")),
                    message: String::from("Unknown property is not allowed.",),
                    related_information: None,
                    tags: None,
                    data: None,
                }],
            }
        ))
    );

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn pull_diagnostics_for_htm_files() -> Result<()> {
    let fs = MemoryFileSystem::default();
    let config = r#"{
        "html": {
            "linter": { "enabled": true }
        }
    }"#;

    fs.insert(to_utf8_file_path_buf(uri!("biome.json")), config);

    let factory = ServerFactory::new_with_fs(Arc::new(fs));
    let (service, client) = factory.create().into_inner();

    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, mut receiver) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server.load_configuration().await?;

    let invalid_html = r#"<div scope="col"></div>"#;
    server
        // VS Code assigns the `html` language identifier to `.htm` files.
        .open_named_document(invalid_html, uri!("document.htm"), "html")
        .await?;

    let notification = wait_for_notification(&mut receiver, |n| n.is_publish_diagnostics()).await;

    assert_eq!(
        notification,
        Some(ServerNotification::PublishDiagnostics(
            PublishDiagnosticsParams {
                uri: uri!("document.htm"),
                version: Some(0),
                diagnostics: vec![Diagnostic {
                    range: Range {
                        start: Position {
                            line: 0,
                            character: 5,
                        },
                        end: Position {
                            line: 0,
                            character: 16,
                        },
                    },
                    severity: Some(DiagnosticSeverity::ERROR),
                    code: Some(NumberOrString::String(String::from(
                        "lint/a11y/noHeaderScope"
                    ))),
                    code_description: Some(CodeDescription {
                        href: "https://biomejs.dev/linter/rules/no-header-scope".parse()?
                    }),
                    source: Some(String::from("biome")),
                    message: String::from(
                        "Avoid using the scope attribute on elements other than th elements.",
                    ),
                    related_information: None,
                    tags: None,
                    data: None,
                }],
            }
        ))
    );

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn pull_diagnostics_for_svg_files() -> Result<()> {
    let fs = MemoryFileSystem::default();
    let config = r#"{
        "html": {
            "formatter": { "enabled": true }
        }
    }"#;

    fs.insert(to_utf8_file_path_buf(uri!("biome.json")), config);

    let factory = ServerFactory::new_with_fs(Arc::new(fs));
    let (service, client) = factory.create().into_inner();

    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, mut receiver) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server.load_configuration().await?;

    let incorrect_config = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><circle cx="50" cy="50" r="40" fill="red" /></svg>"#;
    server
        .open_named_document(incorrect_config, uri!("document.svg"), "xml")
        .await?;

    let notification = wait_for_notification(&mut receiver, |n| n.is_publish_diagnostics()).await;

    assert_eq!(
        notification,
        Some(ServerNotification::PublishDiagnostics(
            PublishDiagnosticsParams {
                uri: uri!("document.svg"),
                version: Some(0),
                diagnostics: vec![Diagnostic {
                    range: Range {
                        start: Position {
                            line: 0,
                            character: 0,
                        },
                        end: Position {
                            line: 0,
                            character: 112,
                        },
                    },
                    severity: Some(DiagnosticSeverity::ERROR),
                    code: Some(NumberOrString::String(String::from(
                        "lint/a11y/noSvgWithoutTitle"
                    ))),
                    code_description: Some(CodeDescription {
                        href: "https://biomejs.dev/linter/rules/no-svg-without-title".parse()?
                    }),
                    source: Some(String::from("biome")),
                    message: String::from("Alternative text title element cannot be empty",),
                    related_information: None,
                    tags: None,
                    data: None,
                }],
            }
        ))
    );

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn no_code_actions_for_ignored_json_files() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, mut receiver) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    let incorrect_config = r#"{
       "name": "test"
    }"#;
    server
        .open_named_document(
            incorrect_config,
            uri!("./node_modules/preact/package.json"),
            "json",
        )
        .await?;

    let notification = wait_for_notification(&mut receiver, |n| n.is_publish_diagnostics()).await;

    assert_eq!(
        notification,
        Some(ServerNotification::PublishDiagnostics(
            PublishDiagnosticsParams {
                uri: uri!("./node_modules/preact/package.json"),
                version: Some(0),
                diagnostics: vec![],
            }
        ))
    );
    let res: CodeActionResponse = server
        .request(
            "textDocument/codeAction",
            "pull_code_actions",
            CodeActionParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("./node_modules/preact/package.json"),
                },
                range: Range {
                    start: Position {
                        line: 0,
                        character: 7,
                    },
                    end: Position {
                        line: 0,
                        character: 7,
                    },
                },
                context: CodeActionContext {
                    diagnostics: vec![],
                    ..Default::default()
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
                partial_result_params: PartialResultParams {
                    partial_result_token: None,
                },
            },
        )
        .await?
        .context("codeAction returned None")?;

    assert_eq!(res, vec![]);

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn pull_code_actions_with_import_sorting() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server
        .open_document(
            r#"
import z from "zod";
import { test } from "./test";
import { describe } from "node:test";

export { describe, test, z };

if(a === -0) {}
"#,
        )
        .await?;

    let res: CodeActionResponse = server
        .request(
            "textDocument/codeAction",
            "pull_code_actions",
            CodeActionParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("document.js"),
                },
                range: Range {
                    start: Position {
                        line: 0,
                        character: 6,
                    },
                    end: Position {
                        line: 0,
                        character: 10,
                    },
                },
                context: CodeActionContext {
                    diagnostics: vec![fixable_diagnostic(0)?],
                    ..Default::default()
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
                partial_result_params: PartialResultParams {
                    partial_result_token: None,
                },
            },
        )
        .await?
        .context("codeAction returned None")?;

    let mut changes = HashMap::default();
    changes.insert(
        uri!("document.js"),
        vec![
            TextEdit {
                range: Range {
                    start: Position {
                        line: 1,
                        character: 7,
                    },
                    end: Position {
                        line: 1,
                        character: 8,
                    },
                },
                new_text: String::from("{ describe }"),
            },
            TextEdit {
                range: Range {
                    start: Position {
                        line: 1,
                        character: 15,
                    },
                    end: Position {
                        line: 1,
                        character: 18,
                    },
                },
                new_text: String::from("node:test"),
            },
            TextEdit {
                range: Range {
                    start: Position {
                        line: 2,
                        character: 7,
                    },
                    end: Position {
                        line: 2,
                        character: 15,
                    },
                },
                new_text: String::from("z"),
            },
            TextEdit {
                range: Range {
                    start: Position {
                        line: 2,
                        character: 22,
                    },
                    end: Position {
                        line: 2,
                        character: 28,
                    },
                },
                new_text: String::from("zod"),
            },
            TextEdit {
                range: Range {
                    start: Position {
                        line: 3,
                        character: 9,
                    },
                    end: Position {
                        line: 3,
                        character: 17,
                    },
                },
                new_text: String::from("test"),
            },
            TextEdit {
                range: Range {
                    start: Position {
                        line: 3,
                        character: 26,
                    },
                    end: Position {
                        line: 3,
                        character: 35,
                    },
                },
                new_text: String::from("./test"),
            },
        ],
    );

    let expected_code_action = CodeActionOrCommand::CodeAction(CodeAction {
        title: String::from("Organize imports and exports (Biome)"),
        kind: Some(CodeActionKind::new("source.organizeImports.biome")),
        diagnostics: None,
        edit: Some(WorkspaceEdit {
            changes: Some(changes),
            document_changes: None,
            change_annotations: None,
        }),
        command: None,
        is_preferred: Some(true),
        disabled: None,
        data: None,
    });

    let mut top_level_changes = HashMap::default();
    top_level_changes.insert(
        uri!("document.js"),
        vec![TextEdit {
            range: Range {
                start: Position {
                    line: 0,
                    character: 0,
                },
                end: Position {
                    line: 0,
                    character: 0,
                },
            },
            new_text: String::from(
                "/** biome-ignore-all assist/source/organizeImports: <explanation> */\n",
            ),
        }],
    );

    let mut inline_changes = HashMap::default();
    inline_changes.insert(
        uri!("document.js"),
        vec![TextEdit {
            range: Range {
                start: Position {
                    line: 1,
                    character: 0,
                },
                end: Position {
                    line: 1,
                    character: 0,
                },
            },
            new_text: String::from(
                "// biome-ignore assist/source/organizeImports: <explanation>\n",
            ),
        }],
    );

    let expected_toplevel_suppression_action = CodeActionOrCommand::CodeAction(CodeAction {
        title: String::from("Suppress action assist/source/organizeImports for the whole file."),
        kind: Some(CodeActionKind::new("quickfix.suppressRule.topLevel.biome")),
        diagnostics: None,
        edit: Some(WorkspaceEdit {
            changes: Some(top_level_changes),
            document_changes: None,
            change_annotations: None,
        }),
        command: None,
        is_preferred: None,
        disabled: None,
        data: None,
    });

    let expected_line_suppression_action = CodeActionOrCommand::CodeAction(CodeAction {
        title: String::from("Suppress action assist/source/organizeImports for this line."),
        kind: Some(CodeActionKind::new("quickfix.suppressRule.inline.biome")),
        diagnostics: None,
        edit: Some(WorkspaceEdit {
            changes: Some(inline_changes),
            document_changes: None,
            change_annotations: None,
        }),
        command: None,
        is_preferred: None,
        disabled: None,
        data: None,
    });

    assert_eq!(
        res,
        vec![
            expected_code_action,
            expected_line_suppression_action,
            expected_toplevel_suppression_action
        ]
    );

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn pull_organize_imports_when_only_filter_is_set_issue_9741() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize_with_resolve_support().await?;
    server.initialized().await?;

    server
        .open_document(
            r#"
import z from "zod";
import { test } from "./test";
import { describe } from "node:test";

export { describe, test, z };
"#,
        )
        .await?;

    // Request code actions with only: ["source.organizeImports.biome"]
    // This is what editors like Zed send when configured with
    // "code_actions_on_format": { "source.organizeImports.biome": true }
    let res: CodeActionResponse = server
        .request(
            "textDocument/codeAction",
            "pull_code_actions",
            CodeActionParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("document.js"),
                },
                range: Range {
                    start: Position {
                        line: 0,
                        character: 0,
                    },
                    end: Position {
                        line: 6,
                        character: 0,
                    },
                },
                context: CodeActionContext {
                    diagnostics: vec![Diagnostic {
                        range: Range {
                            start: Position {
                                line: 1,
                                character: 0,
                            },
                            end: Position {
                                line: 1,
                                character: 19,
                            },
                        },
                        severity: Some(DiagnosticSeverity::INFORMATION),
                        code: Some(NumberOrString::String(String::from(
                            "assist/source/organizeImports",
                        ))),
                        source: Some(String::from("biome")),
                        message: String::from("The imports and exports are not sorted."),
                        ..Default::default()
                    }],
                    only: Some(vec![CodeActionKind::new("source.organizeImports.biome")]),
                    ..Default::default()
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
                partial_result_params: PartialResultParams {
                    partial_result_token: None,
                },
            },
        )
        .await?
        .context("codeAction returned None")?;

    // The response must contain the organize imports action.
    // Before the fix for #9741, this returned an empty array because the
    // "source.organizeImports.biome" filter was not matching the action category.
    assert!(
        !res.is_empty(),
        "Expected at least one code action, but got an empty response"
    );

    let action = match &res[0] {
        CodeActionOrCommand::CodeAction(action) => action,
        other => panic!("Expected CodeAction, got {:?}", other),
    };

    assert_eq!(action.title, "Apply safe fix for organizeImports");
    assert_eq!(
        action.kind,
        Some(CodeActionKind::new("source.organizeImports.biome"))
    );

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn resolve_organize_imports_action_issue_9812() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize_with_resolve_support().await?;
    server.initialized().await?;

    server
        .open_document(
            r#"
import z from "zod";
import { test } from "./test";
import { describe } from "node:test";

export { describe, test, z };
"#,
        )
        .await?;

    // Request code actions with only: ["source.organizeImports.biome"]
    // This is less to behave like #9741's test, and more to make it so that I only get a single
    // code action back from the server.
    let res: CodeActionResponse = server
        .request(
            "textDocument/codeAction",
            "pull_code_actions",
            CodeActionParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("document.js"),
                },
                range: Range {
                    start: Position {
                        line: 0,
                        character: 0,
                    },
                    end: Position {
                        line: 6,
                        character: 0,
                    },
                },
                context: CodeActionContext {
                    diagnostics: vec![Diagnostic {
                        range: Range {
                            start: Position {
                                line: 1,
                                character: 0,
                            },
                            end: Position {
                                line: 1,
                                character: 19,
                            },
                        },
                        severity: Some(DiagnosticSeverity::INFORMATION),
                        code: Some(NumberOrString::String(String::from(
                            "assist/source/organizeImports",
                        ))),
                        source: Some(String::from("biome")),
                        message: String::from("The imports and exports are not sorted."),
                        ..Default::default()
                    }],
                    only: Some(vec![CodeActionKind::new("source.organizeImports.biome")]),
                    ..Default::default()
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
                partial_result_params: PartialResultParams {
                    partial_result_token: None,
                },
            },
        )
        .await?
        .context("codeAction returned None")?;

    // This is already fixed and proven in #9741
    assert!(
        !res.is_empty(),
        "Expected at least one code action, but got an empty response"
    );

    let action = match &res[0] {
        CodeActionOrCommand::CodeAction(action) => action,
        other => panic!("Expected CodeAction, got {:?}", other),
    };

    assert_eq!(action.title, "Apply safe fix for organizeImports");
    assert_eq!(
        action.kind,
        Some(CodeActionKind::new("source.organizeImports.biome"))
    );
    // With resolve support, the edit should be deferred so we need to call resolve in order to get
    // the changes back.
    assert!(
        action.edit.is_none(),
        "expected no edit in unresolved action"
    );

    // With the changes in #9812 this now succeeds, if you comment out the changes in #9812 this
    // part will fail with an `Internal error: The rule doesn't exist`.
    let action_to_resolve = action.clone();
    let resolved: CodeAction = server
        .request(
            "codeAction/resolve",
            "resolve_code_action",
            action_to_resolve,
        )
        .await?
        .context("codeAction/resolve returned None")?;

    assert!(resolved.edit.is_some(), "expected edit in resolved action");
    let edit = resolved.edit.unwrap();
    let changes = edit.changes.unwrap();
    let edits = &changes[&uri!("document.js")];
    assert!(
        !edits.is_empty(),
        "expected at least one text edit for the organize imports fix"
    );

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn organize_imports_embedded_offsets_issue_8177() -> Result<()> {
    let imports = "import { ref } from 'vue'
import { useMagicKeys } from '@vueuse/core'
import { useRemoteModel } from '~/models/remote-model'
import { useLogModel } from '~/models/log-model'
import { useUiModel } from '~/models/ui-model'
";
    let sorted = "import { useMagicKeys } from '@vueuse/core'
import { ref } from 'vue'
import { useLogModel } from '~/models/log-model'
import { useRemoteModel } from '~/models/remote-model'
import { useUiModel } from '~/models/ui-model'
";
    for (uri, language, prefix, suffix) in [
        (
            uri!("document.vue"),
            "vue",
            "<template>\n    <v-app-bar>\n        \n    </v-app-bar>\n</template>\n\n<script setup lang=\"ts\">\n",
            "</script>\n",
        ),
        (
            uri!("document.svelte"),
            "svelte",
            "<div>é</div>\n<script lang=\"ts\">\n",
            "</script>\n",
        ),
        (uri!("document.astro"), "astro", "---\n", "---\n<div />\n"),
    ] {
        for full_support in [false, true] {
            for resolve in [false, true] {
                let fs = MemoryFileSystem::default();
                fs.insert(
                    to_utf8_file_path_buf(uri!("biome.json")),
                    serde_json::json!({
                        "linter": { "enabled": false },
                        "html": { "experimentalFullSupportEnabled": full_support }
                    })
                    .to_string(),
                );
                let factory = ServerFactory::new_with_fs(Arc::new(fs));
                let (service, client) = factory.create().into_inner();
                let (stream, sink) = client.split();
                let mut server = Server::new(service);
                let (sender, _receiver) = channel(CHANNEL_BUFFER_SIZE);
                let reader = tokio::spawn(client_handler(stream, sink, sender));
                if resolve {
                    server.initialize_with_resolve_support().await?;
                } else {
                    server.initialize().await?;
                }
                server.initialized().await?;
                let input = format!("{prefix}{imports}{suffix}");
                server
                    .open_named_document(&input, uri.clone(), language)
                    .await?;
                let actions: CodeActionResponse = server
                    .request(
                        "textDocument/codeAction",
                        "code_actions",
                        CodeActionParams {
                            text_document: TextDocumentIdentifier { uri: uri.clone() },
                            range: Range::new(
                                Position::default(),
                                Position::new(input.lines().count() as u32, 0),
                            ),
                            context: CodeActionContext {
                                diagnostics: vec![],
                                only: Some(vec![CodeActionKind::new(
                                    "source.organizeImports.biome",
                                )]),
                                trigger_kind: None,
                            },
                            work_done_progress_params: Default::default(),
                            partial_result_params: Default::default(),
                        },
                    )
                    .await?
                    .context("codeAction returned None")?;
                assert_eq!(
                    actions.len(),
                    1,
                    "{language}, full={full_support}, resolve={resolve}"
                );
                let CodeActionOrCommand::CodeAction(mut action) =
                    actions.into_iter().next().unwrap()
                else {
                    panic!("Expected a code action");
                };
                if resolve {
                    assert!(action.edit.is_none());
                    action = server
                        .request("codeAction/resolve", "resolve_code_action", action)
                        .await?
                        .context("codeAction/resolve returned None")?;
                }
                let edits = action.edit.unwrap().changes.unwrap().remove(&uri).unwrap();
                assert!(!edits.is_empty());
                let changes = edits
                    .into_iter()
                    .rev()
                    .map(|edit| TextDocumentContentChangeEvent {
                        range: Some(edit.range),
                        range_length: None,
                        text: edit.new_text,
                    })
                    .collect();
                let output = crate::utils::apply_document_changes(
                    biome_lsp_converters::negotiated_encoding(&ClientCapabilities::default()),
                    input,
                    changes,
                );
                assert_eq!(
                    output,
                    format!("{prefix}{sorted}{suffix}"),
                    "{language}, full={full_support}, resolve={resolve}"
                );
                server.shutdown().await?;
                reader.abort();
            }
        }
    }
    Ok(())
}

#[tokio::test]
async fn pull_action_in_astro_expression_after_frontmatter_issue_12433() -> Result<()> {
    let uri = uri!("document.astro");
    let input = "---\nconst value = true;\n---\n{true && <div class=\"px-2 p-4\" />}\n";
    for resolve in [false, true] {
        let fs = MemoryFileSystem::default();
        fs.insert(
            to_utf8_file_path_buf(uri!("biome.json")),
            serde_json::json!({
                "html": { "experimentalFullSupportEnabled": true },
                "linter": {
                    "rules": {
                        "recommended": false,
                        "nursery": { "useTailwindSortedClasses": "error" }
                    }
                }
            })
            .to_string(),
        );
        let factory = ServerFactory::new_with_fs(Arc::new(fs));
        let (service, client) = factory.create().into_inner();
        let (stream, sink) = client.split();
        let mut server = Server::new(service);
        let (sender, _receiver) = channel(CHANNEL_BUFFER_SIZE);
        let reader = tokio::spawn(client_handler(stream, sink, sender));
        if resolve {
            server.initialize_with_resolve_support().await?;
        } else {
            server.initialize().await?;
        }
        server.initialized().await?;
        server
            .open_named_document(input, uri.clone(), "astro")
            .await?;

        // The cursor sits on the first class name.
        let cursor = Position::new(3, 21);
        let actions: CodeActionResponse = server
            .request(
                "textDocument/codeAction",
                "code_actions",
                CodeActionParams {
                    text_document: TextDocumentIdentifier { uri: uri.clone() },
                    range: Range::new(cursor, cursor),
                    context: CodeActionContext {
                        diagnostics: vec![],
                        only: Some(vec![CodeActionKind::new(
                            "quickfix.biome.nursery.useTailwindSortedClasses",
                        )]),
                        trigger_kind: None,
                    },
                    work_done_progress_params: Default::default(),
                    partial_result_params: Default::default(),
                },
            )
            .await?
            .context("codeAction returned None")?;
        assert_eq!(actions.len(), 1, "resolve={resolve}");
        let CodeActionOrCommand::CodeAction(mut action) = actions.into_iter().next().unwrap()
        else {
            panic!("Expected a code action");
        };
        if resolve {
            action = server
                .request("codeAction/resolve", "resolve_code_action", action)
                .await?
                .context("codeAction/resolve returned None")?;
        }
        let edits = action.edit.unwrap().changes.unwrap().remove(&uri).unwrap();
        let changes = edits
            .into_iter()
            .rev()
            .map(|edit| TextDocumentContentChangeEvent {
                range: Some(edit.range),
                range_length: None,
                text: edit.new_text,
            })
            .collect();
        let output = crate::utils::apply_document_changes(
            biome_lsp_converters::negotiated_encoding(&ClientCapabilities::default()),
            input.to_string(),
            changes,
        );
        assert_eq!(
            output, "---\nconst value = true;\n---\n{true && <div class=\"p-4 px-2\" />}\n",
            "resolve={resolve}"
        );
        server.shutdown().await?;
        reader.abort();
    }
    Ok(())
}

#[tokio::test]
async fn does_not_pull_action_for_disabled_rule_in_override_issue_2782() -> Result<()> {
    let fs = MemoryFileSystem::default();
    let config = r#"{
    "$schema": "https://biomejs.dev/schemas/1.7.3/schema.json",
    "assist": { "enabled": false },
    "linter": {
        "enabled": true,
        "rules": {
            "recommended": false,
            "style": {
                "useEnumInitializers": "error"
            }
        }
    },
    "overrides": [
        {
            "includes": ["**/*.ts", "**/*.tsx"],
            "linter": {
                "rules": {
                    "style": {
                        "useEnumInitializers": "off"
                    }
                }
            }
        }
    ]
}"#;

    fs.insert(to_utf8_file_path_buf(uri!("biome.json")), config);

    let factory = ServerFactory::new_with_fs(Arc::new(fs));
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;
    server
        .open_named_document(config, uri!("biome.json"), "json")
        .await?;
    server
        .open_named_document(
            r#"enum X {
	A,
	B,
	C,
}"#,
            uri!("test.ts"),
            "typescript",
        )
        .await?;

    server.load_configuration().await?;

    let res: CodeActionResponse = server
        .request(
            "textDocument/codeAction",
            "pull_code_actions",
            CodeActionParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("test.ts"),
                },
                range: Range {
                    start: Position {
                        line: 0,
                        character: 1,
                    },
                    end: Position {
                        line: 3,
                        character: 10,
                    },
                },
                context: CodeActionContext {
                    diagnostics: vec![fixable_diagnostic(0)?],
                    only: Some(vec![CodeActionKind::new(
                        "quickfix.biome.style.useEnumInitializers",
                    )]),
                    ..Default::default()
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
                partial_result_params: PartialResultParams {
                    partial_result_token: None,
                },
            },
        )
        .await?
        .context("codeAction returned None")?;

    assert!(res.is_empty(), "This should not have code actions");

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn pull_refactors() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server
        .open_document("let variable = \"value\"; func(variable);")
        .await?;

    let res: CodeActionResponse = server
        .request(
            "textDocument/codeAction",
            "pull_code_actions",
            CodeActionParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("document.js"),
                },
                range: Range {
                    start: Position {
                        line: 0,
                        character: 7,
                    },
                    end: Position {
                        line: 0,
                        character: 7,
                    },
                },
                context: CodeActionContext {
                    diagnostics: vec![],
                    only: Some(vec![CodeActionKind::REFACTOR]),
                    ..Default::default()
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
                partial_result_params: PartialResultParams {
                    partial_result_token: None,
                },
            },
        )
        .await?
        .context("codeAction returned None")?;

    let mut changes = HashMap::default();

    changes.insert(
        uri!("document.js"),
        vec![
            TextEdit {
                range: Range {
                    start: Position {
                        line: 0,
                        character: 0,
                    },
                    end: Position {
                        line: 0,
                        character: 15,
                    },
                },
                new_text: String::from("func("),
            },
            TextEdit {
                range: Range {
                    start: Position {
                        line: 0,
                        character: 22,
                    },
                    end: Position {
                        line: 0,
                        character: 37,
                    },
                },
                new_text: String::new(),
            },
        ],
    );

    let _expected_action = CodeActionOrCommand::CodeAction(CodeAction {
        title: String::from("Inline variable"),
        kind: Some(CodeActionKind::new("refactor.inline.biome")),
        diagnostics: None,
        edit: Some(WorkspaceEdit {
            changes: Some(changes),
            document_changes: None,
            change_annotations: None,
        }),
        command: None,
        is_preferred: Some(true),
        disabled: None,
        data: None,
    });

    assert_eq!(res, vec![]);

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn pull_fix_all() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server
        .open_document("if(a === -0) {}\nif(a === -0) {}\nif(a === -0) {}")
        .await?;

    let res: CodeActionResponse = server
        .request(
            "textDocument/codeAction",
            "pull_code_actions",
            CodeActionParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("document.js"),
                },
                range: Range {
                    start: Position {
                        line: 0,
                        character: 7,
                    },
                    end: Position {
                        line: 0,
                        character: 7,
                    },
                },
                context: CodeActionContext {
                    diagnostics: vec![
                        fixable_diagnostic(0)?,
                        fixable_diagnostic(1)?,
                        fixable_diagnostic(2)?,
                    ],
                    only: Some(vec![CodeActionKind::new("source.fixAll")]),
                    ..Default::default()
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
                partial_result_params: PartialResultParams {
                    partial_result_token: None,
                },
            },
        )
        .await?
        .context("codeAction returned None")?;

    let mut changes = HashMap::default();

    changes.insert(
        uri!("document.js"),
        vec![TextEdit {
            range: Range {
                start: Position {
                    line: 0,
                    character: 0,
                },
                end: Position {
                    line: 3,
                    character: 0,
                },
            },
            new_text: String::from("if (a === 0) {\n}\nif (a === 0) {\n}\nif (a === 0) {\n}\n"),
        }],
    );

    let expected_action = CodeActionOrCommand::CodeAction(CodeAction {
        title: String::from("Apply all safe fixes (Biome)"),
        kind: Some(CodeActionKind::new("source.fixAll.biome")),
        diagnostics: Some(vec![
            fixable_diagnostic(0)?,
            fixable_diagnostic(1)?,
            fixable_diagnostic(2)?,
        ]),
        edit: Some(WorkspaceEdit {
            changes: Some(changes),
            document_changes: None,
            change_annotations: None,
        }),
        command: None,
        is_preferred: Some(true),
        disabled: None,
        data: None,
    });

    assert_eq!(res, vec![expected_action]);

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

async fn fix_all_edit(
    config: &str,
    document: &str,
    document_uri: Uri,
    language: &str,
) -> Result<String> {
    let fs = MemoryFileSystem::default();
    fs.insert(to_utf8_file_path_buf(uri!("biome.json")), config);

    let factory = ServerFactory::new_with_fs(Arc::new(fs));
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;
    server.load_configuration().await?;
    server
        .open_named_document(document, document_uri.clone(), language)
        .await?;

    let res: CodeActionResponse = server
        .request(
            "textDocument/codeAction",
            "pull_code_actions",
            CodeActionParams {
                text_document: TextDocumentIdentifier {
                    uri: document_uri.clone(),
                },
                range: Range {
                    start: Position {
                        line: 0,
                        character: 0,
                    },
                    end: Position {
                        line: 0,
                        character: 0,
                    },
                },
                context: CodeActionContext {
                    diagnostics: vec![],
                    only: Some(vec![CodeActionKind::new("source.fixAll.biome")]),
                    ..Default::default()
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
                partial_result_params: PartialResultParams {
                    partial_result_token: None,
                },
            },
        )
        .await?
        .context("codeAction returned None")?;

    let [CodeActionOrCommand::CodeAction(action)] = res.as_slice() else {
        panic!("expected one fix-all action: {res:?}");
    };
    let edit = action.edit.as_ref().context("expected edit")?;
    let changes = edit.changes.as_ref().context("expected changes")?;
    let edits = changes
        .get(&document_uri)
        .context("expected edits for document")?;
    let [edit] = edits.as_slice() else {
        panic!("expected one full-document edit: {edits:?}");
    };
    let new_text = edit.new_text.clone();

    server
        .notify(
            "textDocument/didClose",
            DidCloseTextDocumentParams {
                text_document: TextDocumentIdentifier { uri: document_uri },
            },
        )
        .await?;
    server.shutdown().await?;
    reader.abort();

    Ok(new_text)
}

#[tokio::test]
async fn fix_all_respects_format_with_errors() -> Result<()> {
    let config = r#"{
        "formatter": { "formatWithErrors": false },
        "linter": {
            "rules": {
                "recommended": false,
                "style": { "useConst": "on" }
            }
        }
    }"#;
    let new_text = fix_all_edit(
        config,
        "let a = 1; this is not valid javascript",
        uri!("document.js"),
        "javascript",
    )
    .await?;

    assert_eq!(new_text, "const a = 1; this is not valid javascript");
    Ok(())
}

#[tokio::test]
async fn fix_all_does_not_format_embedded_code_with_errors() -> Result<()> {
    let config = r#"{
        "html": {
            "experimentalFullSupportEnabled": true,
            "formatter": { "enabled": true },
            "linter": { "enabled": true }
        },
        "formatter": { "formatWithErrors": false },
        "linter": {
            "rules": {
                "recommended": false,
                "style": { "useConst": "on" }
            }
        }
    }"#;
    let new_text = fix_all_edit(
        config,
        "<script>let a = 1; this is not valid javascript</script>",
        uri!("document.html"),
        "html",
    )
    .await?;

    assert_eq!(
        new_text,
        "<script>const a = 1; this is not valid javascript</script>"
    );
    Ok(())
}

#[tokio::test]
async fn fix_all_does_not_sort_imports_unless_requested() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    // Document with unsorted imports AND a lint error (comparing to -0).
    // If fix-all respects the filter, it should fix the lint error but
    // leave the import order unchanged.
    server
        .open_document("import { b } from \"b\";\nimport { a } from \"a\";\nif(a === -0) {}")
        .await?;

    // Request source.fixAll WITHOUT source.organizeImports
    let res: CodeActionResponse = server
        .request(
            "textDocument/codeAction",
            "pull_code_actions",
            CodeActionParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("document.js"),
                },
                range: Range {
                    start: Position {
                        line: 0,
                        character: 0,
                    },
                    end: Position {
                        line: 2,
                        character: 15,
                    },
                },
                context: CodeActionContext {
                    diagnostics: vec![fixable_diagnostic(2)?],
                    only: Some(vec![CodeActionKind::new("source.fixAll")]),
                    ..Default::default()
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
                partial_result_params: PartialResultParams {
                    partial_result_token: None,
                },
            },
        )
        .await?
        .context("codeAction returned None")?;

    // The fix-all action should exist
    assert_eq!(res.len(), 1);

    let CodeActionOrCommand::CodeAction(action) = &res[0] else {
        panic!("expected CodeAction");
    };
    assert_eq!(
        action.kind,
        Some(CodeActionKind::new("source.fixAll.biome"))
    );

    // The edit should fix the -0 comparison but NOT reorder imports.
    // If imports were sorted, "a" would come before "b".
    let edit = action.edit.as_ref().context("expected edit")?;
    let changes = edit.changes.as_ref().context("expected changes")?;
    let edits = changes
        .get(&uri!("document.js"))
        .context("expected edits for document.js")?;
    let new_text = &edits[0].new_text;
    assert!(
        new_text.starts_with("import { b }"),
        "imports should NOT be reordered when organizeImports is not requested, got: {new_text}"
    );

    server.close_document().await?;
    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn change_document_remove_line() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server
        .open_document(
            r#"("Jan 1, 2018 – Jan 1, 2019");
("Jan 1, 2018 – Jan 1, 2019");
isSpreadAssignment;
"#,
        )
        .await?;

    server
        .change_document(
            1,
            vec![TextDocumentContentChangeEvent {
                range: Some(Range {
                    start: Position {
                        line: 0,
                        character: 30,
                    },
                    end: Position {
                        line: 1,
                        character: 0,
                    },
                }),
                range_length: None,
                text: String::new(),
            }],
        )
        .await?;

    // `open_project()` will return an existing key if called with a path
    // for an existing project.
    let OpenProjectResult { project_key } = server
        .request(
            "biome/open_project",
            "open_project",
            OpenProjectParams {
                path: BiomePath::new(""),
                open_uninitialized: true,
            },
        )
        .await?
        .expect("open_project returned an error");

    let actual: String = server
        .request(
            "biome/get_file_content",
            "get_file_content",
            GetFileContentParams {
                project_key,
                path: BiomePath::from_platform_path(uri!("document.js").to_file_path().unwrap())
                    .unwrap(),
            },
        )
        .await?
        .context("get file content error")?;

    let expected = r#"("Jan 1, 2018 – Jan 1, 2019");("Jan 1, 2018 – Jan 1, 2019");
isSpreadAssignment;
"#;

    assert_eq!(&actual, expected);

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn format_with_syntax_errors() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server.open_document("expression(").await?;

    let res: Option<Vec<TextEdit>> = server
        .request(
            "textDocument/formatting",
            "formatting",
            DocumentFormattingParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("document.js"),
                },
                options: FormattingOptions {
                    tab_size: 4,
                    insert_spaces: false,
                    properties: HashMap::default(),
                    trim_trailing_whitespace: None,
                    insert_final_newline: None,
                    trim_final_newlines: None,
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
            },
        )
        .await?
        .context("formatting returned None")?;

    assert!(res.is_none());

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn format_jsx_in_javascript_file() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server
        .notify(
            "textDocument/didOpen",
            DidOpenTextDocumentParams {
                text_document: TextDocumentItem {
                    uri: uri!("document"),
                    language_id: String::from("javascript"),
                    version: 0,
                    text: String::from("const f  =  () => <div/>;"),
                },
            },
        )
        .await?;

    let res: Option<Vec<TextEdit>> = server
        .request(
            "textDocument/formatting",
            "formatting",
            DocumentFormattingParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("document"),
                },
                options: FormattingOptions::default(),
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
            },
        )
        .await?
        .context("formatting returned None")?;

    let edits = res.context("formatting did not return an edit list")?;
    assert!(!edits.is_empty(), "formatting returned an empty edit list");

    server
        .notify(
            "textDocument/didClose",
            DidCloseTextDocumentParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("document"),
                },
            },
        )
        .await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn does_not_format_ignored_files_inside_includes() -> Result<()> {
    let fs = MemoryFileSystem::default();
    let config = r#"{
        "files": {
            "includes": ["**", "!document.js"]
        }
    }"#;

    fs.insert(to_utf8_file_path_buf(uri!("biome.json")), config);

    let factory = ServerFactory::new_with_fs(Arc::new(fs));
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server.load_configuration().await?;

    server
        .open_named_document("statement (   );", uri!("document.js"), "javascript")
        .await?;

    let res: Option<Vec<TextEdit>> = server
        .request(
            "textDocument/formatting",
            "formatting",
            DocumentFormattingParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("document.js"),
                },
                options: FormattingOptions {
                    tab_size: 4,
                    insert_spaces: false,
                    properties: HashMap::default(),
                    trim_trailing_whitespace: None,
                    insert_final_newline: None,
                    trim_final_newlines: None,
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
            },
        )
        .await?
        .context("formatting returned None")?;

    assert!(res.is_none());

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn does_not_format_ignored_files_inside_ignore_file() -> Result<()> {
    let fs = MemoryFileSystem::default();
    let config = r#"{
    "vcs": {
        "useIgnoreFile": true,
        "clientKind": "git",
        "enabled": true
    }
}"#;

    fs.insert(to_utf8_file_path_buf(uri!("biome.json")), config);
    fs.insert(to_utf8_file_path_buf(uri!(".gitignore")), "document.js\n");

    let factory = ServerFactory::new_with_fs(Arc::new(fs));
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server.load_configuration().await?;

    server
        .open_named_document("statement (   );", uri!("document.js"), "javascript")
        .await?;

    let res: Option<Vec<TextEdit>> = server
        .request(
            "textDocument/formatting",
            "formatting",
            DocumentFormattingParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("document.js"),
                },
                options: FormattingOptions {
                    tab_size: 4,
                    insert_spaces: false,
                    properties: HashMap::default(),
                    trim_trailing_whitespace: None,
                    insert_final_newline: None,
                    trim_final_newlines: None,
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
            },
        )
        .await?
        .context("formatting returned None")?;

    assert!(res.is_none());

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn does_not_format_ignored_files_inside_ignore_file_with_dir() -> Result<()> {
    let fs = MemoryFileSystem::default();
    let config = r#"{
    "vcs": {
        "useIgnoreFile": true,
        "clientKind": "git",
        "enabled": true
    }
}"#;

    fs.insert(to_utf8_file_path_buf(uri!("biome.json")), config);
    fs.insert(to_utf8_file_path_buf(uri!(".gitignore")), "dist/\n");

    let factory = ServerFactory::new_with_fs(Arc::new(fs));
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server.load_configuration().await?;

    server
        .open_named_document("statement (   );", uri!("dist/document.js"), "javascript")
        .await?;

    let res: Option<Vec<TextEdit>> = server
        .request(
            "textDocument/formatting",
            "formatting",
            DocumentFormattingParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("document.js"),
                },
                options: FormattingOptions {
                    tab_size: 4,
                    insert_spaces: false,
                    properties: HashMap::default(),
                    trim_trailing_whitespace: None,
                    insert_final_newline: None,
                    trim_final_newlines: None,
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
            },
        )
        .await?
        .context("formatting returned None")?;

    assert!(res.is_none());

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
#[ignore = "Find a way to retrieve the last notification sent"]
async fn pull_diagnostics_from_manifest() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, mut receiver) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    let config = r#"{
        "linter": {
            "rules": {
                "all": false,
                "nursery": { "noDeclaredDependencies": "error" }
            }
        }
    }"#;
    server
        .open_named_document(config, uri!("biome.json"), "json")
        .await?;

    let manifest = r#"{
        "dependencies": { "react": "latest" }
    }"#;
    server
        .open_named_document(manifest, uri!("package.json"), "json")
        .await?;

    server.load_configuration().await?;

    server
        .open_document(r#"import "lodash"; import "react"; "#)
        .await?;

    let notification = wait_for_notification(&mut receiver, |n| n.is_publish_diagnostics()).await;

    assert_eq!(
        notification,
        Some(ServerNotification::PublishDiagnostics(
            PublishDiagnosticsParams {
                uri: uri!("document.js"),
                version: Some(0),
                diagnostics: vec![Diagnostic {
                    range: Range {
                        start: Position {
                            line: 0,
                            character: 5,
                        },
                        end: Position {
                            line: 0,
                            character: 7,
                        },
                    },
                    severity: Some(DiagnosticSeverity::ERROR),
                    code: Some(NumberOrString::String(String::from(
                        "lint/suspicious/noDoubleEquals",
                    ))),
                    code_description: Some(CodeDescription {
                        href: "https://biomejs.dev/linter/rules/no-double-equals".parse()?
                    }),
                    source: Some(String::from("biome")),
                    message: String::from(
                        "Use === instead of ==.\n== is only allowed when comparing against `null`",
                    ),
                    related_information: Some(vec![DiagnosticRelatedInformation {
                        location: Location {
                            uri: uri!("untitled-1"),
                            range: Range {
                                start: Position {
                                    line: 0,
                                    character: 5,
                                },
                                end: Position {
                                    line: 0,
                                    character: 7,
                                },
                            },
                        },
                        message: String::new(),
                    }]),
                    tags: None,
                    data: None,
                }],
            }
        ))
    );

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn server_shutdown() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    let cancellation = factory.cancellation();
    let cancellation = cancellation.notified();

    server.biome_shutdown().await?;

    cancellation.await;

    reader.abort();

    Ok(())
}

#[tokio::test]
async fn multiple_projects() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize_projects().await?;
    server.initialized().await?;

    let config_only_formatter = r#"{
        "linter": {
            "enabled": false
        },
        "organizeImports": {
            "enabled": false
        }
    }"#;
    server
        .open_named_document(config_only_formatter, uri!("test_one/biome.json"), "json")
        .await?;

    let config_only_linter = r#"{
        "formatter": {
            "enabled": false
        },
        "organizeImports": {
            "enabled": false
        }
    }"#;
    server
        .open_named_document(config_only_linter, uri!("test_two/biome.json"), "json")
        .await?;

    // it should add a `;` but no diagnostics
    let file_format_only = r#"debugger"#;
    server
        .open_named_document(file_format_only, uri!("test_one/file.js"), "javascript")
        .await?;

    // it should raise a diagnostic, but no formatting
    let file_lint_only = r#"debugger;\n"#;
    server
        .open_named_document(file_lint_only, uri!("test_two/file.js"), "javascript")
        .await?;

    let res: Option<Vec<TextEdit>> = server
        .request(
            "textDocument/formatting",
            "formatting",
            DocumentFormattingParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("test_two/file.js"),
                },
                options: FormattingOptions {
                    tab_size: 4,
                    insert_spaces: false,
                    properties: HashMap::default(),
                    trim_trailing_whitespace: None,
                    insert_final_newline: None,
                    trim_final_newlines: None,
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
            },
        )
        .await?
        .context("formatting returned None")?;

    assert!(
        res.is_none(),
        "We should not have any edits here, we call the project where formatting is disabled."
    );

    let res: Option<Vec<TextEdit>> = server
        .request(
            "textDocument/formatting",
            "formatting",
            DocumentFormattingParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("test_one/file.js"),
                },
                options: FormattingOptions {
                    tab_size: 4,
                    insert_spaces: false,
                    properties: HashMap::default(),
                    trim_trailing_whitespace: None,
                    insert_final_newline: None,
                    trim_final_newlines: None,
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
            },
        )
        .await?
        .context("formatting returned None")?;

    assert!(
        res.is_some(),
        "We should have any edits here, we call the project where formatting is enabled."
    );

    let cancellation = factory.cancellation();
    let cancellation = cancellation.notified();

    server.biome_shutdown().await?;

    cancellation.await;

    reader.abort();

    Ok(())
}

#[tokio::test]
async fn pull_source_assist_action() -> Result<()> {
    let fs = MemoryFileSystem::default();
    let config = r#"{
        "assist": {
            "enabled": true,
            "actions": {
                "source": {
                    "useSortedKeys": "on"
                }
            }
        }
    }"#;

    fs.insert(to_utf8_file_path_buf(uri!("biome.json")), config);

    let factory = ServerFactory::new_with_fs(Arc::new(fs));
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let unsafe_fixable = Diagnostic {
        range: Range {
            start: Position {
                line: 0,
                character: 6,
            },
            end: Position {
                line: 0,
                character: 9,
            },
        },
        severity: Some(DiagnosticSeverity::ERROR),
        code: Some(NumberOrString::String(String::from(
            "lint/suspicious/noDoubleEquals",
        ))),
        code_description: None,
        source: Some(String::from("biome")),
        message: String::from("Use === instead of ==."),
        related_information: None,
        tags: None,
        data: None,
    };

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server
        .open_named_document(
            r#"{"zod": true,"lorem": "ipsum","foo": "bar"}"#,
            uri!("file.json"),
            "json",
        )
        .await?;

    let res: CodeActionResponse = server
        .request(
            "textDocument/codeAction",
            "pull_code_actions",
            CodeActionParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("file.json"),
                },
                range: Range {
                    start: Position {
                        line: 0,
                        character: 0,
                    },
                    end: Position {
                        line: 0,
                        character: 15,
                    },
                },
                context: CodeActionContext {
                    diagnostics: vec![unsafe_fixable.clone()],
                    only: Some(vec![CodeActionKind::new("source.biome.useSortedKeys")]),
                    ..Default::default()
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
                partial_result_params: PartialResultParams {
                    partial_result_token: None,
                },
            },
        )
        .await?
        .context("codeAction returned None")?;
    let mut changes = HashMap::default();
    changes.insert(
        uri!("file.json"),
        vec![
            TextEdit {
                range: Range {
                    start: Position {
                        line: 0,
                        character: 2,
                    },
                    end: Position {
                        line: 0,
                        character: 5,
                    },
                },
                new_text: "foo".to_string(),
            },
            TextEdit {
                range: Range {
                    start: Position {
                        line: 0,
                        character: 8,
                    },
                    end: Position {
                        line: 0,
                        character: 12,
                    },
                },
                new_text: "\"bar\"".to_string(),
            },
            TextEdit {
                range: Range {
                    start: Position {
                        line: 0,
                        character: 31,
                    },
                    end: Position {
                        line: 0,
                        character: 34,
                    },
                },
                new_text: "zod".to_string(),
            },
            TextEdit {
                range: Range {
                    start: Position {
                        line: 0,
                        character: 37,
                    },
                    end: Position {
                        line: 0,
                        character: 42,
                    },
                },
                new_text: "true".to_string(),
            },
        ],
    );
    let expected_action = CodeActionOrCommand::CodeAction(CodeAction {
        title: String::from("Sort the members by key."),
        kind: Some(CodeActionKind::new("source.biome.useSortedKeys")),
        diagnostics: None,
        edit: Some(WorkspaceEdit {
            changes: Some(changes),
            document_changes: None,
            change_annotations: None,
        }),
        command: None,
        is_preferred: Some(true),
        disabled: None,
        data: None,
    });

    assert_eq!(res, vec![expected_action]);

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

async fn apply_source_action(
    server: &mut Server,
    uri: &Uri,
    input: &str,
    resolve: bool,
) -> Result<String> {
    let actions: CodeActionResponse = server
        .request(
            "textDocument/codeAction",
            "pull_code_actions",
            CodeActionParams {
                text_document: TextDocumentIdentifier { uri: uri.clone() },
                range: Range::new(
                    Position::new(0, 0),
                    Position::new(input.lines().count() as u32, 0),
                ),
                context: CodeActionContext {
                    diagnostics: vec![],
                    only: Some(vec![CodeActionKind::new("source.biome")]),
                    ..Default::default()
                },
                work_done_progress_params: Default::default(),
                partial_result_params: Default::default(),
            },
        )
        .await?
        .context("codeAction returned None")?;

    let [CodeActionOrCommand::CodeAction(action)] = actions.as_slice() else {
        panic!("expected one source action: {actions:?}");
    };
    let mut action = action.clone();
    if resolve && action.edit.is_none() {
        action = server
            .request("codeAction/resolve", "resolve_code_action", action)
            .await?
            .context("codeAction/resolve returned None")?;
    }

    let edits = action
        .edit
        .context("expected edit")?
        .changes
        .context("expected changes")?
        .remove(uri)
        .context("expected edits for document")?;
    let changes = edits
        .into_iter()
        .rev()
        .map(|edit| TextDocumentContentChangeEvent {
            range: Some(edit.range),
            range_length: None,
            text: edit.new_text,
        })
        .collect();

    Ok(crate::utils::apply_document_changes(
        biome_lsp_converters::negotiated_encoding(&ClientCapabilities::default()),
        input.to_string(),
        changes,
    ))
}

#[tokio::test]
async fn source_assists_suppress_nested_actions() -> Result<()> {
    for (config, uri, language, input, after_first_action, expected) in [
        (
            r#"{
                "assist": {
                    "actions": {
                        "source": {
                            "useSortedKeys": "on"
                        }
                    }
                }
            }"#,
            uri!("file.ts"),
            "typescript",
            "const test = {\n\taVar: 1,\n\tcVar: 2,\n\tbVar: {\n\t\ta: 3,\n\t\tb: 4,\n\t\td: 6,\n\t\tc: 5,\n\t}\n}\n",
            "const test = {\n\taVar: 1,\n\tbVar: {\n\t\ta: 3,\n\t\tb: 4,\n\t\td: 6,\n\t\tc: 5,\n\t}, \n\tcVar: 2\n}\n",
            "const test = {\n\taVar: 1,\n\tbVar: {\n\t\ta: 3,\n\t\tb: 4,\n\t\tc: 5,\n\t\td: 6,\n\t}, \n\tcVar: 2\n}\n",
        ),
        (
            r#"{
                "assist": {
                    "actions": {
                        "source": {
                            "useSortedKeys": "on"
                        }
                    }
                }
            }"#,
            uri!("file.json"),
            "json",
            "{\"a\":1,\"c\":2,\"b\":{\"a\":3,\"d\":6,\"c\":5}}\n",
            "{\"a\":1,\"b\":{\"a\":3,\"d\":6,\"c\":5},\"c\":2}\n",
            "{\"a\":1,\"b\":{\"a\":3,\"c\":5,\"d\":6},\"c\":2}\n",
        ),
        (
            r#"{
                "graphql": {
                    "assist": {
                        "enabled": true
                    }
                },
                "assist": {
                    "actions": {
                        "source": {
                            "useSortedSelectionSet": "on"
                        }
                    }
                }
            }"#,
            uri!("file.graphql"),
            "graphql",
            "query {\n\tz {\n\t\tz\n\t\ta\n\t}\n\ta\n}\n",
            "query {\n\ta\n\tz {\n\t\tz\n\t\ta\n\t}\n}\n",
            "query {\n\ta\n\tz {\n\t\ta\n\t\tz\n\t}\n}\n",
        ),
    ] {
        for resolve in [false, true] {
            let fs = MemoryFileSystem::default();
            fs.insert(to_utf8_file_path_buf(uri!("biome.json")), config);

            let factory = ServerFactory::new_with_fs(Arc::new(fs));
            let (service, client) = factory.create().into_inner();
            let (stream, sink) = client.split();
            let mut server = Server::new(service);
            let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
            let reader = tokio::spawn(client_handler(stream, sink, sender));

            if resolve {
                server.initialize_with_resolve_support().await?;
            } else {
                server.initialize().await?;
            }
            server.initialized().await?;
            server
                .open_named_document(input, uri.clone(), language)
                .await?;

            let output = apply_source_action(&mut server, &uri, input, resolve).await?;
            assert_eq!(output, after_first_action, "{language}, resolve={resolve}");

            server
                .notify(
                    "textDocument/didChange",
                    lsp::DidChangeTextDocumentParams {
                        text_document: lsp::VersionedTextDocumentIdentifier {
                            uri: uri.clone(),
                            version: 1,
                        },
                        content_changes: vec![TextDocumentContentChangeEvent {
                            range: None,
                            range_length: None,
                            text: output.clone(),
                        }],
                    },
                )
                .await?;

            let output = apply_source_action(&mut server, &uri, &output, resolve).await?;
            assert_eq!(output, expected, "{language}, resolve={resolve}");

            server.shutdown().await?;
            reader.abort();
        }
    }

    Ok(())
}

#[tokio::test]
#[ignore]
async fn watcher_updates_module_graph_simple() -> Result<()> {
    const FOO_CONTENT: &str = r#"import { bar } from "./bar.ts";

export function foo() {
    bar();
}
"#;
    const BAR_CONTENT: &str = r#"import { foo } from "./foo.ts";

export function bar() {
    foo();
}
"#;
    const BAR_CONTENT_FIXED: &str = r#"import { foo } from "./shared.ts";

export function bar() {
    foo();
}
"#;

    // ARRANGE: Set up FS and LSP connection in order to test import cycles.
    let mut fs = TemporaryFs::new("watcher_updates_module_graph");
    fs.create_file(
        "biome.json",
        r#"{
  "linter": {
    "enabled": true,
    "rules": {
      "nursery": {
        "noImportCycles": "error"
      }
    }
  }
}
"#,
    );

    fs.create_file("foo.ts", FOO_CONTENT);
    fs.create_file("bar.ts", BAR_CONTENT);

    let (watcher, instruction_channel) = Watcher::new(WatcherOptions::default())?;

    let mut factory = ServerFactory::new(true, instruction_channel.sender.clone());

    let workspace = factory.workspace();
    let db_state = factory.db_state();
    spawn_blocking(move || {
        workspace.start_watcher(&db_state, watcher);
    });

    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;

    let OpenProjectResult { project_key } = server
        .request(
            "biome/open_project",
            "open_project",
            OpenProjectParams {
                path: fs.working_directory.clone().into(),
                open_uninitialized: true,
            },
        )
        .await?
        .expect("open_project returned an error");

    // ARRANGE: Scanning the project folder initializes the service data.
    let result: ScanProjectResult = server
        .request(
            "biome/scan_project",
            "scan_project",
            ScanProjectParams {
                project_key,
                watch: true,
                force: false,
                scan_kind: ScanKind::Project,
                verbose: false,
            },
        )
        .await?
        .expect("scan_project returned an error");
    assert_eq!(result.diagnostics.len(), 0);

    let _: OpenFileResult = server
        .request(
            "biome/open_file",
            "open_file",
            OpenFileParams {
                project_key,
                path: fs.working_directory.join("foo.ts").into(),
                content: FileContent::FromServer,
                document_file_source: None,
                persist_node_cache: false,
                inline_config: None,
                editor_features: None,
            },
        )
        .await?
        .expect("open_file returned an error");

    // ACT: Pull diagnostics.
    let result: PullDiagnosticsResult = server
        .request(
            "biome/pull_diagnostics",
            "pull_diagnostics",
            PullDiagnosticsParams {
                project_key,
                path: fs.working_directory.join("foo.ts").into(),
                categories: RuleCategories::all(),
                only: Vec::new(),
                skip: Vec::new(),
                enabled_rules: vec![RuleSelector::Rule("nursery", "noImportCycles").into()],
                include_code_fix: false,
                inline_config: None,
                max_diagnostics: None,
                diagnostic_level: biome_diagnostics::Severity::Hint,
                enforce_assist: false,
            },
        )
        .await?
        .expect("pull_diagnostics returned an error");

    // ASSERT: One diagnostic should be emitted for the cyclic dependency.
    assert_eq!(result.diagnostics.len(), 1);
    assert_eq!(
        PrintDescription(&result.diagnostics[0]).to_string(),
        "This import is part of a cycle."
    );

    // ARRANGE: Remove `bar.ts`.
    clear_notifications!(factory.service_rx);
    std::fs::remove_file(fs.working_directory.join("bar.ts")).expect("Cannot remove bar.ts");
    await_notification!(factory.service_rx);

    // ACT: Pull diagnostics.
    let result: PullDiagnosticsResult = server
        .request(
            "biome/pull_diagnostics",
            "pull_diagnostics",
            PullDiagnosticsParams {
                project_key,
                path: fs.working_directory.join("foo.ts").into(),
                categories: RuleCategories::empty(),
                only: Vec::new(),
                skip: Vec::new(),
                enabled_rules: vec![RuleSelector::Rule("nursery", "noImportCycles").into()],
                include_code_fix: false,
                inline_config: None,
                max_diagnostics: None,
                diagnostic_level: biome_diagnostics::Severity::Hint,
                enforce_assist: false,
            },
        )
        .await?
        .expect("pull_diagnostics returned an error");

    // ASSERT: Diagnostic should've disappeared because `bar.ts` is removed.
    assert_eq!(result.diagnostics.len(), 0);

    // ARRANGE: Recreate `bar.ts`.
    clear_notifications!(factory.service_rx);
    fs.create_file("bar.ts", BAR_CONTENT);
    await_notification!(factory.service_rx);

    // ACT: Pull diagnostics.
    let result: PullDiagnosticsResult = server
        .request(
            "biome/pull_diagnostics",
            "pull_diagnostics",
            PullDiagnosticsParams {
                project_key,
                path: fs.working_directory.join("foo.ts").into(),
                categories: RuleCategories::all(),
                only: Vec::new(),
                skip: Vec::new(),
                enabled_rules: vec![RuleSelector::Rule("nursery", "noImportCycles").into()],
                include_code_fix: false,
                inline_config: None,
                max_diagnostics: None,
                diagnostic_level: biome_diagnostics::Severity::Hint,
                enforce_assist: false,
            },
        )
        .await?
        .expect("pull_diagnostics returned an error");

    // ASSERT: Diagnostic is expected to reappear.
    assert_eq!(result.diagnostics.len(), 1);
    assert_eq!(
        PrintDescription(&result.diagnostics[0]).to_string(),
        "This import is part of a cycle."
    );

    // ARRANGE: Fix `bar.ts`.
    clear_notifications!(factory.service_rx);
    fs.create_file("bar.ts", BAR_CONTENT_FIXED);
    await_notification!(factory.service_rx);

    // ACT: Pull diagnostics.
    let result: PullDiagnosticsResult = server
        .request(
            "biome/pull_diagnostics",
            "pull_diagnostics",
            PullDiagnosticsParams {
                project_key,
                path: fs.working_directory.join("foo.ts").into(),
                categories: RuleCategories::all(),
                only: Vec::new(),
                skip: Vec::new(),
                enabled_rules: vec![RuleSelector::Rule("nursery", "noImportCycles").into()],
                include_code_fix: false,
                inline_config: None,
                max_diagnostics: None,
                diagnostic_level: biome_diagnostics::Severity::Hint,
                enforce_assist: false,
            },
        )
        .await?
        .expect("pull_diagnostics returned an error");

    // ASSERT: Diagnostic should disappear again with a fixed `bar.ts`.
    assert_eq!(result.diagnostics.len(), 0);

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
#[ignore = "Currently flaky, and fails from time to time. To review later"]
async fn watcher_updates_tailwind_stylesheet() -> Result<()> {
    const THEME_WITH_BRAND: &str = "@theme {\n    --color-brand: #00f;\n}\n";
    const THEME_WITHOUT_BRAND: &str = "@theme {\n}\n";

    // ARRANGE: `bg-brand` is only known through the theme that `app.css`
    // imports, so the class list is only unsorted while the theme defines it.
    let mut fs = TemporaryFs::new("watcher_updates_tailwind_stylesheet");
    fs.create_file(
        "app.css",
        "@import \"tailwindcss\";\n@import \"./theme.css\";\n",
    );
    fs.create_file("theme.css", THEME_WITH_BRAND);
    fs.create_file(
        "App.jsx",
        "export const a = <div className=\"bg-brand flex\" />;\n",
    );

    let (watcher, instruction_channel) = Watcher::new(WatcherOptions::default())?;
    let mut factory = ServerFactory::new(true, instruction_channel.sender.clone());
    let workspace = factory.workspace();
    let db_state = factory.db_state();
    spawn_blocking(move || {
        workspace.start_watcher(&db_state, watcher);
    });
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);
    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));
    server.initialize().await?;

    let OpenProjectResult { project_key } = server
        .request(
            "biome/open_project",
            "open_project",
            OpenProjectParams {
                path: fs.working_directory.clone().into(),
                open_uninitialized: true,
            },
        )
        .await?
        .expect("open_project returned an error");

    // These tests don't load `biome.json`, so the settings are sent directly.
    let _: biome_service::workspace::UpdateSettingsResult = server
        .request(
            "biome/update_settings",
            "update_settings",
            biome_service::workspace::UpdateSettingsParams {
                project_key,
                configuration: Configuration {
                    tailwind: Some(biome_configuration::TailwindConfiguration {
                        stylesheet: Some("./app.css".into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                workspace_directory: Some(fs.working_directory.clone().into()),
                extended_configurations: Vec::new(),
                module_graph_resolution_kind: Default::default(),
            },
        )
        .await?
        .expect("update_settings returned an error");

    let result: ScanProjectResult = server
        .request(
            "biome/scan_project",
            "scan_project",
            ScanProjectParams {
                project_key,
                watch: true,
                force: false,
                scan_kind: ScanKind::Project,
                verbose: false,
            },
        )
        .await?
        .expect("scan_project returned an error");
    assert_eq!(result.diagnostics.len(), 0);

    let _: OpenFileResult = server
        .request(
            "biome/open_file",
            "open_file",
            OpenFileParams {
                project_key,
                path: fs.working_directory.join("App.jsx").into(),
                content: FileContent::FromServer,
                document_file_source: None,
                persist_node_cache: false,
                inline_config: None,
                editor_features: None,
            },
        )
        .await?
        .expect("open_file returned an error");

    // ACT: Pull diagnostics.
    let result: PullDiagnosticsResult = server
        .request(
            "biome/pull_diagnostics",
            "pull_diagnostics",
            PullDiagnosticsParams {
                project_key,
                path: fs.working_directory.join("App.jsx").into(),
                categories: RuleCategories::all(),
                only: Vec::new(),
                skip: Vec::new(),
                enabled_rules: vec![
                    RuleSelector::Rule("nursery", "useTailwindSortedClasses").into(),
                ],
                include_code_fix: false,
                inline_config: None,
                max_diagnostics: None,
                diagnostic_level: biome_diagnostics::Severity::Hint,
                enforce_assist: false,
            },
        )
        .await?
        .expect("pull_diagnostics returned an error");

    // ASSERT: `bg-brand` is a known color, so it sorts after `flex`.
    assert_eq!(result.diagnostics.len(), 1);
    assert_eq!(
        PrintDescription(&result.diagnostics[0]).to_string(),
        "These CSS classes should be sorted."
    );

    // ARRANGE: Remove `--color-brand` from the imported theme.
    clear_notifications!(factory.service_rx);
    fs.create_file("theme.css", THEME_WITHOUT_BRAND);
    await_notification!(factory.service_rx);

    // ACT: Pull diagnostics.
    let result: PullDiagnosticsResult = server
        .request(
            "biome/pull_diagnostics",
            "pull_diagnostics",
            PullDiagnosticsParams {
                project_key,
                path: fs.working_directory.join("App.jsx").into(),
                categories: RuleCategories::all(),
                only: Vec::new(),
                skip: Vec::new(),
                enabled_rules: vec![
                    RuleSelector::Rule("nursery", "useTailwindSortedClasses").into(),
                ],
                include_code_fix: false,
                inline_config: None,
                max_diagnostics: None,
                diagnostic_level: biome_diagnostics::Severity::Hint,
                enforce_assist: false,
            },
        )
        .await?
        .expect("pull_diagnostics returned an error");

    // ASSERT: `bg-brand` is unknown now, so it keeps its place in front.
    assert_eq!(result.diagnostics.len(), 0);

    // ARRANGE: Restore `--color-brand`.
    clear_notifications!(factory.service_rx);
    fs.create_file("theme.css", THEME_WITH_BRAND);
    await_notification!(factory.service_rx);

    // ACT: Pull diagnostics.
    let result: PullDiagnosticsResult = server
        .request(
            "biome/pull_diagnostics",
            "pull_diagnostics",
            PullDiagnosticsParams {
                project_key,
                path: fs.working_directory.join("App.jsx").into(),
                categories: RuleCategories::all(),
                only: Vec::new(),
                skip: Vec::new(),
                enabled_rules: vec![
                    RuleSelector::Rule("nursery", "useTailwindSortedClasses").into(),
                ],
                include_code_fix: false,
                inline_config: None,
                max_diagnostics: None,
                diagnostic_level: biome_diagnostics::Severity::Hint,
                enforce_assist: false,
            },
        )
        .await?
        .expect("pull_diagnostics returned an error");

    // ASSERT: The diagnostic is expected to reappear.
    assert_eq!(result.diagnostics.len(), 1);

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
#[ignore]
async fn watcher_updates_module_graph_with_directories() -> Result<()> {
    const FOO_CONTENT: &str = r#"import { bar } from "./utils/bar.ts";

export function foo() {
    bar();
}
"#;
    const BAR_CONTENT: &str = r#"import { foo } from "../foo.ts";

export function bar() {
    foo();
}
"#;

    // ARRANGE: Set up FS and LSP connection in order to test import cycles.
    let mut fs = TemporaryFs::new("watcher_updates_module_graph_with_directories");
    fs.create_file(
        "biome.json",
        r#"{
  "linter": {
    "enabled": true,
    "rules": {
      "nursery": {
        "noImportCycles": "error"
      }
    }
  }
}
"#,
    );

    fs.create_file("foo.ts", FOO_CONTENT);
    fs.create_file("utils/bar.ts", BAR_CONTENT);

    let (watcher, instruction_channel) = Watcher::new(WatcherOptions::default())?;

    let mut factory = ServerFactory::new(true, instruction_channel.sender.clone());

    let workspace = factory.workspace();
    let db_state = factory.db_state();
    spawn_blocking(move || {
        workspace.start_watcher(&db_state, watcher);
    });

    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;

    let OpenProjectResult { project_key } = server
        .request(
            "biome/open_project",
            "open_project",
            OpenProjectParams {
                path: fs.working_directory.clone().into(),
                open_uninitialized: true,
            },
        )
        .await?
        .expect("open_project returned an error");

    // ARRANGE: Scanning the project folder initializes the service data.
    let result: ScanProjectResult = server
        .request(
            "biome/scan_project",
            "scan_project",
            ScanProjectParams {
                project_key,
                watch: true,
                force: false,
                scan_kind: ScanKind::Project,
                verbose: false,
            },
        )
        .await?
        .expect("scan_project returned an error");
    assert_eq!(result.diagnostics.len(), 0);

    let _: OpenFileResult = server
        .request(
            "biome/open_file",
            "open_file",
            OpenFileParams {
                project_key,
                path: fs.working_directory.join("foo.ts").into(),
                content: FileContent::FromServer,
                document_file_source: None,
                persist_node_cache: false,
                inline_config: None,
                editor_features: None,
            },
        )
        .await?
        .expect("open_file returned an error");

    // ACT: Pull diagnostics.
    let result: PullDiagnosticsResult = server
        .request(
            "biome/pull_diagnostics",
            "pull_diagnostics",
            PullDiagnosticsParams {
                project_key,
                path: fs.working_directory.join("foo.ts").into(),
                categories: RuleCategories::all(),
                only: Vec::new(),
                skip: Vec::new(),
                enabled_rules: vec![RuleSelector::Rule("nursery", "noImportCycles").into()],
                include_code_fix: false,
                inline_config: None,
                max_diagnostics: None,
                diagnostic_level: biome_diagnostics::Severity::Hint,
                enforce_assist: false,
            },
        )
        .await?
        .expect("pull_diagnostics returned an error");

    // ASSERT: One diagnostic should be emitted for the cyclic dependency.
    assert_eq!(result.diagnostics.len(), 1);
    assert_eq!(
        PrintDescription(&result.diagnostics[0]).to_string(),
        "This import is part of a cycle."
    );

    // ARRANGE: Move `utils` directory.
    clear_notifications!(factory.service_rx);
    std::fs::rename(
        fs.working_directory.join("utils"),
        fs.working_directory.join("bin"),
    )
    .expect("Cannot move utils");
    await_notification!(factory.service_rx);

    // ACT: Pull diagnostics.
    let result: PullDiagnosticsResult = server
        .request(
            "biome/pull_diagnostics",
            "pull_diagnostics",
            PullDiagnosticsParams {
                project_key,
                path: fs.working_directory.join("foo.ts").into(),
                categories: RuleCategories::empty(),
                only: Vec::new(),
                skip: Vec::new(),
                enabled_rules: vec![RuleSelector::Rule("nursery", "noImportCycles").into()],
                include_code_fix: false,
                inline_config: None,
                max_diagnostics: None,
                diagnostic_level: biome_diagnostics::Severity::Hint,
                enforce_assist: false,
            },
        )
        .await?
        .expect("pull_diagnostics returned an error");

    // ASSERT: Diagnostic should've disappeared because `utils/bar.ts` is no
    //         longer there.
    assert_eq!(result.diagnostics.len(), 0);

    // ARRANGE: Move `utils` back.
    clear_notifications!(factory.service_rx);
    std::fs::rename(
        fs.working_directory.join("bin"),
        fs.working_directory.join("utils"),
    )
    .expect("Cannot restore utils");
    await_notification!(factory.service_rx);

    // ACT: Pull diagnostics.
    let result: PullDiagnosticsResult = server
        .request(
            "biome/pull_diagnostics",
            "pull_diagnostics",
            PullDiagnosticsParams {
                project_key,
                path: fs.working_directory.join("foo.ts").into(),
                categories: RuleCategories::all(),
                only: Vec::new(),
                skip: Vec::new(),
                enabled_rules: vec![RuleSelector::Rule("nursery", "noImportCycles").into()],
                include_code_fix: false,
                inline_config: None,
                max_diagnostics: None,
                diagnostic_level: biome_diagnostics::Severity::Hint,
                enforce_assist: false,
            },
        )
        .await?
        .expect("pull_diagnostics returned an error");

    // ASSERT: Diagnostic is expected to reappear.
    assert_eq!(result.diagnostics.len(), 1);
    assert_eq!(
        PrintDescription(&result.diagnostics[0]).to_string(),
        "This import is part of a cycle."
    );

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[ignore]
#[tokio::test]
async fn should_open_and_update_nested_files() -> Result<()> {
    // ARRANGE: Set up folder.
    const FILE_PATH: &str = "src/a.js";
    const FILE_CONTENT_BEFORE: &str = "import 'foo';";
    const FILE_CONTENT_AFTER: &str = "import 'bar';";

    let mut fs = TemporaryFs::new("should_open_and_update_nested_files");
    fs.create_file(FILE_PATH, FILE_CONTENT_BEFORE);

    let (watcher, instruction_channel) = Watcher::new(WatcherOptions::default())?;

    // ARRANGE: Start server.
    let mut factory = ServerFactory::new(true, instruction_channel.sender.clone());

    let workspace = factory.workspace();
    let db_state = factory.db_state();
    spawn_blocking(move || {
        workspace.start_watcher(&db_state, watcher);
    });

    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;

    // ARRANGE: Open project.
    let OpenProjectResult { project_key } = server
        .request(
            "biome/open_project",
            "open_project",
            OpenProjectParams {
                path: fs.working_directory.clone().into(),
                open_uninitialized: true,
            },
        )
        .await?
        .expect("open_project returned an error");

    // ACT: Scanning the project folder initialises the service data.
    let result: ScanProjectResult = server
        .request(
            "biome/scan_project",
            "scan_project",
            ScanProjectParams {
                project_key,
                watch: true,
                force: false,
                scan_kind: ScanKind::Project,
                verbose: false,
            },
        )
        .await
        .expect("scan_project returned an error")
        .expect("result must not be empty");
    assert_eq!(result.diagnostics.len(), 0);

    // ASSERT: File should be indexed.
    let result: GetModuleGraphResult = server
        .request(
            "biome/get_module_graph",
            "get_module_graph",
            GetModuleGraphParams {},
        )
        .await
        .expect("get module graph error")
        .expect("result must not be empty");
    assert_eq!(
        result
            .data
            .get(fs.working_directory.join("src").join("a.js").as_str())
            .map(|module_info| module_info
                .as_js_module_info()
                .unwrap()
                .static_import_paths
                .clone()),
        Some(BTreeMap::from([("foo".to_string(), "foo".to_string())]))
    );

    // ACT: Update the file content.
    clear_notifications!(factory.service_rx);
    std::fs::write(
        fs.working_directory.join("src").join("a.js"),
        FILE_CONTENT_AFTER,
    )
    .expect("cannot update file");
    await_notification!(factory.service_rx);

    // ASSERT: Index should have updated.
    let result: GetModuleGraphResult = server
        .request(
            "biome/get_module_graph",
            "get_module_graph",
            GetModuleGraphParams {},
        )
        .await
        .expect("get module graph error")
        .expect("result must not be empty");
    assert_eq!(
        result
            .data
            .get(fs.working_directory.join("src").join("a.js").as_str())
            .map(|module_info| module_info
                .as_js_module_info()
                .unwrap()
                .static_import_paths
                .clone()),
        Some(BTreeMap::from([("bar".to_string(), "bar".to_string())]))
    );

    // ACT: Remove the directory.
    clear_notifications!(factory.service_rx);
    std::fs::remove_dir_all(fs.working_directory.join("src")).expect("cannot remove dir");
    await_notification!(factory.service_rx);

    // ASSERT: File should be unloaded from the index.
    let result: GetModuleGraphResult = server
        .request(
            "biome/get_module_graph",
            "get_module_graph",
            GetModuleGraphParams {},
        )
        .await
        .expect("get module graph error")
        .expect("result must not be empty");
    assert!(
        !result
            .data
            .contains_key(fs.working_directory.join("src").join("a.js").as_str())
    );

    // ARRANGE: Shutdown server.
    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn did_save_syncs_content_from_text_parameter() -> Result<()> {
    const INITIAL_CONTENT: &str = "const   a=1;";
    const SAVED_CONTENT: &str = "const   b=2;";

    let fs = Arc::new(MemoryFileSystem::default());
    let file_path = to_utf8_file_path_buf(uri!("document.js"));
    fs.insert(file_path, INITIAL_CONTENT);

    let factory = ServerFactory::new_with_fs(fs.clone());
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server.open_document(INITIAL_CONTENT).await?;

    // Send didSave with text parameter (as per LSP spec)
    server
        .notify(
            "textDocument/didSave",
            DidSaveTextDocumentParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("document.js"),
                },
                text: Some(SAVED_CONTENT.to_string()),
            },
        )
        .await?;

    // Format the document to verify the content was updated
    let edits: Option<Vec<TextEdit>> = server
        .request(
            "textDocument/formatting",
            "formatting",
            DocumentFormattingParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("document.js"),
                },
                options: FormattingOptions {
                    tab_size: 4,
                    insert_spaces: false,
                    properties: HashMap::default(),
                    trim_trailing_whitespace: None,
                    insert_final_newline: None,
                    trim_final_newlines: None,
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
            },
        )
        .await?
        .context("formatting returned None")?;

    // If content was properly updated to "const   b=2;",
    // formatting should add spaces around = and ;
    let edits = edits.context("formatting did not return edits")?;
    assert!(
        !edits.is_empty(),
        "Formatting should produce edits for 'const   b=2;'"
    );

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

// #region MONOREPO TESTS

#[tokio::test]
#[ignore]
async fn pull_diagnostics_monorepo() -> Result<()> {
    let fs = MemoryFileSystem::default();

    fs.insert(
        to_utf8_file_path_buf(uri!("biome.json")),
        r#"{
  "root": true,
  "linter": {
    "enabled": false
  }
}
"#,
    );
    fs.insert(
        to_utf8_file_path_buf(uri!("packages/lib/biome.json")),
        r#"{
  "linter": {
    "enabled": true
  }
}
"#,
    );
    fs.insert(
        to_utf8_file_path_buf(uri!("file.ts")),
        r#"const a = 1; a = 2;"#,
    );
    fs.insert(
        to_utf8_file_path_buf(uri!("packages/lib/file.ts")),
        r#"const a = 1; a = 2;"#,
    );

    let factory = ServerFactory::new_with_fs(Arc::new(fs));
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, mut receiver) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server.load_configuration().await?;

    server
        .open_named_document(
            r#"const a = 1; a = 2;"#,
            uri!("packages/lib/file.ts"),
            "typescript",
        )
        .await?;

    let notification = wait_for_notification(&mut receiver, |n| n.is_publish_diagnostics()).await;
    let notification = notification.unwrap();
    assert_diagnostics_count(&notification, 1);
    assert_diagnostic_code(&notification, "noConstAssign");

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn scan_project_describes_nested_root_configuration() -> Result<()> {
    let mut fs = TemporaryFs::new("scan_project_describes_nested_root_configuration");
    fs.create_file("biome.json", r#"{ "root": true }"#);
    fs.create_file("packages/lib/biome.json", r#"{ "root": true }"#);

    let (_watcher, instruction_channel) = Watcher::new(WatcherOptions::default())?;
    let factory = ServerFactory::new(true, instruction_channel.sender.clone());
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;

    let OpenProjectResult { project_key } = server
        .request(
            "biome/open_project",
            "open_project",
            OpenProjectParams {
                path: fs.working_directory.clone().into(),
                open_uninitialized: true,
            },
        )
        .await?
        .expect("open_project returned an error");

    let result: ScanProjectResult = server
        .request(
            "biome/scan_project",
            "scan_project",
            ScanProjectParams {
                project_key,
                watch: false,
                force: false,
                scan_kind: ScanKind::Project,
                verbose: false,
            },
        )
        .await?
        .expect("scan_project returned an error");

    // The language server logs these diagnostics to the client using their description.
    assert_eq!(result.diagnostics.len(), 1);
    assert_eq!(
        PrintDescription(&result.diagnostics[0]).to_string(),
        "Found a nested root configuration, but there's already a root configuration."
    );

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn should_correctly_fix_all_astro_files() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server
        .open_named_document(
            r#"---
loop: for (let i = 0; i < 5; i++) {
  continue loop;
}
---
<!doctype html>"#,
            uri!("document.astro"),
            "astro",
        )
        .await?;

    let res: CodeActionResponse = server
        .request(
            "textDocument/codeAction",
            "pull_code_actions",
            CodeActionParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("document.astro"),
                },
                range: Range {
                    start: Position {
                        line: 1,
                        character: 7,
                    },
                    end: Position {
                        line: 1,
                        character: 7,
                    },
                },
                context: CodeActionContext {
                    diagnostics: vec![],
                    only: Some(vec![CodeActionKind::new("source.fixAll.biome")]),
                    ..Default::default()
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
                partial_result_params: PartialResultParams {
                    partial_result_token: None,
                },
            },
        )
        .await?
        .context("codeAction returned None")?;

    let mut changes = HashMap::default();

    changes.insert(
        uri!("document.astro"),
        vec![TextEdit {
            range: Range {
                start: Position {
                    line: 0,
                    character: 0,
                },
                end: Position {
                    line: 6,
                    character: 0,
                },
            },
            new_text: String::from(
                r#"---
for (let i = 0; i < 5; i++) {}
---
<!doctype html>"#,
            ),
        }],
    );

    let expected_action = CodeActionOrCommand::CodeAction(CodeAction {
        title: String::from("Apply all safe fixes (Biome)"),
        kind: Some(CodeActionKind::new("source.fixAll.biome")),
        diagnostics: Some(vec![]),
        edit: Some(WorkspaceEdit {
            changes: Some(changes),
            document_changes: None,
            change_annotations: None,
        }),
        command: None,
        is_preferred: Some(true),
        disabled: None,
        data: None,
    });

    assert_eq!(res, vec![expected_action]);

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn should_not_return_error_on_code_actions_for_grit_files() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server
        .open_named_document(r#"`console.log($args);`"#, uri!("example.grit"), "grit")
        .await?;

    let res: CodeActionResponse = server
        .request(
            "textDocument/codeAction",
            "pull_code_actions",
            CodeActionParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("example.grit"),
                },
                range: Range {
                    start: Position {
                        line: 0,
                        character: 0,
                    },
                    end: Position {
                        line: 0,
                        character: 21,
                    },
                },
                context: CodeActionContext {
                    diagnostics: vec![],
                    only: Some(vec![CodeActionKind::new("source.fixAll.biome")]),
                    ..Default::default()
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
                partial_result_params: PartialResultParams {
                    partial_result_token: None,
                },
            },
        )
        .await?
        .context("codeAction returned None")?;

    assert_eq!(res, vec![]);

    server.close_document().await?;
    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn should_apply_the_inline_configuration_when_formatting_a_file() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server
        .load_configuration_with_settings(WorkspaceSettings {
            inline_config: Some(Configuration {
                formatter: Some(FormatterConfiguration {
                    enabled: Some(false.into()),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        })
        .await?;

    server
        .notify(
            "textDocument/didOpen",
            DidOpenTextDocumentParams {
                text_document: TextDocumentItem {
                    uri: uri!("document.js"),
                    language_id: String::from("javascript"),
                    version: 0,
                    text: String::from(r#"function f() {return "Foobar"}"#),
                },
            },
        )
        .await?;

    let res: Option<Vec<TextEdit>> = server
        .request(
            "textDocument/formatting",
            "formatting",
            DocumentFormattingParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("document.js"),
                },
                options: FormattingOptions {
                    tab_size: 4,
                    insert_spaces: false,
                    properties: HashMap::default(),
                    trim_trailing_whitespace: None,
                    insert_final_newline: None,
                    trim_final_newlines: None,
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
            },
        )
        .await?
        .context("formatting returned None")?;

    assert!(
        res.is_none(),
        "It should not format the file because the inline settings disabled the formatter"
    );

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn should_acknowledge_changes_in_settings_in_formatting() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server
        .notify(
            "textDocument/didOpen",
            DidOpenTextDocumentParams {
                text_document: TextDocumentItem {
                    uri: uri!("document.js"),
                    language_id: String::from("javascript"),
                    version: 0,
                    text: String::from(r#"function f() {return "Foobar"}"#),
                },
            },
        )
        .await?;

    let res: Option<Vec<TextEdit>> = server
        .request(
            "textDocument/formatting",
            "formatting",
            DocumentFormattingParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("document.js"),
                },
                options: FormattingOptions {
                    tab_size: 4,
                    insert_spaces: false,
                    properties: HashMap::default(),
                    trim_trailing_whitespace: None,
                    insert_final_newline: None,
                    trim_final_newlines: None,
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
            },
        )
        .await?
        .context("formatting returned None")?;

    assert!(
        res.is_some(),
        "It should format the file because by the default the formatter is enabled"
    );

    sleep(Duration::from_millis(300)).await;

    server
        .load_configuration_with_settings(WorkspaceSettings {
            inline_config: Some(Configuration {
                formatter: Some(FormatterConfiguration {
                    enabled: Some(false.into()),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        })
        .await?;

    server
        .notify(
            "textDocument/didOpen",
            DidOpenTextDocumentParams {
                text_document: TextDocumentItem {
                    uri: uri!("document.js"),
                    language_id: String::from("javascript"),
                    version: 0,
                    text: String::from(r#"function f() {return "Foobar"}"#),
                },
            },
        )
        .await?;

    let res: Option<Vec<TextEdit>> = server
        .request(
            "textDocument/formatting",
            "formatting",
            DocumentFormattingParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("document.js"),
                },
                options: FormattingOptions {
                    tab_size: 4,
                    insert_spaces: false,
                    properties: HashMap::default(),
                    trim_trailing_whitespace: None,
                    insert_final_newline: None,
                    trim_final_newlines: None,
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
            },
        )
        .await?
        .context("formatting returned None")?;

    assert!(
        res.is_none(),
        "It should not format the file because the inline settings disabled the formatter now"
    );

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn should_apply_the_inline_configuration_when_pulling_diagnostics() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, mut receiver) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server
        .load_configuration_with_settings(WorkspaceSettings {
            inline_config: Some(Configuration {
                linter: Some(LinterConfiguration {
                    enabled: Some(false.into()),
                    ..Default::default()
                }),
                assist: Some(AssistConfiguration {
                    enabled: Some(false.into()),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        })
        .await?;
    server.open_document("const a = 1; a = 2;").await?;

    let notification = wait_for_notification(&mut receiver, |n| n.is_publish_diagnostics()).await;

    assert_eq!(
        notification,
        Some(ServerNotification::PublishDiagnostics(
            PublishDiagnosticsParams {
                uri: uri!("document.js"),
                version: Some(0),
                diagnostics: vec![],
            }
        )),
        "diagnostics should be empty because linting and assist are disabled"
    );

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn should_acknowledge_changes_in_settings_when_pulling_diagnostics() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, mut receiver) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server.open_document("const a = 1; a = 2;").await?;

    let notification = wait_for_notification(&mut receiver, |n| n.is_publish_diagnostics()).await;

    assert!(notification.is_some());

    let notification = notification.expect("notification");
    assert!(matches!(
        notification,
        ServerNotification::PublishDiagnostics(_)
    ));
    if let ServerNotification::PublishDiagnostics(result) = notification {
        assert!(!result.diagnostics.is_empty(), "should contain diagnostics");
    }

    sleep(Duration::from_millis(300)).await;

    server
        .load_configuration_with_settings(WorkspaceSettings {
            inline_config: Some(Configuration {
                linter: Some(LinterConfiguration {
                    enabled: Some(false.into()),
                    ..Default::default()
                }),
                assist: Some(AssistConfiguration {
                    enabled: Some(false.into()),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        })
        .await?;

    server.open_document("const a = 1; a = 2;").await?;

    let notification = wait_for_notification(&mut receiver, |n| n.is_publish_diagnostics()).await;

    assert_eq!(
        notification,
        Some(ServerNotification::PublishDiagnostics(
            PublishDiagnosticsParams {
                uri: uri!("document.js"),
                version: Some(0),
                diagnostics: vec![],
            }
        )),
        "diagnostics should be empty because linting and assist are disabled"
    );

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn should_apply_wrapped_biome_settings_from_did_change_configuration() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, mut receiver) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server
        .open_document("import { b, a } from \"./foo\";\n")
        .await?;

    let notification = wait_for_notification(&mut receiver, |n| n.is_publish_diagnostics()).await;

    assert!(notification.is_some());

    let notification = notification.expect("notification");
    assert!(matches!(
        notification,
        ServerNotification::PublishDiagnostics(_)
    ));
    if let ServerNotification::PublishDiagnostics(result) = notification {
        assert!(
            !result.diagnostics.is_empty(),
            "should contain diagnostics before applying wrapped biome settings"
        );
    }

    sleep(Duration::from_millis(300)).await;

    server
        .notify(
            "workspace/didChangeConfiguration",
            DidChangeConfigurationParams {
                settings: serde_json::json!({
                    "biome": {
                        "requireConfiguration": true,
                        "configurationPath": null,
                    }
                }),
            },
        )
        .await?;

    let notification = wait_for_notification(&mut receiver, |n| n.is_publish_diagnostics()).await;

    assert_eq!(
        notification,
        Some(ServerNotification::PublishDiagnostics(
            PublishDiagnosticsParams {
                uri: uri!("document.js"),
                version: Some(0),
                diagnostics: vec![],
            }
        )),
        "diagnostics should be cleared after applying wrapped biome settings from didChangeConfiguration"
    );

    server.close_document().await?;

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn pull_plugin_diagnostics_for_vue_files() -> Result<()> {
    let fs = MemoryFileSystem::default();

    let config = r#"{
        "plugins": ["./noFoo.grit"],
        "html": { "experimentalFullSupportEnabled": true }
    }"#;

    let plugin = br#"language js;

JsIdentifierBinding() as $name where {
    $name <: r"^foo$",
    register_diagnostic(
        span = $name,
        message = "Avoid using 'foo' as a variable name.",
        severity = "error"
    )
}
"#;

    fs.insert(to_utf8_file_path_buf(uri!("biome.json")), config);
    fs.insert(to_utf8_file_path_buf(uri!("noFoo.grit")), plugin.as_slice());

    let factory = ServerFactory::new_with_fs(Arc::new(fs));
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, mut receiver) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    server.load_configuration().await?;

    // The template is intentionally multi-line so that if the diagnostic offset
    // is not applied, the reported span would point into the template instead of
    // the script section.
    let vue_file = r#"<template>
<p>line 1</p>
<p>line 2</p>
<p>line 3</p>
<p>line 4</p>
<p>line 5</p>
<p>line 6</p>
<p>line 7</p>
<p>line 8</p>
<p>line 9</p>
<p>line 10</p>
</template>

<script setup lang="ts">
const foo = 'bad'
</script>
"#;

    server
        .open_named_document(vue_file, uri!("file.vue"), "vue")
        .await?;

    let notification = wait_for_notification(&mut receiver, |n| n.is_publish_diagnostics()).await;

    // The plugin diagnostic for `foo` should point to line 14 (0-indexed),
    // character 6-9 in the full Vue file, not within the extracted script block.
    match &notification {
        Some(ServerNotification::PublishDiagnostics(params)) => {
            assert_eq!(params.uri, uri!("file.vue"));
            let plugin_diag = params
                .diagnostics
                .iter()
                .find(|d| d.message.contains("Avoid using 'foo'"))
                .expect("expected a plugin diagnostic for 'foo'");
            assert_eq!(
                plugin_diag.range,
                Range {
                    start: Position {
                        line: 14,
                        character: 6,
                    },
                    end: Position {
                        line: 14,
                        character: 9,
                    },
                },
                "plugin diagnostic should point to 'foo' on line 14 of the full Vue file"
            );
        }
        other => panic!("expected PublishDiagnostics, got {other:?}"),
    }

    let virtual_uri = Uri::from_str("untitled:Vue-1")?;
    server
        .open_named_document(vue_file, virtual_uri.clone(), "vue")
        .await?;

    let notification = wait_for_notification(&mut receiver, |n| n.is_publish_diagnostics()).await;
    match &notification {
        Some(ServerNotification::PublishDiagnostics(params)) => {
            assert_eq!(params.uri, virtual_uri);
            let plugin_diag = params
                .diagnostics
                .iter()
                .find(|d| d.message.contains("Avoid using 'foo'"))
                .expect("expected a plugin diagnostic for 'foo'");
            assert_eq!(
                plugin_diag.range,
                Range {
                    start: Position {
                        line: 14,
                        character: 6,
                    },
                    end: Position {
                        line: 14,
                        character: 9,
                    },
                },
                "plugin diagnostic should use full Vue document coordinates"
            );
        }
        other => panic!("expected PublishDiagnostics, got {other:?}"),
    }

    server.close_document().await?;
    server.shutdown().await?;
    reader.abort();

    Ok(())
}

// #region CONFIGURATION PATH RESOLUTION

/// Verifies that a relative `configurationPath` in the extension settings is
/// resolved against the workspace root URI.
///
/// Regression test for <https://github.com/biomejs/biome/issues/9217>
#[tokio::test]
async fn relative_configuration_path_resolves_against_root_uri() -> Result<()> {
    let fs = MemoryFileSystem::default();

    // Place the config in a sub-directory so the path must be relative.
    let config = r#"{
        "formatter": {
            "enabled": false
        }
    }"#;
    fs.insert(to_utf8_file_path_buf(uri!("configs/biome.json")), config);

    let factory = ServerFactory::new_with_fs(Arc::new(fs));
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    // Set configurationPath to a relative path (the bug: this used to be
    // resolved against the daemon's cwd instead of the workspace root).
    server
        .load_configuration_with_settings(WorkspaceSettings {
            configuration_path: Some("configs/biome.json".to_string()),
            ..Default::default()
        })
        .await?;

    server.open_document(r#"statement(   );"#).await?;

    // The config disables the formatter, so formatting should return no edits.
    let res: Option<Vec<TextEdit>> = server
        .request(
            "textDocument/formatting",
            "formatting",
            DocumentFormattingParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("document.js"),
                },
                options: FormattingOptions {
                    tab_size: 4,
                    insert_spaces: false,
                    properties: HashMap::default(),
                    trim_trailing_whitespace: None,
                    insert_final_newline: None,
                    trim_final_newlines: None,
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
            },
        )
        .await?
        .context("formatting returned None")?;

    assert!(
        res.is_none(),
        "Expected no formatting edits because the config at configs/biome.json disables the formatter. \
         If this fails, the relative configurationPath was not resolved against the workspace root."
    );

    server.close_document().await?;
    server.shutdown().await?;
    reader.abort();

    Ok(())
}

/// Verifies that a relative `configurationPath` is resolved against the
/// workspace folder that **contains the file being opened**, not always the
/// first workspace folder.
///
/// Regression test for <https://github.com/biomejs/biome/issues/9217>
#[tokio::test]
#[expect(deprecated)]
async fn relative_configuration_path_resolves_against_correct_workspace_folder() -> Result<()> {
    let fs = MemoryFileSystem::default();

    // test_one has formatting enabled (default), test_two disables it.
    // Both configs live at `<folder>/configs/biome.json`.
    let config_one = r#"{}"#;
    let config_two = r#"{
        "formatter": {
            "enabled": false
        }
    }"#;

    fs.insert(
        to_utf8_file_path_buf(uri!("test_one/configs/biome.json")),
        config_one,
    );
    fs.insert(
        to_utf8_file_path_buf(uri!("test_two/configs/biome.json")),
        config_two,
    );

    let factory = ServerFactory::new_with_fs(Arc::new(fs));
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    // Initialize with two workspace folders (test_one, test_two).
    let _res: InitializeResult = server
        .request(
            "initialize",
            "_init",
            InitializeParams {
                process_id: None,
                root_path: None,
                root_uri: Some(uri!("/")),
                initialization_options: None,
                capabilities: ClientCapabilities::default(),
                trace: None,
                workspace_folders: Some(vec![
                    WorkspaceFolder {
                        name: "test_one".to_string(),
                        uri: uri!("test_one"),
                    },
                    WorkspaceFolder {
                        name: "test_two".to_string(),
                        uri: uri!("test_two"),
                    },
                ]),
                client_info: None,
                locale: None,
                work_done_progress_params: Default::default(),
            },
        )
        .await?
        .context("initialize returned None")?;

    server.initialized().await?;

    // Set a relative configurationPath. Each workspace folder has its own
    // `configs/biome.json`; the correct one must be picked per file.
    server
        .load_configuration_with_settings(WorkspaceSettings {
            configuration_path: Some("configs/biome.json".to_string()),
            ..Default::default()
        })
        .await?;

    // Open a file in test_one first, so a project is already open.
    server
        .open_named_document(
            r#"statement(   );"#,
            uri!("test_one/document.js"),
            "javascript",
        )
        .await?;

    // Now open a file in test_two — its config disables the formatter.
    server
        .open_named_document(
            r#"statement(   );"#,
            uri!("test_two/document.js"),
            "javascript",
        )
        .await?;

    let res: Option<Vec<TextEdit>> = server
        .request(
            "textDocument/formatting",
            "formatting",
            DocumentFormattingParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("test_two/document.js"),
                },
                options: FormattingOptions {
                    tab_size: 4,
                    insert_spaces: false,
                    properties: HashMap::default(),
                    trim_trailing_whitespace: None,
                    insert_final_newline: None,
                    trim_final_newlines: None,
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
            },
        )
        .await?
        .context("formatting returned None")?;

    assert!(
        res.is_none(),
        "Expected no formatting edits because test_two/configs/biome.json disables the formatter. \
         If this fails, the relative configurationPath was resolved against the wrong workspace folder."
    );

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

/// Regression test for <https://github.com/biomejs/biome/issues/9566>.
///
/// In a multi-root workspace, a configuration that fails to load in one workspace
/// folder must not disable lint/assist diagnostics for files in another, healthy
/// workspace folder.
#[tokio::test]
#[expect(deprecated)]
async fn broken_configuration_in_one_workspace_folder_does_not_disable_another() -> Result<()> {
    let fs = MemoryFileSystem::default();

    // `good` has a valid config that enables a lint rule; `bad` has a malformed
    // config that cannot be parsed, so loading it yields an error status.
    let good_config = r#"{
        "linter": {
            "rules": {
                "recommended": false,
                "suspicious": { "noDoubleEquals": "error" }
            }
        }
    }"#;
    let bad_config = r#"{ "linter": { "rules": "#;

    fs.insert(to_utf8_file_path_buf(uri!("good/biome.json")), good_config);
    fs.insert(to_utf8_file_path_buf(uri!("bad/biome.json")), bad_config);

    let factory = ServerFactory::new_with_fs(Arc::new(fs));
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, mut receiver) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    let _res: InitializeResult = server
        .request(
            "initialize",
            "_init",
            InitializeParams {
                process_id: None,
                root_path: None,
                root_uri: Some(uri!("/")),
                initialization_options: None,
                capabilities: ClientCapabilities::default(),
                trace: None,
                workspace_folders: Some(vec![
                    WorkspaceFolder {
                        name: "good".to_string(),
                        uri: uri!("good"),
                    },
                    WorkspaceFolder {
                        name: "bad".to_string(),
                        uri: uri!("bad"),
                    },
                ]),
                client_info: None,
                locale: None,
                work_done_progress_params: Default::default(),
            },
        )
        .await?
        .context("initialize returned None")?;

    server.initialized().await?;

    let good_uri = uri!("good/document.js");

    // Open the healthy file: it must produce a lint diagnostic.
    server
        .open_named_document("a == b;", good_uri.clone(), "javascript")
        .await?;

    let notification = wait_for_notification(
        &mut receiver,
        |n| matches!(n, ServerNotification::PublishDiagnostics(params) if params.uri == good_uri),
    )
    .await;
    let Some(ServerNotification::PublishDiagnostics(params)) = notification else {
        panic!("Expected PublishDiagnostics for the healthy file, got {notification:?}");
    };
    assert!(
        !params.diagnostics.is_empty(),
        "Expected a lint diagnostic for the healthy file on open"
    );

    // Open a file in the folder with the broken configuration. Its configuration
    // fails to load; previously this overwrote the shared status.
    server
        .open_named_document("a == b;", uri!("bad/document.js"), "javascript")
        .await?;

    // Re-trigger diagnostics for the healthy file. The lint diagnostic must still
    // be reported, proving the broken folder did not disable the healthy one.
    server
        .notify(
            "textDocument/didChange",
            lsp::DidChangeTextDocumentParams {
                text_document: lsp::VersionedTextDocumentIdentifier {
                    uri: good_uri.clone(),
                    version: 1,
                },
                content_changes: vec![TextDocumentContentChangeEvent {
                    range: None,
                    range_length: None,
                    text: "a == b;".to_string(),
                }],
            },
        )
        .await?;

    let notification = wait_for_notification(
        &mut receiver,
        |n| matches!(n, ServerNotification::PublishDiagnostics(params) if params.uri == good_uri),
    )
    .await;
    let Some(ServerNotification::PublishDiagnostics(params)) = notification else {
        panic!("Expected PublishDiagnostics for the healthy file, got {notification:?}");
    };
    assert!(
        !params.diagnostics.is_empty(),
        "The healthy file must keep its lint diagnostic even after a sibling \
         workspace folder failed to load its configuration"
    );

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

/// Verifies that an absolute `configurationPath` (e.g. `C:/shared-config/biome.json`)
/// pointing to a file outside the workspace roots properly attributes the registered
/// project to the workspace root, so that files opened inside the workspace are
/// matched correctly.
///
/// Regression test for external absolute config path bug (PR #9049).
#[tokio::test]
async fn absolute_configuration_path_resolves_outside_workspace() -> Result<()> {
    let fs = MemoryFileSystem::default();

    // The config lives outside the workspace.
    let external_config_path = to_utf8_file_path_buf(
        lsp::Uri::from_str(if cfg!(windows) {
            "file:///z%3A/shared-config/biome.json"
        } else {
            "file:///shared-config/biome.json"
        })
        .unwrap(),
    );

    let config = r#"{
        "formatter": {
            "enabled": true
        }
    }"#;

    fs.insert(external_config_path.clone(), config);

    let factory = ServerFactory::new_with_fs(Arc::new(fs));
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let settings = WorkspaceSettings {
        configuration_path: Some(external_config_path.to_string()),
        ..Default::default()
    };

    // To reproduce the bug, the initial settings must have
    // `configuration_path` set. This matches what happens when an IDE starts.
    let reader = tokio::spawn(client_handler_with_settings(stream, sink, sender, settings));

    server.initialize().await?;
    server.initialized().await?;

    // Open a document inside the workspace.
    server.open_document("statement(   );\n").await?;

    // The document has extra whitespace, so there should be formatting changes.
    let res: Option<Vec<TextEdit>> = server
        .request(
            "textDocument/formatting",
            "formatting",
            DocumentFormattingParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("document.js"),
                },
                options: FormattingOptions {
                    tab_size: 4,
                    insert_spaces: false,
                    properties: HashMap::default(),
                    trim_trailing_whitespace: None,
                    insert_final_newline: None,
                    trim_final_newlines: None,
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
            },
        )
        .await?
        .context("formatting returned None")?;

    assert!(
        res.is_some(),
        "Expected formatting edits because the external config is enabled and there's extra spaces. \
         If this is None, the configurationPath caused the project to be created with the wrong path."
    );

    let edits = res.unwrap();
    assert_eq!(
        edits,
        vec![TextEdit {
            range: Range {
                start: Position {
                    line: 0,
                    character: 10,
                },
                end: Position {
                    line: 0,
                    character: 13,
                },
            },
            new_text: String::new(),
        }]
    );

    server.close_document().await?;
    server.shutdown().await?;
    reader.abort();

    Ok(())
}

/// Verifies that a relative `configurationPath` (e.g. `../shared-config/biome.json`)
/// that resolves to a file outside the workspace roots properly attributes the registered
/// project to the workspace root, so that files opened inside the workspace are
/// matched correctly.
///
/// Same scenario as [absolute_configuration_path_resolves_outside_workspace] but with
/// a relative path instead of an absolute one.
#[tokio::test]
async fn relative_configuration_path_resolves_outside_workspace() -> Result<()> {
    let fs = MemoryFileSystem::default();

    let absolute_external_config_path = to_utf8_file_path_buf(
        lsp::Uri::from_str(if cfg!(windows) {
            "file:///z%3A/shared-config/biome.json"
        } else {
            "file:///shared-config/biome.json"
        })
        .unwrap(),
    );

    let config = r#"{
        "formatter": {
            "enabled": true
        }
    }"#;
    fs.insert(absolute_external_config_path, config);

    let factory = ServerFactory::new_with_fs(Arc::new(fs));
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let settings = WorkspaceSettings {
        configuration_path: Some("../shared-config/biome.json".to_string()),
        ..Default::default()
    };

    let reader = tokio::spawn(client_handler_with_settings(stream, sink, sender, settings));

    server.initialize().await?;
    server.initialized().await?;

    // Open a document inside the workspace.
    server.open_document("statement(   );\n").await?;

    // The document has extra whitespace, so there should be formatting changes.
    let res: Option<Vec<TextEdit>> = server
        .request(
            "textDocument/formatting",
            "formatting",
            DocumentFormattingParams {
                text_document: TextDocumentIdentifier {
                    uri: uri!("document.js"),
                },
                options: FormattingOptions {
                    tab_size: 4,
                    insert_spaces: false,
                    properties: HashMap::default(),
                    trim_trailing_whitespace: None,
                    insert_final_newline: None,
                    trim_final_newlines: None,
                },
                work_done_progress_params: WorkDoneProgressParams {
                    work_done_token: None,
                },
            },
        )
        .await?
        .context("formatting returned None")?;

    assert!(
        res.is_some(),
        "Expected formatting edits because the external config is enabled and there's extra spaces. \
         If this is None, the relative configurationPath caused the project to be created with the wrong path."
    );

    let edits = res.unwrap();
    assert_eq!(
        edits,
        vec![TextEdit {
            range: Range {
                start: Position {
                    line: 0,
                    character: 10,
                },
                end: Position {
                    line: 0,
                    character: 13,
                },
            },
            new_text: String::new(),
        }]
    );

    server.close_document().await?;
    server.shutdown().await?;
    reader.abort();

    Ok(())
}

// #endregion

// #region TEST UTILS

fn assert_diagnostic_code(server_notification: &ServerNotification, code: &str) {
    match server_notification {
        ServerNotification::PublishDiagnostics(publish) => {
            assert!(publish.diagnostics.iter().all(|d| {
                d.code
                    .as_ref()
                    .is_some_and(|c| &NumberOrString::String(code.to_string()) == c)
            }));
        }
        ServerNotification::ShowMessage(_) => {
            panic!("Unexpected notification: {server_notification:?}",);
        }
        ServerNotification::RegisterCapability(_) | ServerNotification::UnregisterCapability(_) => {
            panic!("Unexpected notification: {server_notification:?}",);
        }
    }
}

fn assert_diagnostics_count(server_notification: &ServerNotification, expected_count: usize) {
    match server_notification {
        ServerNotification::PublishDiagnostics(publish) => {
            assert_eq!(publish.diagnostics.len(), expected_count)
        }
        ServerNotification::ShowMessage(_) => {
            panic!("Unexpected notification: {server_notification:?}",);
        }
        ServerNotification::RegisterCapability(_) | ServerNotification::UnregisterCapability(_) => {
            panic!("Unexpected notification: {server_notification:?}",);
        }
    }
}

/// Regression test: an inverted LSP range in a `textDocument/didChange` event
/// must not panic inside `TextRange::new`. The invalid change should be
/// silently skipped and the document content must remain unchanged.
#[tokio::test]
async fn change_document_inverted_range_does_not_panic() -> Result<()> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;

    let original = "abc\ndef\nghi";
    server.open_document(original).await?;

    // Send a change with an inverted range (start is after end)
    server
        .change_document(
            1,
            vec![TextDocumentContentChangeEvent {
                range: Some(Range {
                    start: Position {
                        line: 1,
                        character: 3,
                    },
                    end: Position {
                        line: 0,
                        character: 0,
                    },
                }),
                range_length: None,
                text: String::from("replaced"),
            }],
        )
        .await?;

    let OpenProjectResult { project_key } = server
        .request(
            "biome/open_project",
            "open_project",
            OpenProjectParams {
                path: BiomePath::new(""),
                open_uninitialized: true,
            },
        )
        .await?
        .expect("open_project returned an error");

    let actual: String = server
        .request(
            "biome/get_file_content",
            "get_file_content",
            GetFileContentParams {
                project_key,
                path: BiomePath::from_platform_path(uri!("document.js").to_file_path().unwrap())
                    .unwrap(),
            },
        )
        .await?
        .context("get file content error")?;

    // The inverted range should be skipped; document content stays the same
    assert_eq!(&actual, original);

    server.close_document().await?;
    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[expect(deprecated)]
async fn registered_watched_files(
    root_uri: Option<Uri>,
    workspace_folders: Option<Vec<WorkspaceFolder>>,
    relative_pattern_support: Option<bool>,
) -> Result<lsp::DidChangeWatchedFilesRegistrationOptions> {
    let factory = ServerFactory::default();
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);

    let (sender, mut receiver) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    let _res: InitializeResult = server
        .request(
            "initialize",
            "_init",
            InitializeParams {
                process_id: None,
                root_path: None,
                root_uri,
                initialization_options: None,
                capabilities: ClientCapabilities {
                    workspace: Some(lsp::WorkspaceClientCapabilities {
                        did_change_watched_files: Some(
                            lsp::DidChangeWatchedFilesClientCapabilities {
                                dynamic_registration: Some(true),
                                relative_pattern_support,
                            },
                        ),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                trace: None,
                workspace_folders,
                client_info: None,
                locale: None,
                work_done_progress_params: Default::default(),
            },
        )
        .await?
        .context("initialize returned None")?;

    server.initialized().await?;

    let notification = wait_for_notification(&mut receiver, |notification| {
        matches!(
            notification,
            ServerNotification::RegisterCapability(_) | ServerNotification::UnregisterCapability(_)
        )
    })
    .await;
    let Some(ServerNotification::RegisterCapability(params)) = notification else {
        panic!("Expected a watched-file registration, got {notification:?}");
    };
    let registration = params
        .registrations
        .into_iter()
        .find(|registration| registration.id == "biome_did_change_watched_files")
        .context("watched-file registration not found")?;
    let options = from_value(
        registration
            .register_options
            .context("watched-file registration has no options")?,
    )?;

    server.load_configuration().await?;
    wait_for_no_notification(&mut receiver, Duration::from_millis(250), |notification| {
        matches!(
            notification,
            ServerNotification::RegisterCapability(_) | ServerNotification::UnregisterCapability(_)
        )
    })
    .await;

    server.shutdown().await?;
    reader.abort();

    Ok(options)
}

fn assert_relative_watched_files(
    options: lsp::DidChangeWatchedFilesRegistrationOptions,
    expected_bases: &[lsp::OneOf<WorkspaceFolder, Uri>],
) {
    let expected_patterns = [
        "**/biome.{json,jsonc}",
        "**/.biome.{json,jsonc}",
        ".editorconfig",
        "pnpm-workspace.yaml",
        "**/.gitignore",
        "**/.ignore",
    ];
    assert_eq!(
        options.watchers.len(),
        expected_bases.len() * expected_patterns.len()
    );

    for (watchers, expected_base) in options
        .watchers
        .chunks_exact(expected_patterns.len())
        .zip(expected_bases)
    {
        for (watcher, expected_pattern) in watchers.iter().zip(expected_patterns) {
            assert_eq!(watcher.kind, Some(lsp::WatchKind::all()));
            assert_eq!(
                watcher.glob_pattern,
                lsp::GlobPattern::Relative(lsp::RelativePattern {
                    base_uri: expected_base.clone(),
                    pattern: expected_pattern.to_string(),
                })
            );
        }
    }
}

fn assert_string_watched_files(
    options: lsp::DidChangeWatchedFilesRegistrationOptions,
    expected_bases: &[Uri],
) {
    let expected_patterns = [
        "**/biome.{json,jsonc}",
        "**/.biome.{json,jsonc}",
        ".editorconfig",
        "pnpm-workspace.yaml",
        "**/.gitignore",
        "**/.ignore",
    ];
    assert_eq!(
        options.watchers.len(),
        expected_bases.len() * expected_patterns.len()
    );

    for (watchers, expected_base) in options
        .watchers
        .chunks_exact(expected_patterns.len())
        .zip(expected_bases)
    {
        let base_path = expected_base.to_file_path().unwrap();
        let base_path = base_path.to_string_lossy();
        let separator = if base_path.ends_with('/') || base_path.ends_with('\\') {
            ""
        } else {
            "/"
        };
        for (watcher, expected_pattern) in watchers.iter().zip(expected_patterns) {
            assert_eq!(watcher.kind, Some(lsp::WatchKind::all()));
            assert_eq!(
                watcher.glob_pattern,
                lsp::GlobPattern::String(format!("{base_path}{separator}{expected_pattern}"))
            );
        }
    }
}

#[tokio::test]
async fn registers_relative_watched_files_for_workspace_folders() -> Result<()> {
    let folders = vec![
        WorkspaceFolder {
            name: "test_one".to_string(),
            uri: uri!("test_one"),
        },
        WorkspaceFolder {
            name: "test_two".to_string(),
            uri: uri!("test_two"),
        },
    ];
    let options =
        registered_watched_files(Some(uri!("fallback")), Some(folders.clone()), Some(true)).await?;

    assert_relative_watched_files(
        options,
        &folders
            .into_iter()
            .map(lsp::OneOf::Left)
            .collect::<Vec<_>>(),
    );
    Ok(())
}

#[tokio::test]
async fn registers_relative_watched_files_from_root_uri() -> Result<()> {
    let root_uri = uri!("root");
    for workspace_folders in [None, Some(Vec::new())] {
        let options =
            registered_watched_files(Some(root_uri.clone()), workspace_folders, Some(true)).await?;
        assert_relative_watched_files(options, &[lsp::OneOf::Right(root_uri.clone())]);
    }
    Ok(())
}

#[tokio::test]
async fn registers_string_watched_files_without_relative_pattern_support() -> Result<()> {
    let folders = vec![
        WorkspaceFolder {
            name: "test_one".to_string(),
            uri: uri!("test_one"),
        },
        WorkspaceFolder {
            name: "test_two".to_string(),
            uri: uri!("test_two"),
        },
    ];
    let expected_bases = folders
        .iter()
        .map(|folder| folder.uri.clone())
        .collect::<Vec<_>>();

    for relative_pattern_support in [None, Some(false)] {
        let options = registered_watched_files(
            Some(uri!("fallback")),
            Some(folders.clone()),
            relative_pattern_support,
        )
        .await?;
        assert_string_watched_files(options, &expected_bases);
    }
    Ok(())
}

#[tokio::test]
#[expect(deprecated)]
async fn watched_ancestor_ignore_changes_reload_workspace_folder_without_root_uri() -> Result<()> {
    let mut fs = TemporaryFs::new(
        "watched_ancestor_ignore_changes_reload_workspace_folder_without_root_uri",
    );
    fs.create_file(
        "repository/packages/project/biome.json",
        r#"{
            "vcs": {
                "enabled": true,
                "clientKind": "git",
                "useIgnoreFile": true,
                "root": "../.."
            },
            "formatter": { "enabled": true }
        }"#,
    );
    fs.create_file("repository/.git/HEAD", "ref: refs/heads/main\n");
    let root_ignore_path = fs.create_file("repository/.gitignore", "");
    let ignore_path = fs.create_file("repository/packages/.gitignore", "file.js\n");
    let file_path = fs.create_file("repository/packages/project/file.js", "let value= 1\n");
    let project_path = file_path.parent().unwrap();
    let project_uri = Uri::from_str(
        url::Url::from_directory_path(project_path)
            .expect("project path should convert to a URL")
            .as_str(),
    )?;
    let file_uri = Uri::from_str(
        url::Url::from_file_path(&file_path)
            .expect("file path should convert to a URL")
            .as_str(),
    )?;
    let ignore_uri = Uri::from_str(
        url::Url::from_file_path(&ignore_path)
            .expect("ignore path should convert to a URL")
            .as_str(),
    )?;

    let factory = ServerFactory::new_with_fs(Arc::new(fs.create_os()));
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);
    let (sender, mut receiver) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    let _result: InitializeResult = server
        .request(
            "initialize",
            "_init",
            InitializeParams {
                process_id: None,
                root_path: None,
                root_uri: None,
                initialization_options: None,
                capabilities: ClientCapabilities {
                    workspace: Some(lsp::WorkspaceClientCapabilities {
                        did_change_watched_files: Some(
                            lsp::DidChangeWatchedFilesClientCapabilities {
                                dynamic_registration: Some(true),
                                relative_pattern_support: Some(true),
                            },
                        ),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                trace: None,
                workspace_folders: Some(vec![WorkspaceFolder {
                    uri: project_uri,
                    name: "project".to_string(),
                }]),
                client_info: None,
                locale: None,
                work_done_progress_params: Default::default(),
            },
        )
        .await?
        .context("initialize returned None")?;
    server.initialized().await?;

    let registration = wait_for_notification(&mut receiver, |notification| {
        matches!(notification, ServerNotification::RegisterCapability(_))
    })
    .await;
    let Some(ServerNotification::RegisterCapability(params)) = registration else {
        panic!("expected watched-file registration");
    };
    let registration = params
        .registrations
        .into_iter()
        .find(|registration| registration.id == "biome_did_change_watched_files")
        .context("watched-file registration not found")?;
    let options: lsp::DidChangeWatchedFilesRegistrationOptions = from_value(
        registration
            .register_options
            .context("watched-file registration has no options")?,
    )?;
    for ignore_path in [&root_ignore_path, &ignore_path] {
        let ignore_pattern = super::escape_string_glob_base(ignore_path.as_str());
        assert!(options.watchers.iter().any(|watcher| {
            watcher.glob_pattern == lsp::GlobPattern::String(ignore_pattern.clone())
        }));
    }

    server
        .notify(
            "textDocument/didOpen",
            DidOpenTextDocumentParams {
                text_document: TextDocumentItem {
                    uri: file_uri.clone(),
                    language_id: "javascript".to_string(),
                    version: 1,
                    text: "let value= 1\n".to_string(),
                },
            },
        )
        .await?;
    let session = factory
        .sessions
        .lock()
        .unwrap()
        .values()
        .next()
        .cloned()
        .context("server session not found")?;
    let file_path = session.document_path(&file_uri);
    let project_key = session
        .project_for_path(file_path.as_path())
        .context("project not found for open document")?;
    assert!(session.workspace().is_path_ignored(PathIsIgnoredParams {
        project_key,
        path: file_path.clone(),
        is_dir: false,
        features: FeatureName::default(),
        ignore_kind: IgnoreKind::Path,
    })?);

    std::fs::write(&ignore_path, "")?;
    server
        .notify(
            "workspace/didChangeWatchedFiles",
            lsp::DidChangeWatchedFilesParams {
                changes: vec![lsp::FileEvent {
                    uri: ignore_uri,
                    typ: lsp::FileChangeType::CHANGED,
                }],
            },
        )
        .await?;

    assert!(!session.workspace().is_path_ignored(PathIsIgnoredParams {
        project_key,
        path: file_path,
        is_dir: false,
        features: FeatureName::default(),
        ignore_kind: IgnoreKind::Path,
    })?);

    server.shutdown().await?;
    reader.abort();
    Ok(())
}

#[tokio::test]
#[expect(deprecated)]
async fn git_info_exclude_changes_are_watched_and_reloaded() -> Result<()> {
    let mut fs = TemporaryFs::new("git_info_exclude_changes_are_watched_and_reloaded");
    fs.create_file(
        "project/biome.json",
        r#"{
            "vcs": {
                "enabled": true,
                "clientKind": "git",
                "useIgnoreFile": true
            },
            "formatter": { "enabled": true }
        }"#,
    );
    let git_directory = fs.working_directory.join("git-dir");
    fs.create_file("git-dir/commondir", "../common\n");
    fs.create_file("project/.git", &format!("gitdir: {git_directory}\n"));
    let exclude_path = fs.create_file("common/info/exclude", "file.js\n");
    let file_path = fs.create_file("project/file.js", "let value= 1\n");
    let project_path = file_path.parent().unwrap();
    let project_uri = Uri::from_str(
        url::Url::from_directory_path(project_path)
            .expect("project path should convert to a URL")
            .as_str(),
    )?;
    let file_uri = Uri::from_str(
        url::Url::from_file_path(&file_path)
            .expect("file path should convert to a URL")
            .as_str(),
    )?;
    let exclude_uri = Uri::from_str(
        url::Url::from_file_path(&exclude_path)
            .expect("exclude path should convert to a URL")
            .as_str(),
    )?;

    let factory = ServerFactory::new_with_fs(Arc::new(fs.create_os()));
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);
    let (sender, mut receiver) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    let _result: InitializeResult = server
        .request(
            "initialize",
            "_init",
            InitializeParams {
                process_id: None,
                root_path: None,
                root_uri: None,
                initialization_options: None,
                capabilities: ClientCapabilities {
                    workspace: Some(lsp::WorkspaceClientCapabilities {
                        did_change_watched_files: Some(
                            lsp::DidChangeWatchedFilesClientCapabilities {
                                dynamic_registration: Some(true),
                                relative_pattern_support: Some(true),
                            },
                        ),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                trace: None,
                workspace_folders: Some(vec![WorkspaceFolder {
                    uri: project_uri,
                    name: "project".to_string(),
                }]),
                client_info: None,
                locale: None,
                work_done_progress_params: Default::default(),
            },
        )
        .await?
        .context("initialize returned None")?;
    server.initialized().await?;

    let registration = wait_for_notification(&mut receiver, |notification| {
        matches!(notification, ServerNotification::RegisterCapability(_))
    })
    .await;
    let Some(ServerNotification::RegisterCapability(params)) = registration else {
        panic!("expected watched-file registration");
    };
    let registration = params
        .registrations
        .into_iter()
        .find(|registration| registration.id == "biome_did_change_watched_files")
        .context("watched-file registration not found")?;
    let options: lsp::DidChangeWatchedFilesRegistrationOptions = from_value(
        registration
            .register_options
            .context("watched-file registration has no options")?,
    )?;
    let exclude_pattern = super::escape_string_glob_base(exclude_path.as_str());
    assert!(options.watchers.iter().any(|watcher| {
        watcher.glob_pattern == lsp::GlobPattern::String(exclude_pattern.clone())
    }));

    server
        .notify(
            "textDocument/didOpen",
            DidOpenTextDocumentParams {
                text_document: TextDocumentItem {
                    uri: file_uri.clone(),
                    language_id: "javascript".to_string(),
                    version: 1,
                    text: "let value= 1\n".to_string(),
                },
            },
        )
        .await?;
    let session = factory
        .sessions
        .lock()
        .unwrap()
        .values()
        .next()
        .cloned()
        .context("server session not found")?;
    let file_path = session.document_path(&file_uri);
    let project_key = session
        .project_for_path(file_path.as_path())
        .context("project not found for open document")?;
    assert!(session.workspace().is_path_ignored(PathIsIgnoredParams {
        project_key,
        path: file_path.clone(),
        is_dir: false,
        features: FeatureName::default(),
        ignore_kind: IgnoreKind::Path,
    })?);

    std::fs::write(&exclude_path, "")?;
    server
        .notify(
            "workspace/didChangeWatchedFiles",
            lsp::DidChangeWatchedFilesParams {
                changes: vec![lsp::FileEvent {
                    uri: exclude_uri,
                    typ: lsp::FileChangeType::CHANGED,
                }],
            },
        )
        .await?;

    assert!(!session.workspace().is_path_ignored(PathIsIgnoredParams {
        project_key,
        path: file_path,
        is_dir: false,
        features: FeatureName::default(),
        ignore_kind: IgnoreKind::Path,
    })?);

    server.shutdown().await?;
    reader.abort();
    Ok(())
}

#[tokio::test]
async fn escapes_workspace_paths_in_string_watched_files() -> Result<()> {
    let folder_uri = Uri::from_str(if cfg!(windows) {
        "file:///z%3A/workspace/%5Btest%5D"
    } else {
        "file:///workspace/%5Btest%5D%5Cdir"
    })?;
    let options = registered_watched_files(
        None,
        Some(vec![WorkspaceFolder {
            name: "test".to_string(),
            uri: folder_uri,
        }]),
        None,
    )
    .await?;

    let expected = if cfg!(windows) {
        "z:/workspace/[[]test[]]/**/biome.{json,jsonc}"
    } else {
        "/workspace/[[]test[]]\\dir/**/biome.{json,jsonc}"
    };
    assert_eq!(
        options.watchers[0].glob_pattern,
        lsp::GlobPattern::String(expected.to_string())
    );
    Ok(())
}

// #endregion

/// Each connection to the server is a separate client: opening a file doesn't
/// replace the content of the clients that already have it open, and a file
/// that only one client opened doesn't exist for the others.
#[tokio::test]
async fn connections_keep_their_own_content() -> Result<()> {
    const EDITOR_CONTENT: &str = "let editor = 1;";

    let factory = ServerFactory::default();
    let (editor_service, editor_client) = factory.create().into_inner();
    let (editor_stream, editor_sink) = editor_client.split();
    let mut editor = Server::new(editor_service);
    let (editor_sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let editor_reader = tokio::spawn(client_handler(editor_stream, editor_sink, editor_sender));
    let (other_service, other_client) = factory.create().into_inner();
    let (other_stream, other_sink) = other_client.split();
    let mut other = Server::new(other_service);
    let (other_sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let other_reader = tokio::spawn(client_handler(other_stream, other_sink, other_sender));

    editor.initialize().await?;
    editor.initialized().await?;
    other.initialize().await?;
    other.initialized().await?;
    editor.open_document(EDITOR_CONTENT).await?;

    let path = BiomePath::from_platform_path(uri!("document.js").to_file_path().unwrap()).unwrap();
    let OpenProjectResult { project_key } = other
        .request(
            "biome/open_project",
            "open_project",
            OpenProjectParams {
                path: BiomePath::new(""),
                open_uninitialized: true,
            },
        )
        .await?
        .context("open_project returned an error")?;
    let exists: bool = other
        .request(
            "biome/file_exists",
            "file_exists",
            FileExistsParams {
                file_path: path.clone(),
            },
        )
        .await?
        .context("file_exists returned an error")?;
    assert!(!exists);

    let _: OpenFileResult = other
        .request(
            "biome/open_file",
            "open_file",
            OpenFileParams {
                project_key,
                path: path.clone(),
                content: FileContent::from_client("let other = 2;"),
                document_file_source: None,
                persist_node_cache: false,
                inline_config: None,
                editor_features: None,
            },
        )
        .await?
        .context("open_file returned an error")?;
    let content: String = editor
        .request(
            "biome/get_file_content",
            "get_file_content",
            GetFileContentParams { project_key, path },
        )
        .await?
        .context("get_file_content returned an error")?;
    assert_eq!(content, EDITOR_CONTENT);

    editor.close_document().await?;
    editor.shutdown().await?;
    other.shutdown().await?;
    editor_reader.abort();
    other_reader.abort();

    Ok(())
}
