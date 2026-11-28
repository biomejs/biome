use super::*;
use crate::test_utils::setup_workspace_and_open_project;
use biome_fs::MemoryFileSystem;
use biome_rowan::{TextRange, TextSize};

/// Marks the cursor in test sources. `|` is not used because it is the
/// TypeScript union operator.
const CURSOR: &str = "<|>";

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
            result.declaration.print().unwrap(),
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
        "type Palette = {};\nlet colors: Pa<|>lette;",
        "interface Panel {}\nlet panel: Pa<|>nel;",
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
