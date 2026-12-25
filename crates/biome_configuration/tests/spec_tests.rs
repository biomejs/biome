use biome_configuration::Configuration;
use biome_deserialize::json::deserialize_from_json_str;
use biome_diagnostics::{DiagnosticExt, print_diagnostic_to_string};
use biome_json_parser::JsonParserOptions;
use std::ffi::OsStr;
use std::fs::read_to_string;
use std::path::Path;

tests_macros::gen_tests! {"tests/invalid/**/*.{json,jsonc}", crate::run_invalid_configurations, "module"}
tests_macros::gen_tests! {"tests/valid/**/*.{json,jsonc}", crate::run_valid_configurations, "module"}

fn run_invalid_configurations(input: &'static str, _: &str, _: &str, _: &str) {
    let input_file = Path::new(input);
    let file_name = input_file.file_name().and_then(OsStr::to_str).unwrap();

    // TODO: remove this line once markdown is stable
    if file_name == "top_level_extraneous_field.json" {
        return;
    }

    let input_code = read_to_string(input_file)
        .unwrap_or_else(|err| panic!("failed to read {input_file:?}: {err:?}"));

    let result = match input_file.extension().map(OsStr::as_encoded_bytes) {
        Some(b"json") => deserialize_from_json_str::<Configuration>(
            input_code.as_str(),
            JsonParserOptions::default(),
            "",
        ),
        Some(b"jsonc") => deserialize_from_json_str::<Configuration>(
            input_code.as_str(),
            JsonParserOptions::default()
                .with_allow_comments()
                .with_allow_trailing_commas(),
            "",
        ),
        _ => {
            panic!("Extension not supported");
        }
    };

    assert!(
        result.has_errors() || result.has_warnings(),
        "This test should have diagnostics, but it doesn't have any"
    );

    let result = result
        .into_diagnostics()
        .into_iter()
        .map(|diagnostic| {
            print_diagnostic_to_string(
                &diagnostic
                    .with_file_path(file_name)
                    .with_file_source_code(input_code.as_str()),
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n");

    insta::with_settings!({
        prepend_module_to_snapshot => false,
        snapshot_path => input_file.parent().unwrap(),
    }, {
        insta::assert_snapshot!(file_name, result, file_name);
    });
}

fn run_valid_configurations(input: &'static str, _: &str, _: &str, _: &str) {
    let input_file = Path::new(input);
    let file_name = input_file.file_name().and_then(OsStr::to_str).unwrap();
    let input_code = read_to_string(input_file)
        .unwrap_or_else(|err| panic!("failed to read {input_file:?}: {err:?}"));

    let result = match input_file.extension().map(OsStr::as_encoded_bytes) {
        Some(b"json") => deserialize_from_json_str::<Configuration>(
            input_code.as_str(),
            JsonParserOptions::default(),
            "",
        ),
        Some(b"jsonc") => deserialize_from_json_str::<Configuration>(
            input_code.as_str(),
            JsonParserOptions::default()
                .with_allow_comments()
                .with_allow_trailing_commas(),
            "",
        ),
        _ => {
            panic!("Extension not supported");
        }
    };

    let has_errors = result.has_errors();

    if let Some(configuration) = &result.deserialized
        && !has_errors
    {
        let json = serde_json::to_string(configuration).unwrap();
        let bytes = biome_serialize::json::serialize_to_json_bytes(configuration).unwrap();
        assert_eq!(json.as_bytes(), bytes);
        let parsed = biome_json_parser::parse_json(
            std::str::from_utf8(&bytes).unwrap(),
            JsonParserOptions::default(),
        );
        assert!(parsed.diagnostics().is_empty());
        assert_eq!(
            &serde_json::from_str::<Configuration>(&json).unwrap(),
            configuration
        );
    }

    if !result.diagnostics().is_empty() {
        let diagnostics = result
            .into_diagnostics()
            .into_iter()
            .map(|diagnostic| {
                print_diagnostic_to_string(
                    &diagnostic
                        .with_file_path(file_name)
                        .with_file_source_code(input_code.as_str()),
                )
            })
            .collect::<Vec<_>>()
            .join("\n\n");
        if has_errors {
            panic!(
                "This test should not have diagnostics, but some have been emitted.\n {diagnostics}"
            );
        }
    } else {
        // test passed, no errors
    }
}

#[test]
fn configurations_survive_serde() {
    for source in [
        r#"{"root":false,"extends":"//"}"#,
        // Only a program produces these two forms.
        r#"{"overrides":[{"includes":"**/*.{md,txt}"}]}"#,
        r#"{"plugins":[{"path":"/plugin","resolutionKind":"config","__resolvedPackageSpecifier":"@scope/plugin"}]}"#,
        // A validator rejects this in a file, but merging can produce it.
        r#"{"vcs":{"enabled":true}}"#,
        r#"{"linter":{"rules":{"correctness":{"useExhaustiveDependencies":{"level":"on","options":{"hooks":[{"name":"a","closureIndex":0,"dependenciesIndex":1,"stableResult":true},{"name":"b","closureIndex":0,"dependenciesIndex":1,"stableResult":[1]},{"name":"c","closureIndex":0,"dependenciesIndex":1,"stableResult":["set"]}]}}}}}}"#,
        r#"{"linter":{"rules":{"correctness":{"noRestrictedElements":{"level":"on","options":{"elements":{"z":"first","a":"second"}}}}}}}"#,
        r#"{"linter":{"rules":{"nursery":{"noVueRestrictedCallAfterAwait":{"level":"on","options":{"functions":[{"module":"a","path":["default"]}]}}}}}}"#,
        r#"{"assist":{"enabled":true,"actions":{"source":{"organizeImports":{"level":"on","options":{"groups":[":NODE:",":BLANK_LINE:",["react","!react-dom"]]}}}}}}"#,
    ] {
        let configuration: Configuration =
            serde_json::from_str(source).unwrap_or_else(|err| panic!("{err}\n{source}"));
        assert_eq!(serde_json::to_string(&configuration).unwrap(), source);
        let bytes = biome_serialize::json::serialize_to_json_bytes(&configuration).unwrap();
        assert_eq!(bytes, source.as_bytes());
        let round_trip: Configuration = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(round_trip, configuration);
    }
}

#[test]
fn files_reject_forms_that_only_programs_produce() {
    for source in [
        r#"{ "overrides": [{ "includes": "*.md" }] }"#,
        r#"{ "plugins": [{ "path": "./a.grit", "__resolvedPackageSpecifier": "a" }] }"#,
    ] {
        let result =
            deserialize_from_json_str::<Configuration>(source, JsonParserOptions::default(), "");
        assert!(result.has_errors(), "{source}");
    }
}

#[ignore]
#[test]
fn quick_test() {
    let source = r#"{
        "javascript": {
            "formatter": {
                "overrides": [
                {}]
            }
        }
    }"#;
    let result =
        deserialize_from_json_str::<Configuration>(source, JsonParserOptions::default(), "");

    dbg!(result.diagnostics());
    assert!(!result.has_errors());
}
