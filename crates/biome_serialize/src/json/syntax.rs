use super::{key_matches_tag, number, string, with_key};
use crate::{
    ErasedSerializable, Event, Serializable, SerializationError, SerializeArray, SerializeMap,
    emit_one,
};
use biome_json_factory::make::{self, token};
use biome_json_syntax::{AnyJsonValue, JsonMember, JsonRoot, JsonSyntaxKind, JsonSyntaxToken, T};
use biome_rowan::TriviaPiece;

/// Controls the layout hint read by the JSON formatter in automatic expansion mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum JsonObjectLayout {
    /// Emit no trivia. Short objects can fit on one line.
    #[default]
    Compact,
    /// Put a newline before the first member of each object. Arrays remain compact.
    Expanded,
}

/// Builds a JSON syntax tree directly, preserving member order and numeric spellings.
pub fn serialize_to_json_root<T: Serializable + ?Sized>(
    value: &T,
    layout: JsonObjectLayout,
) -> Result<JsonRoot, SerializationError> {
    let mut builder = TreeBuilder {
        layout,
        remaining: u32::MAX as usize,
    };
    Ok(make::json_root(builder.build(value)?, token(T![EOF])).build())
}

struct TreeBuilder {
    layout: JsonObjectLayout,
    // Rowan stores both token lengths and cumulative offsets as u32.
    remaining: usize,
}

impl TreeBuilder {
    fn consume(&mut self, bytes: usize) -> Result<(), SerializationError> {
        self.remaining = self.remaining.checked_sub(bytes).ok_or_else(|| {
            SerializationError::new("JSON syntax tree exceeds the maximum text size")
        })?;
        Ok(())
    }

    fn build(
        &mut self,
        value: &(impl ErasedSerializable + ?Sized),
    ) -> Result<AnyJsonValue, SerializationError> {
        let mut result = None;
        emit_one(value, &mut |event| {
            result = Some(self.build_event(event)?);
            Ok(())
        })?;
        Ok(result.expect("emit_one requires a value"))
    }

    fn build_event(&mut self, event: Event<'_>) -> Result<AnyJsonValue, SerializationError> {
        Ok(match event {
            Event::Null => make::json_null_value(self.keyword(T![null])?).into(),
            Event::Bool(value) => {
                make::json_boolean_value(self.keyword(if value { T![true] } else { T![false] })?)
                    .into()
            }
            Event::Str(text) => make::json_string_value(self.string_token(text, false)?).into(),
            Event::Number(value) => {
                let mut integer = itoa::Buffer::new();
                let mut float = zmij::Buffer::new();
                let literal = number(value, &mut integer, &mut float)?;
                self.consume(literal.len())?;
                make::json_number_value(JsonSyntaxToken::new_detached(
                    JsonSyntaxKind::JSON_NUMBER_LITERAL,
                    literal,
                    [],
                    [],
                ))
                .into()
            }
            Event::Array(len, items) => {
                let list = items.write_to(List::new(len, self)?)?;
                let commas = separators(list.items.len());
                make::json_array_value(
                    token(T!['[']),
                    make::json_array_element_list(list.items, commas),
                    token(T![']']),
                )
                .into()
            }
            Event::Map(len, entries) => {
                let list = entries.write_to(List::new(len, self)?)?;
                let commas = separators(list.items.len());
                make::json_object_value(
                    token(T!['{']),
                    make::json_member_list(list.items, commas),
                    token(T!['}']),
                )
                .into()
            }
        })
    }

    fn keyword(&mut self, kind: JsonSyntaxKind) -> Result<JsonSyntaxToken, SerializationError> {
        let token = token(kind);
        self.consume(token.text().len())?;
        Ok(token)
    }

    fn string_token(
        &mut self,
        text: &str,
        newline: bool,
    ) -> Result<JsonSyntaxToken, SerializationError> {
        self.consume(text.len())?;
        let mut literal = String::with_capacity(text.len() + 3);
        if newline {
            literal.push('\n');
        }
        string(&mut literal, text);
        self.consume(literal.len() - text.len())?;
        Ok(JsonSyntaxToken::new_detached(
            JsonSyntaxKind::JSON_STRING_LITERAL,
            &literal,
            newline.then(|| TriviaPiece::newline(1)),
            [],
        ))
    }
}

fn separators(len: usize) -> impl ExactSizeIterator<Item = JsonSyntaxToken> {
    std::iter::repeat_n(token(T![,]), len.saturating_sub(1))
}

struct List<'a, T> {
    items: Vec<T>,
    builder: &'a mut TreeBuilder,
}

impl<'a, T> List<'a, T> {
    fn new(len: Option<usize>, builder: &'a mut TreeBuilder) -> Result<Self, SerializationError> {
        builder.consume(2)?; // Opening and closing delimiters.
        Ok(Self {
            items: Vec::with_capacity(len.unwrap_or_default().min(4096)),
            builder,
        })
    }
}

impl SerializeArray for List<'_, AnyJsonValue> {
    fn element(&mut self, value: &dyn ErasedSerializable) -> Result<(), SerializationError> {
        let element = self
            .builder
            .consume(usize::from(!self.items.is_empty()))
            .and_then(|()| self.builder.build(value))
            .map_err(|error| error.at_index(self.items.len()))?;
        self.items.push(element);
        Ok(())
    }
}

impl SerializeMap for List<'_, JsonMember> {
    fn matches_tag(&self, key: Event<'_>, tag: &str) -> bool {
        key_matches_tag(key, tag)
    }

    fn entry(
        &mut self,
        key: &dyn ErasedSerializable,
        value: &dyn ErasedSerializable,
    ) -> Result<(), SerializationError> {
        with_key(key, self.items.len(), |name| {
            let first = self.items.is_empty();
            self.builder.consume(1 + usize::from(!first))?; // Colon and optional comma.
            let newline = first && self.builder.layout == JsonObjectLayout::Expanded;
            self.items.push(make::json_member(
                make::json_member_name(self.builder.string_token(name, newline)?).into(),
                token(T![:]),
                self.builder.build(value)?,
            ));
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn tree_size_includes_encoded_tokens_delimiters_and_trivia() {
        let data = BTreeMap::from([
            ("a\n", (true, false, (), 123, "é\0")),
            ("b", (false, true, (), 0, "")),
        ]);
        let layout = JsonObjectLayout::Expanded;
        let size = serialize_to_json_root(&data, layout)
            .unwrap()
            .to_string()
            .len();
        let mut builder = TreeBuilder {
            layout,
            remaining: size,
        };
        builder.build(&data).unwrap();
        assert_eq!(builder.remaining, 0);
        builder.remaining = size - 1;
        assert!(builder.build(&data).is_err());
        builder.remaining = 7;
        assert!(builder.build("\0").is_err());
    }
}
