//! Implements serde's deserialization for types that implement [Deserializable].

use crate::{
    DefaultDeserializationContext, Deserializable, DeserializationContext,
    DeserializationDiagnostic, json::deserialize_from_json_ast_with_context,
};
use biome_diagnostics::{Error as DiagnosticError, PrintDescription, Severity};
use biome_json_parser::{JsonParserOptions, parse_json};
use serde::de::{DeserializeSeed, Deserializer, Error, MapAccess, SeqAccess, Visitor};
use std::fmt;

/// Deserializes a `T` from a serde data format with its [Deserializable]
/// implementation.
///
/// Returns an error when the deserialization reports a diagnostic with a
/// severity of at least [Severity::Error], and drops the other diagnostics.
/// Validators don't run, because [DeserializationContext::is_transport] returns
/// `true`.
///
/// ## Examples
///
/// ```
/// use biome_deserialize::adapters;
/// use biome_deserialize_macros::Deserializable;
///
/// #[derive(Debug, Default, Deserializable, Eq, PartialEq)]
/// struct Person { name: String }
///
/// impl<'de> serde::Deserialize<'de> for Person {
///     fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
///         adapters::serde::deserialize(deserializer)
///     }
/// }
///
/// let person: Person = serde_json::from_str(r#"{ "name": "Ada" }"#).unwrap();
/// assert_eq!(person, Person { name: "Ada".to_string() });
/// assert!(serde_json::from_str::<Person>(r#"{ "name": 1 }"#).is_err());
/// ```
pub fn deserialize<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserializable,
{
    // [Deserializable] is compiled for every type of source value. JSON text
    // reuses the JSON implementation instead of adding one for serde.
    let mut source = String::new();
    JsonWriter(&mut source).deserialize(deserializer)?;
    deserialize_from_source(&source).map_err(Error::custom)
}

fn deserialize_from_source<T: Deserializable>(source: &str) -> Result<T, String> {
    let parse = parse_json(source, JsonParserOptions::default());
    let mut ctx = TransportContext(DefaultDeserializationContext::new(""));
    let value = deserialize_from_json_ast_with_context(&parse.tree(), &mut ctx);
    let errors: Vec<_> = parse
        .into_diagnostics()
        .into_iter()
        .map(DiagnosticError::from)
        .chain(ctx.0.diagnostics)
        .filter(|diagnostic| diagnostic.severity() >= Severity::Error)
        .map(|diagnostic| PrintDescription(&diagnostic).to_string())
        .collect();
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    value.ok_or_else(|| "the value has an unexpected type".to_string())
}

struct TransportContext(DefaultDeserializationContext<'static>);

impl DeserializationContext for TransportContext {
    type State = ();

    fn id(&self) -> Option<&str> {
        self.0.id()
    }

    fn report(&mut self, diagnostic: DeserializationDiagnostic) {
        self.0.report(diagnostic);
    }

    fn state(&self) -> &() {
        self.0.state()
    }

    fn state_mut(&mut self) -> &mut () {
        self.0.state_mut()
    }

    fn is_transport(&self) -> bool {
        true
    }
}

/// Appends a serde value to a string as JSON. Object members keep their order.
struct JsonWriter<'a>(&'a mut String);

impl JsonWriter<'_> {
    fn write_number<E: Error>(self, value: impl Into<serde_json::Number>) -> Result<(), E> {
        self.0.push_str(&value.into().to_string());
        Ok(())
    }
}

impl<'de> DeserializeSeed<'de> for JsonWriter<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for JsonWriter<'_> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("a JSON value")
    }

    fn visit_bool<E: Error>(self, value: bool) -> Result<(), E> {
        self.0.push_str(if value { "true" } else { "false" });
        Ok(())
    }

    fn visit_i64<E: Error>(self, value: i64) -> Result<(), E> {
        self.write_number(value)
    }

    fn visit_u64<E: Error>(self, value: u64) -> Result<(), E> {
        self.write_number(value)
    }

    fn visit_f64<E: Error>(self, value: f64) -> Result<(), E> {
        let number = serde_json::Number::from_f64(value)
            .ok_or_else(|| E::custom("JSON numbers must be finite"))?;
        self.write_number(number)
    }

    fn visit_str<E: Error>(self, value: &str) -> Result<(), E> {
        self.0
            .push_str(&serde_json::to_string(value).map_err(E::custom)?);
        Ok(())
    }

    fn visit_none<E: Error>(self) -> Result<(), E> {
        self.visit_unit()
    }

    fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        self.deserialize(deserializer)
    }

    fn visit_unit<E: Error>(self) -> Result<(), E> {
        self.0.push_str("null");
        Ok(())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<(), A::Error> {
        self.0.push('[');
        let start = self.0.len();
        loop {
            let end = self.0.len();
            if end > start {
                self.0.push(',');
            }
            if items.next_element_seed(JsonWriter(self.0))?.is_none() {
                self.0.truncate(end);
                break;
            }
        }
        self.0.push(']');
        Ok(())
    }

    fn visit_map<A: MapAccess<'de>>(self, mut members: A) -> Result<(), A::Error> {
        self.0.push('{');
        let start = self.0.len();
        while let Some(key) = members.next_key::<String>()? {
            let end = self.0.len();
            if end > start {
                self.0.push(',');
            }
            JsonWriter(self.0).visit_str(&key)?;
            self.0.push(':');
            let value_start = self.0.len();
            members.next_value_seed(JsonWriter(self.0))?;
            // Serde reads `null` as an absent `Option`, while [Deserializable]
            // can reject the object that contains it.
            if &self.0[value_start..] == "null" {
                self.0.truncate(end);
            }
        }
        self.0.push('}');
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::de::value::StrDeserializer;

    fn to_json_text(source: &str) -> String {
        let mut text = String::new();
        JsonWriter(&mut text)
            .deserialize(&mut serde_json::Deserializer::from_str(source))
            .unwrap();
        text
    }

    #[test]
    fn writes_values_in_their_original_order() {
        let source = r#"{"z":[1,-2,0.5,[],{}],"a":{"nested":[null],"on":true},"m":"x"}"#;
        assert_eq!(to_json_text(source), source);
    }

    #[test]
    fn leaves_out_null_members() {
        assert_eq!(
            to_json_text(r#"{"a":null,"b":1,"c":null,"d":{"e":null},"f":2,"g":null}"#),
            r#"{"b":1,"d":{},"f":2}"#
        );
    }

    #[test]
    fn escapes_keys_and_strings() {
        let source = r#"{"a\"b":"C:\\dir\n\\d+ é"}"#;
        assert_eq!(to_json_text(source), source);
        assert_eq!(
            deserialize::<_, String>(StrDeserializer::<serde_json::Error>::new("\\d+\n\"é"))
                .unwrap(),
            "\\d+\n\"é"
        );
    }

    #[test]
    fn fails_when_the_type_is_unexpected() {
        let error = deserialize::<_, bool>(StrDeserializer::<serde_json::Error>::new("on"))
            .unwrap_err()
            .to_string();
        assert!(error.contains("boolean"), "{error}");
    }
}
