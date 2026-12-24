use super::*;
use crate::settings::ModuleGraphResolutionKind;
use crate::test_utils::setup_workspace_and_open_project;
use biome_fs::MemoryFileSystem;
use biome_rowan::{TextRange, TextSize};

/// Marks the cursor in test sources. `|` is not used because it is the
/// TypeScript union operator.
const CURSOR: &str = "<|>";

/// Removes the [CURSOR] marker and the `«` and `»` destination markers from
/// `marked_source`.
///
/// Returns the source, the cursor offset, and the ranges between each pair of
/// destination markers.
fn unmark(marked_source: &str) -> (String, Option<TextSize>, Vec<TextRange>) {
    let mut source = String::new();
    let mut cursor = None;
    let mut destinations = Vec::new();
    let mut destination_start = None;
    let mut rest = marked_source;
    while let Some(character) = rest.chars().next() {
        let offset = TextSize::from(source.len() as u32);
        if let Some(after) = rest.strip_prefix(CURSOR) {
            cursor = Some(offset);
            rest = after;
            continue;
        }
        match character {
            '«' => destination_start = Some(offset),
            '»' => destinations.push(TextRange::new(
                destination_start
                    .take()
                    .expect("a destination should open before it closes"),
                offset,
            )),
            _ => source.push(character),
        }
        rest = &rest[character.len_utf8()..];
    }
    (source, cursor, destinations)
}

/// Opens `marked_source` as the unsaved content of the document
/// `/project/{file_name}`, saved empty in a scanned project that also contains
/// `files`, given by path relative to `/project`. Asserts that type-definition
/// at the [CURSOR] selects the ranges marked with `«` and `»` in the document
/// and in `files`, or nothing when no range is marked.
fn assert_destinations_in_project(files: &[(&str, &str)], file_name: &str, marked_source: &str) {
    let fs = MemoryFileSystem::default();
    // The scan indexes only the files on disk, and a document that isn't
    // indexed has no imports to follow.
    fs.insert(format!("/project/{file_name}").into(), "");
    let mut expected = Vec::new();
    for (name, marked_content) in files {
        let (content, _, destinations) = unmark(marked_content);
        let path = format!("/project/{name}");
        fs.insert(path.clone().into(), content);
        expected.extend(
            destinations
                .into_iter()
                .map(|range| (BiomePath::new(&path), range)),
        );
    }
    let (workspace, project_key) = setup_workspace_and_open_project(fs, "/project");
    workspace
        .update_settings(UpdateSettingsParams {
            project_key,
            workspace_directory: Some(BiomePath::new("/project")),
            configuration: Configuration::default(),
            extended_configurations: vec![],
            module_graph_resolution_kind: ModuleGraphResolutionKind::Modules,
        })
        .unwrap();
    workspace
        .scan_project(ScanProjectParams {
            project_key,
            watch: false,
            force: false,
            scan_kind: ScanKind::Project,
            verbose: false,
        })
        .unwrap();

    let (source, cursor, destinations) = unmark(marked_source);
    let path = BiomePath::new(format!("/project/{file_name}"));
    expected.extend(destinations.into_iter().map(|range| (path.clone(), range)));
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
        .type_definition(TypeDefinitionParams {
            project_key,
            path,
            offset: cursor.expect("the source should contain a cursor marker"),
        })
        .unwrap();

    let destinations = result.map_or_default(|result| result.matches);
    assert_eq!(destinations, expected, "{marked_source:?}");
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
