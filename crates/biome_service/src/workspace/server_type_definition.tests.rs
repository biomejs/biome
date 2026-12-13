use super::*;
use crate::test_utils::{ScannedProjectDocument, open_in_scanned_project};

/// Opens `marked_source` with [open_in_scanned_project] and asserts that
/// type-definition at its cursor selects the ranges marked in the project,
/// or nothing when no range is marked.
fn assert_destinations_in_project(files: &[(&str, &str)], file_name: &str, marked_source: &str) {
    let ScannedProjectDocument {
        workspace,
        project_key,
        path,
        cursor,
        marked_ranges,
    } = open_in_scanned_project(files, file_name, marked_source);

    let result = workspace
        .type_definition(TypeDefinitionParams {
            project_key,
            path,
            offset: cursor,
        })
        .unwrap();

    let destinations = result.map_or_default(|result| result.matches);
    assert_eq!(destinations, marked_ranges, "{marked_source:?}");
}

/// Asserts the destinations of each of `cases` with
/// [assert_destinations_in_project], in a project without other files.
fn assert_destinations(file_name: &str, cases: &[&str]) {
    for marked_source in cases {
        assert_destinations_in_project(&[], file_name, marked_source);
    }
}

#[test]
fn selects_the_declaration_of_the_written_type_of_a_value() {
    assert_destinations(
        "file.ts",
        &[
            "type Theme = { dark: boolean };\ntype «Palette» = Theme;\nconst colors: Palette = { dark: true };\nco<|>lors;",
            "type «Palette» = { dark: boolean };\nlet colors: Palette;\nco<|>lors = { dark: true };",
            "type «Palette» = { dark: boolean };\nlet colors: Palette;\n[co<|>lors] = [{ dark: true }];",
        ],
    );
}

#[test]
fn follows_a_type_alias_one_alias_at_a_time() {
    assert_destinations(
        "file.ts",
        &[
            "type «Theme» = { dark: boolean };\ntype Pa<|>lette = Theme;",
            "type Theme = { dark: boolean };\ntype «Palette» = Theme;\ntype Sch<|>eme = Palette;",
        ],
    );
}

#[test]
fn selects_the_declaration_of_a_type_name() {
    assert_destinations(
        "file.ts",
        &[
            "type Theme = { dark: boolean };\ntype «Palette» = Theme;\nconst colors: Pal<|>ette = { dark: true };",
            "type «Theme» = { dark: boolean };\ntype Palette = The<|>me;",
            "type Theme = { dark: boolean };\ntype «Palette» = Theme;\nexport type { Pal<|>ette };",
            "interface «Theme» {\n  dark: boolean;\n}\nexport { The<|>me };",
        ],
    );
}

#[test]
fn selects_the_only_type_a_union_names() {
    assert_destinations(
        "file.ts",
        &[
            "type «Palette» = { dark: boolean };\nlet colors: Palette | null = null;\nco<|>lors;",
            "type «Palette» = { dark: boolean };\nlet colors: undefined | 'none' | Palette;\nco<|>lors;",
            "type Light = { dark: false };\ntype Dark = { dark: true };\nlet theme: Light | Dark;\nth<|>eme;",
        ],
    );
}

#[test]
fn sees_through_arrays_readonly_and_parentheses() {
    assert_destinations(
        "file.ts",
        &[
            "type «Palette» = { dark: boolean };\nlet colors: Palette[];\nco<|>lors;",
            "type «Palette» = { dark: boolean };\nlet colors: readonly Palette[][];\nco<|>lors;",
            "type «Palette» = { dark: boolean };\nlet colors: (Palette | null)[];\nco<|>lors;",
            "type Palette = { dark: boolean };\nlet key: keyof Palette;\nk<|>ey;",
            "type Light = { dark: false };\ntype Dark = { dark: true };\ntype Palette = {};\nlet theme: (Light | Dark) | Palette;\nth<|>eme;",
            "type Palette = { dark: boolean };\nlet colors: Array<Palette>;\nco<|>lors;",
            "type «Palette» = { dark: boolean };\nlet colors: Array<Pal<|>ette>;",
        ],
    );
}

