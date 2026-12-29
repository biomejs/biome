use crate::diagnostic_to_string;
use biome_analyze::options::{JsxRuntime, PreferredQuote};
use biome_analyze::{AnalyzerConfiguration, AnalyzerOptions, AnalyzerRules, MetadataRegistry};
use biome_configuration::{Configuration, push_to_analyzer_assist, push_to_analyzer_rules};
use biome_deserialize::json::deserialize_from_json_str;
use biome_json_parser::JsonParserOptions;
use camino::Utf8Path;

/// Loads the rule fixture's `.options.json` sidecar, if any.
pub fn read_options(input_file: &Utf8Path, diagnostics: &mut Vec<String>) -> Option<Configuration> {
    let path = input_file.with_extension("options.json");
    let source = match std::fs::read_to_string(&path) {
        Ok(source) => source,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
        Err(error) => panic!("failed to read {path}: {error}"),
    };
    let deserialized =
        deserialize_from_json_str::<Configuration>(&source, JsonParserOptions::default(), "");
    if deserialized.has_errors() {
        diagnostics.extend(
            deserialized
                .into_diagnostics()
                .into_iter()
                .map(|diagnostic| {
                    diagnostic_to_string(path.file_stem().unwrap(), &source, diagnostic)
                }),
        );
        return None;
    }
    let configuration = deserialized.into_deserialized();

    let configuration = configuration.unwrap_or_default();
    assert!(
        configuration.extends.is_none() && configuration.overrides.is_none(),
        "{path}: extends and overrides require a workspace test"
    );
    Some(configuration)
}

pub fn options(
    input_file: &Utf8Path,
    metadata: &MetadataRegistry,
    diagnostics: &mut Vec<String>,
) -> AnalyzerOptions {
    options_with(input_file, metadata, diagnostics, |options, _| options)
}

#[cfg(feature = "lang_css")]
pub fn css_options(
    input_file: &Utf8Path,
    metadata: &MetadataRegistry,
    diagnostics: &mut Vec<String>,
) -> AnalyzerOptions {
    options_with(input_file, metadata, diagnostics, |options, config| {
        let quote_style = config
            .css
            .and_then(|css| css.formatter)
            .and_then(|formatter| formatter.quote_style);
        options.with_preferred_quote(preferred_quote(quote_style.unwrap_or_default()))
    })
}

#[cfg(feature = "lang_html")]
pub fn html_options(
    input_file: &Utf8Path,
    metadata: &MetadataRegistry,
    diagnostics: &mut Vec<String>,
) -> AnalyzerOptions {
    options_with(input_file, metadata, diagnostics, |options, config| {
        options.with_tailwind(config.tailwind.unwrap_or_default().into())
    })
}

#[cfg(feature = "lang_js")]
pub fn js_options(
    input_file: &Utf8Path,
    metadata: &MetadataRegistry,
    diagnostics: &mut Vec<String>,
) -> AnalyzerOptions {
    use biome_analyze::options::PreferredIndentation;
    use biome_configuration::javascript::JsxRuntime as ConfigJsxRuntime;

    options_with(input_file, metadata, diagnostics, |options, config| {
        let global = config.formatter.unwrap_or_default();
        let javascript = config.javascript.unwrap_or_default();
        let format = javascript.formatter.unwrap_or_default();
        let indentation = if format
            .indent_style
            .or(global.indent_style)
            .unwrap_or_default()
            .is_tab()
        {
            PreferredIndentation::Tab
        } else {
            PreferredIndentation::Spaces(
                format
                    .indent_width
                    .or(global.indent_width)
                    .unwrap_or_default()
                    .value(),
            )
        };
        let jsx_runtime = match javascript.jsx_runtime.unwrap_or_default() {
            ConfigJsxRuntime::Transparent => JsxRuntime::Transparent,
            ConfigJsxRuntime::ReactClassic => JsxRuntime::ReactClassic,
        };

        options
            .with_jsx_runtime(jsx_runtime)
            .with_globals(javascript.globals.unwrap_or_default().into_iter().collect())
            .with_tailwind(config.tailwind.unwrap_or_default().into())
            .with_preferred_quote(preferred_quote(format.quote_style.unwrap_or_default()))
            .with_preferred_jsx_quote(preferred_quote(format.jsx_quote_style.unwrap_or_default()))
            .with_preferred_indentation(indentation)
    })
}

#[cfg(any(feature = "lang_css", feature = "lang_js"))]
fn preferred_quote(quote_style: biome_formatter::QuoteStyle) -> PreferredQuote {
    match quote_style {
        biome_formatter::QuoteStyle::Double => PreferredQuote::Double,
        biome_formatter::QuoteStyle::Single => PreferredQuote::Single,
    }
}

fn options_with(
    input_file: &Utf8Path,
    metadata: &MetadataRegistry,
    diagnostics: &mut Vec<String>,
    configure: impl FnOnce(AnalyzerConfiguration, Configuration) -> AnalyzerConfiguration,
) -> AnalyzerOptions {
    let options = AnalyzerOptions::default().with_file_path(input_file);
    let Some(configuration) = read_options(input_file, diagnostics) else {
        return options
            .with_working_directory(input_file.parent().unwrap_or(input_file))
            .with_configuration(
                AnalyzerConfiguration::default()
                    .with_preferred_quote(PreferredQuote::Double)
                    .with_jsx_runtime(JsxRuntime::Transparent),
            );
    };

    let mut rules = AnalyzerRules::default();
    if let Some(rules_config) = configuration
        .linter
        .as_ref()
        .and_then(|linter| linter.rules.as_ref())
    {
        push_to_analyzer_rules(rules_config, metadata, &mut rules);
    }
    if let Some(actions) = configuration
        .assist
        .as_ref()
        .and_then(|assist| assist.actions.as_ref())
    {
        push_to_analyzer_assist(actions, metadata, &mut rules);
    }
    options.with_configuration(configure(
        AnalyzerConfiguration::default().with_rules(rules),
        configuration,
    ))
}
