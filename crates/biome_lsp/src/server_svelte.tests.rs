use crate::server_test_utils::*;
use anyhow::{Context, Result};
use biome_fs::MemoryFileSystem;
use futures::channel::mpsc::channel;
use std::collections::HashMap;
use std::str::FromStr;
use std::sync::Arc;
use tower_lsp_server::ls_types::{
    self as lsp, ClientCapabilities, CodeActionCapabilityResolveSupport,
    CodeActionClientCapabilities, CodeActionContext, CodeActionKind, CodeActionOrCommand,
    CodeActionParams, DocumentFormattingParams, FormattingOptions, InitializeParams,
    InitializeResult, PartialResultParams, Position, Range, TextDocumentClientCapabilities,
    TextDocumentContentChangeEvent, TextDocumentIdentifier, TextEdit, Uri, WorkDoneProgressParams,
    WorkspaceFolder,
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
