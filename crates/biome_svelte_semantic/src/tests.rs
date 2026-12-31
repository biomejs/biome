use crate::{
    Access, ComponentMode, OpenReason, RefBase, RefSite, Resolution, SvelteEmbeddedSemanticModel,
    SvelteSemanticModel, SvelteSemanticModelOptions, SvelteSnippet, SymbolKind,
    svelte_model_with_options,
};
use biome_html_parser::{HtmlParserOptions, parse_html};
use biome_html_syntax::{
    HtmlElement, HtmlEmbeddedContent, HtmlRoot, HtmlSyntaxKind, HtmlTextExpression,
    SvelteDebugBlock,
};
use biome_js_parser::JsParserOptions;
use biome_js_semantic::{SemanticModelOptions, semantic_model};
use biome_js_syntax::AnyJsRoot;
use biome_languages::javascript::{JsEmbeddingKind, SvelteEmbeddingKind, SvelteFileKind};
use biome_languages::{HtmlFileSource, JsFileSource};
use biome_rowan::{AstNode, AstSeparatedList, TextRange, TextSize};
use biome_semantic::{Binding, BindingUsageKind, EmbeddedSemanticModel};
use std::fmt::Write;

struct FoundSnippet {
    text: String,
    range: TextRange,
    source: JsFileSource,
}

fn svelte_source(embedding_kind: SvelteEmbeddingKind, is_module_script: bool) -> JsFileSource {
    JsFileSource::ts().with_embedding_kind(JsEmbeddingKind::Svelte {
        file_kind: SvelteFileKind::Component,
        embedding_kind,
        is_class_attribute: false,
        is_module_script,
    })
}

/// Finds the guest snippets of a component the way the workspace does for
/// the constructs these tests use.
fn find_snippets(host: &HtmlRoot) -> Vec<FoundSnippet> {
    let mut found = Vec::new();
    for node in host.syntax().descendants() {
        if let Some(element) = HtmlElement::cast_ref(&node)
            && element.is_script_tag()
        {
            let attributes = element
                .opening_element()
                .map(|opening| opening.attributes())
                .ok();
            let is_module = attributes
                .as_ref()
                .is_some_and(|attributes| attributes.find_attribute_by_name("module").is_some());
            if let Some(token) = element
                .children()
                .syntax()
                .descendants()
                .find_map(HtmlEmbeddedContent::cast)
                .and_then(|content| content.value_token().ok())
            {
                found.push(FoundSnippet {
                    text: token.text().to_string(),
                    range: token.text_range(),
                    source: svelte_source(SvelteEmbeddingKind::Source, is_module),
                });
            }
            if let Some(attribute) = attributes
                .as_ref()
                .and_then(|attributes| attributes.find_attribute_by_name("generics"))
                && let Some(string) = attribute
                    .as_html_attribute()
                    .and_then(|attribute| attribute.initializer())
                    .and_then(|initializer| initializer.value().ok())
                    .and_then(|value| value.as_html_string().cloned())
                && let Ok(token) = string.value_token()
                && let Ok(text) = string.inner_string_text()
            {
                found.push(FoundSnippet {
                    text: text.text().to_string(),
                    range: text.source_range(token.text_range()),
                    source: svelte_source(SvelteEmbeddingKind::Generics, false),
                });
            }
        } else if let Some(expression) = HtmlTextExpression::cast_ref(&node)
            && let Ok(token) = expression.html_literal_token()
        {
            let parent = node.parent().map(|parent| parent.kind());
            let kind = match parent {
                Some(HtmlSyntaxKind::SVELTE_EACH_BINDING_CLAUSE) => {
                    SvelteEmbeddingKind::EachBinding
                }
                Some(HtmlSyntaxKind::SVELTE_SNIPPET_OPENING_BLOCK) => {
                    SvelteEmbeddingKind::SnippetSignature
                }
                Some(HtmlSyntaxKind::SVELTE_CONST_BLOCK) => SvelteEmbeddingKind::LegacyConst,
                Some(HtmlSyntaxKind::SVELTE_DECLARATION_BLOCK) => SvelteEmbeddingKind::Declaration,
                Some(
                    HtmlSyntaxKind::SVELTE_AWAIT_THEN_CLAUSE
                    | HtmlSyntaxKind::SVELTE_AWAIT_CATCH_CLAUSE
                    | HtmlSyntaxKind::SVELTE_AWAIT_THEN_BLOCK
                    | HtmlSyntaxKind::SVELTE_AWAIT_CATCH_BLOCK,
                ) => SvelteEmbeddingKind::AwaitBinding,
                _ => SvelteEmbeddingKind::Expression,
            };
            found.push(FoundSnippet {
                text: token.text().to_string(),
                range: token.text_range(),
                source: svelte_source(kind, false),
            });
        } else if let Some(debug) = SvelteDebugBlock::cast_ref(&node) {
            for name in debug.bindings().iter().flatten() {
                if let Ok(token) = name.ident_token() {
                    found.push(FoundSnippet {
                        text: token.text().to_string(),
                        range: token.text_range(),
                        source: svelte_source(SvelteEmbeddingKind::Expression, false),
                    });
                }
            }
        }
    }
    found
}

