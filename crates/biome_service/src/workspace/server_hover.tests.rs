use super::*;
use crate::test_utils::{
    CURSOR, ScannedProjectDocument, open_in_scanned_project, setup_workspace_and_open_project,
    unmark,
};
use biome_fs::MemoryFileSystem;
use biome_rowan::{TextRange, TextSize};

/// Opens `marked_source` as an unsaved document named `file_name` and requests
/// the hover at the [CURSOR] marker, which is removed from the document.
///
/// Returns the result and the cursor offset in the document.
fn hover_at(file_name: &str, marked_source: &str) -> (Option<HoverResult>, TextSize) {
    let cursor = marked_source
        .find(CURSOR)
        .expect("the source should contain a cursor marker");
    let offset = TextSize::from(cursor as u32);
    let source = marked_source.replacen(CURSOR, "", 1);
    let path = BiomePath::new(format!("/project/{file_name}"));

    let (workspace, project_key) =
        setup_workspace_and_open_project(MemoryFileSystem::default(), "/project");
    workspace
        .open_file(OpenFileParams {
            project_key,
            path: path.clone(),
            content: FileContent::FromClient {
                content: source,
                version: 0,
            },
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();

    let result = workspace
        .hover(HoverParams {
            project_key,
            path,
            offset,
        })
        .unwrap();
    (result, offset)
}

/// Asserts that the hover at the cursor of each marked source in `cases`
/// describes the expected signature.
fn assert_signatures(file_name: &str, cases: &[(&str, &str)]) {
    for (marked_source, expected) in cases {
        let (result, _) = hover_at(file_name, marked_source);
        let result = result.unwrap_or_else(|| panic!("expected a hover in {marked_source:?}"));
        assert_eq!(
            HoverResult {
                documentation: None,
                ..result
            }
            .print(&HoverFormat::PlainText)
            .unwrap(),
            *expected,
            "{marked_source:?}"
        );
    }
}

#[test]
fn describes_the_written_signature_of_a_function_without_its_documentation() {
    assert_signatures(
        "file.js",
        &[
            (
                "/** Paints a color. */\nfunction paint(color, size = 1) {\n  return color;\n}\npa<|>int('red');",
                "function paint(color, size = 1)",
            ),
            (
                "async function* load(url) {}\nlo<|>ad('/');",
                "async function* load(url)",
            ),
            (
                "export default function paint(color) {}\npa<|>int('red');",
                "function paint(color)",
            ),
            (
                "const draw = function paint(color) { return pa<|>int; };",
                "function paint(color)",
            ),
            ("function pa<|>int(color) {}", "function paint(color)"),
        ],
    );
    assert_signatures(
        "file.ts",
        &[
            (
                "function pick<T>(value: T): T {\n  return value;\n}\npi<|>ck(1);",
                "function pick<T>(value: T): T",
            ),
            (
                "declare function paint(color: string): void;\npa<|>int('red');",
                "function paint(color: string): void",
            ),
        ],
    );
}

#[test]
fn describes_the_written_type_of_a_variable() {
    assert_signatures(
        "file.ts",
        &[
            ("const size: number = 1;\nsi<|>ze;", "const size: number"),
            (
                "let theme: 'light' | 'dark' = 'light';\nth<|>eme;",
                "let theme: 'light' | 'dark'",
            ),
            (
                "type Theme = { dark: boolean };\ntype Palette = Theme;\nconst colors: Palette = { dark: true };\nco<|>lors;",
                "const colors: Palette",
            ),
            ("var count: number;\nco<|>unt = 1;", "var count: number"),
            ("const si<|>ze: number = 1;", "const size: number"),
            (
                "const colors = { dark: true };\nconst copy = colors;\nco<|>py;",
                "const copy",
            ),
            (
                "for (const color of ['red']) {\n  co<|>lor;\n}",
                "const color",
            ),
        ],
    );
}

#[test]
fn describes_a_parameter_without_its_default_value() {
    assert_signatures(
        "file.ts",
        &[
            (
                "function paint(color: string, size?: number, ...rest: string[]) {\n  co<|>lor;\n}",
                "(parameter) color: string",
            ),
            (
                "function paint(color: string, size?: number, ...rest: string[]) {\n  si<|>ze;\n}",
                "(parameter) size?: number",
            ),
            (
                "function paint(color: string, size?: number, ...rest: string[]) {\n  re<|>st;\n}",
                "(parameter) ...rest: string[]",
            ),
            (
                "function paint(color = 'red') {\n  co<|>lor;\n}",
                "(parameter) color",
            ),
            ("const paint = color => co<|>lor;", "(parameter) color"),
        ],
    );
}

#[test]
fn describes_a_type_alias_and_an_interface() {
    assert_signatures(
        "file.ts",
        &[
            (
                "type Theme = { dark: boolean };\ntype Palette = Theme;\nconst colors: Pal<|>ette = { dark: true };",
                "type Palette = Theme",
            ),
            ("type Pal<|>ette = Theme;", "type Palette = Theme"),
            (
                "type Box<T> = { value: T };\nlet box: Bo<|>x<number>;",
                "type Box<T> = { value: T }",
            ),
            (
                "interface Swatch<T> extends Base {\n  name: T;\n}\nlet swatch: Swa<|>tch<string>;",
                "interface Swatch<T>",
            ),
            ("export interface Pa<|>nel {}", "interface Panel"),
        ],
    );
    assert_documentation(
        "file.ts",
        &[
            (
                "/** The palette in use. */\ntype Palette = {};\nlet colors: Pa<|>lette;",
                Some("The palette in use."),
            ),
            (
                "/** A color sample. */\nexport interface Swatch {}\nlet swatch: Swa<|>tch;",
                Some("A color sample."),
            ),
        ],
    );
}

#[test]
fn covers_the_whole_hovered_name() {
    let (result, cursor) = hover_at("file.js", "function paint(color) {}\npa<|>int('red');");

    let result = result.expect("a function use should have a hover");
    assert_eq!(
        result.range,
        TextRange::new(cursor - TextSize::from(2), cursor + TextSize::from(3)),
        "the hover should cover `paint`"
    );
}

#[test]
fn describes_nothing_for_other_names() {
    for marked_source in [
        "class Painter {}\nnew Pa<|>inter();",
        "import { paint } from './ui';\npa<|>int('red');",
        "const { size } = { size: 1 };\nsi<|>ze;",
        "con<|>sole.log('red');",
        "const colors = { dark: true };\ncolors.da<|>rk;",
        "const colors = 'da<|>rk';",
        "co<|>nst colors = 1;",
        "// co<|>lors",
    ] {
        let (result, _) = hover_at("file.ts", marked_source);
        assert!(
            result.is_none(),
            "expected no hover in {marked_source:?}, got {result:?}"
        );
    }
}

#[test]
fn describes_nothing_in_vue_svelte_and_astro_components() {
    for (file_name, marked_source) in [
        (
            "file.vue",
            "<script>\nconst size = 1;\nsi<|>ze;\n</script>\n",
        ),
        (
            "file.svelte",
            "<script>\nconst size = 1;\nsi<|>ze;\n</script>\n",
        ),
        ("file.astro", "---\nconst size = 1;\nsi<|>ze;\n---\n"),
    ] {
        let (result, _) = hover_at(file_name, marked_source);
        assert!(
            result.is_none(),
            "expected no hover in {file_name}, got {result:?}"
        );
    }
}

/// Asserts that the hover at the cursor of each marked source in `cases`
/// has the expected documentation.
fn assert_documentation(file_name: &str, cases: &[(&str, Option<&str>)]) {
    for (marked_source, expected) in cases {
        let (result, _) = hover_at(file_name, marked_source);
        let result = result.unwrap_or_else(|| panic!("expected a hover in {marked_source:?}"));
        assert_eq!(
            result.documentation.as_deref(),
            *expected,
            "{marked_source:?}"
        );
    }
}

#[test]
fn describes_the_documentation_comment_of_a_declaration() {
    assert_documentation(
        "file.ts",
        &[
            (
                "/**\n * Paints a color.\n *\n * Uses the palette.\n */\nfunction paint(color) {}\npa<|>int('red');",
                Some("Paints a color.\n\nUses the palette."),
            ),
            (
                "/** Paints a color. */\nexport function paint(color) {}\npa<|>int('red');",
                Some("Paints a color."),
            ),
            (
                "/** Paints a color. */\nexport default function paint(color) {}\npa<|>int('red');",
                Some("Paints a color."),
            ),
            (
                "/** The size in pixels. */\nconst size = 1;\nsi<|>ze;",
                Some("The size in pixels."),
            ),
            (
                "/** The size in pixels. */\nexport const size = 1;\nsi<|>ze;",
                Some("The size in pixels."),
            ),
            (
                "/** Paints a color. */\nconst paint = (color) => color;\npa<|>int('red');",
                Some("Paints a color."),
            ),
            (
                "/**\n * Paints a color.\n * @param {string} color - The color.\n * @returns Nothing.\n */\nfunction paint(color) {}\npa<|>int('red');",
                Some(
                    "Paints a color.\n\n**Parameters**\n\n- `color` (`string`) — The color.\n\n**Returns** — Nothing.",
                ),
            ),
            ("// Not documentation.\nconst size = 1;\nsi<|>ze;", None),
            ("/* Not documentation. */\nconst size = 1;\nsi<|>ze;", None),
            ("const size = 1;\nsi<|>ze;", None),
            (
                "/** Draws the canvas. */\nfunction draw() {\n  function paint(color) {}\n  pa<|>int('red');\n}",
                None,
            ),
        ],
    );
}

#[test]
fn describes_a_parameter_with_its_param_tag() {
    let documented = "/**\n\
         \x20* Paints a color.\n\
         \x20* @param {string} color - The color to paint.\n\
         \x20* @param [size=1] The size,\n\
         \x20*   in pixels.\n\
         \x20* @returns Nothing.\n\
         \x20*/\n";
    assert_documentation(
        "file.js",
        &[
            (
                &format!(
                    "{documented}function paint(color, size = 1, opacity) {{\n  co<|>lor;\n}}"
                ),
                Some("The color to paint."),
            ),
            (
                &format!("{documented}function paint(color, size = 1, opacity) {{\n  si<|>ze;\n}}"),
                Some("The size,\nin pixels."),
            ),
            (
                &format!(
                    "{documented}function paint(color, size = 1, opacity) {{\n  op<|>acity;\n}}"
                ),
                None,
            ),
            (
                &format!("{documented}const paint = (color) => co<|>lor;"),
                Some("The color to paint."),
            ),
            (
                "class Painter {\n  /** @param color The color. */\n  paint(color) {\n    co<|>lor;\n  }\n}",
                Some("The color."),
            ),
            (
                "/** @param color One of the colors of {@link Palette}. */\nfunction paint(color) {\n  co<|>lor;\n}",
                Some("One of the colors of `Palette`."),
            ),
            ("function paint(color) {\n  co<|>lor;\n}", None),
        ],
    );
}

/// Opens `marked_source` with [open_in_scanned_project] and requests the hover
/// at its cursor.
///
/// Returns the hover, the document without its markers, and the ranges marked
/// in the project.
fn hover_in_project(
    files: &[(&str, &str)],
    file_name: &str,
    marked_source: &str,
) -> (Option<HoverResult>, String, Vec<(BiomePath, TextRange)>) {
    let (source, _, _) = unmark(marked_source);
    let ScannedProjectDocument {
        workspace,
        project_key,
        path,
        cursor,
        marked_ranges,
    } = open_in_scanned_project(files, file_name, marked_source);

    let result = workspace
        .hover(HoverParams {
            project_key,
            path,
            offset: cursor,
        })
        .unwrap();
    (result, source, marked_ranges)
}

/// Opens `marked_source` with [open_in_scanned_project] and asserts that the
/// hover at its cursor targets, for the type written as `Palette`, the
/// declaration marked in the project, or no declaration when no range is
/// marked.
fn assert_type_definition_in_project(files: &[(&str, &str)], file_name: &str, marked_source: &str) {
    let (result, source, marked_ranges) = hover_in_project(files, file_name, marked_source);
    let result = result.unwrap_or_else(|| panic!("expected a hover in {marked_source:?}"));

    assert_eq!(
        result
            .type_definition
            .map(|type_definition| (&source[type_definition.name], type_definition.destination)),
        marked_ranges
            .into_iter()
            .next()
            .map(|destination| ("Palette", destination)),
        "{marked_source:?}"
    );
}

/// Asserts the type target of the hover of each of `cases` with
/// [assert_type_definition_in_project], in a project without other files.
fn assert_type_definitions(file_name: &str, cases: &[&str]) {
    for marked_source in cases {
        assert_type_definition_in_project(&[], file_name, marked_source);
    }
}

#[test]
fn targets_the_declaration_of_the_written_type_without_the_next_alias() {
    assert_type_definitions(
        "file.ts",
        &[
            "type Theme = { dark: boolean };\ntype «Palette» = Theme;\nconst colors: Palette = { dark: true };\nco<|>lors;",
            "type «Palette» = { dark: boolean };\nfunction paint(color: Palette) {\n  co<|>lor;\n}",
            "type «Palette» = { dark: boolean };\nlet colors: Palette | null = null;\nco<|>lors;",
        ],
    );
}

#[test]
fn targets_no_declaration_without_a_single_named_type() {
    assert_type_definitions(
        "file.ts",
        &[
            "const size: number = 1;\nsi<|>ze;",
            "type Light = { dark: false };\ntype Dark = { dark: true };\nlet theme: Light | Dark;\nth<|>eme;",
            "type Palette = { dark: boolean };\nconst colors: Palette = { dark: true };\nconst copy = colors;\nco<|>py;",
            "type Palette = { dark: boolean };\nfunction paint(color: Palette): Palette {\n  return color;\n}\npa<|>int;",
        ],
    );
}

#[test]
fn targets_an_imported_type_once_the_project_is_scanned() {
    assert_type_definition_in_project(
        &[("theme.ts", "export type «Palette» = { dark: boolean };")],
        "index.ts",
        "import type { Palette } from './theme';\nconst colors: Palette = { dark: true };\nco<|>lors;",
    );
    // The declaration has another name than the export.
    assert_type_definition_in_project(
        &[(
            "theme.ts",
            "type «Theme» = { dark: boolean };\nexport type { Theme as Palette };",
        )],
        "index.ts",
        "import type { Palette } from './theme';\nconst colors: Palette = { dark: true };\nco<|>lors;",
    );
    // A module without the export has no declaration to target.
    assert_type_definition_in_project(
        &[("theme.ts", "export const other = 1;")],
        "index.ts",
        "import type { Palette } from './theme';\nconst colors: Palette = { dark: true };\nco<|>lors;",
    );

    // The same files on disk, without a scan.
    let source =
        "import type { Palette } from './theme';\nconst colors: Palette = { dark: true };\ncolors;";
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/project/theme.ts".into(),
        "export type Palette = { dark: boolean };",
    );
    fs.insert("/project/index.ts".into(), source);
    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/project");
    let path = BiomePath::new("/project/index.ts");
    workspace
        .open_file(OpenFileParams {
            project_key,
            path: path.clone(),
            content: FileContent::FromClient {
                content: source.into(),
                version: 0,
            },
            document_file_source: None,
            persist_node_cache: false,
            inline_config: None,
            editor_features: None,
        })
        .unwrap();
    let result = workspace
        .hover(HoverParams {
            project_key,
            path,
            offset: TextSize::from(source.rfind("colors").unwrap() as u32),
        })
        .unwrap()
        .expect("the variable should have a hover in a project that isn't scanned");
    assert_eq!(result.type_definition, None);
}

#[test]
fn describes_the_declaration_that_an_import_names() {
    let theme = "/** The palette in use. */\nexport type «Palette» = Theme;\nexport type Theme = { dark: boolean };";
    for (marked_source, hovered_name) in [
        ("import type { Pal<|>ette as P } from './theme';", "Palette"),
        ("import type { Palette as <|>P } from './theme';", "P"),
        ("import type { Pa<|>lette } from './theme';", "Palette"),
        (
            "import type { Palette as P } from './theme';\nlet colors: <|>P;",
            "P",
        ),
    ] {
        let (result, source, marked_ranges) =
            hover_in_project(&[("theme.ts", theme)], "index.ts", marked_source);
        let result = result.unwrap_or_else(|| panic!("expected a hover in {marked_source:?}"));

        assert_eq!(&source[result.range], hovered_name, "{marked_source:?}");
        assert_eq!(
            HoverResult {
                documentation: None,
                ..result.clone()
            }
            .print(&HoverFormat::PlainText)
            .unwrap(),
            "type Palette = Theme",
            "{marked_source:?}"
        );
        assert_eq!(
            result.documentation.as_deref(),
            Some("The palette in use."),
            "{marked_source:?}"
        );
        assert_eq!(
            result.declared_in,
            marked_ranges.into_iter().next(),
            "{marked_source:?}"
        );
    }
}

#[test]
fn describes_the_default_export_that_an_import_names() {
    for marked_source in [
        "import pa<|>int from './defaults';",
        "import paint from './defaults';\npa<|>int('red');",
    ] {
        let (result, _, marked_ranges) = hover_in_project(
            &[(
                "defaults.ts",
                "export default function «paint»(color: string): void {}",
            )],
            "index.ts",
            marked_source,
        );
        let result = result.unwrap_or_else(|| panic!("expected a hover in {marked_source:?}"));

        assert_eq!(
            result.print(&HoverFormat::PlainText).unwrap(),
            "function paint(color: string): void",
            "{marked_source:?}"
        );
        assert_eq!(result.declared_in, marked_ranges.into_iter().next());
    }
}

#[test]
fn describes_the_export_that_a_renamed_dynamic_import_names() {
    for marked_source in [
        "const { paint: dr<|>aw } = await import('./defaults');",
        "const { paint: draw } = await import('./defaults');\ndr<|>aw('red');",
    ] {
        let (result, source, marked_ranges) = hover_in_project(
            &[(
                "defaults.ts",
                "export function «paint»(color: string): void {}",
            )],
            "index.ts",
            marked_source,
        );
        let result = result.unwrap_or_else(|| panic!("expected a hover in {marked_source:?}"));

        assert_eq!(&source[result.range], "draw", "{marked_source:?}");
        assert_eq!(
            result.print(&HoverFormat::PlainText).unwrap(),
            "function paint(color: string): void",
            "{marked_source:?}"
        );
        assert_eq!(result.declared_in, marked_ranges.into_iter().next());
    }
}

#[test]
fn describes_the_declaration_in_a_package_without_type_declarations() {
    for marked_source in [
        "import { hel<|>per } from 'plain-pkg';",
        "import { helper } from 'plain-pkg';\nhel<|>per('red');",
    ] {
        let (result, _, marked_ranges) = hover_in_project(
            &[
                (
                    "node_modules/plain-pkg/package.json",
                    r#"{ "name": "plain-pkg", "main": "index.js" }"#,
                ),
                (
                    "node_modules/plain-pkg/index.js",
                    "/** Helps with a color. */\nexport function «helper»(color) {}",
                ),
            ],
            "index.ts",
            marked_source,
        );
        let result = result.unwrap_or_else(|| panic!("expected a hover in {marked_source:?}"));

        assert_eq!(
            result.print(&HoverFormat::PlainText).unwrap(),
            "function helper(color)\n\nHelps with a color.",
            "{marked_source:?}"
        );
        assert_eq!(result.declared_in, marked_ranges.into_iter().next());
    }
}

#[test]
fn describes_no_import_of_a_whole_module_or_outside_a_scanned_project() {
    let (result, _, _) = hover_in_project(
        &[("theme.ts", "export type Palette = { dark: boolean };")],
        "index.ts",
        "import * as th<|>eme from './theme';",
    );
    assert_eq!(result, None, "a namespace stands for a whole module");

    let (result, _) = hover_at("index.ts", "import type { Pa<|>lette } from './theme';");
    assert_eq!(result, None, "the project isn't scanned");
}
