use crate::TestArgs as Args;
use crate::run_cli;
use crate::snap_test::{SnapshotPayload, assert_cli_snapshot};
use biome_console::BufferConsole;
use biome_fs::MemoryFileSystem;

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
