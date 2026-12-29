use biome_formatter::Expand;
use biome_formatter_test::spec::SpecTestFile;
use biome_json_formatter::{
    JsonFormatLanguage,
    context::{JsonFormatOptions, TrailingCommas},
};
use biome_json_parser::{JsonParserOptions, parse_json};
use biome_languages::JsonFileSource;
use camino::Utf8Path;

pub fn run(spec_input_file: &str, _expected_file: &str, _test_directory: &str, _file_type: &str) {
    let root_path = Utf8Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/specs/"));
    let Some(test_file) = SpecTestFile::try_from_file(spec_input_file, root_path) else {
        return;
    };

    let source_type: JsonFileSource = test_file.input_file().as_path().try_into().unwrap();

    test_file.test_formatter_with_config(|configuration| {
        let global = configuration.formatter.unwrap_or_default();
        let config = configuration.json.unwrap_or_default();
        let local = config.formatter.unwrap_or_default();
        let format = JsonFormatOptions::new()
            .with_indent_style(
                local
                    .indent_style
                    .or(global.indent_style)
                    .unwrap_or_default(),
            )
            .with_indent_width(
                local
                    .indent_width
                    .or(global.indent_width)
                    .unwrap_or_default(),
            )
            .with_line_ending(local.line_ending.or(global.line_ending).unwrap_or_default())
            .with_line_width(local.line_width.or(global.line_width).unwrap_or_default())
            .with_bracket_spacing(
                local
                    .bracket_spacing
                    .or(global.bracket_spacing)
                    .unwrap_or_default(),
            )
            .with_delimiter_spacing(
                local
                    .delimiter_spacing
                    .or(global.delimiter_spacing)
                    .unwrap_or_default(),
            )
            .with_trailing_newline(
                local
                    .trailing_newline
                    .or(global.trailing_newline)
                    .unwrap_or_default(),
            )
            .with_trailing_commas(
                if source_type.kind().is_biome_json() && !source_type.allow_trailing_commas() {
                    TrailingCommas::None
                } else {
                    local.trailing_commas.unwrap_or_default()
                },
            )
            .with_expand(local.expand.or(global.expand).unwrap_or_else(|| {
                if source_type.kind().is_package_json() {
                    Expand::Always
                } else {
                    Expand::default()
                }
            }));

        let parser = config.parser.unwrap_or_default();
        let parser = JsonParserOptions {
            allow_comments: parser
                .allow_comments
                .map_or(source_type.allow_comments(), |value| value.value()),
            allow_trailing_commas: parser
                .allow_trailing_commas
                .map_or(source_type.allow_trailing_commas(), |value| value.value()),
        };

        (JsonFormatLanguage::new(format), move |source: &str| {
            parse_json(source, parser).into()
        })
    });
}
