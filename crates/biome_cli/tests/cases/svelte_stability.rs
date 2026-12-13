use crate::TestArgs as Args;
use crate::run_cli;
use crate::snap_test::{SnapshotPayload, assert_cli_snapshot, assert_file_contents};
use biome_console::BufferConsole;
use biome_fs::MemoryFileSystem;
use camino::Utf8Path;

const CONFIG: &str = r#"{
    "html": {
        "experimentalFullSupportEnabled": true,
        "formatter": { "enabled": true }
    },
    "linter": { "enabled": false },
    "assist": { "enabled": false }
}"#;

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

#[test]
fn svelte_full_support_formatting_is_idempotent() {
    let fs = MemoryFileSystem::default();
    fs.insert("biome.json".into(), CONFIG.as_bytes());
    fs.insert("stability.svelte".into(), INPUT.as_bytes());
    let mut console = BufferConsole::default();

    let (fs, first_format_result) = run_cli(
        fs,
        &mut console,
        Args::from(["format", "--write", "stability.svelte"].as_slice()),
    );
    assert!(
        first_format_result.is_ok(),
        "first format returned {first_format_result:?}\n{console:#?}"
    );

    let (fs, check_result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "stability.svelte"].as_slice()),
    );
    assert!(
        check_result.is_ok(),
        "check returned {check_result:?}\n{console:#?}"
    );

    let (fs, second_format_result) = run_cli(
        fs,
        &mut console,
        Args::from(["format", "--write", "stability.svelte"].as_slice()),
    );
    assert!(
        second_format_result.is_ok(),
        "second format returned {second_format_result:?}\n{console:#?}"
    );

    let result = first_format_result
        .followed_by(check_result)
        .followed_by(second_format_result);
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "svelte_full_support_formatting_is_idempotent",
        fs,
        console,
        result,
    ));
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

// The language server fixes the same component in
// `crates/biome_lsp/src/server_svelte.tests.rs` and expects the same output.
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

#[test]
fn svelte_full_support_lint_write_fixes_scripts_and_template_expressions() {
    let fs = MemoryFileSystem::default();
    fs.insert("biome.json".into(), LINT_CONFIG.as_bytes());
    fs.insert("lint.svelte".into(), LINT_INPUT.as_bytes());
    let mut console = BufferConsole::default();

    let (fs, write_result) = run_cli(
        fs,
        &mut console,
        Args::from(["lint", "--write", "lint.svelte"].as_slice()),
    );
    assert!(
        write_result.is_ok(),
        "lint --write returned {write_result:?}\n{console:#?}"
    );
    assert_file_contents(&fs, Utf8Path::new("lint.svelte"), LINT_EXPECTED);

    let (_, lint_result) = run_cli(
        fs,
        &mut console,
        Args::from(["lint", "lint.svelte"].as_slice()),
    );
    assert!(
        lint_result.is_ok(),
        "lint returned {lint_result:?}\n{console:#?}"
    );
}
