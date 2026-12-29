use biome_css_formatter::{CssFormatLanguage, context::CssFormatOptions};
use biome_formatter::{IndentStyle, IndentWidth};
use biome_formatter_test::test_prettier_snapshot::{PrettierSnapshot, PrettierTestFile};
use biome_languages::CssFileSource;
use camino::Utf8Path;
use std::env;

use biome_css_parser::{CssParserOptions, parse_css};

mod css {
    tests_macros::gen_tests! {"tests/specs/prettier/{css}/**/*.{css}", crate::test_snapshot, ""}
}

mod scss {
    tests_macros::gen_tests! {"tests/specs/prettier/{scss}/**/*.{scss}", crate::test_snapshot, ""}
}

fn test_snapshot(input: &'static str, _: &str, _: &str, _: &str) {
    countme::enable(true);

    let root_path = Utf8Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/specs/prettier/"
    ));

    let test_file = PrettierTestFile::new(input, root_path);
    let source_type = {
        if test_file.file_extension() == "scss" {
            CssFileSource::scss()
        } else {
            CssFileSource::css()
        }
    };
    let options = CssFormatOptions::new(source_type)
        .with_indent_style(IndentStyle::Space)
        .with_indent_width(IndentWidth::default());
    let parser = CssParserOptions::default()
        .allow_wrong_line_comments()
        .allow_css_modules()
        .allow_tailwind_directives();
    PrettierSnapshot::new(test_file, CssFormatLanguage::new(options))
        .test(|source| parse_css(source, source_type, parser).into());
}
