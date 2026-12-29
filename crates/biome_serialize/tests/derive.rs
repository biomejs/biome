mod common;

use biome_serialize::{Serializable, json::serialize_to_json_bytes};
use common::check;

#[test]
fn distinguishes_omission_from_null_and_prefers_native_attributes() {
    #[derive(Serializable)]
    struct Config<T> {
        #[serde(rename = "schema")]
        #[serializable(rename = "$schema")]
        schema: T,
        #[serde(skip_serializing_if = "Option::is_none")]
        omitted: Option<bool>,
        line_width: Option<u16>,
    }

    check(
        &Config {
            schema: "x",
            omitted: None,
            line_width: None,
        },
        r#"{"$schema":"x","lineWidth":null}"#,
    );
}

#[test]
fn structs_and_internally_tagged_newtypes() {
    #[derive(Serializable)]
    struct Unit;
    #[derive(Serializable)]
    struct Pair(bool, u8);
    #[derive(Serializable)]
    struct Payload {
        line_width: u8,
    }
    #[derive(Serializable)]
    #[serializable(tag = "kind")]
    enum Message {
        Update(Payload),
        Custom(std::collections::BTreeMap<&'static str, u8>),
        Invalid(u8),
    }

    check(&Unit, "null");
    check(&Pair(false, 5), "[false,5]");
    check(
        &Message::Update(Payload { line_width: 80 }),
        r#"{"kind":"update","lineWidth":80}"#,
    );
    assert!(serialize_to_json_bytes(&Message::Invalid(5)).is_err());
    let conflict = Message::Custom(std::collections::BTreeMap::from([("kind", 42)]));
    assert!(serialize_to_json_bytes(&conflict).is_err());

    #[derive(Serializable)]
    #[serializable(serde, tag = "true")]
    enum Flags {
        Set(std::collections::BTreeMap<bool, bool>),
    }
    let conflict = Flags::Set(std::collections::BTreeMap::from([(true, false)]));
    assert!(serialize_to_json_bytes(&conflict).is_err());
    assert!(serde_json::to_string(&conflict).is_err());
    #[cfg(feature = "serde_json")]
    assert!(biome_serialize::json::serialize_to_json_value(&conflict).is_err());
    #[cfg(feature = "json_syntax")]
    {
        use biome_serialize::json::{JsonObjectLayout, serialize_to_json_root};
        assert!(serialize_to_json_root(&conflict, JsonObjectLayout::Compact).is_err());
    }
}

#[test]
fn tagged_payloads_cannot_recover_from_a_conflicting_key() {
    struct Payload;
    impl Serializable for Payload {
        fn serialize<S: biome_serialize::Serializer>(
            &self,
            serializer: S,
        ) -> Result<S::Output, S::Error> {
            serializer.serialize_map(None, |map| {
                map.entry(&"kind", &1)
                    .or_else(|_| map.entry(&"fallback", &2))
            })
        }
    }

    #[derive(Serializable)]
    #[serializable(serde, tag = "kind")]
    enum Message {
        Update(Payload),
    }

    let message = Message::Update(Payload);
    assert!(serialize_to_json_bytes(&message).is_err());
    assert!(serde_json::to_string(&message).is_err());
}

#[test]
fn enum_representations() {
    #[derive(Serializable)]
    enum Operation {
        Shorthand,
        Pair(u32, bool),
        SetValue { new_value: bool },
    }

    #[derive(Serializable)]
    #[serde(tag = "type", rename_all = "camelCase")]
    enum Content {
        FromServer,
        FromClient { content: String },
    }

    #[derive(Serializable)]
    #[serde(untagged)]
    enum Setting {
        On(bool),
        Detailed { value: u8 },
    }

    check(&Operation::Shorthand, r#""shorthand""#);
    check(&Operation::Pair(2, true), r#"{"pair":[2,true]}"#);
    check(
        &Operation::SetValue { new_value: false },
        r#"{"setValue":{"newValue":false}}"#,
    );
    check(&Content::FromServer, r#"{"type":"fromServer"}"#);
    check(
        &Content::FromClient {
            content: "y".into(),
        },
        r#"{"type":"fromClient","content":"y"}"#,
    );
    check(&Setting::On(false), "false");
    check(&Setting::Detailed { value: 3 }, r#"{"value":3}"#);
}

#[test]
#[cfg(feature = "serde")]
fn forwards_nested_values_without_requiring_serde_for_children() {
    #[derive(Serializable)]
    struct Inner(bool);

    #[derive(Serializable)]
    #[serializable(serde)]
    struct Outer {
        flags: Vec<Inner>,
        #[serde(serialize_with = "legacy_serializer")]
        #[serializable(serialize_with = "as_string")]
        code: u16,
    }

    fn as_string<S: biome_serialize::Serializer>(
        value: &u16,
        serializer: S,
    ) -> Result<S::Output, S::Error> {
        value.to_string().serialize(serializer)
    }
    let value = Outer {
        flags: vec![Inner(false)],
        code: 404,
    };
    let expected = r#"{"flags":[false],"code":"404"}"#;
    check(&value, expected);
    assert_eq!(serde_json::to_string(&value).unwrap(), expected);
}

#[test]
fn missing_custom_values_are_errors() {
    fn missing(
        _: &u8,
        _: biome_serialize::ErasedSerializer<'_>,
    ) -> Result<(), biome_serialize::SerializationError> {
        Ok(())
    }

    #[derive(Serializable)]
    struct Container {
        #[serializable(serialize_with = "missing")]
        value: u8,
    }
    let error = serialize_to_json_bytes(&Container { value: 1 }).unwrap_err();
    assert_eq!(error.to_string(), "value: Missing serialized value");
}

#[test]
#[cfg(feature = "serde")]
fn forwarding_preserves_error_paths() {
    #[derive(Serializable)]
    enum Item {
        Valid,
        #[serializable(skip)]
        Local,
    }
    #[derive(Serializable)]
    #[serializable(serde)]
    struct Data {
        items: Vec<Item>,
    }
    let data = Data {
        items: vec![Item::Valid, Item::Local],
    };
    let expected = "items[1]: Cannot serialize a skipped variant";
    assert_eq!(
        serialize_to_json_bytes(&data).unwrap_err().to_string(),
        expected
    );
    assert_eq!(
        serde_json::to_string(&data).unwrap_err().to_string(),
        expected
    );
}

#[test]
fn bounds_apply_to_associated_types() {
    #[derive(Serializable)]
    #[serializable(serde)]
    #[serde(bound(deserialize = "I::Item: serde::Deserialize<'de>",))]
    struct Row<I: Iterator> {
        value: I::Item,
        other: Option<<I as Iterator>::Item>,
    }

    trait Factory {
        type Hasher;
    }
    struct Backend;
    impl Factory for Backend {
        type Hasher = std::hash::RandomState;
    }
    #[derive(Serializable)]
    struct Table<T>(std::collections::HashMap<u8, T, <Backend as Factory>::Hasher>);

    check(
        &Table(std::collections::HashMap::from([(1, false)])),
        r#"{"1":false}"#,
    );

    let row = Row::<std::vec::IntoIter<u8>> {
        value: 1,
        other: Some(2),
    };
    let expected = r#"{"value":1,"other":2}"#;
    check(&row, expected);
    assert_eq!(serde_json::to_string(&row).unwrap(), expected);
}

#[test]
fn skipped_parameters_need_no_serialization_bound() {
    struct NotSerializable;

    #[derive(Serializable)]
    enum State<T> {
        Ready,
        #[serde(skip)]
        Local(T),
    }

    check(&State::<NotSerializable>::Ready, r#""ready""#);
    assert!(serialize_to_json_bytes(&State::Local(NotSerializable)).is_err());

    #[derive(Serializable)]
    struct Request<'a, T, const N: usize> {
        values: &'a [usize; N],
        #[serializable(skip)]
        _local: T,
    }

    check(
        &Request {
            values: &[1, 2],
            _local: NotSerializable,
        },
        r#"{"values":[1,2]}"#,
    );
}
