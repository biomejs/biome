use crate::{
    Checked, ErasedSerializable, Event, Number, Serializable, SerializationError, SerializeArray,
    SerializeMap, emit_one,
};

/// Writes one compact JSON document as UTF-8 bytes.
pub fn serialize_to_json_bytes<T: Serializable + ?Sized>(
    value: &T,
) -> Result<Vec<u8>, SerializationError> {
    let mut bytes = Vec::new();
    emit_one(value, &mut |event| write(&mut bytes, event))?;
    Ok(bytes)
}

fn write(out: &mut Vec<u8>, event: Event<'_>) -> Result<(), SerializationError> {
    match event {
        Event::Null => out.extend_from_slice(b"null"),
        Event::Bool(value) => out.extend_from_slice(if value { b"true" } else { b"false" }),
        Event::Str(text) => string(out, text),
        Event::Number(value) => out.extend_from_slice(
            number(value, &mut itoa::Buffer::new(), &mut zmij::Buffer::new())?.as_bytes(),
        ),
        Event::Array(_, items) => {
            out.push(b'[');
            Checked::run(Compound { out, index: 0 }, |array| items(array))?;
            out.push(b']');
        }
        Event::Map(_, entries) => {
            out.push(b'{');
            Checked::run(Compound { out, index: 0 }, |map| entries(map))?;
            out.push(b'}');
        }
    }
    Ok(())
}

struct Compound<'a> {
    out: &'a mut Vec<u8>,
    index: usize,
}

impl SerializeArray for Compound<'_> {
    fn element(&mut self, value: &dyn ErasedSerializable) -> Result<(), SerializationError> {
        if self.index != 0 {
            self.out.push(b',');
        }
        emit_one(value, &mut |event| write(self.out, event))
            .map_err(|error| error.at_index(self.index))?;
        self.index += 1;
        Ok(())
    }
}

impl SerializeMap for Compound<'_> {
    fn matches_tag(&self, key: Event<'_>, tag: &str) -> bool {
        key_name(key, &mut itoa::Buffer::new(), &mut zmij::Buffer::new())
            .is_ok_and(|name| name == tag)
    }

    fn entry(
        &mut self,
        key: &dyn ErasedSerializable,
        value: &dyn ErasedSerializable,
    ) -> Result<(), SerializationError> {
        if self.index != 0 {
            self.out.push(b',');
        }
        let mut wrote_key = false;
        emit_one(key, &mut |event| {
            let mut integer = itoa::Buffer::new();
            let mut float = zmij::Buffer::new();
            let name = key_name(event, &mut integer, &mut float)?;
            string(self.out, name);
            wrote_key = true;
            self.out.push(b':');
            emit_one(value, &mut |event| write(self.out, event)).map_err(|error| error.at_key(name))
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

pub(crate) fn key_name<'a>(
    event: Event<'a>,
    integer: &'a mut itoa::Buffer,
    float: &'a mut zmij::Buffer,
) -> Result<&'a str, SerializationError> {
    match event {
        Event::Str(name) => Ok(name),
        Event::Bool(true) => Ok("true"),
        Event::Bool(false) => Ok("false"),
        Event::Number(n) => number(n, integer, float),
        _ => Err(SerializationError::new(
            "Expected a string, number or boolean as a JSON key",
        )),
    }
}

fn number<'a>(
    value: Number<'a>,
    integer: &'a mut itoa::Buffer,
    float: &'a mut zmij::Buffer,
) -> Result<&'a str, SerializationError> {
    let text = match value {
        Number::Unsigned(n) => integer.format(n),
        Number::Signed(n) => integer.format(n),
        Number::U128(n) => integer.format(n),
        Number::I128(n) => integer.format(n),
        Number::F32(n) if n.is_finite() => float.format_finite(n),
        Number::F64(n) if n.is_finite() => float.format_finite(n),
        Number::Text(text) if valid_number(text) => text,
        Number::Text(_) => return Err(SerializationError::new("Invalid JSON number")),
        _ => return Err(SerializationError::new("JSON numbers must be finite")),
    };
    Ok(text)
}

pub(crate) fn valid_number(text: &str) -> bool {
    fn digits(bytes: &mut std::iter::Peekable<std::str::Bytes<'_>>) -> bool {
        if bytes.next_if(u8::is_ascii_digit).is_none() {
            return false;
        }
        while bytes.next_if(u8::is_ascii_digit).is_some() {}
        true
    }

    let mut bytes = text.bytes().peekable();
    bytes.next_if_eq(&b'-');
    match bytes.next() {
        Some(b'0') => {}
        Some(b'1'..=b'9') => while bytes.next_if(u8::is_ascii_digit).is_some() {},
        _ => return false,
    }
    if bytes.next_if_eq(&b'.').is_some() && !digits(&mut bytes) {
        return false;
    }
    if bytes.next_if(|b| matches!(b, b'e' | b'E')).is_some() {
        bytes.next_if(|b| matches!(b, b'-' | b'+'));
        if !digits(&mut bytes) {
            return false;
        }
    }
    bytes.next().is_none()
}

fn string(out: &mut Vec<u8>, text: &str) {
    const HEX: &[u8] = b"0123456789abcdef";
    out.push(b'"');
    let bytes = text.as_bytes();
    let mut start = 0;
    for (i, &byte) in bytes.iter().enumerate() {
        let escape = match byte {
            b'"' | b'\\' => byte,
            b'\n' => b'n',
            b'\r' => b'r',
            b'\t' => b't',
            8 => b'b',
            12 => b'f',
            0..=31 => b'u',
            _ => continue,
        };
        out.extend_from_slice(&bytes[start..i]);
        out.extend_from_slice(&[b'\\', escape]);
        if escape == b'u' {
            out.extend_from_slice(&[
                b'0',
                b'0',
                HEX[usize::from(byte >> 4)],
                HEX[usize::from(byte & 15)],
            ]);
        }
        start = i + 1;
    }
    out.extend_from_slice(&bytes[start..]);
    out.push(b'"');
}
