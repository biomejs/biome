//! Forwards Biome serialization to Serde consumers. Only the format bridge is
//! generic over the Serde serializer, not the traversal of each Rust type.

use crate::{
    Checked, ErasedSerializable, Event, Number, SerializationError, SerializeArray, SerializeMap,
};
use serde::ser::{Error, Serialize, SerializeMap as _, SerializeSeq, Serializer};
use std::cell::Cell;

pub fn serialize<S: Serializer>(
    value: &dyn ErasedSerializable,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    Child(value, &ErrorSlot::default()).serialize(serializer)
}

// Serde requires its own error type between calls to serialize. Keep the
// structured error alongside it so parents can extend the path on failure.
#[derive(Default)]
struct ErrorSlot(Cell<Option<SerializationError>>);

impl ErrorSlot {
    fn record<E: Error>(&self, error: SerializationError) -> E {
        let result = E::custom(&error);
        self.0.set(Some(error));
        result
    }

    fn recover(&self, error: impl Error) -> SerializationError {
        self.0
            .take()
            .unwrap_or_else(|| SerializationError::new(error.to_string()))
    }
}

struct Child<'a>(&'a dyn ErasedSerializable, &'a ErrorSlot);

impl Serialize for Child<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut serializer = Some(serializer);
        let mut output = None;
        self.0
            .emit_to(&mut |event| {
                let target = serializer
                    .take()
                    .ok_or_else(|| SerializationError::new("Expected a single serialized value"))?;
                output = Some(forward(event, target, self.1));
                Ok(())
            })
            .map_err(|error| self.1.record(error))?;
        output.ok_or_else(|| S::Error::custom("Missing serialized value"))?
    }
}

fn forward<S: Serializer>(
    event: Event<'_>,
    serializer: S,
    errors: &ErrorSlot,
) -> Result<S::Ok, S::Error> {
    match event {
        Event::Null => serializer.serialize_unit(),
        Event::Str(s) => serializer.serialize_str(s),
        Event::Bool(b) => serializer.serialize_bool(b),
        Event::Number(n) => match n {
            Number::Signed(v) => serializer.serialize_i64(v),
            Number::Unsigned(v) => serializer.serialize_u64(v),
            Number::I128(v) => serializer.serialize_i128(v),
            Number::U128(v) => serializer.serialize_u128(v),
            Number::F32(v) => serializer.serialize_f32(v),
            Number::F64(v) => serializer.serialize_f64(v),
            Number::Text(text) => {
                if !crate::json::valid_number(text) {
                    return Err(S::Error::custom("Invalid JSON number"));
                }
                if text == "-0" {
                    serializer.serialize_f64(-0.0)
                } else if let Ok(value) = text.parse::<u128>() {
                    serializer.serialize_u128(value)
                } else if let Ok(value) = text.parse::<i128>() {
                    serializer.serialize_i128(value)
                } else if let Ok(value) = text.parse::<f64>()
                    && value.is_finite()
                    && zmij::Buffer::new().format_finite(value) == text
                {
                    serializer.serialize_f64(value)
                } else {
                    Err(S::Error::custom(
                        "Cannot forward a textual number losslessly",
                    ))
                }
            }
        },
        Event::Array(len, items) => {
            let array = Array {
                inner: serializer.serialize_seq(len)?,
                errors,
                index: 0,
            };
            Checked::run(array, |array| items(array))
                .map_err(|error| errors.record(error))?
                .inner
                .end()
        }
        Event::Map(len, entries) => {
            let map = Map {
                inner: serializer.serialize_map(len)?,
                errors,
                index: 0,
            };
            Checked::run(map, |map| entries(map))
                .map_err(|error| errors.record(error))?
                .inner
                .end()
        }
    }
}

struct Array<'a, A> {
    inner: A,
    errors: &'a ErrorSlot,
    index: usize,
}

impl<A: SerializeSeq> SerializeArray for Array<'_, A> {
    fn element(&mut self, value: &dyn ErasedSerializable) -> Result<(), SerializationError> {
        self.inner
            .serialize_element(&Child(value, self.errors))
            .map_err(|error| self.errors.recover(error).at_index(self.index))?;
        self.index += 1;
        Ok(())
    }
}

struct Map<'a, M> {
    inner: M,
    errors: &'a ErrorSlot,
    index: usize,
}

impl<M: serde::ser::SerializeMap> SerializeMap for Map<'_, M> {
    fn matches_tag(&self, key: Event<'_>, tag: &str) -> bool {
        // The bridge preserves the JSON wire contract. Serde's human-readable
        // flag doesn't specify whether a format stringifies map keys.
        crate::json::key_name(key, &mut itoa::Buffer::new(), &mut zmij::Buffer::new())
            .is_ok_and(|name| name == tag)
    }

    fn entry(
        &mut self,
        key: &dyn ErasedSerializable,
        value: &dyn ErasedSerializable,
    ) -> Result<(), SerializationError> {
        let mut wrote_key = false;
        crate::emit_one(key, &mut |event| {
            let key = crate::erased_from_fn(|s| crate::Serializer::emit(s, event));
            self.inner
                .serialize_key(&Child(&key, self.errors))
                .map_err(|error| self.errors.recover(error))?;
            wrote_key = true;
            self.inner
                .serialize_value(&Child(value, self.errors))
                .map_err(|error| {
                    let error = self.errors.recover(error);
                    match crate::json::key_name(
                        event,
                        &mut itoa::Buffer::new(),
                        &mut zmij::Buffer::new(),
                    ) {
                        Ok(name) => error.at_key(name),
                        Err(_) => error.at_index(self.index),
                    }
                })
        })
        .map_err(|error| {
            if wrote_key {
                error
            } else {
                error.at_index(self.index)
            }
        })?;
        self.index += 1;
        Ok(())
    }
}
