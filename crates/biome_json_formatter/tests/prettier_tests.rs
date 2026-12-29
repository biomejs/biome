use biome_formatter::{IndentStyle, IndentWidth};
use biome_formatter_test::test_prettier_snapshot::{PrettierSnapshot, PrettierTestFile};
use biome_json_formatter::{JsonFormatLanguage, context::JsonFormatOptions};
use camino::Utf8Path;
use std::env;

use biome_json_parser::{JsonParserOptions, parse_json};

tests_macros::gen_tests! {"tests/specs/prettier/{json}/**/*.{json,jsonc}", crate::test_snapshot, ""}

fn test_snapshot(input: &'static str, _: &str, _: &str, _: &str) {
    countme::enable(true);

    let root_path = Utf8Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/specs/prettier/"
    ));

    let test_file = PrettierTestFile::new(input, root_path);
    let options = JsonFormatOptions::default()
        .with_indent_style(IndentStyle::Space)
        .with_indent_width(IndentWidth::default());
    let parser = JsonParserOptions::default()
        .with_allow_comments()
        .with_allow_trailing_commas();
    PrettierSnapshot::new(test_file, JsonFormatLanguage::new(options))
        .test(|source| parse_json(source, parser).into());
}
