use crate::projects::ProjectKey;
use crate::test_utils::setup_workspace_and_open_project;
use crate::workspace::{
    FileContent, FixFileMode, FixFileParams, OpenFileParams, ProjectConfiguration,
    PullDiagnosticsParams, ScanKind, ScanProjectParams,
};
use crate::{LocalWorkspace, Workspace};
use biome_analyze::RuleCategoriesBuilder;
use biome_configuration::{Configuration, HtmlConfiguration, analyzer::AnalyzerSelector};
use biome_diagnostics::{Diagnostic, PrintDescription, Severity};
use biome_fs::{BiomePath, MemoryFileSystem};
use biome_parser::prelude::ParseDiagnostic;
use biome_rowan::TextRange;
use camino::{Utf8Path, Utf8PathBuf};

fn prepare_workspace(file: &str, content: &str) -> (LocalWorkspace, ProjectKey) {
    let fs = MemoryFileSystem::default();
    fs.insert(Utf8PathBuf::from(file), content);

    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/");

    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::NoScanner,
            verbose: false,
            load_configuration_only: false,
            configuration: Some(ProjectConfiguration::Inline(Box::new(Configuration {
                html: Some(HtmlConfiguration {
                    experimental_full_support_enabled: Some(true.into()),
                    ..Default::default()
                }),
                ..Default::default()
            }))),
            inline_configuration: None,
        })
        .unwrap();

    workspace
        .open_file(OpenFileParams {
            project_key,
            path: BiomePath::new(file),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    (workspace, project_key)
}

fn prepare(file: &str, content: &str) -> Vec<ParseDiagnostic> {
    let (workspace, _) = prepare_workspace(file, content);
    workspace.db_get_parse_diagnostics(Utf8Path::new(file))
}

fn assert_no_diagnostics(file: &str, content: &str) {
    let diagnostics = prepare(file, content);
    assert!(
        diagnostics.is_empty(),
        "Expected no parse errors for typed Svelte snippet, got: {diagnostics:#?}"
    );
}

fn assert_diagnostics(file: &str, content: &str) {
    let diagnostics = prepare(file, content);

    assert!(
        !diagnostics.is_empty(),
        "Expected diagnostics, but none were emitted"
    );
}

#[test]
fn snippet_svelte_ts_parsing() {
    const FILE_PATH: &str = "/project/file.svelte";
    const FILE_CONTENT: &str = r#"<script lang="ts">
	let name = $state('world');
</script>

<h1>Hello {name}!</h1>

{#snippet add(a: any, b: float)}
	{a} + {b} = {a + b}
{/snippet}

{@render add(1, 2)}
"#;

    assert_no_diagnostics(FILE_PATH, FILE_CONTENT);
}

#[test]
fn snippet_svelte_ts_type_parameters_parsing() {
    const FILE_PATH: &str = "/project/file.svelte";
    const FILE_CONTENT: &str = r#"<script lang="ts">
	let items = $state(["a", "b"]);
</script>

{#snippet row<T extends string>(item: T)}
	<li>{item}</li>
{/snippet}

{#each items as item (item)}
	{@render row(item)}
{/each}
"#;

    assert_no_diagnostics(FILE_PATH, FILE_CONTENT);
}

#[test]
fn snippet_svelte_incorrect() {
    const FILE_PATH: &str = "/project/file.svelte";
    const FILE_CONTENT: &str = r#"<script lang="ts">
	let name = $state('world');
</script>

<h1>Hello {name}!</h1>

{#snippet add}
	{a} + {b} = {a + b}
{/snippet}

{@render add(1, 2)}
"#;

    assert_diagnostics(FILE_PATH, FILE_CONTENT);
}

fn pull_all_diagnostics(file: &str, content: &str) -> Vec<biome_diagnostics::serde::Diagnostic> {
    let (workspace, project_key) = prepare_workspace(file, content);
    workspace
        .pull_diagnostics(PullDiagnosticsParams {
            project_key,
            path: BiomePath::new(file),
            categories: RuleCategoriesBuilder::default().build(),
            only: vec![],
            skip: vec![],
            enabled_rules: vec![],
            include_code_fix: false,
            inline_config: None,
            max_diagnostics: None,
            diagnostic_level: Severity::Hint,
            enforce_assist: false,
        })
        .unwrap()
        .diagnostics
}

fn assert_diagnostic_text(file: &str, content: &str, expected: &str) {
    let diagnostics = pull_all_diagnostics(file, content);
    assert!(
        diagnostics.iter().any(|diagnostic| {
            diagnostic
                .location()
                .span
                .is_some_and(|span| &content[span] == expected)
        }),
        "Expected a diagnostic on {expected:?}, got: {diagnostics:#?}"
    );
}

#[test]
fn svelte_each_with_correct_method_call_key() {
    const FILE_PATH: &str = "/project/file.svelte";
    const FILE_CONTENT: &str = r#"<script lang="ts">
    const numbers = [1, 2, 3, 4];
</script>
{#each numbers as number, index (number.toString())}
  <p>{number}</p>
{/each}
"#;

    assert_no_diagnostics(FILE_PATH, FILE_CONTENT);
}

#[test]
fn svelte_each_with_incorrect_method_call_key() {
    const FILE_PATH: &str = "/project/file.svelte";
    const FILE_CONTENT: &str = r#"<script lang="ts">
    const numbers = [1, 2, 3, 4];
</script>
{#each numbers as number, index (number.toString(})}
  <p>{number}</p>
{/each}
"#;

    assert_diagnostics(FILE_PATH, FILE_CONTENT);
}

#[test]
fn svelte_each_advanced_binding_parsing() {
    const FILE_PATH: &str = "/project/file.svelte";
    const FILE_CONTENT: &str = r#"<script lang="ts">
    const items = [];
    const property = "value";
    const fallback = 0;
</script>
{#each items as { [property]: [value = fallback, ...rest] }: Record<string, number[]>, index (value)}
  <p>{index}: {value}: {rest}</p>
{/each}
"#;

    assert_no_diagnostics(FILE_PATH, FILE_CONTENT);
}

#[test]
fn svelte_each_binding_diagnostic_uses_host_range() {
    const FILE_PATH: &str = "/project/file.svelte";
    const FILE_CONTENT: &str = "{#each items as item = fallback}{item}{/each}";

    assert_diagnostic_text(FILE_PATH, FILE_CONTENT, "=");
}

fn assert_no_syntax_errors(file: &str, content: &str) {
    let (workspace, project_key) = prepare_workspace(file, content);
    let diagnostics = workspace
        .pull_diagnostics(PullDiagnosticsParams {
            project_key,
            path: BiomePath::new(file),
            categories: RuleCategoriesBuilder::default().with_syntax().build(),
            only: vec![],
            skip: vec![],
            enabled_rules: vec![],
            include_code_fix: false,
            inline_config: None,
            max_diagnostics: None,
            diagnostic_level: Severity::Error,
            enforce_assist: false,
        })
        .unwrap()
        .diagnostics;

    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}

#[test]
fn svelte_component_is_typescript_when_its_first_lang_is_ts() {
    const FILE_PATH: &str = "/project/file.svelte";

    assert_no_syntax_errors(
        FILE_PATH,
        r#"<script module lang="ts">
export type Id = number;
</script>
<script>
import type { Item } from "./item";
let id: Id = 1;
</script>
{id satisfies Id}"#,
    );
    assert_no_syntax_errors(
        FILE_PATH,
        r#"<script lang="ts"></script>
{#snippet row(id: number)}{id}{/snippet}"#,
    );
    assert_no_syntax_errors(
        FILE_PATH,
        r#"<script lang="ts">export type Id = number;</script>
<script module lang="js">export const id: Id = 1;</script>"#,
    );
}

#[test]
fn svelte_typescript_applies_to_scripts_with_an_empty_or_missing_lang() {
    const FILE_PATH: &str = "/project/file.svelte";
    assert_no_syntax_errors(
        FILE_PATH,
        r#"<script module>export const id: number = 1;</script>
<script lang="typescript"></script>
<p>{id satisfies number}</p>"#,
    );
    assert_no_syntax_errors(
        FILE_PATH,
        r#"<script module lang="TypeScript">export type Id = number;</script>
<script lang="">const id: Id = 1;</script>
<p>{id satisfies Id}</p>"#,
    );
}

#[test]
fn svelte_javascript_component_reports_top_level_type_annotations() {
    for content in [
        r#"<p>café</p>
<script module lang="javascript">export const first: number = 1;</script>
<p>東京</p>
<script>const second: number = 2;</script>"#,
        r#"<script module lang="js">export const id: number = 1;</script>
<script lang="ts"></script>"#,
    ] {
        let diagnostics = pull_all_diagnostics("/project/file.svelte", content);
        assert_host_ranges(&diagnostics, "parse", content, ": number");
    }
}

#[test]
fn svelte_script_in_another_language_is_not_parsed_as_typescript() {
    assert_no_syntax_errors(
        "/project/file.svelte",
        r#"<script module lang="ts">export type Id = number;</script>
<script lang="coffee">let = ;</script>"#,
    );
}

#[test]
fn svelte_nested_script_keeps_its_own_language() {
    assert_diagnostic_text(
        "/project/file.svelte",
        r#"<script lang="ts"></script>
<svelte:head><script>const id: number = 1;</script></svelte:head>"#,
        ": number",
    );
}

#[test]
fn svelte_component_without_ts_lang_rejects_typescript() {
    assert_diagnostic_text(
        "/project/file.svelte",
        "<script>\nlet id: number = 1;\n</script>{id}",
        ": number",
    );
}

#[test]
fn svelte_each_expression_without_item_reports_guest_errors() {
    const FILE_PATH: &str = "/project/file.svelte";

    assert_diagnostic_text(FILE_PATH, "{#each items item}{/each}", "item");
    assert_diagnostic_text(FILE_PATH, "{#each somethi{}}{/each}", "{");

    let diagnostics =
        pull_all_diagnostics(FILE_PATH, "{#each items.filter((item) => item.ok}{/each}");
    assert!(
        diagnostics.iter().any(|diagnostic| {
            PrintDescription(diagnostic).to_string() == "expected `)` but instead the file ends"
        }),
        "{diagnostics:#?}"
    );
}

#[test]
fn svelte_await_binding_diagnostics_use_host_ranges() {
    const FILE_PATH: &str = "/project/file.svelte";

    assert_diagnostic_text(FILE_PATH, "{#await p then value = a}{/await}", "=");
    assert_diagnostic_text(FILE_PATH, "{#await p}{:then value, index}{/await}", ",");
    assert_diagnostic_text(FILE_PATH, "{#await p}{:catch error?}{/await}", "?");
}

#[test]
fn vue_css_bindings_report_references_in_host_coordinates() {
    assert_undeclared_references(
        "/project/file.vue",
        r#"<template><p>café {{ missing }}</p></template>
<script setup>const accent = "red";</script>
<style scoped>
  .été {
    color: v-bind( missing );
    background: v-bind("missing.background");
    width: calc(100% - 2px);
    border-color: v-bind(accent);
  }
</style>
<style>
  .東京 {
    color: var(--accent, v-bind('missing.color'));
    background: v-bind();
    border-color: v-bind("");
  }
</style>"#,
    );
}

#[test]
fn vue_css_binding_parse_errors_point_inside_the_expressions() {
    let content = r#"<template><p>café</p></template>
<style>
  .été { width: v-bind( size + * 2 ); }
  .東京 { height: v-bind("size + * 2"); }
</style>"#;
    let diagnostics = pull_all_diagnostics("/project/file.vue", content);
    assert_host_ranges(&diagnostics, "parse", content, "*");
}

#[test]
fn vue_template_uses_tsx_from_both_scripts() {
    assert_undeclared_references(
        "/project/file.vue",
        r#"<script lang="tsx">export const title: string = "café";</script>
<script setup lang="tsx">const label = <b>{title}</b>;</script>
<template><Card :render="() => <span>{missing as string}</span>" /></template>"#,
    );
}

#[test]
fn svelte_typescript_directives_report_references_in_host_coordinates() {
    assert_undeclared_references(
        "/project/file.svelte",
        r#"<script lang="typescript">let value: string = "";</script>
<p>café {missing as string}</p>
<input bind:value={() => missing as string, (next: string) => value = missing(next)} />
<div {...missing} {@attach (node: HTMLElement) => missing(node)}>東京</div>"#,
    );
}

fn assert_host_ranges(
    diagnostics: &[biome_diagnostics::serde::Diagnostic],
    category: &str,
    content: &str,
    text: &str,
) {
    let expected: Vec<_> = content
        .match_indices(text)
        .map(|(start, text)| TextRange::try_from((start, start + text.len())).unwrap())
        .collect();
    assert!(!expected.is_empty());
    let mut ranges = Vec::new();
    for diagnostic in diagnostics {
        assert_eq!(
            diagnostic.category().unwrap().name(),
            category,
            "{diagnostic:#?}"
        );
        ranges.push(diagnostic.location().span.unwrap());
    }
    ranges.sort_unstable();
    assert_eq!(ranges, expected, "{diagnostics:#?}");
}

fn assert_undeclared_references(file: &str, content: &str) {
    let (workspace, project_key) = prepare_workspace(file, content);
    let rule = "lint/correctness/noUndeclaredVariables";
    let selector = rule.parse::<AnalyzerSelector>().unwrap();
    let diagnostics = workspace
        .pull_diagnostics(PullDiagnosticsParams {
            project_key,
            path: BiomePath::new(file),
            categories: RuleCategoriesBuilder::default()
                .with_syntax()
                .with_lint()
                .build(),
            only: vec![selector],
            skip: vec![],
            enabled_rules: vec![selector],
            include_code_fix: false,
            inline_config: None,
            max_diagnostics: None,
            diagnostic_level: Severity::Hint,
            enforce_assist: false,
        })
        .unwrap()
        .diagnostics;
    assert_host_ranges(&diagnostics, rule, content, "missing");
}

#[test]
fn vue_fixes_script_and_template_but_preserves_css_bindings() {
    let content = r#"<template><p>café {{ 'r' + 'ed' }}</p></template>
<script setup>const color = 'r' + 'ed';</script>
<style scoped>
  .東京 { color: v-bind("'r' + 'ed'"); background: v-bind('r' + 'ed'); }
</style>"#;
    assert_concat_fixes(
        "/project/file.vue",
        content,
        r#"<template><p>café {{ "red" }}</p></template>
<script setup>const color = "red";</script>
<style scoped>
  .東京 { color: v-bind("'r' + 'ed'"); background: v-bind('r' + 'ed'); }
</style>"#,
    );
}

#[test]
fn svelte_fixes_typed_script_and_template_but_preserves_literal_text() {
    let content = r#"<script module lang="typescript"></script>
<script lang="">const label: string = 'ca' + 'fé';</script>
<p title="東京">{label} {'a' + 'b'}</p>
<style>p::before { content: "'a' + 'b'"; }</style>"#;
    let expected = r#"<script module lang="typescript"></script>
<script lang="">const label: string = "café";</script>
<p title="東京">{label} {"ab"}</p>
<style>p::before { content: "'a' + 'b'"; }</style>"#;
    assert_concat_fixes("/project/file.svelte", content, expected);
}

fn assert_concat_fixes(file: &str, content: &str, expected: &str) {
    let (workspace, project_key) = prepare_workspace(file, content);
    let selector = "lint/complexity/noUselessStringConcat"
        .parse::<AnalyzerSelector>()
        .unwrap();
    let result = workspace
        .fix_file(FixFileParams {
            project_key,
            path: BiomePath::new(file),
            fix_file_mode: FixFileMode::SafeFixes,
            should_format: false,
            only: vec![selector],
            skip: vec![],
            enabled_rules: vec![selector],
            rule_categories: RuleCategoriesBuilder::default().with_lint().build(),
            suppression_reason: None,
            inline_config: None,
        })
        .unwrap();
    assert_eq!(result.code, expected);
    assert_eq!(result.actions.len(), 2);
}

#[test]
fn vue_v_on_accepts_inline_statements_and_expression_handlers() {
    // Mirrors Vue's v-on handler cases:
    // https://github.com/vuejs/core/blob/86ad0764fd9f7b01cef75b4fc941b03419306bf8/packages/compiler-core/__tests__/transforms/vOn.spec.ts#L148-L161
    // https://github.com/vuejs/core/blob/86ad0764fd9f7b01cef75b4fc941b03419306bf8/packages/compiler-core/__tests__/transforms/vOn.spec.ts#L163-L179
    // https://github.com/vuejs/core/blob/86ad0764fd9f7b01cef75b4fc941b03419306bf8/packages/compiler-core/__tests__/transforms/vOn.spec.ts#L181-L197
    // https://github.com/vuejs/core/blob/86ad0764fd9f7b01cef75b4fc941b03419306bf8/packages/compiler-core/__tests__/transforms/vOn.spec.ts#L260-L273
    // https://github.com/vuejs/core/blob/86ad0764fd9f7b01cef75b4fc941b03419306bf8/packages/compiler-core/__tests__/transforms/vOn.spec.ts#L305-L320
    // https://github.com/vuejs/core/blob/86ad0764fd9f7b01cef75b4fc941b03419306bf8/packages/compiler-core/__tests__/transforms/vOn.spec.ts#L347-L370
    // https://github.com/vuejs/core/blob/86ad0764fd9f7b01cef75b4fc941b03419306bf8/packages/compiler-core/__tests__/transforms/vOn.spec.ts#L372-L385
    const FILE_PATH: &str = "/project/file.vue";
    const FILE_CONTENT: &str = r#"<script setup>
let counter = 0;
function foo() {}
function bar() {}
const a = { b: foo };
const c = "b";
</script>
<template>
  <button @click="counter++; counter++;"></button>
  <button @click="foo();bar()"></button>
  <button @click="
    counter++;
    counter++;
  "></button>
  <button @click="foo"></button>
  <button @click="a['b' + c]"></button>
  <button @click="$event => foo($event)"></button>
  <button @click="async $event => foo($event)"></button>
  <button @click="function($event) { foo($event) }"></button>
  <button v-on:click="counter++; counter++;"></button>
  <button @click="if (counter) foo(); else bar()"></button>
  <button @click="const next = counter + 1; foo(next)"></button>
  <button @click="if (counter) { foo() }"></button>
</template>
"#;

    assert_no_diagnostics(FILE_PATH, FILE_CONTENT);
}

#[test]
fn vue_v_on_accepts_typescript_function_handler() {
    // Mirrors Vue's TypeScript function-expression v-on handler case:
    // https://github.com/vuejs/core/blob/86ad0764fd9f7b01cef75b4fc941b03419306bf8/packages/compiler-core/__tests__/transforms/vOn.spec.ts#L275-L303
    const FILE_PATH: &str = "/project/file.vue";
    const FILE_CONTENT: &str = r#"<script lang="ts">
let counter = 0;
</script>
<template>
  <button @click="($event: MouseEvent) => counter++"></button>
</template>
"#;

    assert_no_diagnostics(FILE_PATH, FILE_CONTENT);
}

#[test]
fn vue_v_on_rejects_function_handler_with_trailing_statement() {
    // Enforces Vue's split between function-expression handlers and inline
    // statement handlers by combining these upstream cases:
    // https://github.com/vuejs/core/blob/86ad0764fd9f7b01cef75b4fc941b03419306bf8/packages/compiler-core/__tests__/transforms/vOn.spec.ts#L260-L273
    // https://github.com/vuejs/core/blob/86ad0764fd9f7b01cef75b4fc941b03419306bf8/packages/compiler-core/__tests__/transforms/vOn.spec.ts#L163-L179
    const FILE_PATH: &str = "/project/file.vue";
    const FILE_CONTENT: &str = r#"<template>
  <button @click="() => {counter++}; counter++;"></button>
</template>
"#;

    assert_diagnostics(FILE_PATH, FILE_CONTENT);
}

#[test]
fn vue_v_on_without_event_name_accepts_handler_object() {
    const FILE_PATH: &str = "/project/file.vue";
    const FILE_CONTENT: &str = r#"<script setup>
function onClick() {}
function onKeyup() {}
</script>
<template>
  <button @="{ click: onClick, keyup: onKeyup }"></button>
  <button v-on="{ click: onClick, keyup: onKeyup }"></button>
</template>
"#;

    assert_no_diagnostics(FILE_PATH, FILE_CONTENT);
}

#[test]
fn vue_v_on_without_event_name_rejects_inline_statements() {
    const FILE_PATH: &str = "/project/file.vue";
    const FILE_CONTENT: &str = r#"<template>
  <button @="counter++; counter++"></button>
</template>
"#;

    assert_diagnostics(FILE_PATH, FILE_CONTENT);
}

#[test]
fn vue_non_event_directives_stay_expression_only() {
    const FILE_PATH: &str = "/project/file.vue";
    const FILE_CONTENT: &str = r#"<script setup>
const isActive = true;
const foo = "foo";
const bar = "bar";
const duration = 100;
</script>
<template>
  <div :class="{ active: isActive }"></div>
  <div v-bind="{ id: foo, class: bar }"></div>
  <div>{{ { duration } }}</div>
</template>
"#;

    assert_no_diagnostics(FILE_PATH, FILE_CONTENT);
}

#[test]
fn vue_v_for_default_values_are_parsed_as_javascript() {
    const FILE_PATH: &str = "/project/file.vue";

    assert_no_diagnostics(
        FILE_PATH,
        r#"<template><div v-for="{ value = gt('v-for default') } in rows" /></template>"#,
    );
    assert_diagnostics(
        FILE_PATH,
        r#"<template><div v-for="{ value = gt('v-for default' + ) } in rows" /></template>"#,
    );
}

#[test]
fn svelte_generics_are_parsed_as_type_parameters() {
    const FILE_PATH: &str = "/project/file.svelte";

    assert_no_diagnostics(
        FILE_PATH,
        r#"<script lang="ts" generics="T extends { selected?: boolean; name?: string }">
let items: T[] = [];
</script>"#,
    );
    assert_diagnostics(
        FILE_PATH,
        r#"<script lang="ts" generics="T extends">
let items: T[] = [];
</script>"#,
    );
}

#[test]
fn unsupported_script_and_style_languages_are_opaque() {
    assert_no_diagnostics(
        "/project/file.astro",
        r#"<style lang="less">
.mixin(@color) { color: @color; }
</style>
<script lang="coffee">
square = (value) -> value * value
</script>"#,
    );
    assert_no_diagnostics(
        "/project/file.html",
        r#"<style type="text/less">
.mixin(@color) { color: @color; }
</style>"#,
    );
}

#[test]
fn html_style_attribute_is_parsed_as_css() {
    assert_diagnostics("/project/file.html", r#"<div style="color: rgb("></div>"#);
}

#[test]
fn html_style_attribute_rejects_qualified_rules() {
    assert_diagnostics(
        "/project/file.html",
        r#"<div style="a { color: red }"></div>"#,
    );
}

#[test]
fn html_style_attribute_reports_invalid_declaration() {
    for content in [
        r#"<div style="9fill-opacity:1;"></div>"#,
        r#"<div style="color(display-p3 0.4549 0.8745 0.5451);fill-opacity:1;"></div>"#,
    ] {
        assert_diagnostics("/project/file.html", content);
    }
}

#[test]
fn html_style_attribute_decodes_character_references() {
    for quote in ["&quot;", "&QUOT;", "&#34;", "&#x22;"] {
        let content = format!(
            r#"<p style="font-family:RotisSansCyrillic, {quote}Rotis Sans Cyrillic{quote}, sans-serif; font-size:10px;">test</p>"#
        );
        assert_no_diagnostics("/project/file.html", &content);
    }
    for quote in ["&apos;", "&#39;", "&#x27;"] {
        let content = format!(r#"<p style="font-family:{quote}Rotis Sans{quote};">test</p>"#);
        assert_no_diagnostics("/project/file.html", &content);
    }

    for content in [
        r#"<p style="content:&quot;a\&quot;b&quot;; color:red">test</p>"#,
        r#"<p style="content:&quot;a&apos;b&quot;; color:red">test</p>"#,
        r#"<p style='content:&quot;a"; color:red'>test</p>"#,
        r#"<p style='content:"a&quot;; color:red'>test</p>"#,
    ] {
        assert_no_diagnostics("/project/file.html", content);
    }

    let svg = r#"<text style="font-family:&quot;Rotis Sans Cyrillic&quot;;">test</text>"#;
    assert_no_diagnostics("/project/file.svg", svg);
}

#[test]
fn html_style_attribute_reports_unclosed_character_reference_quote() {
    assert_diagnostics(
        "/project/file.html",
        r#"<p style="font-family:&quot;Rotis Sans;">test</p>"#,
    );
}

#[test]
fn html_non_style_attribute_is_not_parsed_as_css() {
    assert_no_diagnostics(
        "/project/file.html",
        r#"<div data-style="color: rgb("></div>"#,
    );
}
