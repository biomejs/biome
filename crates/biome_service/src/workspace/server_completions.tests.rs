use super::*;
use crate::test_utils::setup_workspace_and_open_project;
use biome_fs::MemoryFileSystem;
use biome_rowan::{TextRange, TextSize};

/// Marks the cursor in test sources. `|` is not used because it is the
/// TypeScript union operator.
const CURSOR: &str = "<|>";

/// Opens `marked_source` as an unsaved document named `file_name` and requests
/// completions at the [CURSOR] marker, which is removed from the document.
///
/// Returns the result and the cursor offset in the document.
fn completions_at(file_name: &str, marked_source: &str) -> (Option<CompletionsResult>, TextSize) {
    let cursor = marked_source
        .find(CURSOR)
        .expect("the source should contain a cursor marker");
    let offset = TextSize::from(cursor as u32);
    let result =
        completions_at_offset(file_name, &marked_source.replacen(CURSOR, "", 1), offset, 0);
    (result, offset)
}

/// Opens `source` at version zero and requests completions at `offset`
/// for the given `version`.
fn completions_at_offset(
    file_name: &str,
    source: &str,
    offset: TextSize,
    version: i32,
) -> Option<CompletionsResult> {
    let path = BiomePath::new(format!("/project/{file_name}"));

    let (workspace, project_key) =
        setup_workspace_and_open_project(MemoryFileSystem::default(), "/project");
    workspace
        .open_file(OpenFileParams {
            project_key,
            path: path.clone(),
            content: FileContent::from_client(source),
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    workspace
        .completions(CompletionsParams {
            project_key,
            path,
            version,
            offset,
        })
        .unwrap()
}

fn candidate_names(result: &CompletionsResult) -> Vec<&str> {
    let mut names: Vec<_> = result
        .candidates
        .iter()
        .map(|candidate| candidate.name.as_str())
        .collect();
    names.sort_unstable();
    names
}

#[test]
fn offers_visible_values_and_replaces_the_identifier_at_the_cursor() {
    let (result, cursor) = completions_at(
        "file.ts",
        "type Theme = { dark: boolean };\n\
         type Palette = Theme;\n\
         const colors: Palette = { dark: true };\n\
         const copy = colors;\n\
         console.log(col<|>);\n",
    );

    let result = result.expect("a value expression should have completions");
    assert_eq!(candidate_names(&result), ["colors", "copy"]);
    assert_eq!(
        result.range,
        TextRange::new(cursor - TextSize::from(3), cursor),
        "the candidate should replace `col`"
    );
}

#[test]
fn offers_parameters_and_functions_and_a_shadowed_name_once() {
    let (result, _) = completions_at(
        "file.js",
        "const color = 'red';\n\
         function paint(color) {\n\
         \x20 return col<|>;\n\
         }\n",
    );

    let result = result.expect("a value expression should have completions");
    assert_eq!(candidate_names(&result), ["color", "paint"]);
}

#[test]
fn deduplicates_decoded_identifier_names() {
    let (result, _) = completions_at(
        "file.js",
        "let theme = 1; { let th\\u0065me = 2; console.log(th<|>); }",
    );

    let result = result.expect("a value expression should have completions");
    assert_eq!(candidate_names(&result), ["theme"]);
}

#[test]
fn offers_visible_values_at_an_empty_expression() {
    let (result, cursor) = completions_at(
        "file.ts",
        "const colors = { dark: true };\n\
         const active = <|>",
    );

    let result = result.expect("an empty expression should have completions");
    assert!(
        candidate_names(&result).contains(&"colors"),
        "{:?}",
        candidate_names(&result)
    );
    assert_eq!(result.range, TextRange::empty(cursor));
}

#[test]
fn offers_completion_after_a_closed_block_comment() {
    let (result, _) = completions_at("file.js", "const colour = 1; const value = /* note */<|>");
    let result = result.expect("a closed block comment should not own its end offset");
    assert!(candidate_names(&result).contains(&"colour"));

    for marked_source in [
        "const colour = 1; const value = // note<|>",
        "const colour = 1; const value = /* note<|>",
        "const colour = 1; const value = /*/<|>",
        "const colour = 1; const value = // */<|>",
    ] {
        let (result, _) = completions_at("file.js", marked_source);
        assert!(
            result.is_none(),
            "expected no completions in {marked_source:?}, got {result:?}"
        );
    }
}

#[test]
fn replaces_the_whole_identifier_from_a_cursor_in_its_middle() {
    let (result, cursor) = completions_at("file.js", "const theme = 1;\nth<|>me;\n");

    let result = result.expect("a value expression should have completions");
    assert_eq!(
        result.range,
        TextRange::new(cursor - TextSize::from(2), cursor + TextSize::from(2)),
        "the candidate should replace `thme`"
    );
}

#[test]
fn offers_value_imports_but_not_type_only_imports() {
    let (result, _) = completions_at(
        "file.ts",
        "import type { Theme } from './theme';\n\
         import { type Palette, paint } from './ui';\n\
         import * as tokens from './tokens';\n\
         <|>\n",
    );

    let result = result.expect("a statement position should have completions");
    assert_eq!(candidate_names(&result), ["paint", "tokens"]);
}

#[test]
fn offers_values_in_a_shorthand_property() {
    let (result, _) = completions_at("file.js", "const colors = {};\nconst theme = { col<|> };\n");

    let result = result.expect("a shorthand property should have completions");
    assert!(
        candidate_names(&result).contains(&"colors"),
        "{:?}",
        candidate_names(&result)
    );
}

#[test]
fn offers_values_in_the_target_of_an_assignment() {
    for marked_source in [
        "let theme;\nthe<|> = 1;\n",
        "let theme = 0;\nthe<|> += 1;\n",
        "let theme;\n[the<|>] = [1];\n",
    ] {
        let (result, cursor) = completions_at("file.js", marked_source);

        let result = result.unwrap_or_else(|| panic!("expected completions in {marked_source:?}"));
        assert_eq!(candidate_names(&result), ["theme"], "{marked_source:?}");
        assert_eq!(
            result.range,
            TextRange::new(cursor - TextSize::from(3), cursor),
            "the candidate should replace `the` in {marked_source:?}"
        );
    }
}

#[test]
fn offers_names_that_the_file_assigns_without_declaring_them() {
    let (result, _) = completions_at(
        "file.cjs",
        "var foo = false;\n\
         lorem = foo;\n\
         function later() {\n\
         \x20 ipsum = 1;\n\
         }\n\
         console.log(lo<|>);\n",
    );
    let result = result.expect("a value expression should have completions");
    assert_eq!(
        candidate_names(&result),
        ["foo", "ipsum", "later", "lorem"],
        "undeclared names that are only read, such as `console`, are not candidates"
    );

    let (result, _) = completions_at("file.cjs", "lorem = 1;\nlor<|> = 2;\n");
    let result = result.expect("the target of an assignment should have completions");
    assert_eq!(
        candidate_names(&result),
        ["lorem"],
        "the undeclared name being written is not a candidate"
    );
}

#[test]
fn excludes_unresolved_writes_from_strict_code() {
    for (file_name, marked_source) in [
        (
            "file.mjs",
            "const visible = 1; ghost = 1; console.log(gh<|>);",
        ),
        ("file.cjs", "'use strict'; ghost = 1; console.log(gh<|>);"),
        (
            "file.cjs",
            "function strict() { 'use strict'; ghost = 1; } console.log(gh<|>);",
        ),
        (
            "file.cjs",
            "class Example { method() { ghost = 1; } } console.log(gh<|>);",
        ),
    ] {
        let (result, _) = completions_at(file_name, marked_source);
        let result = result.unwrap_or_else(|| panic!("expected completions in {marked_source:?}"));
        assert!(
            !candidate_names(&result).contains(&"ghost"),
            "a write in strict code does not create a global in {marked_source:?}"
        );
    }
}

#[test]
fn offers_nothing_outside_value_expressions() {
    for marked_source in [
        "const colors = {};\nconst co<|>",
        "const colors = {};\ncolors.da<|>;\n",
        "const colors = {};\nconst label = 'co<|>';\n",
        "const colors = {};\n// co<|>\n",
    ] {
        let (result, _) = completions_at("file.ts", marked_source);
        assert!(
            result.is_none(),
            "expected no completions in {marked_source:?}, got {result:?}"
        );
    }
}

#[test]
fn an_unrelated_syntax_error_does_not_hide_completions() {
    let (result, _) = completions_at(
        "file.ts",
        "const colors = {};\n\
         const broken = ;\n\
         function paint() {\n\
         \x20 return col<|>;\n\
         }\n\
         class {\n",
    );

    let result = result.expect("a value expression should have completions");
    assert_eq!(candidate_names(&result), ["broken", "colors", "paint"]);
}

/// Each group of cases is one kind of position where an expression can start,
/// in the order that `referents_after` in
/// `file_handlers/javascript/completion.rs` checks them.
#[test]
fn offers_values_in_a_gap_where_an_expression_can_start() {
    for marked_source in [
        // The start of the document.
        "<|>\nconst colors = 1;\n",
        // After an operator or a keyword that an operand follows.
        "const colors = 1;\n1 + <|>",
        "const colors = 1;\ntrue && <|>",
        "const colors = 1;\nlet active; active = <|>",
        "const colors = 1;\n'dark' in <|>",
        "const colors = 1;\n[] instanceof <|>",
        "const colors = 1;\n!<|>",
        "const colors = 1;\nasync function load() { await <|> }",
        "const colors = 1;\n[...<|>]",
        "let colors = 1;\n++<|>",
        "const colors = 1;\nnew <|>",
        "const colors = 1;\nfunction* pick() { yield <|> }",
        "const colors = 1;\nclass Theme extends <|> {}",
        // After a token that the grammar of its node follows with an
        // expression, or with a statement after the `:` of a label or of a
        // switch clause.
        "const colors = 1;\nconst active = <|>",
        "const colors = 1;\nfunction pick() { return <|> }",
        "const colors = 1;\nfunction fail() { throw <|> }",
        "const colors = 1;\nexport default <|>",
        "const colors = 1;\nexport default\n<|>",
        "const colors = 1;\nswitch (colors) { case <|> }",
        "const colors = 1;\nconst pick = () => <|>",
        "const colors = 1;\nconst theme = { palette: <|> };",
        "const colors = 1;\nloop: <|>",
        "const colors = 1;\nswitch (colors) { case 1:\n  <|>\n}",
        "const colors = 1;\nswitch (colors) { default: <|> }",
        "const colors = 1;\ntrue ? <|> : 1;",
        "const colors = 1;\ntrue ? 1 : <|>;",
        "const colors = 1;\nfor (const color of <|>) {}",
        "const colors = 1;\nfor (const key in <|>) {}",
        "const colors = 1;\nfor (let index = 0; <|>; index++) {}",
        "const colors = 1;\nfor (let index = 0; index < 1; <|>) {}",
        "const colors = 1;\n`${<|>}`;",
        "const colors = 1;\nconst element = <div {...<|>} />;",
        "const colors = 1;\nconst element = <div>{...<|>}</div>;",
        // After an opening brace, parenthesis or bracket, or a comma.
        "const colors = 1;\nconst element = <div>{<|>}</div>;",
        "const colors = 1;\nconst element = <div title={<|>} />;",
        "const colors = 1;\nconst theme = { <|> };",
        "const colors = 1;\nif (colors) {<|>}\n",
        "const colors = 1;\nfunction paint() {<|>}\n",
        "const colors = 1;\nconsole.log(<|>);",
        "const colors = 1;\n(<|>);",
        "const colors = 1;\nif (<|>) {}",
        "const colors = 1;\nwhile (<|>) {}",
        "const colors = 1;\nswitch (<|>) {}",
        "const colors = 1;\ndo {} while (<|>);",
        "const colors = 1;\n[<|>];",
        "const colors = 1;\nconst list = [];\nlist[<|>];",
        "const colors = 1;\nconsole.log(1, <|>);",
        "const colors = 1;\n[1, <|>];",
        "const colors = 1;\nconst theme = { colors, <|> };",
        "const colors = 1;\ncolors, <|>;",
        // After a token that the grammar of its node follows with a
        // statement.
        "const colors = 1;\nif (colors) <|>",
        "const colors = 1;\nwhile (colors) <|>",
        "const colors = 1;\nfor (;;) <|>",
        "const colors = 1;\nfor (const color of []) <|>",
        "const colors = 1;\nfor (const key in {}) <|>",
        "const colors = 1;\nif (colors) {} else <|>",
        "const colors = 1;\ndo <|>",
        // After a complete statement.
        "const colors = 1;\n<|>",
        "const colors = 1;\nif (colors) {}\n<|>",
        "const colors = 1\n<|>",
    ] {
        let (result, cursor) = completions_at("file.tsx", marked_source);
        let result = result.unwrap_or_else(|| panic!("expected completions in {marked_source:?}"));
        assert!(
            candidate_names(&result).contains(&"colors"),
            "expected `colors` in {marked_source:?}, got {:?}",
            candidate_names(&result)
        );
        assert_eq!(result.range, TextRange::empty(cursor), "{marked_source:?}");
    }
}

#[test]
fn uses_the_enclosing_scope_for_a_switch_discriminant() {
    for marked_source in [
        "const outer = 1; switch (<|>) { default: let caseOnly = 1; }",
        "const outer = 1; switch (ou<|>) { default: let caseOnly = 1; }",
        "switch (ou<|>) { default: var outer = 1; let caseOnly = 1; }",
    ] {
        let (result, _) = completions_at("file.js", marked_source);
        let result = result.expect("a switch discriminant should have completions");
        assert_eq!(candidate_names(&result), ["outer"], "{marked_source:?}");
    }

    let (result, _) = completions_at(
        "file.js",
        "const outer = 1; switch (outer) { default: let caseOnly = 1; ca<|>; }",
    );
    let result = result.expect("a switch clause should have completions");
    assert!(candidate_names(&result).contains(&"caseOnly"));
}

#[test]
fn uses_the_enclosing_scope_after_a_completed_loop() {
    let (result, _) = completions_at("file.js", "const outer = 1; for (let item of []) {} <|>");
    let result = result.expect("a statement position should have completions");
    assert_eq!(candidate_names(&result), ["outer"]);

    let (result, _) = completions_at(
        "file.js",
        "const outer = 1; for (let item of []) { it<|>; }",
    );
    let result = result.expect("a loop body should have completions");
    assert_eq!(candidate_names(&result), ["item", "outer"]);
}

#[test]
fn recognizes_line_terminators_inside_block_comments() {
    let (result, _) = completions_at("file.js", "const colour = 1 /*\n*/ <|>");
    let result = result.expect("a line terminator should allow a new statement");
    assert_eq!(candidate_names(&result), ["colour"]);

    let (result, _) = completions_at("file.js", "const colour = 1 /* note */ <|>");
    assert!(
        result.is_none(),
        "a one-line comment does not insert a semicolon"
    );
}

#[test]
fn distinguishes_block_statements_from_object_literals() {
    let (result, _) = completions_at("file.js", "const colour = {} <|>");
    assert!(
        result.is_none(),
        "an object literal's closing brace does not end its statement"
    );

    let (result, _) = completions_at("file.js", "const colour = 1; if (true) {} <|>");
    let result = result.expect("a block statement's closing brace ends its statement");
    assert_eq!(candidate_names(&result), ["colour"]);
}

#[test]
fn offers_the_values_of_the_scope_at_the_cursor() {
    let (result, _) = completions_at(
        "file.js",
        "function paint(color) {}\n\
         if (true) { const inner = 1; }\n\
         <|>",
    );
    let result = result.expect("a statement position should have completions");
    assert_eq!(
        candidate_names(&result),
        ["paint"],
        "declarations inside a closed function or block are not visible after it"
    );

    let (result, _) = completions_at(
        "file.js",
        "const colors = 1;\n\
         function paint(color) {\n\
         \x20 return <|>",
    );
    let result = result.expect("an empty expression should have completions");
    assert_eq!(
        candidate_names(&result),
        ["color", "colors", "paint"],
        "an unclosed function body still sees its parameters"
    );
}

#[test]
fn completes_a_name_that_starts_like_a_keyword() {
    for (marked_source, keyword, expected) in [
        ("const index = 0;\nconst value = in<|>", "in", "index"),
        (
            "const newValue = 0;\nconsole.log(new<|>);",
            "new",
            "newValue",
        ),
        (
            "const nullable = 0;\nconst value = null<|>",
            "null",
            "nullable",
        ),
        (
            "const returnValue = 0;\nfunction pick() { return<|> }",
            "return",
            "returnValue",
        ),
    ] {
        let (result, cursor) = completions_at("file.js", marked_source);

        let result = result.unwrap_or_else(|| panic!("expected completions in {marked_source:?}"));
        assert!(
            candidate_names(&result).contains(&expected),
            "expected `{expected}` in {marked_source:?}, got {:?}",
            candidate_names(&result)
        );
        assert_eq!(
            result.range,
            TextRange::new(cursor - TextSize::of(keyword), cursor),
            "the candidate should replace `{keyword}` in {marked_source:?}"
        );
    }

    let (result, _) = completions_at(
        "file.js",
        "const returnValue = 0; function pick() { return<|> 1; }",
    );
    assert!(
        result.is_none(),
        "a `return` with an operand is not an identifier prefix"
    );
}

#[test]
fn requires_an_editor_view_even_when_the_file_is_indexed() {
    let path = BiomePath::new("/project/file.js");
    let fs = MemoryFileSystem::default();
    let source = "const disk = 1; di";
    fs.insert(path.as_path().to_path_buf(), source);
    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/project");
    workspace
        .open_file(OpenFileParams {
            project_key,
            path: path.clone(),
            content: FileContent::FromServer,
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let result = workspace.completions(CompletionsParams {
        project_key,
        path,
        version: 0,
        offset: TextSize::of(source),
    });
    assert!(
        matches!(result, Err(WorkspaceError::NotFound(_))),
        "{result:?}"
    );
}

#[test]
fn does_not_complete_against_a_different_document_version() {
    let source = "const theme = 1; th";
    let result = completions_at_offset("file.js", source, TextSize::of(source), 1);
    assert!(result.is_none(), "{result:?}");
}

#[test]
fn offers_nothing_past_the_end_of_the_document() {
    let source = "const colors = 1;\n";

    let result = completions_at_offset(
        "file.js",
        source,
        TextSize::of(source) + TextSize::from(10),
        0,
    );

    assert!(result.is_none(), "{result:?}");
}

#[test]
fn offers_nothing_where_an_expression_cannot_start() {
    for marked_source in [
        "const colors = 1;\ncolors <|>",
        "const colors = 1;\ncolors.<|>",
        "const colors = 1;\n1<|>",
        "const colors = 1;\n<|>const other = 2;",
        "const colors = 1;\nfunction paint(<|>) {}",
        "const colors = 1;\nconst [first, <|>] = [];",
        "const colors = 1;\nimport { <|> } from './theme';",
        "const colors = 1;\nclass Theme { <|> }",
        "const colors = 1;\nconst element = <div><|></div>;",
        "const colors = 1;\nconst label = `co<|>`;",
        "const colors = 1;\n/* <|> */",
        // After a statement that misses a part its grammar requires, the
        // missing part follows rather than a new statement.
        "const colors = 1;\nconst\n<|>",
        "const colors = 1;\nclass Theme extends Object\n<|>",
        "const colors = 1;\nimport theme from\n<|>",
    ] {
        let (result, _) = completions_at("file.tsx", marked_source);
        assert!(
            result.is_none(),
            "expected no completions in {marked_source:?}, got {result:?}"
        );
    }
}

#[test]
fn offers_nothing_in_vue_svelte_and_astro_components() {
    for (file_name, marked_source) in [
        (
            "file.vue",
            "<script>\nconst colors = 1;\ncol<|>\n</script>\n",
        ),
        (
            "file.svelte",
            "<script>\nconst colors = 1;\ncol<|>\n</script>\n",
        ),
        ("file.astro", "---\nconst colors = 1;\ncol<|>\n---\n"),
    ] {
        let (result, _) = completions_at(file_name, marked_source);
        assert!(
            result.is_none(),
            "expected no completions in {file_name}, got {result:?}"
        );
    }
}

#[test]
fn offers_values_and_types_in_an_export_specifier() {
    for marked_source in [
        "export { pa<|>",
        "export { pa<|> };",
        "export { pa<|> as brush };",
        "export type { pa<|> };",
    ] {
        let (result, cursor) = completions_at(
            "file.ts",
            &format!(
                "import type {{ Panel }} from './panel';\n\
                 function paint() {{ const inner = 1; }}\n\
                 const palette = 1;\n\
                 type Palette = {{}};\n\
                 interface Pane {{}}\n\
                 lorem = 1;\n\
                 {marked_source}"
            ),
        );

        let result = result.unwrap_or_else(|| panic!("expected completions in {marked_source:?}"));
        assert_eq!(
            candidate_names(&result),
            ["Palette", "Pane", "Panel", "paint", "palette"],
            "an export specifier refers to a declaration of the module in {marked_source:?}"
        );
        assert_eq!(
            result.range,
            TextRange::new(cursor - TextSize::from(2), cursor),
            "the candidate should replace `pa` in {marked_source:?}"
        );
    }
}

#[test]
fn offers_values_after_typeof_in_a_type() {
    for marked_source in [
        "type Active = typeof col<|>;",
        "type Active = typeof col<|>.dark;",
    ] {
        let (result, cursor) = completions_at(
            "file.ts",
            &format!(
                "import type {{ Theme }} from './theme';\n\
                 type Colors = {{}};\n\
                 const colors = {{ dark: true }};\n\
                 {marked_source}"
            ),
        );

        let result = result.unwrap_or_else(|| panic!("expected completions in {marked_source:?}"));
        assert_eq!(candidate_names(&result), ["colors"], "{marked_source:?}");
        assert_eq!(
            result.range,
            TextRange::new(cursor - TextSize::from(3), cursor),
            "the candidate should replace `col` in {marked_source:?}"
        );
    }

    let (result, _) = completions_at(
        "file.ts",
        "const colors = 1;\nfunction paint(color: string): typeof col<|> {}",
    );
    let result = result.expect("a name after `typeof` should have completions");
    assert!(
        candidate_names(&result).contains(&"color"),
        "the return type sees the parameters, got {:?}",
        candidate_names(&result)
    );
}

#[test]
fn offers_the_parameters_of_its_function_to_the_subject_of_a_type_predicate() {
    for marked_source in [
        "function isTheme(value: unknown, { other }: object, ...rest: unknown[]): val<|> is Theme { return true; }",
        "const isTheme = (value: unknown): val<|> is Theme => true;",
        "class Guard { check(value: unknown): val<|> is Theme { return true; } }",
        "interface Guard { check(value: unknown): val<|> is Theme; }",
        "type Guard = (value: unknown) => val<|> is Theme;",
        "function check(item: unknown, guard: (value: unknown) => val<|> is Theme) {}",
        "function assertTheme(value: unknown): asserts val<|> is Theme {}",
        "function assertDefined(value: unknown): asserts val<|> {}",
    ] {
        let (result, cursor) = completions_at(
            "file.ts",
            &format!("type Theme = {{}};\nconst valid = 1;\n{marked_source}"),
        );

        let result = result.unwrap_or_else(|| panic!("expected completions in {marked_source:?}"));
        assert_eq!(
            candidate_names(&result),
            ["value"],
            "a type predicate refers to an identifier parameter of its function in {marked_source:?}"
        );
        assert_eq!(
            result.range,
            TextRange::new(cursor - TextSize::from(3), cursor),
            "the candidate should replace `val` in {marked_source:?}"
        );
    }
}

#[test]
fn offers_nothing_in_the_name_of_a_new_declaration() {
    for marked_source in [
        "const colors = 1;\nfunction col<|>() {}",
        "const colors = 1;\nclass Col<|> {}",
        "const colors = 1;\ntype Col<|> = {};",
        "const colors = 1;\ninterface Col<|> {}",
        "const colors = 1;\nenum Col<|> {}",
        "const colors = 1;\nfunction paint(col<|>) {}",
        "const colors = 1;\nimport { col<|> } from './theme';",
        "const colors = 1;\nexport { colors as col<|> };",
        "const colors = 1;\nexport { col<|> } from './theme';",
    ] {
        let (result, _) = completions_at("file.ts", marked_source);
        assert!(
            result.is_none(),
            "expected no completions in {marked_source:?}, got {result:?}"
        );
    }
}

#[test]
fn offers_visible_values_in_a_jsx_component_tag() {
    for marked_source in [
        "<Pa<|>",
        "<Pa<|> />;",
        "<Pa<|>></Palette>;",
        "<Palette></Pa<|>>;",
        "<Pa<|>.Swatch />;",
    ] {
        let (result, cursor) = completions_at(
            "file.tsx",
            &format!(
                "import {{ Palette }} from './palette';\n\
                 function Panel() {{ return null; }}\n\
                 const colors = 1;\n\
                 {marked_source}"
            ),
        );

        let result = result.unwrap_or_else(|| panic!("expected completions in {marked_source:?}"));
        assert_eq!(
            candidate_names(&result),
            ["Palette", "Panel", "colors"],
            "{marked_source:?}"
        );
        assert_eq!(
            result.range,
            TextRange::new(cursor - TextSize::from(2), cursor),
            "the candidate should replace `Pa` in {marked_source:?}"
        );
    }
}

#[test]
fn replaces_the_whole_component_name_from_a_cursor_in_its_middle() {
    let (result, cursor) = completions_at(
        "file.tsx",
        "import { Palette } from './palette';\n<Pa<|>lte />;\n",
    );

    let result = result.expect("a component tag should have completions");
    assert_eq!(
        result.range,
        TextRange::new(cursor - TextSize::from(2), cursor + TextSize::from(3)),
        "the candidate should replace `Palte`"
    );
}

#[test]
fn offers_nothing_for_an_intrinsic_element_or_a_member_of_a_component() {
    for marked_source in [
        "<di<|> />;",
        "<div<|>></div>;",
        "<Palette.Sw<|> />;",
        "<svg:re<|> />;",
        "<Palette ti<|>=\"\" />;",
    ] {
        let (result, _) = completions_at(
            "file.tsx",
            &format!("import {{ Palette }} from './palette';\n{marked_source}"),
        );
        assert!(
            result.is_none(),
            "expected no completions in {marked_source:?}, got {result:?}"
        );
    }
}

/// Declares types, namespaces and values whose names start with `Pa` or `pa`.
const TYPES_AND_VALUES: &str = "import type { Theme } from './theme';\n\
     import { Paper } from './paper';\n\
     interface Panel {}\n\
     type Palette = {};\n\
     class Painter {}\n\
     enum Pane {}\n\
     namespace Parts { export type Part = {}; }\n\
     const palette = 1;\n\
     function pick() {}\n";

/// Asserts that `result` offers the types and namespaces of
/// [TYPES_AND_VALUES], including a regular import, which can be a type, and
/// none of its plain values.
fn assert_offers_types(
    result: Option<CompletionsResult>,
    marked_source: &str,
) -> CompletionsResult {
    let result = result.unwrap_or_else(|| panic!("expected completions in {marked_source:?}"));
    let names = candidate_names(&result);
    for expected in [
        "Painter", "Palette", "Pane", "Panel", "Paper", "Parts", "Theme",
    ] {
        assert!(
            names.contains(&expected),
            "expected `{expected}` in {marked_source:?}, got {names:?}"
        );
    }
    for unexpected in ["palette", "pick"] {
        assert!(
            !names.contains(&unexpected),
            "a plain value such as `{unexpected}` isn't a type in {marked_source:?}, got {names:?}"
        );
    }
    result
}

#[test]
fn offers_visible_types_in_a_type_position() {
    for marked_source in [
        "let value: Pa<|>;",
        "function choose(): Pa<|> {}",
        "type Choice = Pa<|>;",
        "let value: Array<Pa<|>>;",
        "let value: Array<Pa<|>",
        "pick<Pa<|>>();",
        "function choose<T extends Pa<|>>() {}",
        "function choose<T = Pa<|>>() {}",
        "type Choice = string | Pa<|>;",
        "type Choice = string & Pa<|>;",
        "interface Choice extends Pa<|> {}",
        "class Choice implements Pa<|> {}",
        "let value: Pa<|>.Part;",
    ] {
        let (result, cursor) =
            completions_at("file.ts", &format!("{TYPES_AND_VALUES}{marked_source}"));

        let result = assert_offers_types(result, marked_source);
        assert_eq!(
            result.range,
            TextRange::new(cursor - TextSize::from(2), cursor),
            "the candidate should replace `Pa` in {marked_source:?}"
        );
    }
}

/// Each case is a position where a type can start, in the order that
/// `referents_after` in `file_handlers/javascript/completion.rs` checks them.
#[test]
fn offers_visible_types_in_an_empty_type_position() {
    for marked_source in [
        "let value: <|>",
        "function choose(): <|>",
        "type Choice = <|>",
        "function choose<T = <|>>() {}",
        "let value: Array<<|>",
        "let value: Map<string, <|>",
        "class Choice implements Panel, <|>",
        "function choose<T extends <|>>() {}",
        "interface Choice extends <|>",
        "class Choice implements <|>",
        "type Choice = string | <|>",
        "type Choice = string & <|>",
    ] {
        let (result, cursor) =
            completions_at("file.ts", &format!("{TYPES_AND_VALUES}{marked_source}"));

        let result = assert_offers_types(result, marked_source);
        assert_eq!(result.range, TextRange::empty(cursor), "{marked_source:?}");
    }
}

#[test]
fn an_inner_type_parameter_shadows_an_outer_type() {
    let (result, _) = completions_at(
        "file.ts",
        "type Theme = {};\nfunction paint<Theme>(value: Th<|>) {}\n",
    );
    let result = result.expect("a type position should have completions");
    assert_eq!(candidate_names(&result), ["Theme"]);

    let (result, _) = completions_at(
        "file.ts",
        "type Box<Item> = Item;\ntype Theme = {};\nlet value: <|>",
    );
    let result = result.expect("a type position should have completions");
    assert_eq!(
        candidate_names(&result),
        ["Box", "Theme"],
        "a type parameter is visible only inside its declaration"
    );
}
