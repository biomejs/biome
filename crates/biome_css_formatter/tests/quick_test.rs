use biome_css_formatter::{CssFormatLanguage, context::CssFormatOptions};
use biome_css_parser::{CssParserOptions, parse_css};
use biome_languages::CssFileSource;

#[ignore]
#[test]
fn quick_test() {
    let src = r#"
$map: (
  ('key': 'value'): 'hello world',
  ('k': 'v', 'k2': 'v2'): 'hello world',
);

"#;
    let source_type = CssFileSource::scss();
    let parser = CssParserOptions::default().allow_css_modules();
    biome_formatter_test::quick_test(
        src,
        CssFormatLanguage::new(CssFormatOptions::new(source_type)),
        |source| parse_css(source, source_type, parser).into(),
    );
}
