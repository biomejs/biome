use biome_formatter_test::spec::SpecTestFile;
use biome_html_formatter::{HtmlFormatLanguage, context::HtmlFormatOptions};
use biome_html_parser::{HtmlParserOptions, parse_html};
use biome_languages::HtmlFileSource;
use camino::Utf8Path;

pub fn run(spec_input_file: &str, _expected_file: &str, _test_directory: &str, _file_type: &str) {
    let root_path = Utf8Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/specs/html"));
    let Some(test_file) = SpecTestFile::try_from_file(spec_input_file, root_path) else {
        return;
    };

    let source_type: HtmlFileSource = test_file.input_file().as_path().try_into().unwrap();

    test_file.test_formatter_with_config(|configuration| {
        let global = configuration.formatter.unwrap_or_default();
        let config = configuration.html.unwrap_or_default();
        let local = config.formatter.unwrap_or_default();
        let format = HtmlFormatOptions::new(source_type)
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
            .with_attribute_position(
                local
                    .attribute_position
                    .or(global.attribute_position)
                    .unwrap_or_default(),
            )
            .with_bracket_same_line(
                local
                    .bracket_same_line
                    .or(global.bracket_same_line)
                    .unwrap_or_default(),
            )
            .with_whitespace_sensitivity(local.whitespace_sensitivity.unwrap_or_default())
            .with_indent_script_and_style(local.indent_script_and_style.unwrap_or_default())
            .with_self_close_void_elements(local.self_close_void_elements.unwrap_or_default())
            .with_trailing_newline(local.trailing_newline.unwrap_or_default());

        let parser = config.parser.unwrap_or_default();
        (HtmlFormatLanguage::new(format), move |source: &str| {
            let mut options = HtmlParserOptions::from(&source_type);
            if source_type.is_html() {
                if parser.interpolation.unwrap_or_default().into() {
                    options = options.with_double_text_expression();
                }
                if parser.vue.unwrap_or_default().into() {
                    options = options.with_vue().with_double_text_expression();
                }
            }
            parse_html(source, options).into()
        })
    });
}
