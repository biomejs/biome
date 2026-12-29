mod common;

#[cfg(feature = "json_syntax")]
use biome_serialize::json::{JsonObjectLayout, serialize_to_json_root};
use biome_serialize::{Serializable, json::serialize_to_json_bytes};
use common::check;

#[test]
fn preserves_duration_and_range_fields() {
    check(&std::time::Duration::new(1, 23), r#"{"secs":1,"nanos":23}"#);
    check(&(2..4), r#"{"start":2,"end":4}"#);
}

#[test]
fn escapes_strings_without_changing_unicode() {
    check(
        "é\\\"\n\t\r\u{8}\u{c}\0\u{1f}",
        r#""é\\\"\n\t\r\b\f\u0000\u001f""#,
    );
}

#[test]
#[cfg(feature = "json_syntax")]
fn syntax_tree_preserves_escaped_keys_and_object_layout() {
    use std::collections::BTreeMap;

    let empty = BTreeMap::<String, String>::new();
    let data = BTreeMap::from([(
        "a\"\\\n",
        (BTreeMap::from([("key", "é\t")]), empty, Vec::<i32>::new()),
    )]);
    check(&data, r#"{"a\"\\\n":[{"key":"é\t"},{},[]]}"#);
    let root = serialize_to_json_root(&data, JsonObjectLayout::Expanded).unwrap();
    assert_eq!(
        root.to_string(),
        r#"{
"a\"\\\n":[{
"key":"é\t"},{},[]]}"#
    );
}

#[test]
#[cfg(feature = "json_syntax")]
fn syntax_tree_reports_the_failing_key_or_index() {
    use std::collections::BTreeMap;

    let invalid = BTreeMap::from([("values", [1.0, f64::NAN])]);
    assert_eq!(
        serialize_to_json_root(&invalid, JsonObjectLayout::Compact)
            .unwrap_err()
            .to_string(),
        "values[1]: JSON numbers must be finite"
    );
    let invalid_key = BTreeMap::from([("map", BTreeMap::from([(None::<i32>, 0)]))]);
    assert_eq!(
        serialize_to_json_root(&invalid_key, JsonObjectLayout::Compact)
            .unwrap_err()
            .to_string(),
        "map[0]: Expected a string, number or boolean as a JSON key"
    );
}

#[test]
fn pretty_json_indents_nonempty_containers_and_preserves_escaping() {
    use biome_serialize::json::{serialize_to_json_string, serialize_to_pretty_json_string};
    #[derive(Serializable)]
    struct View {
        names: Vec<&'static str>,
        other: Vec<u8>,
        #[serializable(skip_serializing_if = "Option::is_none")]
        omitted: Option<u8>,
    }
    let view = View {
        names: vec!["a\"b", "é\n"],
        other: vec![],
        omitted: None,
    };
    assert_eq!(
        serialize_to_pretty_json_string(&view).unwrap(),
        r#"{
  "names": [
    "a\"b",
    "é\n"
  ],
  "other": []
}"#
    );
    assert_eq!(
        serialize_to_json_string(&view.names).unwrap(),
        r#"["a\"b","é\n"]"#
    );
    assert_eq!(
        serialize_to_pretty_json_string(&std::collections::BTreeMap::<i32, i32>::new()).unwrap(),
        "{}"
    );
}

#[test]
fn nested_collections_preserve_types_order_and_error_paths() {
    use std::collections::BTreeMap;
    check(
        &BTreeMap::from([(false, (Some(1u8), -2i32, 1.5f32, true, None::<i32>, ()))]),
        r#"{"false":[1,-2,1.5,true,null,null]}"#,
    );
    check(&[u128::MAX], "[340282366920938463463374607431768211455]");
    check(&BTreeMap::from([(-1, vec!["x"])]), r#"{"-1":["x"]}"#);
    let invalid = BTreeMap::from([("thresholds", [0.0, f64::INFINITY])]);
    assert_eq!(
        serialize_to_json_bytes(&invalid).unwrap_err().to_string(),
        "thresholds[1]: JSON numbers must be finite"
    );
    assert!(serialize_to_json_bytes(&BTreeMap::from([([1, 2], 0)])).is_err());
    let literal_index = BTreeMap::from([("map", BTreeMap::from([("[0]", f32::NAN)]))]);
    assert_eq!(
        serialize_to_json_bytes(&literal_index)
            .unwrap_err()
            .to_string(),
        r#"map["[0]"]: JSON numbers must be finite"#
    );
    let invalid_key = BTreeMap::from([("map", BTreeMap::from([(None::<i32>, 0)]))]);
    assert_eq!(
        serialize_to_json_bytes(&invalid_key)
            .unwrap_err()
            .to_string(),
        "map[0]: Expected a string, number or boolean as a JSON key"
    );
    let escaped_key = BTreeMap::from([("trailing\"", f32::NAN)]);
    assert_eq!(
        serialize_to_json_bytes(&escaped_key)
            .unwrap_err()
            .to_string(),
        "trailing\": JSON numbers must be finite"
    );
}

#[test]
#[cfg(feature = "serde_json")]
fn builds_json_values_without_serde_derives_or_integer_rounding() {
    use biome_serialize::json::serialize_to_json_value;
    use std::collections::BTreeMap;

    #[derive(Serializable)]
    struct Payload {
        file_sizes: Vec<Option<u64>>,
        names: BTreeMap<bool, &'static str>,
    }
    let payload = Payload {
        file_sizes: vec![Some(u64::MAX), None],
        names: BTreeMap::from([(true, "é\n")]),
    };
    assert_eq!(
        serialize_to_json_value(&payload).unwrap(),
        serde_json::json!({"fileSizes": [u64::MAX, null], "names": {"true": "é\n"}})
    );
    let invalid = BTreeMap::from([("values", [1.0, f64::NAN])]);
    assert_eq!(
        serialize_to_json_value(&invalid).unwrap_err().to_string(),
        "values[1]: JSON numbers must be finite"
    );
    assert!(serialize_to_json_value(&BTreeMap::from([([1, 2], 0)])).is_err());
    assert!(serialize_to_json_value(&u128::MAX).is_err());
}

#[test]
#[cfg(feature = "serde_json")]
fn writes_dynamic_values() {
    check(
        &serde_json::json!({"values":[1, -2, 0.25, null, false,"x"]}),
        r#"{"values":[1,-2,0.25,null,false,"x"]}"#,
    );
}

#[test]
fn textual_numbers_must_be_one_complete_json_number() {
    struct Literal<'a>(&'a str);
    impl Serializable for Literal<'_> {
        fn serialize<S: biome_serialize::Serializer>(
            &self,
            serializer: S,
        ) -> Result<S::Output, S::Error> {
            serializer.emit(biome_serialize::Event::Number(
                biome_serialize::Number::Text(self.0),
            ))
        }
    }

    for valid in [
        "0",
        "-0",
        "10.000",
        "1e10",
        "-0.2E-3",
        "10000000000000000000000.1",
    ] {
        check(&Literal(valid), valid);
    }

    #[cfg(feature = "serde")]
    {
        #[derive(Serializable)]
        #[serializable(serde)]
        struct Forward<'a>(Literal<'a>);

        let forward = |text| serde_json::to_string(&Forward(Literal(text)));
        assert_eq!(forward("1.25").unwrap(), "1.25");
        assert_eq!(forward("-0").unwrap(), "-0.0");
        assert_eq!(
            forward("340282366920938463463374607431768211455").unwrap(),
            u128::MAX.to_string()
        );
        assert!(forward("01").is_err());
        assert!(forward("0.100000000000000000001").is_err());
    }
    #[cfg(feature = "serde_json")]
    {
        use biome_serialize::json::serialize_to_json_value;
        assert_eq!(serialize_to_json_value(&Literal("1.25")).unwrap(), 1.25);
        assert!(serialize_to_json_value(&Literal("01")).is_err());
        assert!(serialize_to_json_value(&Literal("0.100000000000000000001")).is_err());
    }
    for invalid in [
        "", "+1", "01", ".1", "NaN", "1.", "1e", "1e+", "1,false", "- 4", "0x4",
    ] {
        assert!(
            serialize_to_json_bytes(&Literal(invalid)).is_err(),
            "{invalid}"
        );
        #[cfg(feature = "json_syntax")]
        assert!(serialize_to_json_root(&Literal(invalid), JsonObjectLayout::Compact).is_err());
    }
}

