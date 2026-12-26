use super::{ParsedNumber, key_name};
use crate::{
    Checked, ErasedSerializable, Event, Number, Serializable, SerializationError, SerializeArray,
    SerializeMap, emit_one,
};
use serde_json::{Map, Number as JsonNumber, Value};

/// Builds a JSON value directly for consumers that need to inspect or compare its children.
/// Numbers that cannot be represented without rounding are rejected.
pub fn serialize_to_json_value<T: Serializable + ?Sized>(
    value: &T,
) -> Result<Value, SerializationError> {
    build(value)
}

fn build(value: &(impl ErasedSerializable + ?Sized)) -> Result<Value, SerializationError> {
    let mut result = Value::Null;
    emit_one(value, &mut |event| {
        result = from_event(event)?;
        Ok(())
    })?;
    Ok(result)
}

fn from_event(event: Event<'_>) -> Result<Value, SerializationError> {
    Ok(match event {
        Event::Null => Value::Null,
        Event::Bool(b) => Value::Bool(b),
        Event::Str(s) => Value::String(s.to_owned()),
        Event::Number(n) => number(n)?,
        Event::Array(len, items) => {
            let array = Vec::with_capacity(len.unwrap_or_default().min(4096));
            Value::Array(Checked::run(array, |array| items(array))?)
        }
        Event::Map(_, entries) => {
            Value::Object(Checked::run(Object::default(), |map| entries(map))?.values)
        }
    })
}

fn number(number: Number<'_>) -> Result<Value, SerializationError> {
    let number = match number {
        Number::Unsigned(n) => return Ok(n.into()),
        Number::Signed(n) => return Ok(n.into()),
        Number::U128(n) => JsonNumber::from_u128(n),
        Number::I128(n) => JsonNumber::from_i128(n),
        Number::F32(n) if n.is_finite() => return Ok(n.into()),
        Number::F64(n) if n.is_finite() => return Ok(n.into()),
        Number::F32(_) | Number::F64(_) => {
            return Err(SerializationError::new("JSON numbers must be finite"));
        }
        Number::Text(text) => match ParsedNumber::from_text(text)? {
            ParsedNumber::Unsigned(n) => JsonNumber::from_u128(n),
            ParsedNumber::Signed(n) => JsonNumber::from_i128(n),
            ParsedNumber::Float(n) => JsonNumber::from_f64(n),
        },
    };
    number
        .map(Value::Number)
        .ok_or_else(|| SerializationError::new("Number outside the JSON value range"))
}

impl SerializeArray for Vec<Value> {
    fn element(&mut self, value: &dyn ErasedSerializable) -> Result<(), SerializationError> {
        self.push(build(value).map_err(|error| error.at_index(self.len()))?);
        Ok(())
    }
}

#[derive(Default)]
struct Object {
    values: Map<String, Value>,
    index: usize,
}

impl SerializeMap for Object {
    fn matches_tag(&self, key: Event<'_>, tag: &str) -> bool {
        super::key_matches_tag(key, tag)
    }

    fn entry(
        &mut self,
        key: &dyn ErasedSerializable,
        value: &dyn ErasedSerializable,
    ) -> Result<(), SerializationError> {
        let mut name = String::new();
        emit_one(key, &mut |event| {
            name.push_str(key_name(
                event,
                &mut itoa::Buffer::new(),
                &mut zmij::Buffer::new(),
            )?);
            Ok(())
        })
        .map_err(|error| error.at_index(self.index))?;
        let value = build(value).map_err(|error| error.at_key(&name))?;
        self.values.insert(name, value);
        self.index += 1;
        Ok(())
    }
}