fn model(source: &str) -> SvelteSemanticModel {
    let parsed = parse_html(source, HtmlParserOptions::from(&HtmlFileSource::svelte()));
    let host: HtmlRoot = parsed.tree();
    let found = find_snippets(&host);
    let parsed: Vec<_> = found
        .iter()
        .map(|snippet| {
            let parse =
                biome_js_parser::parse(&snippet.text, snippet.source, JsParserOptions::default());
            let root: AnyJsRoot = parse.tree();
            let js = semantic_model(&root, SemanticModelOptions::from(&snippet.source));
            (root, js, parse.has_errors())
        })
        .collect();
    let snippets: Vec<_> = found
        .iter()
        .zip(&parsed)
        .map(|(snippet, (root, js, has_errors))| SvelteSnippet {
            root,
            js,
            source: snippet.source,
            content_range: snippet.range,
            content_offset: snippet.range.start(),
            has_errors: *has_errors,
        })
        .collect();
    svelte_model_with_options(
        &host,
        &snippets,
        SvelteSemanticModelOptions {
            globals: vec!["console".into()],
        },
    )
}

fn snapshot(source: &str) -> String {
    let model = model(source);
    let mut snapshot = String::new();
    writeln!(snapshot, "## Input\n\n```svelte").unwrap();
    snapshot.push_str(source);
    if !source.ends_with('\n') {
        snapshot.push('\n');
    }
    writeln!(snapshot, "```\n\n## Semantic model\n\n```text").unwrap();
    write!(snapshot, "{model}").unwrap();
    writeln!(snapshot, "```").unwrap();
    snapshot
}

macro_rules! assert_model_snapshot {
    ($name:ident, $source:expr) => {
        #[test]
        fn $name() {
            insta::assert_snapshot!(snapshot($source));
        }
    };
}

/// Returns the resolution of the reference spelled `name` at its `nth` occurrence.
fn resolution_of(model: &SvelteSemanticModel, name: &str, nth: usize) -> Resolution {
    model
        .references()
        .filter(|reference| reference.name() == name)
        .nth(nth)
        .unwrap_or_else(|| panic!("no reference {nth} named {name}"))
        .resolution()
}

fn resolved_kind(model: &SvelteSemanticModel, name: &str, nth: usize) -> Option<SymbolKind> {
    match resolution_of(model, name, nth) {
        Resolution::Symbol(symbol) => Some(model.symbol(symbol).kind()),
        _ => None,
    }
}

assert_model_snapshot!(
    script_bindings_resolve_in_the_template,
    r#"<script lang="ts">
	import Button from "./Button.svelte";
	import type { Item } from "./types";
	let count = $state(0);
	function increment() { count += 1; }
</script>

<Button onclick={increment}>{count as Item}</Button>
"#
);

