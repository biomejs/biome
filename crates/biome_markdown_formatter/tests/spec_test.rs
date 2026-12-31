use biome_formatter_test::spec::SpecTestFile;
use biome_languages::MdFileSource;
use biome_markdown_formatter::{MdFormatLanguage, context::MdFormatOptions};
use biome_markdown_parser::{MarkdownParserOptions, parse_markdown};
use camino::Utf8Path;

pub fn run(spec_input_file: &str, _expected_file: &str, _test_directory: &str, _file_type: &str) {
    let root_path = Utf8Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/specs/"));
    let Some(test_file) = SpecTestFile::try_from_file(spec_input_file, root_path) else {
        return;
    };

    let source_type: MdFileSource = test_file.input_file().as_path().try_into().unwrap();

    test_file.test_formatter_with_config(|configuration| {
        let global = configuration.formatter.unwrap_or_default();
        let config = configuration.markdown.unwrap_or_default();
        let local = config.formatter.unwrap_or_default();
        let format = MdFormatOptions::new(source_type)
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
            .with_trailing_newline(
                local
                    .trailing_newline
                    .or(global.trailing_newline)
                    .unwrap_or_default(),
            )
            .with_prose_wrap(local.prose_wrap.unwrap_or_default());

        let parser = config.parser.unwrap_or_default();
        let parser = MarkdownParserOptions::default()
            .with_frontmatter(parser.frontmatter.unwrap_or_default().into())
            .with_gfm(parser.gfm.unwrap_or_default().into())
            .with_cjk_friendly_emphasis(parser.cjk_friendly_emphasis.unwrap_or_default().into());

        (MdFormatLanguage::new(format), move |source: &str| {
            parse_markdown(source, parser.clone()).into()
        })
    });
}
