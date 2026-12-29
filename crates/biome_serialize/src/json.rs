use crate::{
    ErasedSerializable, Event, Number, Serializable, SerializationError, SerializeArray,
    SerializeMap, emit_one,
};

#[cfg(feature = "json_syntax")]
mod syntax;
#[cfg(feature = "json_syntax")]
pub use syntax::{JsonObjectLayout, serialize_to_json_root};

#[cfg(feature = "serde_json")]
mod value;
#[cfg(feature = "serde_json")]
pub use value::serialize_to_json_value;

/// Writes one compact JSON document as UTF-8 bytes.
pub fn serialize_to_json_bytes<T: Serializable + ?Sized>(
    value: &T,
) -> Result<Vec<u8>, SerializationError> {
    serialize_to_json_string(value).map(String::into_bytes)
}

/// Writes one compact JSON document.
pub fn serialize_to_json_string<T: Serializable + ?Sized>(
    value: &T,
) -> Result<String, SerializationError> {
    document(value, None)
}

/// Writes JSON with two-space indentation and no trailing newline.
pub fn serialize_to_pretty_json_string<T: Serializable + ?Sized>(
    value: &T,
) -> Result<String, SerializationError> {
    document(value, Some(0))
}

fn document(
    value: &(impl ErasedSerializable + ?Sized),
    indent: Option<usize>,
) -> Result<String, SerializationError> {
    let mut out = String::new();
    emit_one(value, &mut |event| write(&mut out, event, indent))?;
    Ok(out)
}

fn write(
    out: &mut String,
    event: Event<'_>,
    indent: Option<usize>,
) -> Result<(), SerializationError> {
    match event {
        Event::Null => out.push_str("null"),
        Event::Bool(value) => out.push_str(if value { "true" } else { "false" }),
        Event::Str(text) => string(out, text),
        Event::Number(value) => out.push_str(number(
            value,
            &mut itoa::Buffer::new(),
            &mut zmij::Buffer::new(),
        )?),
        Event::Array(_, items) => {
            out.push('[');
            items.write_to(Compound::new(out, indent))?.finish(']');
        }
        Event::Map(_, entries) => {
            out.push('{');
            entries.write_to(Compound::new(out, indent))?.finish('}');
        }
    }
    Ok(())
}

struct Compound<'a> {
    out: &'a mut String,
    index: usize,
    indent: Option<usize>,
}

impl<'a> Compound<'a> {
    fn new(out: &'a mut String, indent: Option<usize>) -> Self {
        Self {
            out,
            index: 0,
            indent: indent.map(|spaces| spaces + 2),
        }
    }

    fn separator(&mut self) {
        if self.index != 0 {
            self.out.push(',');
        }
        if let Some(spaces) = self.indent {
            self.out.push('\n');
            self.out.extend(std::iter::repeat_n(' ', spaces));
        }
    }

    fn finish(self, close: char) {
        if self.index > 0
            && let Some(spaces) = self.indent
        {
            self.out.push('\n');
            self.out.extend(std::iter::repeat_n(' ', spaces - 2));
        }
        self.out.push(close);
    }
}

impl SerializeArray for Compound<'_> {
    fn element(&mut self, value: &dyn ErasedSerializable) -> Result<(), SerializationError> {
        self.separator();
        emit_one(value, &mut |event| write(self.out, event, self.indent))
            .map_err(|error| error.at_index(self.index))?;
        self.index += 1;
        Ok(())
    }
}

impl SerializeMap for Compound<'_> {
    fn matches_tag(&self, key: Event<'_>, tag: &str) -> bool {
        key_matches_tag(key, tag)
    }

    fn entry(
        &mut self,
        key: &dyn ErasedSerializable,
        value: &dyn ErasedSerializable,
    ) -> Result<(), SerializationError> {
        self.separator();
        with_key(key, self.index, |name| {
            string(self.out, name);
            self.out
                .push_str(if self.indent.is_some() { ": " } else { ":" });
            emit_one(value, &mut |event| write(self.out, event, self.indent))
        })?;
        self.index += 1;
        Ok(())
    }
}

fn with_key(
    key: &dyn ErasedSerializable,
    index: usize,
    mut entry: impl FnMut(&str) -> Result<(), SerializationError>,
) -> Result<(), SerializationError> {
    let mut has_name = false;
    emit_one(key, &mut |event| {
        let mut integer = itoa::Buffer::new();
        let mut float = zmij::Buffer::new();
        let name = key_name(event, &mut integer, &mut float)?;
        has_name = true;
        entry(name).map_err(|error| error.at_key(name))
    })
    .map_err(|error| {
        if has_name {
            error
        } else {
            error.at_index(index)
        }
    })
}

pub(crate) fn key_matches_tag(key: Event<'_>, tag: &str) -> bool {
    key_name(key, &mut itoa::Buffer::new(), &mut zmij::Buffer::new()).is_ok_and(|name| name == tag)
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

#[cfg(any(feature = "serde", feature = "serde_json"))]
pub(crate) enum ParsedNumber {
    Unsigned(u128),
    Signed(i128),
    Float(f64),
}

#[cfg(any(feature = "serde", feature = "serde_json"))]
impl ParsedNumber {
    pub(crate) fn from_text(text: &str) -> Result<Self, SerializationError> {
        if !valid_number(text) {
            return Err(SerializationError::new("Invalid JSON number"));
        }
        if text == "-0" {
            Ok(Self::Float(-0.0))
        } else if let Ok(value) = text.parse() {
            Ok(Self::Unsigned(value))
        } else if let Ok(value) = text.parse() {
            Ok(Self::Signed(value))
        } else if let Ok(value) = text.parse::<f64>()
            && value.is_finite()
            && zmij::Buffer::new().format_finite(value) == text
        {
            Ok(Self::Float(value))
        } else {
            Err(SerializationError::new(
                "Cannot forward a textual number losslessly",
            ))
        }
    }
}

fn valid_number(text: &str) -> bool {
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

fn string(out: &mut String, text: &str) {
    const HEX: &[u8] = b"0123456789abcdef";
    out.push('"');
    let mut start = 0;
    for (i, byte) in text.bytes().enumerate() {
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
        out.push_str(&text[start..i]);
        out.push('\\');
        out.push(char::from(escape));
        if escape == b'u' {
            out.push_str("00");
            out.push(char::from(HEX[usize::from(byte >> 4)]));
            out.push(char::from(HEX[usize::from(byte & 15)]));
        }
        start = i + 1;
    }
    out.push_str(&text[start..]);
    out.push('"');
}
