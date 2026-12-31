use biome_formatter::{IndentStyle, IndentWidth};
use biome_formatter_test::test_prettier_snapshot::{PrettierSnapshot, PrettierTestFile};
use biome_markdown_formatter::{MdFormatLanguage, context::MdFormatOptions};
use camino::Utf8Path;
use std::env;

use biome_markdown_parser::{MarkdownParserOptions, parse_markdown};

tests_macros::gen_tests! {"tests/specs/prettier/markdown/**/*.{md}", crate::test_snapshot, ""}

fn test_snapshot(input: &'static str, _: &str, _: &str, _: &str) {
    countme::enable(true);

    let root_path = Utf8Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/specs/prettier/"
    ));

    let test_file = PrettierTestFile::new(input, root_path);
    let options = MdFormatOptions::default()
        .with_indent_style(IndentStyle::Space)
        .with_indent_width(IndentWidth::default());
    let parser = MarkdownParserOptions::default().with_gfm(true);
    PrettierSnapshot::new(test_file, MdFormatLanguage::new(options))
        .test(|source| parse_markdown(source, parser.clone()).into());
}