#[test]
fn supports_borrowed_values_and_enum_keys() {
    use std::{borrow::Cow, collections::BTreeMap, num::NonZeroUsize, sync::Arc};
    #[derive(Serializable, Eq, Ord, PartialEq, PartialOrd)]
    enum Domain {
        ReactNative,
    }
    let entries = BTreeMap::from([(
        Domain::ReactNative,
        (Cow::Borrowed("é"), Arc::new(NonZeroUsize::new(13).unwrap())),
    )]);
    check(&entries, r#"{"reactNative":["é",13]}"#);
}

#[test]
#[cfg(all(feature = "camino", feature = "indexmap", feature = "smallvec"))]
fn preserves_the_order_of_indexed_collections() {
    let paths = indexmap::IndexSet::from([
        camino::Utf8PathBuf::from("src/z.ts"),
        camino::Utf8PathBuf::from("src/a.ts"),
    ]);
    let values = smallvec::SmallVec::<[u8; 2]>::from([2, 1]);
    let map = indexmap::IndexMap::from([("z", &values), ("a", &values)]);
    check(
        &(paths, map),
        r#"[["src/z.ts","src/a.ts"],{"z":[2,1],"a":[2,1]}]"#,
    );
}

#[test]
fn callbacks_cannot_recover_after_a_partial_write() {
    enum Recover {
        Array,
        Map,
    }
    impl Serializable for Recover {
        fn serialize<S: biome_serialize::Serializer>(
            &self,
            serializer: S,
        ) -> Result<S::Output, S::Error> {
            match self {
                Self::Array => serializer.serialize_array(None, |array| {
                    array
                        .element(&[1.0, f64::NAN])
                        .or_else(|_| array.element(&0))
                }),
                Self::Map => serializer.serialize_map(None, |map| {
                    map.entry(&"x", &f64::NAN).or_else(|_| map.entry(&"x", &0))
                }),
            }
        }
    }

    #[cfg(feature = "json_syntax")]
    {
        assert!(serialize_to_json_root(&Recover::Array, JsonObjectLayout::Compact).is_err());
        assert!(serialize_to_json_root(&Recover::Map, JsonObjectLayout::Compact).is_err());
    }

    assert_eq!(
        serialize_to_json_bytes(&Recover::Array)
            .unwrap_err()
            .to_string(),
        "[0][1]: JSON numbers must be finite"
    );
    assert_eq!(
        serialize_to_json_bytes(&Recover::Map)
            .unwrap_err()
            .to_string(),
        "x: JSON numbers must be finite"
    );
}

#[test]
fn rejects_non_finite_values_and_complex_keys() {
    use std::collections::BTreeMap;
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(serialize_to_json_bytes(&value).is_err());
    }
    assert!(serialize_to_json_bytes(&BTreeMap::from([(BTreeMap::from([("a", 1)]), 0)])).is_err());
}

#[test]
#[cfg(all(feature = "serde", feature = "serde_json"))]
fn dynamic_numbers_can_be_forwarded() {
    #[derive(Serializable)]
    #[serializable(serde)]
    struct Data(serde_json::Value);
    let value = Data(serde_json::json!([1.25, 2, -3]));
    check(&value, "[1.25,2,-3]");
    assert_eq!(serde_json::to_string(&value).unwrap(), "[1.25,2,-3]");
}