assert_model_snapshot!(
    template_blocks_scope_their_names,
    r#"<script>
	let items = $state([]);
	let promise = fetch("/");
</script>

{#each items as { id, label }, index (id)}
	{@const text = `${index}: ${label}`}
	<p>{text}</p>
{:else}
	<p>{label}</p>
{/each}

{#await promise then response}
	{response.status}
{:catch error}
	{error.message}
{/await}

{#snippet row(item: string)}
	<td>{item}</td>
{/snippet}

<table>
	{#snippet header()}<th>{items.length}</th>{/snippet}
	{@render header()}
	{@render row("cell")}
</table>
{@render header()}
"#
);

assert_model_snapshot!(
    template_writes_and_directives,
    r#"<script>
	import { fade } from "svelte/transition";
	import { tooltip } from "./actions";
	let value = $state("");
	let checked = $state(false);
	let active = $state(true);
	let count = $state(0);
</script>

<input bind:value={value} />
<input type="checkbox" bind:checked />
<div class:active use:tooltip.show transition:fade onclick={() => count++}></div>
"#
);

assert_model_snapshot!(
    module_script_is_visible_to_the_instance_and_the_template,
    r#"<script module>
	export const shared = 1;
	export { greeting };
</script>

<script>
	const local = shared + 1;
</script>

{#snippet greeting()}hello{/snippet}
<p>{shared} {local}</p>
"#
);

assert_model_snapshot!(
    store_subscriptions_resolve_to_the_store,
    r#"<script>
	import { writable } from "svelte/store";
	const count = writable(0);
</script>

<button onclick={() => $count = 1}>{$count} {$missing}</button>
"#
);

assert_model_snapshot!(
    unknown_differs_from_unresolved,
    r#"<script>
	let declared = 1;
</script>

{undeclared} {console} {declared +}
{#await fetch("/") then { data = declared }}
	{data}
{/await}
"#
);

#[test]
fn each_context_is_not_visible_in_the_else_branch() {
    let model =
        model("{#each items as item}{item}{:else}{item}{/each}<script>let items = [];</script>");
    assert_eq!(
        resolved_kind(&model, "item", 0),
        Some(SymbolKind::EachContext)
    );
    assert_eq!(resolution_of(&model, "item", 1), Resolution::Unresolved);
}

#[test]
fn each_binding_declares_its_pattern_and_reads_the_enclosing_scope() {
    let model = model(
        "<script>let items = []; let key = 'k'; let fallback = 0;</script>\
         {#each items as { [key]: [value = fallback, ...rest] }, index (value)}\
         {value}{rest}{index}{/each}",
    );
    assert_eq!(
        resolved_kind(&model, "value", 0),
        Some(SymbolKind::EachContext)
    );
    assert_eq!(
        resolved_kind(&model, "value", 1),
        Some(SymbolKind::EachContext)
    );
    assert_eq!(
        resolved_kind(&model, "rest", 0),
        Some(SymbolKind::EachContext)
    );
    assert_eq!(
        resolved_kind(&model, "index", 0),
        Some(SymbolKind::EachIndex)
    );
    assert_eq!(resolved_kind(&model, "key", 0), Some(SymbolKind::Local));
    assert_eq!(
        resolved_kind(&model, "fallback", 0),
        Some(SymbolKind::Local)
    );
}

#[test]
fn each_key_resolves_against_the_context() {
    let model = model("<script>let items = [];</script>{#each items as item (item.id)}{/each}");
    let key = model
        .references()
        .find(|reference| reference.name() == "item")
        .unwrap();
    assert_eq!(key.site(), RefSite::Identifier);
    assert!(matches!(key.resolution(), Resolution::Symbol(_)));
}

#[test]
fn each_index_key_resolves_to_the_index() {
    let model = model("<script>let items = [];</script>{#each items, i (i)}{/each}");
    assert_eq!(resolved_kind(&model, "i", 0), Some(SymbolKind::EachIndex));
}

#[test]
fn nested_snippet_is_not_visible_outside_its_element() {
    let model = model("<div>{#snippet inner()}{/snippet}</div>{@render inner()}");
    assert_eq!(resolution_of(&model, "inner", 0), Resolution::Unresolved);
}

#[test]
fn top_level_snippet_is_visible_to_the_scripts() {
    let model = model("<script>const render = row;</script>{#snippet row()}{/snippet}");
    assert_eq!(resolved_kind(&model, "row", 0), Some(SymbolKind::Snippet));
}

#[test]
fn snippet_parameters_are_scoped_to_the_body() {
    let model = model("{#snippet row(item)}{item}{/snippet}{item}");
    assert_eq!(
        resolved_kind(&model, "item", 0),
        Some(SymbolKind::SnippetParameter)
    );
    assert_eq!(resolution_of(&model, "item", 1), Resolution::Unresolved);
}

#[test]
fn instance_bindings_are_not_visible_to_the_module_script() {
    let model = model("<script module>const a = b;</script><script>let b = 1;</script>");
    assert_eq!(resolution_of(&model, "b", 0), Resolution::Unresolved);
}

#[test]
fn bind_shorthand_reads_and_writes_its_name() {
    let model = model("<script>let value = 1;</script><input bind:value />");
    let reference = model
        .references()
        .find(|reference| reference.site() == RefSite::Directive)
        .unwrap();
    assert_eq!(reference.access(), Access::Mutate);
    assert!(matches!(reference.resolution(), Resolution::Symbol(_)));
}

#[test]
fn bind_expression_reads_and_writes_its_root_name() {
    let model = model("<script>let value = 1;</script><input bind:value={value} />");
    let reference = model
        .references()
        .find(|reference| reference.name() == "value" && reference.snippet().is_some())
        .filter(|reference| reference.site() == RefSite::Identifier && reference.scope().is_some())
        .unwrap();
    assert_eq!(reference.access(), Access::Mutate);
}

#[test]
fn store_subscription_in_the_instance_script_is_resolved_by_the_guest() {
    let model = model(
        "<script>import { writable } from 'svelte/store'; const count = writable(0); $count;</script>",
    );
    let reference = model
        .references()
        .find(|reference| reference.name() == "$count")
        .unwrap();
    assert_eq!(reference.base(), RefBase::Store);
    assert_eq!(resolved_kind(&model, "$count", 0), Some(SymbolKind::Local));
}

#[test]
fn store_subscription_of_a_module_store_resolves_from_the_instance() {
    let model = model(
        "<script module>import { writable } from 'svelte/store'; export const count = writable(0);</script><script>$count;</script>",
    );
    let reference = model
        .references()
        .find(|reference| reference.name() == "$count")
        .unwrap();
    assert_eq!(reference.base(), RefBase::Store);
    assert!(matches!(reference.resolution(), Resolution::Symbol(_)));
}

#[test]
fn store_subscription_inside_the_module_script_is_unresolved() {
    let model = model(
        "<script module>import { writable } from 'svelte/store'; const count = writable(0); $count;</script>",
    );
    let reference = model
        .references()
        .find(|reference| reference.name() == "$count")
        .unwrap();
    assert_eq!(reference.base(), RefBase::Bare);
    assert_eq!(reference.resolution(), Resolution::Unresolved);
}

#[test]
fn runes_resolve_as_globals() {
    let model = model("<script>let count = $state(0); $effect(() => {});</script>");
    assert_eq!(resolution_of(&model, "$state", 0), Resolution::Global);
    assert_eq!(resolution_of(&model, "$effect", 0), Resolution::Global);
}

#[test]
fn rune_reference_selects_runes_mode() {
    assert_eq!(
        model("<script>let count = $state(0);</script>").mode(),
        ComponentMode::Runes
    );
}

#[test]
fn runes_marker_selects_runes_mode_after_a_legacy_marker() {
    assert_eq!(
        model("<script>export let a; let count = $state(0);</script>").mode(),
        ComponentMode::Runes
    );
    assert_eq!(
        model("<script>$: double = 2;</script><p>{$state.snapshot(value)}</p>").mode(),
        ComponentMode::Runes
    );
    assert_eq!(
        model("<script>export let a;</script>").mode(),
        ComponentMode::Legacy
    );
}

#[test]
fn top_level_await_selects_runes_mode() {
    assert_eq!(
        model("<script>const data = await fetch('/');</script>").mode(),
        ComponentMode::Runes
    );
    assert_eq!(
        model("<script>async function load() { await fetch('/'); }</script>").mode(),
        ComponentMode::Undetermined
    );
    assert_eq!(
        model("<script>const handlers = { [await key()]() {} };</script>").mode(),
        ComponentMode::Runes
    );
    assert_eq!(
        model("<script>const handlers = { async load() { await fetch('/'); } };</script>").mode(),
        ComponentMode::Undetermined
    );
}

#[test]
fn only_exported_mutable_variables_select_legacy_mode() {
    assert_eq!(
        model("<script>export namespace N { let x = 1; export const get = () => x; }</script>")
            .mode(),
        ComponentMode::Undetermined
    );
    assert_eq!(
        model("<script>export var name;</script>").mode(),
        ComponentMode::Legacy
    );
    assert_eq!(
        model("<script>export const name = 1;</script>").mode(),
        ComponentMode::Undetermined
    );
}

#[test]
fn options_select_the_mode() {
    assert_eq!(
        model("<svelte:options runes /><p></p>").mode(),
        ComponentMode::Runes
    );
    assert_eq!(
        model("<svelte:options runes={false} /><script>let a = $state(0);</script>").mode(),
        ComponentMode::Legacy
    );
}

#[test]
fn legacy_markers_select_legacy_mode_and_open_the_instance() {
    for source in [
        "<script>export let name;</script>{doubled}",
        "<script>let count = 0; $: doubled = count * 2;</script>{doubled}",
        "<p>{$$props.title} {doubled}</p>",
    ] {
        let model = model(source);
        assert_eq!(model.mode(), ComponentMode::Legacy, "{source}");
        assert_eq!(
            resolution_of(&model, "doubled", 0),
            Resolution::Unknowable,
            "{source}"
        );
        let instance = model.scopes().nth(1).unwrap();
        assert!(
            instance
                .open_reasons(crate::Namespace::Value)
                .contains(OpenReason::LegacyMode)
        );
    }
}

#[test]
fn unknowable_references_are_indexed_by_their_decoded_name() {
    let model = model(
        "<script>const fallback = 1;</script>{#await promise then { data = }}{\\u0066allback}{/await}",
    );
    assert_eq!(
        resolution_of(&model, "\\u0066allback", 0),
        Resolution::Unknowable
    );
    assert!(model.has_unknowable_reference_to("fallback"));
}

#[test]
fn options_with_spaces_inside_the_braces_select_the_mode() {
    assert_eq!(
        model("<svelte:options runes={ true } /><p></p>").mode(),
        ComponentMode::Runes
    );
    assert_eq!(
        model("<svelte:options runes={ false } /><p></p>").mode(),
        ComponentMode::Legacy
    );
}

#[test]
fn module_script_exported_lets_are_not_marked_as_written() {
    let model = model("<script module>export let version = '1';</script><p></p>");
    assert_eq!(model.mode(), ComponentMode::Undetermined);
    let symbol = model
        .scopes()
        .flat_map(|scope| scope.symbols().collect::<Vec<_>>())
        .find(|symbol| symbol.name() == "version")
        .unwrap();
    assert!(
        !symbol
            .uses()
            .any(|reference| reference.site() == RefSite::Implicit)
    );
}

#[test]
fn undetermined_component_marks_exported_lets_as_written() {
    let model = model("<script>let name = 'a'; export { name };</script>");
    assert_eq!(model.mode(), ComponentMode::Undetermined);
    let symbol = model
        .scopes()
        .flat_map(|scope| scope.symbols().collect::<Vec<_>>())
        .find(|symbol| symbol.name() == "name")
        .unwrap();
    assert!(
        symbol
            .uses()
            .any(|reference| reference.site() == RefSite::Implicit
                && reference.access() == Access::Write)
    );
}

#[test]
fn runes_component_does_not_mark_exported_lets_as_written() {
    let model = model("<script>let name = $state('a'); export { name };</script>");
    assert!(
        !model
            .references()
            .any(|reference| reference.site() == RefSite::Implicit)
    );
}

fn embedded(source: &str, snippet_text: &str) -> SvelteEmbeddedSemanticModel {
    let model = model(source);
    let start = source.find(snippet_text).unwrap();
    let offset = model
        .snippets()
        .find(|snippet| {
            snippet.host_range().contains_range(TextRange::at(
                TextSize::from(start as u32),
                TextSize::from(snippet_text.len() as u32),
            ))
        })
        .unwrap()
        .host_range()
        .start();
    SvelteEmbeddedSemanticModel::new(model, offset)
}

#[test]
fn embedded_model_reports_template_usage_of_script_bindings() {
    let source = "<script>\nlet count = 0;\nlet unused = 1;\n</script><button onclick={() => count++}>{count}</button>";
    let script = "\nlet count = 0;\nlet unused = 1;\n";
    let model = embedded(source, script);
    let count = TextRange::at(TextSize::from(5), TextSize::from(5));
    let usage = model.binding_usage(Binding::new("count", count)).unwrap();
    assert!(usage.is_read());
    assert!(usage.is_written());
    assert!(usage.writes_are_known());
    let unused = TextRange::at(TextSize::from(20), TextSize::from(6));
    let usage = model.binding_usage(Binding::new("unused", unused)).unwrap();
    assert!(!usage.any());
    assert!(model.is_binding_used("count", BindingUsageKind::Value));
    assert!(!model.is_binding_used("unused", BindingUsageKind::Any));
}

#[test]
fn embedded_model_reports_store_usage_of_script_bindings() {
    let source = "<script>\nconst count = store();\n</script>{$count}";
    let model = embedded(source, "\nconst count = store();\n");
    let count = TextRange::at(TextSize::from(7), TextSize::from(5));
    let usage = model.binding_usage(Binding::new("count", count)).unwrap();
    assert!(usage.is_read());
    assert!(!usage.is_written());
}

#[test]
fn embedded_model_gives_no_usage_when_a_reference_is_unknowable() {
    // The each binding doesn't parse, so names declared by the block are
    // unknown and the read of `fallback` in its body may refer to one of them.
    let source =
        "<script>\nconst fallback = 1;\n</script>{#each items as item extra}{fallback}{/each}";
    let model = embedded(source, "\nconst fallback = 1;\n");
    let fallback = TextRange::at(TextSize::from(7), TextSize::from(8));
    assert_eq!(
        model.binding_usage(Binding::new("fallback", fallback)),
        None
    );
}

#[test]
fn embedded_model_answers_template_references() {
    let source = "<script>let a = 1;</script>{a + missing}";
    let model = embedded(source, "a + missing");
    assert_eq!(
        model.is_known_unresolved_reference(TextRange::at(TextSize::from(0), TextSize::from(1))),
        Some(false)
    );
    assert_eq!(
        model.is_known_unresolved_reference(TextRange::at(TextSize::from(4), TextSize::from(7))),
        Some(true)
    );
}

#[test]
fn embedded_model_is_silent_in_legacy_components() {
    let source = "<script>\nlet count = 0;\n$: doubled = count * 2;\n</script>{doubled}";
    let model = embedded(source, "\nlet count = 0;");
    assert!(model.contains_binding("doubled"));
    let count = TextRange::at(TextSize::from(5), TextSize::from(5));
    assert_eq!(model.binding_usage(Binding::new("count", count)), None);
}

#[test]
fn await_patterns_declare_their_names_in_their_own_branch() {
    let model = model(
        "<script>\nconst fallback = 1;\n</script>\n{#await p then { data = fallback }: { data: number }}{data}{dta}{:catch [first]}{first}{data}{/await}{first}",
    );
    assert_eq!(
        resolved_kind(&model, "data", 0),
        Some(SymbolKind::AwaitValue)
    );
    assert_eq!(resolution_of(&model, "dta", 0), Resolution::Unresolved);
    assert_eq!(
        resolved_kind(&model, "fallback", 0),
        Some(SymbolKind::Local)
    );
    assert_eq!(
        resolved_kind(&model, "first", 0),
        Some(SymbolKind::AwaitError)
    );
    assert_eq!(resolution_of(&model, "data", 1), Resolution::Unresolved);
    assert_eq!(resolution_of(&model, "first", 1), Resolution::Unresolved);
}

#[test]
fn store_subscription_in_a_directive_name_reads_the_store() {
    let model = model(
        "<script>import { writable } from 'svelte/store'; const actions = writable({});</script><div use:$actions.tooltip></div>",
    );
    let reference = model
        .references()
        .find(|reference| reference.name() == "$actions")
        .unwrap();
    assert_eq!(reference.site(), RefSite::Directive);
    assert_eq!(reference.base(), RefBase::Store);
    assert_eq!(
        resolved_kind(&model, "$actions", 0),
        Some(SymbolKind::Local)
    );
}
