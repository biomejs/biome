use biome_graphql_formatter::GraphqlFormatLanguage;
use biome_graphql_parser::parse_graphql;

#[ignore]
#[test]
fn quick_test() {
    let src = r#"
type Type1 implements A & B &
# comment 1
C & D &
# comment 2
E {
	a: a
}


"#;
    biome_formatter_test::quick_test(src, GraphqlFormatLanguage::default(), |source| {
        parse_graphql(source).into()
    });
}
