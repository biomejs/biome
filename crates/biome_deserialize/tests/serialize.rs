#![cfg(feature = "serialize")]

use biome_deserialize::{TextNumber, json::deserialize_from_json_str};
use biome_json_parser::JsonParserOptions;
use biome_serialize::json::serialize_to_json_bytes;

#[test]
fn textual_numbers_do_not_round_trip_through_floats() {
    for number in [
        "340282366920938463463374607431768211455",
        "-0.0000",
        "1.230e+300",
    ] {
        let parsed =
            deserialize_from_json_str::<TextNumber>(number, JsonParserOptions::default(), "");
        let value = parsed.into_deserialized().unwrap();
        assert_eq!(serialize_to_json_bytes(&value).unwrap(), number.as_bytes());
    }
}