#[test]
fn selects_the_declaration_of_the_written_type_of_a_parameter() {
    assert_destinations(
        "file.ts",
        &[
            "type «Palette» = { dark: boolean };\nfunction paint(color?: Palette) {\n  co<|>lor;\n}",
            "type «Palette» = { dark: boolean };\nfunction paint(co<|>lor: Palette = {}) {}",
            "type «Palette» = { dark: boolean };\nfunction paint(...colors: Palette[]) {\n  co<|>lors;\n}",
            "type «Palette» = { dark: boolean };\nclass Canvas {\n  constructor(private co<|>lors: Palette) {}\n}",
        ],
    );
}

#[test]
fn has_no_destination_without_a_named_type() {
    assert_destinations(
        "file.ts",
        &[
            "const size: number = 1;\nsi<|>ze;",
            "let theme: 'light' | 'dark' = 'light';\nth<|>eme;",
            "type Palette = { dark: boolean };\nconst colors: Palette = { dark: true };\nconst copy = colors;\nco<|>py;",
            "type Palette = { dark: boolean };\nfunction paint(color: Palette): Palette {\n  return color;\n}\npa<|>int;",
            "type Palette = { dark: boolean };\nconst { da<|>rk }: Palette = { dark: true };",
            "let colors: Palette;\nco<|>lors;",
            "type Palette = number;\nty<|>pe Theme = Palette;",
            "interface Th<|>eme {\n  dark: boolean;\n}",
        ],
    );
}

#[test]
fn ignores_an_unrelated_syntax_error() {
    assert_destinations(
        "file.ts",
        &[
            "type «Palette» = { dark: boolean };\nconst colors: Palette = { dark: true };\nco<|>lors;\nconst = ;",
        ],
    );
}

#[test]
fn follows_an_imported_type_to_its_declaration() {
    assert_destinations_in_project(
        &[(
            "theme.ts",
            "export type «Palette» = { dark: boolean };\nexport const colors: Palette = { dark: true };",
        )],
        "index.ts",
        "import type { Palette } from './theme';\nconst colors: Palette = { dark: true };\nco<|>lors;",
    );
}

#[test]
fn follows_a_re_exported_type_to_the_module_that_declares_it() {
    for barrel in [
        "export type { Palette } from './palette';",
        "export * from './palette';",
    ] {
        assert_destinations_in_project(
            &[
                ("types.ts", barrel),
                ("palette.ts", "export type «Palette» = { dark: boolean };"),
            ],
            "index.ts",
            "import type { Palette } from './types';\nconst colors: Palette = { dark: true };\nco<|>lors;",
        );
    }
}

#[test]
fn has_no_destination_for_a_type_the_module_does_not_export() {
    for module in [
        "export const other = 1;",
        "export default function paint() {}",
    ] {
        assert_destinations_in_project(
            &[("theme.ts", module)],
            "index.ts",
            "import type { Palette } from './theme';\nconst colors: Palette = { dark: true };\nco<|>lors;",
        );
    }
}

#[test]
fn follows_a_renamed_import_by_the_name_it_imports() {
    assert_destinations_in_project(
        &[("theme.ts", "export type «Palette» = { dark: boolean };")],
        "index.ts",
        "import type { Palette as P } from './theme';\nconst colors: P = { dark: true };\nco<|>lors;",
    );
}

#[test]
fn follows_an_imported_type_into_the_javascript_of_a_dependency() {
    assert_destinations_in_project(
        &[
            (
                "node_modules/plain-pkg/package.json",
                r#"{ "name": "plain-pkg", "main": "index.js" }"#,
            ),
            (
                "node_modules/plain-pkg/lib/canvas.js",
                "export class «Canvas» {}",
            ),
            (
                "node_modules/plain-pkg/index.js",
                "export { Canvas } from './lib/canvas.js';",
            ),
        ],
        "index.ts",
        "import { Canvas } from 'plain-pkg';\nconst canvas: Canvas = new Canvas();\ncan<|>vas;",
    );
}
