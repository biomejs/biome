use crate::server_test_utils::*;
use anyhow::{Context, Result};
use biome_fs::MemoryFileSystem;
use futures::channel::mpsc::{Receiver, channel};
use std::collections::HashMap;
use std::str::FromStr;
use std::sync::Arc;
use tokio::task::JoinHandle;
use tower_lsp_server::ls_types::{
    self as lsp, ClientCapabilities, CodeActionCapabilityResolveSupport,
    CodeActionClientCapabilities, CodeActionContext, CodeActionKind, CodeActionOrCommand,
    CodeActionParams, DidChangeTextDocumentParams, DocumentFormattingParams, FormattingOptions,
    InitializeParams, InitializeResult, PartialResultParams, Position, Range,
    TextDocumentClientCapabilities, TextDocumentContentChangeEvent, TextDocumentIdentifier,
    TextEdit, Uri, VersionedTextDocumentIdentifier, WorkDoneProgressParams, WorkspaceFolder,
};

// The CLI formats the same component in `crates/biome_cli/tests/cases/svelte_stability.rs`, and
// its snapshot holds the same output.
const INPUT: &str = r#"<script module lang="ts">
export type Item={id:number;label:string}
</script>
<script lang="ts">
import Row from "./Row.svelte";
let {items=[],title}:{items:Item[];title:string}=$props();
let count=$state(0);
const doubled=$derived(count*2);
let promise=Promise.resolve({data:"ready"});
</script>
<svelte:head><title>{title}</title></svelte:head>
{#snippet row(item:Item)}<Row {item} label={item.label}/>{/snippet}
<ul class:empty={items.length===0}>{#each items as item,index(item.id)}<li>{index}: {@render row(item)}</li>{:else}<li>none</li>{/each}</ul>
{#await promise then {data}}<p>{data}</p>{:catch error}<p>{error.message}</p>{/await}
{#if count>1}{@const label=`count ${doubled}`}<p>{label}</p>{/if}
<button onclick={()=>count++} disabled={count>9}>{count}</button>
<style>ul{display:grid}</style>
"#;

const EXPECTED: &str = r#"<script module lang="ts">
export type Item = { id: number; label: string };
</script>
<script lang="ts">
import Row from "./Row.svelte";
let { items = [], title }: { items: Item[]; title: string } = $props();
let count = $state(0);
const doubled = $derived(count * 2);
let promise = Promise.resolve({ data: "ready" });
</script>
<svelte:head><title>{title}</title></svelte:head>
{#snippet row(item: Item)}
	<Row {item} label={item.label} />
{/snippet}
<ul class:empty={items.length === 0}>
	{#each items as item, index (item.id)}
		<li>{index}: {@render row(item)}</li>
	{:else}
		<li>none</li>
	{/each}
</ul>
{#await promise then { data }}
	<p>{data}</p>
{:catch error}
	<p>{error.message}</p>
{/await}
{#if count > 1}
	{@const label = `count ${doubled}`}
	<p>{label}</p>
{/if}
<button onclick={() => count++} disabled={count > 9}>{count}</button>
<style>
ul {
	display: grid;
}
</style>
"#;

const FULL_SUPPORT: &str = r#"{
    "html": {
        "experimentalFullSupportEnabled": true,
        "formatter": { "enabled": true }
    },
    "linter": { "enabled": false },
    "assist": { "enabled": false }
}"#;

fn formatting_params(uri: Uri) -> DocumentFormattingParams {
    DocumentFormattingParams {
        text_document: TextDocumentIdentifier { uri },
        options: FormattingOptions {
            tab_size: 4,
            insert_spaces: false,
            properties: HashMap::default(),
            trim_trailing_whitespace: None,
            insert_final_newline: None,
            trim_final_newlines: None,
        },
        work_done_progress_params: WorkDoneProgressParams::default(),
    }
}

/// Applies `edits` to `input`, as an editor does.
fn apply_edits(input: &str, edits: Vec<TextEdit>) -> String {
    let changes = edits
        .into_iter()
        .rev()
        .map(|edit| TextDocumentContentChangeEvent {
            range: Some(edit.range),
            range_length: None,
            text: edit.new_text,
        })
        .collect();
    crate::utils::apply_document_changes(
        biome_lsp_converters::negotiated_encoding(&ClientCapabilities::default()),
        input.to_string(),
        changes,
    )
}

#[tokio::test]
async fn formatting_matches_the_cli_for_a_complete_svelte_document() -> Result<()> {
    let uri = uri!("stability.svelte");
    let fs = MemoryFileSystem::default();
    fs.insert(to_utf8_file_path_buf(uri!("biome.json")), FULL_SUPPORT);

    let factory = ServerFactory::new_with_fs(Arc::new(fs));
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);
    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    server.initialize().await?;
    server.initialized().await?;
    server
        .open_named_document(INPUT, uri.clone(), "svelte")
        .await?;

    let edits: Option<Vec<TextEdit>> = server
        .request(
            "textDocument/formatting",
            "formatting",
            formatting_params(uri),
        )
        .await?
        .context("formatting returned None")?;
    let output = apply_edits(INPUT, edits.context("formatting did not return edits")?);

    assert_eq!(output, EXPECTED);

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[expect(deprecated)]
async fn initialize_multi_project_with_resolve(server: &mut Server) -> Result<()> {
    let _: InitializeResult = server
        .request(
            "initialize",
            "initialize",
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
                        name: "package-a".to_string(),
                        uri: uri!("package-a"),
                    },
                    WorkspaceFolder {
                        name: "package-b".to_string(),
                        uri: uri!("package-b"),
                    },
                ]),
                client_info: None,
                locale: None,
                work_done_progress_params: WorkDoneProgressParams::default(),
            },
        )
        .await?
        .context("initialize returned None")?;
    Ok(())
}

#[tokio::test]
async fn formatting_follows_the_project_of_each_svelte_document() -> Result<()> {
    let uri = uri!("package-a/stability.svelte");
    let fs = MemoryFileSystem::default();
    fs.insert(to_utf8_file_path_buf(uri!("biome.json")), FULL_SUPPORT);
    fs.insert(
        to_utf8_file_path_buf(uri!("package-a/biome.json")),
        FULL_SUPPORT,
    );
    fs.insert(
        to_utf8_file_path_buf(uri!("package-b/biome.json")),
        r#"{
            "formatter": { "enabled": false },
            "html": {
                "experimentalFullSupportEnabled": true,
                "formatter": { "enabled": false }
            }
        }"#,
    );
    fs.insert(to_utf8_file_path_buf(uri.clone()), INPUT);
    fs.insert(
        to_utf8_file_path_buf(uri!("package-b/stability.svelte")),
        INPUT,
    );

    let factory = ServerFactory::new_with_fs(Arc::new(fs));
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);
    let (sender, _) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    initialize_multi_project_with_resolve(&mut server).await?;
    server.initialized().await?;
    server.load_configuration().await?;
    server
        .open_named_document(INPUT, uri!("package-b/stability.svelte"), "svelte")
        .await?;
    server
        .open_named_document(INPUT, uri.clone(), "svelte")
        .await?;

    let package_b_edits: Option<Vec<TextEdit>> = server
        .request(
            "textDocument/formatting",
            "formatting_disabled_in_package_b",
            formatting_params(uri!("package-b/stability.svelte")),
        )
        .await?
        .context("package-b formatting returned None")?;
    assert!(
        package_b_edits.is_none(),
        "package-b formatting should be disabled: {package_b_edits:?}"
    );

    let actions: lsp::CodeActionResponse = server
        .request(
            "textDocument/codeAction",
            "code_actions",
            CodeActionParams {
                text_document: TextDocumentIdentifier { uri: uri.clone() },
                range: Range::new(Position::new(0, 0), Position::new(4, 0)),
                context: CodeActionContext {
                    diagnostics: Vec::new(),
                    only: Some(vec![CodeActionKind::new("source.fixAll.biome")]),
                    trigger_kind: None,
                },
                work_done_progress_params: WorkDoneProgressParams::default(),
                partial_result_params: PartialResultParams::default(),
            },
        )
        .await?
        .context("codeAction returned None")?;
    if let Some(CodeActionOrCommand::CodeAction(action)) = actions.into_iter().next() {
        let _: lsp::CodeAction = server
            .request("codeAction/resolve", "resolve_fix_all", action)
            .await?
            .context("codeAction/resolve returned None")?;
    }

    let edits: Option<Vec<TextEdit>> = server
        .request(
            "textDocument/formatting",
            "formatting",
            formatting_params(uri),
        )
        .await?
        .context("formatting returned None")?;
    let output = apply_edits(INPUT, edits.context("formatting did not return edits")?);

    assert_eq!(output, EXPECTED);

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

const LINT_CONFIG: &str = r#"{
    "html": { "experimentalFullSupportEnabled": true },
    "formatter": { "enabled": false },
    "assist": { "enabled": false },
    "linter": {
        "rules": {
            "preset": "none",
            "style": { "noUnusedTemplateLiteral": "error", "useConst": "error" }
        }
    }
}"#;

// The CLI runs `lint --write` on the same component in
// `crates/biome_cli/tests/cases/svelte_stability.rs` and expects the same output.
const LINT_INPUT: &str = r#"<script lang="ts">
let label = `plain`;
let count = $state(0);
</script>

<!-- biome-ignore lint/style/noUnusedTemplateLiteral: kept as a template -->
<p>{`kept`}</p>
<p title={`title`}>{`text`} {label}</p>
<button type="button" onclick={() => count++}>{count}</button>
"#;

const LINT_EXPECTED: &str = r#"<script lang="ts">
const label = "plain";
let count = $state(0);
</script>

<!-- biome-ignore lint/style/noUnusedTemplateLiteral: kept as a template -->
<p>{`kept`}</p>
<p title={"title"}>{"text"} {label}</p>
<button type="button" onclick={() => count++}>{count}</button>
"#;

/// Starts a server on a workspace of two projects and opens [LINT_INPUT] as
/// `uri`, a document of the project that lints with [LINT_CONFIG].
async fn open_lint_document(
    uri: &Uri,
) -> Result<(Server, JoinHandle<Result<()>>, Receiver<ServerNotification>)> {
    let fs = MemoryFileSystem::default();
    fs.insert(to_utf8_file_path_buf(uri!("biome.json")), LINT_CONFIG);
    fs.insert(
        to_utf8_file_path_buf(uri!("package-a/biome.json")),
        LINT_CONFIG,
    );
    fs.insert(
        to_utf8_file_path_buf(uri!("package-b/biome.json")),
        r#"{ "linter": { "enabled": false } }"#,
    );
    fs.insert(to_utf8_file_path_buf(uri.clone()), LINT_INPUT);

    let factory = ServerFactory::new_with_fs(Arc::new(fs));
    let (service, client) = factory.create().into_inner();
    let (stream, sink) = client.split();
    let mut server = Server::new(service);
    let (sender, receiver) = channel(CHANNEL_BUFFER_SIZE);
    let reader = tokio::spawn(client_handler(stream, sink, sender));

    initialize_multi_project_with_resolve(&mut server).await?;
    server.initialized().await?;
    server.load_configuration().await?;
    server
        .open_named_document(LINT_INPUT, uri.clone(), "svelte")
        .await?;

    Ok((server, reader, receiver))
}

/// Returns the diagnostics that the server publishes for `version` of `uri`.
async fn published_diagnostics(
    receiver: &mut Receiver<ServerNotification>,
    uri: &Uri,
    version: i32,
) -> Result<Vec<lsp::Diagnostic>> {
    let notification = wait_for_notification(receiver, |notification| {
        matches!(
            notification,
            ServerNotification::PublishDiagnostics(params)
                if &params.uri == uri && params.version == Some(version)
        )
    })
    .await;
    match notification {
        Some(ServerNotification::PublishDiagnostics(params)) => Ok(params.diagnostics),
        _ => anyhow::bail!("the server closed before it published diagnostics"),
    }
}

/// Returns the code actions of `kind` that the server offers for `range`.
async fn request_code_actions(
    server: &mut Server,
    uri: &Uri,
    range: Range,
    diagnostics: Vec<lsp::Diagnostic>,
    kind: CodeActionKind,
) -> Result<Vec<lsp::CodeAction>> {
    let actions: lsp::CodeActionResponse = server
        .request(
            "textDocument/codeAction",
            "code_actions",
            CodeActionParams {
                text_document: TextDocumentIdentifier { uri: uri.clone() },
                range,
                context: CodeActionContext {
                    diagnostics,
                    only: Some(vec![kind]),
                    trigger_kind: None,
                },
                work_done_progress_params: WorkDoneProgressParams::default(),
                partial_result_params: PartialResultParams::default(),
            },
        )
        .await?
        .context("codeAction returned None")?;
    Ok(actions
        .into_iter()
        .filter_map(|action| match action {
            CodeActionOrCommand::CodeAction(action) => Some(action),
            CodeActionOrCommand::Command(_) => None,
        })
        .collect())
}

/// Resolves `action` and returns the edits that it makes to `uri`.
async fn resolve_edits(
    server: &mut Server,
    uri: &Uri,
    action: lsp::CodeAction,
) -> Result<Vec<TextEdit>> {
    let action: lsp::CodeAction = server
        .request("codeAction/resolve", "resolve_code_action", action)
        .await?
        .context("codeAction/resolve returned None")?;
    action
        .edit
        .and_then(|edit| edit.changes)
        .and_then(|mut changes| changes.remove(uri))
        .context("the resolved action has no edits for the document")
}

#[tokio::test]
async fn fix_all_matches_lint_write_for_a_svelte_document() -> Result<()> {
    let uri = uri!("package-a/lint.svelte");
    let (mut server, reader, _) = open_lint_document(&uri).await?;

    let line_count = LINT_INPUT.lines().count() as u32;
    let mut actions = request_code_actions(
        &mut server,
        &uri,
        Range::new(Position::new(0, 0), Position::new(line_count, 0)),
        Vec::new(),
        CodeActionKind::new("source.fixAll.biome"),
    )
    .await?;
    assert_eq!(actions.len(), 1, "expected one fix-all action: {actions:?}");
    let edits = resolve_edits(&mut server, &uri, actions.remove(0)).await?;

    // Fix-all replaces the document with one edit. The edit ends on the line
    // after the last one, which a client reads as the end of the document.
    let [edit] = edits.as_slice() else {
        anyhow::bail!("expected one edit: {edits:?}");
    };
    assert_eq!(edit.range.start, Position::new(0, 0));
    assert!(edit.range.end.line >= line_count, "{:?}", edit.range);
    assert_eq!(edit.new_text, LINT_EXPECTED);

    server.shutdown().await?;
    reader.abort();

    Ok(())
}

#[tokio::test]
async fn quick_fixes_match_lint_write_for_a_svelte_document() -> Result<()> {
    let uri = uri!("package-a/lint.svelte");
    let (mut server, reader, mut receiver) = open_lint_document(&uri).await?;

    let mut content = LINT_INPUT.to_string();
    let mut version = 0;
    let mut diagnostics = published_diagnostics(&mut receiver, &uri, version).await?;
    while let Some(diagnostic) = diagnostics.into_iter().next() {
        assert!(
            version < 8,
            "the server still reports {diagnostic:?} for:\n{content}"
        );

        // An editor asks for the quick fixes of one diagnostic at a time.
        let quick_fix = request_code_actions(
            &mut server,
            &uri,
            diagnostic.range,
            vec![diagnostic.clone()],
            CodeActionKind::QUICKFIX,
        )
        .await?
        .into_iter()
        .find(|action| {
            action
                .kind
                .as_ref()
                .is_some_and(|kind| !kind.as_str().contains("suppressRule"))
        })
        .with_context(|| format!("no quick fix for {diagnostic:?}"))?;
        let edits = resolve_edits(&mut server, &uri, quick_fix).await?;
        content = apply_edits(&content, edits);

        version += 1;
        server
            .notify(
                "textDocument/didChange",
                DidChangeTextDocumentParams {
                    text_document: VersionedTextDocumentIdentifier {
                        uri: uri.clone(),
                        version,
                    },
                    content_changes: vec![TextDocumentContentChangeEvent {
                        range: None,
                        range_length: None,
                        text: content.clone(),
                    }],
                },
            )
            .await?;
        diagnostics = published_diagnostics(&mut receiver, &uri, version).await?;
    }

    assert_eq!(content, LINT_EXPECTED);

    server.shutdown().await?;
    reader.abort();

    Ok(())
}
