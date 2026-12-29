use biome_grit_formatter::{context::GritFormatOptions, format_node};
use biome_grit_parser::parse_grit;

#[ignore]
#[test]
fn quick_test() {
    let src = r#"function lines($string) {
    return split($string, separator=`\n`)
}

"#;
    let parsed = parse_grit(src);
    assert!(!parsed.has_errors(), "{:?}", parsed.diagnostics());

    let options = GritFormatOptions::default();
    let formatted = format_node(options.clone(), &parsed.syntax()).unwrap();
    println!("{}", formatted.document());

    let printed = formatted.print().unwrap();
    eprintln!("{}", printed.as_code());

    let reparsed = parse_grit(printed.as_code());
    assert!(!reparsed.has_errors(), "{:?}", reparsed.diagnostics());
    let reprinted = format_node(options, &reparsed.syntax())
        .unwrap()
        .print()
        .unwrap();

    similar_asserts::assert_eq!(
        reprinted.as_code(),
        printed.as_code(),
        "Formatter is not idempotent"
    );
}
