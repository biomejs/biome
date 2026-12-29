use std::sync::Arc;

use biome_configuration::{ConfigurationPathHint, ExtendedConfigurations};
use biome_fs::OsFileSystem;
use biome_json_analyze::ExtendedConfigurationProvider;
use biome_service::configuration::load_configuration;
use biome_test_utils::{CheckActionType, parse_test_path};
use camino::Utf8Path;

#[path = "../../biome_json_analyze/tests/support/fixtures.rs"]
mod json_fixtures;
#[path = "../../biome_json_analyze/tests/support/runner.rs"]
mod json_runner;
#[path = "analyzer_workspace/support.rs"]
mod support;

mod css {
    tests_macros::gen_tests! {
        "tests/specs/**/*.{svelte,vue,html,astro}", crate::run_document, "css", "../biome_css_analyze"
    }
}

mod html {
    tests_macros::gen_tests! {
        "tests/specs/**/*.{html,vue,svg,svelte,astro}", crate::run_document, "html", "../biome_html_analyze"
    }
    tests_macros::gen_tests! {
        "tests/suppression/**/*.{astro,vue,svelte}", crate::run_document, "html", "../biome_html_analyze"
    }
}

mod js {
    tests_macros::gen_tests! {
        "tests/specs/**/*.{svelte,vue,html,astro}", crate::run_document, "js", "../biome_js_analyze"
    }
    tests_macros::gen_tests! {
        "tests/suppression/**/*.{vue,svelte,astro}", crate::run_document, "js", "../biome_js_analyze"
    }
}

mod json {
    crate::json_fixtures::json_spec_tests!(crate::run_json_spec, "../biome_json_analyze", only);
}

fn run_document(input: &str, _: &str, _: &str, language: &str) {
    let path = Utf8Path::new(input);
    let name = path.file_name().unwrap();
    let (group, rule) = parse_test_path(path);
    let metadata = match language {
        "css" => Some(&*biome_css_analyze::METADATA),
        "js" => Some(&*biome_js_analyze::METADATA),
        _ => None,
    };
    if let Some(metadata) = metadata {
        assert!(
            metadata.find_rule(group, rule).is_some(),
            "could not find rule {group}/{rule}"
        );
    }

    let source = std::fs::read_to_string(path).unwrap_or_else(|error| {
        panic!("failed to read {path}: {error}");
    });
    let snapshot = support::analyze_with_workspace(path, source, group, rule);
    insta::with_settings!({
        prepend_module_to_snapshot => false,
        snapshot_path => path.parent().unwrap(),
    }, {
        insta::assert_snapshot!(name, snapshot, name);
    });
}

fn run_json_spec(input: &str, _: &str, _: &str, _: &str) {
    json_runner::run_test(input, CheckActionType::Lint, configuration_provider);
}

fn configuration_provider(input: &Utf8Path) -> Option<Arc<dyn ExtendedConfigurationProvider>> {
    let fs = OsFileSystem::new(input.parent()?.to_path_buf());
    let configuration =
        load_configuration(&fs, ConfigurationPathHint::FromUser(input.to_path_buf())).ok()?;
    Some(Arc::new(ExtendedConfigurations::from(
        configuration.extended_configurations(),
    )))
}
