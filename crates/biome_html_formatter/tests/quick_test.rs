use biome_html_formatter::{HtmlFormatLanguage, context::HtmlFormatOptions};
use biome_html_parser::{HtmlParserOptions, parse_html};

#[ignore]
#[test]
fn quick_test() {
    let src = r#""#;
    biome_formatter_test::quick_test(
        src,
        HtmlFormatLanguage::new(HtmlFormatOptions::default()),
        |source| parse_html(source, HtmlParserOptions::default()).into(),
    );
}
