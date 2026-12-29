use biome_json_formatter::JsonFormatLanguage;
use biome_json_parser::{JsonParserOptions, parse_json};

#[ignore]
#[test]
fn quick_test() {
    let src = r#"// comment
 // comment
 { "test": "test"} /** comment **/
"#;
    let parser = JsonParserOptions::default()
        .with_allow_comments()
        .with_allow_trailing_commas();
    biome_formatter_test::quick_test(src, JsonFormatLanguage::default(), |source| {
        parse_json(source, parser).into()
    });
}
