use biome_css_formatter::{CssFormatLanguage, context::CssFormatOptions};
use biome_css_parser::{CssModulesKind, CssParserOptions, parse_css};
use biome_formatter_test::spec::SpecTestFile;
use biome_languages::CssFileSource;
use camino::Utf8Path;

pub fn run(spec_input_file: &str, _expected_file: &str, _test_directory: &str, _file_type: &str) {
    let root_path = Utf8Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/specs/"));
    let Some(test_file) = SpecTestFile::try_from_file(spec_input_file, root_path) else {
        return;
    };

    let source_type: CssFileSource = test_file.input_file().as_path().try_into().unwrap();

    test_file.test_formatter_with_config(|configuration| {
        let global = configuration.formatter.unwrap_or_default();
        let config = configuration.css.unwrap_or_default();
        let local = config.formatter.unwrap_or_default();
        let format = CssFormatOptions::new(source_type)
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
            .with_quote_style(local.quote_style.unwrap_or_default());

        let parser = config.parser.unwrap_or_default();
        let parser = CssParserOptions {
            allow_wrong_line_comments: parser.allow_wrong_line_comments.unwrap_or_default().into(),
            css_modules: if parser.css_modules.is_none_or(|value| value.value()) {
                CssModulesKind::Classic
            } else {
                CssModulesKind::None
            },
            tailwind_directives: parser.tailwind_directives.unwrap_or_default().into(),
        };

        (CssFormatLanguage::new(format), move |source: &str| {
            parse_css(source, source_type, parser).into()
        })
    });
}
