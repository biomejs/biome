use biome_formatter::TrailingNewline;
use biome_js_formatter::{JsFormatLanguage, context::JsFormatOptions, format_node};
use biome_js_parser::{JsParserOptions, parse};
use biome_languages::JsFileSource;

#[ignore]
#[test]
fn quick_test() {
    let src = r#"
const c = [
  , /* this */
];
    "#;
    let source_type = JsFileSource::tsx();
    biome_formatter_test::quick_test(
        src,
        JsFormatLanguage::new(JsFormatOptions::new(source_type)),
        |source| parse(source, source_type, JsParserOptions::default()).into(),
    );
}

#[test]
fn test_trailing_newline_enabled() {
    let src = r#"const a = 1;"#;
    let source_type = JsFileSource::js_module();
    let tree = parse(src, source_type, JsParserOptions::default());
    let options =
        JsFormatOptions::new(source_type).with_trailing_newline(TrailingNewline::from(true));

    let doc = format_node(options, &tree.syntax(), Vec::new()).unwrap();
    let result = doc.print().unwrap();

    // With trailing newline enabled (default), should end with newline
    assert!(
        result.as_code().ends_with('\n'),
        "Expected code to end with newline"
    );
}

#[test]
fn test_trailing_newline_disabled() {
    let src = r#"const a = 1;"#;
    let source_type = JsFileSource::js_module();
    let tree = parse(src, source_type, JsParserOptions::default());
    let options =
        JsFormatOptions::new(source_type).with_trailing_newline(TrailingNewline::from(false));

    let doc = format_node(options, &tree.syntax(), Vec::new()).unwrap();
    let result = doc.print().unwrap();

    // With trailing newline disabled, should NOT end with newline
    assert!(
        !result.as_code().ends_with('\n'),
        "Expected code to NOT end with newline"
    );
    assert!(
        !result.as_code().ends_with('\r'),
        "Expected code to NOT end with carriage return"
    );
}
