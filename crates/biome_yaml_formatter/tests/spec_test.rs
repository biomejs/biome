use biome_formatter_test::spec::SpecTestFile;
use biome_yaml_formatter::{YamlFormatLanguage, YamlFormatOptions};
use biome_yaml_parser::parse_yaml;
use camino::Utf8Path;

pub fn run(spec_input_file: &str, _expected_file: &str, _test_directory: &str, _file_type: &str) {
    let root_path = Utf8Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/specs/"));
    let Some(test_file) = SpecTestFile::try_from_file(spec_input_file, root_path) else {
        return;
    };

    test_file.test_formatter_with_config(|configuration| {
        let global = configuration.formatter.unwrap_or_default();
        let config = configuration.yaml.unwrap_or_default();
        let local = config.formatter.unwrap_or_default();
        let mut format = YamlFormatOptions::new()
            .with_indent_width(
                local
                    .indent_width
                    .or(global.indent_width)
                    .unwrap_or_default(),
            )
            .with_line_ending(local.line_ending.or(global.line_ending).unwrap_or_default())
            .with_line_width(local.line_width.or(global.line_width).unwrap_or_default())
            .with_trailing_newline(
                local
                    .trailing_newline
                    .or(global.trailing_newline)
                    .unwrap_or_default(),
            )
            .with_quote_style(local.quote_style.unwrap_or_default());
        if let Some(spacing) = local.bracket_spacing.or(global.bracket_spacing) {
            format.set_bracket_spacing(spacing);
        }

        (YamlFormatLanguage::new(format), move |source: &str| {
            parse_yaml(source).into()
        })
    });
}
