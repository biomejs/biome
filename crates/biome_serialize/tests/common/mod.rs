use biome_json_parser::{JsonParserOptions, parse_json};
use biome_serialize::{Serializable, json::serialize_to_json_bytes};

pub fn check(value: &(impl Serializable + ?Sized), expected: &str) {
    let bytes = serialize_to_json_bytes(value).unwrap();
    let json = std::str::from_utf8(&bytes).unwrap();
    assert_eq!(json, expected);
    let parsed = parse_json(json, JsonParserOptions::default());
    #[cfg(feature = "json_syntax")]
    {
        use biome_rowan::AstNode;
        use biome_serialize::json::{JsonObjectLayout, serialize_to_json_root};

        let root = serialize_to_json_root(value, JsonObjectLayout::Compact).unwrap();
        assert_eq!(root.to_string(), expected);
        assert!(
            root.syntax()
                .borrowed_tokens()
                .map(|token| token.kind())
                .eq(parsed.syntax().borrowed_tokens().map(|token| token.kind()))
        );
    }
    assert!(
        parsed.diagnostics().is_empty(),
        "{:?}",
        parsed.diagnostics()
    );
}
