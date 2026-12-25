use biome_json_parser::{JsonParserOptions, parse_json};
use biome_serialize::{Serializable, json::serialize_to_json_bytes};

pub fn check(value: &(impl Serializable + ?Sized), expected: &str) {
    let bytes = serialize_to_json_bytes(value).unwrap();
    let json = std::str::from_utf8(&bytes).unwrap();
    assert_eq!(json, expected);
    let parsed = parse_json(json, JsonParserOptions::default());
    assert!(
        parsed.diagnostics().is_empty(),
        "{:?}",
        parsed.diagnostics()
    );
}
