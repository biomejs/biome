use biome_formatter_test::spec::SpecTestFile;
use biome_graphql_formatter::{GraphqlFormatLanguage, context::GraphqlFormatOptions};
use biome_graphql_parser::parse_graphql;
use camino::Utf8Path;

pub fn run(spec_input_file: &str, _expected_file: &str, _test_directory: &str, _file_type: &str) {
    let root_path = Utf8Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/specs/"));
    let Some(test_file) = SpecTestFile::try_from_file(spec_input_file, root_path) else {
        return;
    };

    test_file.test_formatter_with_config(|configuration| {
        let global = configuration.formatter.unwrap_or_default();
        let config = configuration.graphql.unwrap_or_default();
        let local = config.formatter.unwrap_or_default();
        let format = GraphqlFormatOptions::new()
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
            .with_trailing_newline(
                local
                    .trailing_newline
                    .or(global.trailing_newline)
                    .unwrap_or_default(),
            )
            .with_quote_style(local.quote_style.unwrap_or_default());

        (GraphqlFormatLanguage::new(format), move |source: &str| {
            parse_graphql(source).into()
        })
    });
}
